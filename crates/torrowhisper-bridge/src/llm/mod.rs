//! Backend-independent language-model provider layer.
//!
//! [`provider_for`] is the single place that turns a backend-agnostic
//! [`LlmModelRef`] into a runnable [`LlmProvider`]. Post-processing goes
//! through here instead of dispatching on backend types
//! themselves. The local GGUF backend runs in the existing `torrowhisper-llm-helper`
//! subprocess (ggml symbol-collision workaround); remote backends are blocking
//! HTTP calls.

mod anthropic;
mod apple_foundation;
// Only Apple's on-device model needs chunking so far; other targets compile
// it for the unit tests alone.
#[cfg_attr(
    not(all(target_os = "macos", target_arch = "aarch64")),
    allow(dead_code)
)]
mod context_budget;
mod gemini;
pub(crate) mod keychain;
mod lm_studio;
mod ollama;
mod openai_compatible;
pub(crate) mod registry;

use std::{
    io::{BufRead, BufReader},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use serde_json::Value;

use reqwest::blocking::Client;
use torrowhisper_core::{AppSettings, CustomLlmSource, LlmBackendKind, LlmModelRef, LlmPreset};

use crate::{llm_model_manager, local_llm, vocabulary::append_to_prompt};

/// User-Agent sent on remote/cloud provider HTTP calls.
pub(crate) const USER_AGENT: &str = "torrowhisper-bridge/0.1";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(45);

/// A runnable language-model backend.
///
/// `role_prompt` is the active mode's raw prompt (its "role"). Each backend
/// applies its own system-prompt convention: the local GGUF backend forwards it
/// straight to the llama helper (which builds the chat format), while remote and
/// cloud backends wrap it via [`build_system_prompt`].
pub trait LlmProvider {
    fn generate(
        &self,
        role_prompt: &str,
        user_text: &str,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<String, String>;

    /// The leading part of `terms` that fits next to `role_prompt` and
    /// `user_text`. The default keeps all of them, which suits cloud models with
    /// their large context; backends with a small context override this.
    fn fit_vocabulary<'a>(
        &self,
        _role_prompt: &str,
        _user_text: &str,
        terms: &'a [String],
    ) -> &'a [String] {
        terms
    }

    /// Conversational generation. Unlike [`generate`]
    /// — which frames `role_prompt` as a "revise this dictated text"
    /// instruction — `chat` uses `system_prompt` directly as the assistant's
    /// system message and `user_text` as the user's turn, so the model answers
    /// the question instead of rewriting it. Dormant since the chat plugin was
    /// removed (#34); kept as a generic capability of the provider layer.
    ///
    /// `session_key` is a stable per-conversation identifier. Backends that
    /// support long-term memory scope it to this conversation; the rest ignore it.
    fn chat(
        &self,
        system_prompt: &str,
        user_text: &str,
        session_key: Option<&str>,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<String, String>;

    /// Streaming variant of [`chat`]: `on_chunk` is called with each text delta
    /// as it arrives, and the full accumulated answer is returned. The default
    /// produces the whole answer up front and emits it as a single chunk — so
    /// non-streaming backends still work through the streaming path; SSE-capable
    /// backends (OpenAI-compatible) override this.
    fn chat_stream(
        &self,
        system_prompt: &str,
        user_text: &str,
        session_key: Option<&str>,
        cancelled: &Arc<AtomicBool>,
        on_chunk: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        let full = self.chat(system_prompt, user_text, session_key, cancelled)?;
        if !full.is_empty() {
            on_chunk(&full);
        }
        Ok(full)
    }
}

/// [`LlmProvider::generate`] with the preferred spellings appended to the
/// instruction. When the context is tight the list is shortened, never the
/// text. Without terms the request is the same as a plain `generate`.
pub(crate) fn generate_with_vocabulary(
    provider: &dyn LlmProvider,
    role_prompt: &str,
    vocabulary: &[String],
    user_text: &str,
    cancelled: &Arc<AtomicBool>,
) -> Result<String, String> {
    if vocabulary.is_empty() {
        return provider.generate(role_prompt, user_text, cancelled);
    }
    let terms = provider.fit_vocabulary(role_prompt, user_text, vocabulary);
    if terms.len() < vocabulary.len() {
        log::info!(
            target: "post_processing",
            "vocabulary shortened to {} of {} terms to fit the context",
            terms.len(),
            vocabulary.len()
        );
    }
    provider.generate(&append_to_prompt(role_prompt, terms), user_text, cancelled)
}

/// Context assumed for models whose real size is not known here (Ollama, LM
/// Studio, Apple before macOS 26.4). Ollama cuts a request that does not fit
/// without an error, so this is the smallest usual default.
const ASSUMED_CONTEXT_TOKENS: usize = 4_096;

/// Room for the fixed wording and chat format a backend puts around
/// instruction and text.
const PROMPT_FRAME_TOKENS: usize = 200;

/// Vocabulary that fits a context of `context` tokens by estimate, with
/// `answer` tokens kept free for the output.
fn fit_vocabulary_estimated<'a>(
    context: usize,
    answer: usize,
    role_prompt: &str,
    user_text: &str,
    terms: &'a [String],
) -> &'a [String] {
    let used = PROMPT_FRAME_TOKENS + answer + context_budget::estimate_tokens(user_text);
    context_budget::fit_terms(terms, context.saturating_sub(used), |terms| {
        let prompt = context_budget::estimate_tokens(&append_to_prompt(role_prompt, terms));
        // Rare names and abbreviations take more tokens than ordinary words.
        let names: usize = terms
            .iter()
            .map(|term| context_budget::estimate_tokens(term))
            .sum();
        Some(prompt + names.div_ceil(2))
    })
}

/// [`fit_vocabulary_estimated`] for a model of unknown context size. The answer
/// is about as long as the text.
fn fit_vocabulary_assumed<'a>(
    role_prompt: &str,
    user_text: &str,
    terms: &'a [String],
) -> &'a [String] {
    fit_vocabulary_estimated(
        ASSUMED_CONTEXT_TOKENS,
        context_budget::estimate_tokens(user_text),
        role_prompt,
        user_text,
        terms,
    )
}

/// Resolves a [`LlmModelRef`] into a runnable provider. The single dispatch
/// point used by post-processing.
pub fn provider_for(
    model: &LlmModelRef,
    settings: &AppSettings,
) -> Result<Box<dyn LlmProvider>, String> {
    match model {
        LlmModelRef::AppleSystem => Ok(Box::new(apple_foundation::AppleFoundationProvider)),
        LlmModelRef::LocalPreset { preset } => Ok(Box::new(LocalGgufProvider::Preset(*preset))),
        LlmModelRef::LocalCustom { id } => {
            let custom = settings
                .custom_llm_models
                .iter()
                .find(|entry| &entry.id == id)
                .ok_or_else(|| format!("Custom language model '{id}' is not known in settings."))?;
            let path = match &custom.source {
                CustomLlmSource::LocalPath { path } => PathBuf::from(path),
                CustomLlmSource::DownloadUrl { .. } => {
                    let path = llm_model_manager::default_custom_llm_path(&custom.id)?;
                    if !path.exists() {
                        return Err(format!(
                            "Custom language model '{}' has not been downloaded yet.",
                            custom.name
                        ));
                    }
                    path
                }
            };
            Ok(Box::new(LocalGgufProvider::Custom {
                id: custom.id.clone(),
                name: custom.name.clone(),
                path,
            }))
        }
        LlmModelRef::Ollama { model_name } => Ok(Box::new(ollama::OllamaProvider::new(
            settings.ollama.endpoint.clone(),
            model_name.clone(),
        ))),
        LlmModelRef::LmStudio { model_name } => Ok(Box::new(lm_studio::LmStudioProvider::new(
            settings.lm_studio.endpoint.clone(),
            model_name.clone(),
        ))),
        LlmModelRef::OpenAiCompatible {
            provider,
            model_name,
        } => {
            let api_key = require_api_key(provider.backend_kind())?;
            Ok(Box::new(
                openai_compatible::OpenAiCompatibleProviderImpl::new(
                    *provider,
                    model_name.clone(),
                    api_key,
                ),
            ))
        }
        LlmModelRef::Anthropic { model_name } => {
            let api_key = require_api_key(LlmBackendKind::Anthropic)?;
            Ok(Box::new(anthropic::AnthropicProvider::new(
                model_name.clone(),
                api_key,
            )))
        }
        LlmModelRef::Gemini { model_name } => {
            let api_key = require_api_key(LlmBackendKind::Gemini)?;
            Ok(Box::new(gemini::GeminiProvider::new(
                model_name.clone(),
                api_key,
            )))
        }
    }
}

/// Fetches a cloud backend's Keychain API key, or a clear error if unset.
fn require_api_key(kind: LlmBackendKind) -> Result<String, String> {
    keychain::get_api_key(kind)
        .ok_or_else(|| format!("API key for {} is not configured.", kind.label()))
}

/// Local GGUF backend, backed by the shared llama-helper subprocess.
enum LocalGgufProvider {
    Preset(LlmPreset),
    Custom {
        id: String,
        name: String,
        path: PathBuf,
    },
}

/// Output tokens the llama helper reserves (`MAX_OUTPUT_TOKENS` there). It
/// rejects a prompt that does not leave this much of the context free.
const HELPER_OUTPUT_TOKENS: usize = 512;

impl LlmProvider for LocalGgufProvider {
    fn fit_vocabulary<'a>(
        &self,
        role_prompt: &str,
        user_text: &str,
        terms: &'a [String],
    ) -> &'a [String] {
        let context = match self {
            LocalGgufProvider::Preset(preset) => preset.context_size(),
            LocalGgufProvider::Custom { .. } => local_llm::CUSTOM_CONTEXT_SIZE,
        };
        fit_vocabulary_estimated(
            context as usize,
            HELPER_OUTPUT_TOKENS,
            role_prompt,
            user_text,
            terms,
        )
    }

    fn generate(
        &self,
        role_prompt: &str,
        user_text: &str,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<String, String> {
        match self {
            LocalGgufProvider::Preset(preset) => {
                local_llm::generate_with_shared_runtime(*preset, role_prompt, user_text, cancelled)
            }
            LocalGgufProvider::Custom { id, name, path } => local_llm::generate_with_custom_path(
                id,
                name,
                path,
                role_prompt,
                user_text,
                cancelled,
            ),
        }
    }

    fn chat(
        &self,
        system_prompt: &str,
        user_text: &str,
        _session_key: Option<&str>,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<String, String> {
        match self {
            LocalGgufProvider::Preset(preset) => {
                local_llm::chat_with_shared_runtime(*preset, system_prompt, user_text, cancelled)
            }
            LocalGgufProvider::Custom { id, name, path } => local_llm::chat_with_custom_path(
                id,
                name,
                path,
                system_prompt,
                user_text,
                cancelled,
            ),
        }
    }
}

/// Shared blocking HTTP client for remote/cloud providers.
pub(crate) fn build_http_client() -> Result<Client, String> {
    build_http_client_with_timeout(REQUEST_TIMEOUT)
}

/// Blocking HTTP client with a custom request timeout.
pub(crate) fn build_http_client_with_timeout(timeout: Duration) -> Result<Client, String> {
    Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|err| format!("HTTP client for the language model could not be created: {err}"))
}

/// Reads an OpenAI-style streaming Chat-Completions response (`text/event-stream`
/// with `data: {chunk}` lines, terminated by `data: [DONE]`), forwarding each
/// `choices[0].delta.content` delta to `on_chunk` and returning the full
/// accumulated text. Used by the OpenAI-compatible backends.
pub(crate) fn stream_chat_completion(
    response: reqwest::blocking::Response,
    label: &str,
    cancelled: &Arc<AtomicBool>,
    on_chunk: &mut dyn FnMut(&str),
) -> Result<String, String> {
    let status = response.status();
    if !status.is_success() {
        return Err(format!("{label} returned HTTP {status}."));
    }

    let mut full = String::new();
    let reader = BufReader::new(response);
    for line in reader.lines() {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }
        let line = line.map_err(|err| format!("{label} stream could not be read: {err}"))?;
        let Some(data) = line.strip_prefix("data:") else {
            continue; // event:, id:, comments, blank separators
        };
        let data = data.trim();
        if data.is_empty() {
            continue;
        }
        if data == "[DONE]" {
            break;
        }
        let Ok(value) = serde_json::from_str::<Value>(data) else {
            continue; // tolerate non-JSON keep-alive / progress events
        };
        if let Some(delta) = value
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|choices| choices.first())
            .and_then(|choice| choice.get("delta"))
            .and_then(|delta| delta.get("content"))
            .and_then(Value::as_str)
            && !delta.is_empty()
        {
            full.push_str(delta);
            on_chunk(delta);
        }
    }

    if full.trim().is_empty() {
        return Err(format!("{label} stream contained no answer text."));
    }
    Ok(full)
}

/// Wraps the mode's role prompt into a system prompt for chat-style APIs that
/// take a system message (Ollama, LM Studio, OpenAI-compatible, ...).
pub(crate) fn build_system_prompt(mode_prompt: &str) -> String {
    let base = "You edit dictated text according to a configured role. Return only the final text — no explanations or meta comments.";
    let trimmed = mode_prompt.trim();
    if trimmed.is_empty() {
        base.to_owned()
    } else {
        format!("{base}\n\nRole context:\n{trimmed}")
    }
}

/// Joins a base endpoint with an API path, avoiding a duplicated `/v1` or `/api`
/// segment when the user already included it in the endpoint.
pub(crate) fn join_base_url(endpoint: &str, suffix: &str) -> String {
    let base = endpoint.trim().trim_end_matches('/');
    if suffix.starts_with("/v1/") && base.ends_with("/v1") {
        return format!("{base}{}", &suffix[3..]);
    }
    if suffix.starts_with("/api/") && base.ends_with("/api") {
        return format!("{base}{}", &suffix[4..]);
    }
    format!("{base}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_prompt_gets_safe_default_instruction() {
        let prompt = build_system_prompt("");
        assert!(prompt.contains("Return only the final text"));
    }

    #[test]
    fn role_prompt_is_appended_as_context() {
        let prompt = build_system_prompt("Use developer tone.");
        assert!(prompt.contains("Role context:"));
        assert!(prompt.contains("Use developer tone."));
    }

    /// Records the instruction and text it is asked to run.
    struct RecordingProvider {
        context: usize,
        seen: std::cell::RefCell<Vec<(String, String)>>,
    }

    impl RecordingProvider {
        fn new(context: usize) -> Self {
            Self {
                context,
                seen: Default::default(),
            }
        }

        fn request(&self, role: &str, terms: &[String], text: &str) -> (String, String) {
            let cancelled = Arc::new(AtomicBool::new(false));
            generate_with_vocabulary(self, role, terms, text, &cancelled).unwrap();
            self.seen.borrow_mut().pop().unwrap()
        }
    }

    impl LlmProvider for RecordingProvider {
        fn generate(
            &self,
            role_prompt: &str,
            user_text: &str,
            _cancelled: &Arc<AtomicBool>,
        ) -> Result<String, String> {
            self.seen
                .borrow_mut()
                .push((role_prompt.to_owned(), user_text.to_owned()));
            Ok(String::new())
        }

        fn fit_vocabulary<'a>(
            &self,
            role_prompt: &str,
            user_text: &str,
            terms: &'a [String],
        ) -> &'a [String] {
            fit_vocabulary_estimated(self.context, 512, role_prompt, user_text, terms)
        }

        fn chat(
            &self,
            _system_prompt: &str,
            _user_text: &str,
            _session_key: Option<&str>,
            _cancelled: &Arc<AtomicBool>,
        ) -> Result<String, String> {
            unreachable!()
        }
    }

    #[test]
    fn vocabulary_reaches_the_instruction_but_not_the_text() {
        let terms = vec!["Traefik".to_owned(), "Herdr".to_owned()];
        let (role, text) =
            RecordingProvider::new(4_096).request("Fix it.", &terms, "Träfik läuft im Container");
        assert!(role.starts_with("Fix it."));
        assert!(role.contains(": Traefik; Herdr. "));
        assert_eq!(text, "Träfik läuft im Container");
    }

    #[test]
    fn empty_vocabulary_keeps_the_instruction_exactly() {
        for role in ["Fix it.", "  Fix it.\n", ""] {
            let (seen, _) = RecordingProvider::new(4_096).request(role, &[], "Text");
            assert_eq!(seen, role);
        }
    }

    #[test]
    fn tight_context_shortens_the_vocabulary_not_the_text() {
        let terms: Vec<String> = (0..100).map(|i| format!("Fachbegriff{i}")).collect();
        let listed = |role: &str| role.matches("Fachbegriff").count();
        let provider = RecordingProvider::new(2_048);

        let text = "Ein Satz aus dem Diktat. ".repeat(110);
        let (role, seen) = provider.request("Fix it.", &terms, &text);
        assert!((1..100).contains(&listed(&role)), "{}", listed(&role));
        assert!(role.contains(": Fachbegriff0; "));
        assert_eq!(seen, text);

        // No room at all: exactly the request without a dictionary.
        let text = "Ein Satz aus dem Diktat. ".repeat(400);
        let (role, seen) = provider.request("Fix it.", &terms, &text);
        assert_eq!(role, "Fix it.");
        assert_eq!(seen, text);
    }

    #[test]
    fn join_base_url_trims_trailing_slash() {
        assert_eq!(
            join_base_url("http://127.0.0.1:11434/", "/api/chat"),
            "http://127.0.0.1:11434/api/chat"
        );
    }

    #[test]
    fn join_base_url_avoids_duplicate_version_prefix() {
        assert_eq!(
            join_base_url("http://127.0.0.1:1234/v1", "/v1/chat/completions"),
            "http://127.0.0.1:1234/v1/chat/completions"
        );
    }

    /// Prints what on-device models make of the vocabulary, for judging by eye:
    /// terms must be corrected where they were said and never added elsewhere.
    /// Always tries Apple Foundation Models; `TORROWHISPER_TEST_GGUF` names a
    /// Gemma GGUF file and `OW_LLM_HELPER` the helper binary for the local one.
    /// `cargo test -p torrowhisper-bridge vocabulary_on_device -- --ignored --nocapture`
    #[test]
    #[ignore = "requires an on-device language model on the host"]
    fn vocabulary_on_device() {
        const TERMS: [&str; 6] = [
            "Traefik",
            "Kubernetes",
            "TorroWhisper",
            "Herdr",
            "Alder Creek Design",
            "Mit freundlichen Grüßen",
        ];
        // (dictation, terms that were said)
        const CASES: [(&str, &[&str]); 12] = [
            ("träfik läuft im container", &["Traefik"]),
            (
                "wir haben träfik vor den kubernetis cluster gestellt",
                &["Traefik", "Kubernetes"],
            ),
            (
                "Traefik und Kubernetes laufen beide wieder",
                &["Traefik", "Kubernetes"],
            ),
            (
                "ich diktiere das gerade mit toro whisper",
                &["TorroWhisper"],
            ),
            ("morgen um zehn treffen wir uns im büro", &[]),
            ("der traffic auf der website ist gestiegen", &[]),
            ("die herde steht auf der weide hinter dem haus", &[]),
            ("kannst du mir bitte die rechnung nochmal schicken", &[]),
            ("der herd in der küche ist kaputt", &[]),
            ("wir brauchen ein neues design für die startseite", &[]),
            (
                "das angebot kommt von older creek design",
                &["Alder Creek Design"],
            ),
            (
                "hallo anna danke für deine nachricht ich melde mich morgen",
                &[],
            ),
        ];

        let mut providers: Vec<(&str, Box<dyn LlmProvider>)> = Vec::new();
        if apple_foundation::is_available() {
            providers.push(("apple", Box::new(apple_foundation::AppleFoundationProvider)));
        }
        if let Ok(path) = std::env::var("TORROWHISPER_TEST_GGUF") {
            providers.push((
                "gguf",
                Box::new(LocalGgufProvider::Custom {
                    id: "test".to_owned(),
                    name: "test".to_owned(),
                    path: PathBuf::from(path),
                }),
            ));
        }
        let terms: Vec<String> = TERMS.iter().map(|term| (*term).to_owned()).collect();
        let role = torrowhisper_core::ProcessingMode::cleanup().prompt;
        let cancelled = Arc::new(AtomicBool::new(false));
        for (name, provider) in providers {
            for (text, said) in CASES {
                let run = |terms: &[String]| {
                    generate_with_vocabulary(provider.as_ref(), &role, terms, text, &cancelled)
                };
                let with = run(&terms);
                let ok = with.as_ref().is_ok_and(|out| {
                    TERMS.iter().all(|term| match said.contains(term) {
                        true => out.contains(term),
                        false => !out.to_lowercase().contains(&term.to_lowercase()),
                    })
                });
                eprintln!(
                    "{name} {} | {text}\n    without: {:?}\n    with:    {with:?}",
                    if ok { "ok  " } else { "MISS" },
                    run(&[])
                );
            }
        }
    }
}
