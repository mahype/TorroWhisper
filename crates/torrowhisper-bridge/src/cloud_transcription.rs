//! Cloud speech-to-text over an `/audio/transcriptions` endpoint (OpenAI or
//! Mistral).
//!
//! Audio leaves the Mac here by design: the user picked a cloud model in the
//! language-model settings. A failed request is reported as an error and is
//! never retried locally, so the user always knows where their audio went.
//!
//! The multipart body is assembled by hand (instead of reqwest's `multipart`
//! feature) to avoid a new dependency for a few text fields and one file.
//!
//! Both providers take the same upload but differ in how language and
//! vocabulary are passed; [`RequestDialect`] picks the fields per model.

use std::collections::HashSet;
use std::time::Duration;

use serde_json::Value;
use torrowhisper_core::{CloudTranscriptionModel, CloudTranscriptionProvider};

use crate::llm::{USER_AGENT, build_http_client_with_timeout, keychain};

/// Upper bound for one upload plus transcription. A minute of 16 kHz mono WAV
/// is about 1.9 MB, so this is generous for dictation-sized takes.
const TRANSCRIBE_TIMEOUT: Duration = Duration::from_secs(60);

/// Dictionary terms passed as the `prompt` field. Whisper-family models read
/// roughly the first 224 tokens of a prompt; 800 characters stays well inside.
const PROMPT_MAX_CHARS: usize = 800;

/// Upper bound for vocabulary sent as a list (`keywords[]`, `context_bias`).
/// Mistral counts the entries against the model context together with the
/// audio and rejects the whole request when it overflows; OpenAI documents no
/// limit. Keywords are meant to be short, literal terms, so long dictionary
/// replacements (text snippets) are left out instead of being cut.
const VOCABULARY_MAX_TERMS: usize = 100;
const VOCABULARY_MAX_TERM_CHARS: usize = 80;

const BOUNDARY: &str = "torrowhisper-boundary-7f3a9c2e";

/// Per-request options that come from the app settings, not from the audio.
pub(crate) struct TranscriptionOptions<'a> {
    /// ISO-639-1 code such as `de`. `None` lets the provider detect the language.
    pub language: Option<&'a str>,
    /// Vocabulary hint: the dictionary replacement targets, i.e. the spellings
    /// the user wants to see. How (and whether) they are sent depends on the
    /// model, see [`RequestDialect`].
    pub vocabulary: &'a [String],
}

/// How a model expects language and vocabulary in the multipart request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RequestDialect {
    /// `whisper-1`: `language`, vocabulary joined into `prompt`.
    OpenAiPrompt,
    /// `gpt-4o-*-transcribe`: `language`, no vocabulary. These models cut the
    /// end off a take when a prompt is sent: the hint is read, then the tail
    /// of the audio is dropped, and the hint can even come back as text
    /// ("comitte, comitte, …").
    OpenAiNoHint,
    /// `gpt-transcribe`: `languages[]` instead of `language` (the API wants
    /// only one of them) and vocabulary as `keywords[]`, the field OpenAI
    /// documents for literal terms. No `prompt`: it is meant for free-form
    /// context, and whether this model shares the gpt-4o truncation was not
    /// verified against the live API, so it is not risked.
    OpenAiKeywords,
    /// Mistral Voxtral: `language`, vocabulary as one `context_bias` field per
    /// term.
    MistralContextBias,
}

impl RequestDialect {
    fn of(model: &CloudTranscriptionModel) -> Self {
        let name = model.model_name.as_str();
        match model.provider {
            CloudTranscriptionProvider::Mistral => Self::MistralContextBias,
            CloudTranscriptionProvider::OpenAi if name.starts_with("gpt-transcribe") => {
                Self::OpenAiKeywords
            }
            CloudTranscriptionProvider::OpenAi if name.starts_with("whisper") => Self::OpenAiPrompt,
            // gpt-4o models and anything unknown: no hint is the safe choice,
            // a missing hint never loses audio.
            CloudTranscriptionProvider::OpenAi => Self::OpenAiNoHint,
        }
    }
}

/// Transcribes 16 kHz mono `samples` with the selected cloud model.
pub(crate) fn transcribe(
    model: &CloudTranscriptionModel,
    samples_16khz: &[f32],
    options: &TranscriptionOptions<'_>,
) -> Result<String, String> {
    let api_key = keychain::get_api_key(model.provider.llm_backend())
        .ok_or_else(|| missing_key_message(model.provider))?;
    transcribe_with_key(&api_key, model, samples_16khz, options)
}

/// User-facing error for a provider without a stored key.
pub(crate) fn missing_key_message(provider: CloudTranscriptionProvider) -> String {
    format!(
        "No {} API key is stored. Add one in the language model settings.",
        provider.label()
    )
}

/// Same as [`transcribe`] but with an explicit key, so tests can run against the
/// live API without touching the Keychain.
pub(crate) fn transcribe_with_key(
    api_key: &str,
    model: &CloudTranscriptionModel,
    samples_16khz: &[f32],
    options: &TranscriptionOptions<'_>,
) -> Result<String, String> {
    let wav = encode_wav_16k_mono(samples_16khz);
    let body = multipart_body(model, options, &wav);
    let client = build_http_client_with_timeout(TRANSCRIBE_TIMEOUT)?;
    let url = format!("{}/audio/transcriptions", base_url(model.provider));

    let response = client
        .post(&url)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .bearer_auth(api_key)
        .header(
            reqwest::header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(body)
        .send()
        .map_err(|_| "Cloud transcription is not reachable right now.".to_owned())?;

    let status = response.status();
    let response_body = response
        .text()
        .map_err(|_| "Cloud transcription response could not be read.".to_owned())?;
    if !status.is_success() {
        return Err(describe_http_error(model.provider, status.as_u16()));
    }
    parse_transcript(&response_body)
}

/// Base URL without the trailing `/audio/transcriptions`.
fn base_url(provider: CloudTranscriptionProvider) -> &'static str {
    match provider {
        CloudTranscriptionProvider::OpenAi => "https://api.openai.com/v1",
        CloudTranscriptionProvider::Mistral => "https://api.mistral.ai/v1",
    }
}

/// Wraps 16 kHz mono float samples in a canonical 44-byte WAV header with
/// 16-bit PCM. Samples outside [-1, 1] are clipped.
pub(crate) fn encode_wav_16k_mono(samples: &[f32]) -> Vec<u8> {
    const SAMPLE_RATE: u32 = 16_000;
    const CHANNELS: u16 = 1;
    const BITS_PER_SAMPLE: u16 = 16;
    let block_align = CHANNELS * BITS_PER_SAMPLE / 8;
    let data_len = (samples.len() * usize::from(block_align)) as u32;

    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // audio format: PCM
    out.extend_from_slice(&CHANNELS.to_le_bytes());
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * u32::from(block_align)).to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&BITS_PER_SAMPLE.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16;
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

fn multipart_body(
    model: &CloudTranscriptionModel,
    options: &TranscriptionOptions<'_>,
    wav: &[u8],
) -> Vec<u8> {
    let dialect = RequestDialect::of(model);
    let mut body = Vec::with_capacity(wav.len() + 1024);
    push_text_field(&mut body, "model", &model.model_name);
    // OpenAI defaults to JSON as well; Mistral's endpoint has no such field.
    if dialect != RequestDialect::MistralContextBias {
        push_text_field(&mut body, "response_format", "json");
    }
    if let Some(language) = options.language {
        let field = if dialect == RequestDialect::OpenAiKeywords {
            "languages[]"
        } else {
            "language"
        };
        push_text_field(&mut body, field, language);
    }
    match dialect {
        RequestDialect::OpenAiPrompt => {
            let joined = options.vocabulary.join(", ");
            let flat = truncate_chars(&flatten_line(&joined), PROMPT_MAX_CHARS);
            if !flat.trim().is_empty() {
                push_text_field(&mut body, "prompt", flat.trim());
            }
        }
        RequestDialect::OpenAiNoHint => {}
        RequestDialect::OpenAiKeywords => {
            // OpenAI rejects the whole request for `<`, `>`, CR or LF in a keyword.
            for term in vocabulary_terms(options.vocabulary, &['<', '>']) {
                push_text_field(&mut body, "keywords[]", &term);
            }
        }
        RequestDialect::MistralContextBias => {
            for term in vocabulary_terms(options.vocabulary, &[]) {
                push_text_field(&mut body, "context_bias", &term);
            }
        }
    }
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; \
             filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(wav);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

/// Vocabulary as single-line list entries: line breaks flattened, `forbidden`
/// characters removed, empty, overlong and duplicate terms dropped, capped at
/// [`VOCABULARY_MAX_TERMS`].
fn vocabulary_terms(vocabulary: &[String], forbidden: &[char]) -> Vec<String> {
    let mut seen = HashSet::new();
    vocabulary
        .iter()
        .map(|term| {
            let cleaned: String = flatten_line(term)
                .chars()
                .filter(|c| !forbidden.contains(c))
                .collect();
            cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
        })
        .filter(|term| !term.is_empty() && term.chars().count() <= VOCABULARY_MAX_TERM_CHARS)
        .filter(|term| seen.insert(term.to_lowercase()))
        .take(VOCABULARY_MAX_TERMS)
        .collect()
}

fn flatten_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

fn push_text_field(body: &mut Vec<u8>, name: &str, value: &str) {
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        )
        .as_bytes(),
    );
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

/// Extracts the transcript from a `{"text": "..."}` response. An empty result
/// is an error, matching the local engines' "no text" behaviour.
pub(crate) fn parse_transcript(body: &str) -> Result<String, String> {
    let value: Value = serde_json::from_str(body)
        .map_err(|_| "Cloud transcription returned an unreadable response.".to_owned())?;
    let text = value
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned();
    if text.is_empty() {
        Err("Cloud transcription recognized no text.".to_owned())
    } else {
        Ok(text)
    }
}

/// Maps an HTTP status from the provider to a user-facing message. The response
/// body is deliberately not included: it can echo request details.
pub(crate) fn describe_http_error(provider: CloudTranscriptionProvider, status: u16) -> String {
    let name = provider.label();
    match status {
        401 | 403 => format!("The {name} API key is invalid or missing."),
        429 => format!("{name} rate limit reached. Try again later."),
        400..=499 => format!("{name} rejected the transcription request (HTTP {status})."),
        _ => format!("Cloud transcription is unavailable right now (HTTP {status})."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_describes_16khz_mono_pcm16() {
        let wav = encode_wav_16k_mono(&[0.0, 0.5, -0.5]);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 6);
        assert_eq!(wav.len(), 44 + 6);
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()), 36 + 6);
    }

    #[test]
    fn wav_clips_out_of_range_samples() {
        let wav = encode_wav_16k_mono(&[2.0, -2.0]);
        assert_eq!(i16::from_le_bytes([wav[44], wav[45]]), i16::MAX);
        assert_eq!(i16::from_le_bytes([wav[46], wav[47]]), -i16::MAX);
    }

    fn model(provider: CloudTranscriptionProvider, name: &str) -> CloudTranscriptionModel {
        CloudTranscriptionModel {
            provider,
            model_name: name.to_owned(),
        }
    }

    fn openai(name: &str) -> CloudTranscriptionModel {
        model(CloudTranscriptionProvider::OpenAi, name)
    }

    fn voxtral() -> CloudTranscriptionModel {
        model(
            CloudTranscriptionProvider::Mistral,
            "voxtral-small-transcribe-3",
        )
    }

    fn body_text(model: &CloudTranscriptionModel, options: &TranscriptionOptions<'_>) -> String {
        String::from_utf8_lossy(&multipart_body(model, options, &[1, 2, 3])).into_owned()
    }

    /// All values of the text fields called `name`, in request order.
    fn field_values(body: &str, name: &str) -> Vec<String> {
        let marker = format!("name=\"{name}\"\r\n\r\n");
        body.match_indices(&marker)
            .map(|(at, _)| {
                body[at + marker.len()..]
                    .split("\r\n")
                    .next()
                    .unwrap()
                    .to_owned()
            })
            .collect()
    }

    fn vocab(terms: &[&str]) -> Vec<String> {
        terms.iter().map(|term| (*term).to_owned()).collect()
    }

    #[test]
    fn dialect_is_picked_per_model() {
        assert_eq!(
            RequestDialect::of(&openai("whisper-1")),
            RequestDialect::OpenAiPrompt
        );
        assert_eq!(
            RequestDialect::of(&openai("gpt-4o-transcribe")),
            RequestDialect::OpenAiNoHint
        );
        assert_eq!(
            RequestDialect::of(&openai("gpt-4o-mini-transcribe")),
            RequestDialect::OpenAiNoHint
        );
        assert_eq!(
            RequestDialect::of(&openai("gpt-transcribe")),
            RequestDialect::OpenAiKeywords
        );
        assert_eq!(
            RequestDialect::of(&voxtral()),
            RequestDialect::MistralContextBias
        );
        // Unknown OpenAI models get no hint rather than a prompt.
        assert_eq!(
            RequestDialect::of(&openai("some-future-model")),
            RequestDialect::OpenAiNoHint
        );
    }

    #[test]
    fn every_catalog_model_builds_a_request() {
        let vocabulary = vocab(&["Herdr"]);
        let options = TranscriptionOptions {
            language: Some("de"),
            vocabulary: &vocabulary,
        };
        for (provider, name, _) in torrowhisper_core::CLOUD_TRANSCRIPTION_CATALOG {
            let body = body_text(&model(*provider, name), &options);
            assert_eq!(field_values(&body, "model"), vec![(*name).to_owned()]);
            assert!(body.contains("name=\"file\"; filename=\"audio.wav\""));
            assert!(body.ends_with(&format!("--{BOUNDARY}--\r\n")));
        }
    }

    #[test]
    fn multipart_contains_model_language_and_file() {
        let options = TranscriptionOptions {
            language: Some("de"),
            vocabulary: &[],
        };
        let text = body_text(&openai("gpt-4o-transcribe"), &options);
        assert!(text.contains("name=\"model\"\r\n\r\ngpt-4o-transcribe"));
        assert!(text.contains("name=\"language\"\r\n\r\nde"));
        assert!(text.contains("name=\"response_format\"\r\n\r\njson"));
        assert!(text.contains("name=\"file\"; filename=\"audio.wav\""));
        assert!(text.contains("Content-Type: audio/wav\r\n\r\n\u{1}\u{2}\u{3}\r\n"));
        assert!(!text.contains("name=\"prompt\""));
        assert!(text.ends_with(&format!("--{BOUNDARY}--\r\n")));
    }

    #[test]
    fn gpt4o_models_get_no_prompt_but_whisper_does() {
        let vocabulary = vocab(&["comitte", "Anika", "Herdr"]);
        let options = TranscriptionOptions {
            language: Some("de"),
            vocabulary: &vocabulary,
        };
        let gpt = body_text(&openai("gpt-4o-transcribe"), &options);
        let gpt_mini = body_text(&openai("gpt-4o-mini-transcribe"), &options);
        let whisper = body_text(&openai("whisper-1"), &options);
        for body in [&gpt, &gpt_mini] {
            assert!(!body.contains("name=\"prompt\""));
            assert!(!body.contains("name=\"keywords[]\""));
        }
        assert_eq!(
            field_values(&whisper, "prompt"),
            vec!["comitte, Anika, Herdr".to_owned()]
        );
    }

    #[test]
    fn gpt_transcribe_sends_keywords_and_languages_but_no_prompt() {
        let vocabulary = vocab(&["comitte", "Anika", "Herdr"]);
        let options = TranscriptionOptions {
            language: Some("de"),
            vocabulary: &vocabulary,
        };
        let body = body_text(&openai("gpt-transcribe"), &options);
        assert_eq!(field_values(&body, "model"), vec!["gpt-transcribe"]);
        assert_eq!(field_values(&body, "response_format"), vec!["json"]);
        assert_eq!(field_values(&body, "languages[]"), vec!["de"]);
        // The API wants `languages` or `language`, never both.
        assert!(field_values(&body, "language").is_empty());
        assert!(!body.contains("name=\"prompt\""));
        assert_eq!(
            field_values(&body, "keywords[]"),
            vec!["comitte", "Anika", "Herdr"]
        );
    }

    #[test]
    fn gpt_transcribe_keywords_avoid_characters_the_api_rejects() {
        let vocabulary = vocab(&["<b>Torro</b>", "Zeile\r\neins", "   ", "zeile  eins"]);
        let options = TranscriptionOptions {
            language: None,
            vocabulary: &vocabulary,
        };
        let body = body_text(&openai("gpt-transcribe"), &options);
        let keywords = field_values(&body, "keywords[]");
        assert_eq!(keywords, vec!["bTorro/b", "Zeile eins"]);
        for keyword in &keywords {
            assert!(!keyword.contains(['<', '>', '\r', '\n']));
        }
    }

    #[test]
    fn auto_language_omits_language_fields() {
        let options = TranscriptionOptions {
            language: None,
            vocabulary: &[],
        };
        for model in [openai("whisper-1"), openai("gpt-transcribe"), voxtral()] {
            let body = body_text(&model, &options);
            assert!(!body.contains("name=\"language\""));
            assert!(!body.contains("name=\"languages[]\""));
        }
    }

    #[test]
    fn mistral_sends_language_and_one_context_bias_per_term() {
        let vocabulary = vocab(&["Herdr", "Alder Creek Design", "Herdr", "TorroWhisper, Mac"]);
        let options = TranscriptionOptions {
            language: Some("de"),
            vocabulary: &vocabulary,
        };
        let body = body_text(&voxtral(), &options);
        assert_eq!(
            field_values(&body, "model"),
            vec!["voxtral-small-transcribe-3"]
        );
        assert_eq!(field_values(&body, "language"), vec!["de"]);
        assert_eq!(
            field_values(&body, "context_bias"),
            vec!["Herdr", "Alder Creek Design", "TorroWhisper, Mac"]
        );
        // Fields Mistral does not document are not sent.
        assert!(!body.contains("name=\"response_format\""));
        assert!(!body.contains("name=\"prompt\""));
        assert!(!body.contains("name=\"keywords[]\""));
        assert!(!body.contains("name=\"languages[]\""));
        assert!(body.contains("name=\"file\"; filename=\"audio.wav\""));
    }

    #[test]
    fn list_vocabulary_drops_snippets_and_is_capped() {
        let mut vocabulary = vec!["x".repeat(VOCABULARY_MAX_TERM_CHARS + 1)];
        vocabulary.extend((0..VOCABULARY_MAX_TERMS + 20).map(|i| format!("Term{i}")));
        let options = TranscriptionOptions {
            language: None,
            vocabulary: &vocabulary,
        };
        let terms = field_values(&body_text(&voxtral(), &options), "context_bias");
        assert_eq!(terms.len(), VOCABULARY_MAX_TERMS);
        assert_eq!(terms[0], "Term0");
    }

    #[test]
    fn prompt_is_flattened_and_truncated() {
        let vocabulary = vec![format!("Kubernetes\n{}", "x".repeat(2_000))];
        let options = TranscriptionOptions {
            language: None,
            vocabulary: &vocabulary,
        };
        let body = body_text(&openai("whisper-1"), &options);
        let value = field_values(&body, "prompt").remove(0);
        assert!(value.starts_with("Kubernetes x"));
        assert_eq!(value.chars().count(), PROMPT_MAX_CHARS);
    }

    #[test]
    fn parses_text_and_rejects_empty() {
        assert_eq!(
            parse_transcript(r#"{"text":" Hallo Welt "}"#).unwrap(),
            "Hallo Welt"
        );
        assert!(parse_transcript(r#"{"text":"  "}"#).is_err());
        assert!(parse_transcript(r#"{"error":{}}"#).is_err());
        assert!(parse_transcript("not json").is_err());
    }

    #[test]
    fn parses_gpt_transcribe_response_with_languages() {
        let body = r#"{"text":"Hallo, das ist ein Test.","languages":[{"code":"de"}],"usage":{"type":"duration","seconds":3.2}}"#;
        assert_eq!(parse_transcript(body).unwrap(), "Hallo, das ist ein Test.");
    }

    #[test]
    fn parses_mistral_response() {
        let body = r#"{
            "model": "voxtral-small-transcribe-3",
            "text": " Guten Morgen, Herdr ist bereit.\n",
            "language": null,
            "segments": [],
            "usage": {"prompt_audio_seconds": 4, "prompt_tokens": 3, "total_tokens": 120, "completion_tokens": 12},
            "finish_reason": null
        }"#;
        assert_eq!(
            parse_transcript(body).unwrap(),
            "Guten Morgen, Herdr ist bereit."
        );
        assert!(
            parse_transcript(r#"{"model":"voxtral-small-transcribe-3","text":"","segments":[]}"#)
                .is_err()
        );
    }

    #[test]
    fn maps_http_statuses_without_leaking_body() {
        let openai = CloudTranscriptionProvider::OpenAi;
        assert_eq!(
            describe_http_error(openai, 401),
            "The OpenAI API key is invalid or missing."
        );
        assert!(describe_http_error(openai, 429).contains("rate limit"));
        assert!(describe_http_error(openai, 400).contains("HTTP 400"));
        assert!(describe_http_error(openai, 503).contains("HTTP 503"));
    }

    #[test]
    fn http_errors_name_the_provider() {
        let mistral = CloudTranscriptionProvider::Mistral;
        assert_eq!(
            describe_http_error(mistral, 401),
            "The Mistral API key is invalid or missing."
        );
        assert_eq!(
            describe_http_error(mistral, 429),
            "Mistral rate limit reached. Try again later."
        );
        assert_eq!(
            describe_http_error(mistral, 400),
            "Mistral rejected the transcription request (HTTP 400)."
        );
        assert_eq!(
            missing_key_message(mistral),
            "No Mistral API key is stored. Add one in the language model settings."
        );
    }

    #[test]
    fn mistral_uses_its_own_endpoint() {
        assert_eq!(
            base_url(CloudTranscriptionProvider::Mistral),
            "https://api.mistral.ai/v1"
        );
        assert_eq!(
            base_url(CloudTranscriptionProvider::OpenAi),
            "https://api.openai.com/v1"
        );
    }

    /// Sentence for the live tests. It ends on a distinctive word, so a model
    /// that drops the end of the take (as gpt-4o does with a prompt) fails.
    const LIVE_SENTENCE: &str =
        "Dies ist ein Test der Cloud Transkription mit Herdr. Zum Schluss sage ich Erdbeere.";

    fn assert_live_transcript(model_name: &str, text: &str) {
        println!("{model_name}: {text}");
        let lower = text.to_lowercase();
        assert!(lower.contains("test"), "{model_name} returned {text:?}");
        assert!(
            lower.contains("erdbeere"),
            "{model_name} dropped the end of the take: {text:?}"
        );
        assert!(
            !lower.contains("parakeet"),
            "{model_name} echoed an unspoken keyword: {text:?}"
        );
    }

    /// Live check against the OpenAI API. Needs a real key and network, so it is
    /// ignored by default. Run with:
    /// `OPENAI_API_KEY=... cargo test -p torrowhisper-bridge live_openai -- --ignored --nocapture`
    #[test]
    #[ignore = "calls the OpenAI API; needs OPENAI_API_KEY"]
    fn live_openai_transcribes_spoken_sample() {
        let key = std::env::var("OPENAI_API_KEY").expect("set OPENAI_API_KEY");
        let samples = synthesize_speech_16khz(LIVE_SENTENCE);
        let vocabulary = vocab(&["TorroWhisper", "Parakeet", "Herdr"]);
        let options = TranscriptionOptions {
            language: Some("de"),
            vocabulary: &vocabulary,
        };
        for model_name in [
            "gpt-transcribe",
            "gpt-4o-transcribe",
            "gpt-4o-mini-transcribe",
            "whisper-1",
        ] {
            let text = transcribe_with_key(&key, &openai(model_name), &samples, &options)
                .unwrap_or_else(|err| panic!("{model_name} failed: {err}"));
            assert_live_transcript(model_name, &text);
        }
    }

    /// Live check against the Mistral API. Run with:
    /// `MISTRAL_API_KEY=... cargo test -p torrowhisper-bridge live_mistral -- --ignored --nocapture`
    #[test]
    #[ignore = "calls the Mistral API; needs MISTRAL_API_KEY"]
    fn live_mistral_transcribes_spoken_sample() {
        let key = std::env::var("MISTRAL_API_KEY").expect("set MISTRAL_API_KEY");
        let samples = synthesize_speech_16khz(LIVE_SENTENCE);
        let vocabulary = vocab(&["TorroWhisper", "Parakeet", "Herdr"]);
        for language in [Some("de"), None] {
            let options = TranscriptionOptions {
                language,
                vocabulary: &vocabulary,
            };
            let model = voxtral();
            let text = transcribe_with_key(&key, &model, &samples, &options)
                .unwrap_or_else(|err| panic!("{} failed: {err}", model.model_name));
            assert_live_transcript(&model.model_name, &text);
        }
    }

    /// Generates speech with macOS `say` and converts it to 16 kHz mono PCM16
    /// with `afconvert`, then reads the samples back as f32.
    fn synthesize_speech_16khz(text: &str) -> Vec<f32> {
        let dir = std::env::temp_dir().join("torrowhisper-cloud-test");
        std::fs::create_dir_all(&dir).unwrap();
        let aiff = dir.join("speech.aiff");
        let wav = dir.join("speech.wav");
        let status = std::process::Command::new("say")
            .args(["-o"])
            .arg(&aiff)
            .arg(text)
            .status()
            .unwrap();
        assert!(status.success(), "say failed");
        let status = std::process::Command::new("afconvert")
            .args(["-f", "WAVE", "-d", "LEI16@16000", "-c", "1"])
            .arg(&aiff)
            .arg(&wav)
            .status()
            .unwrap();
        assert!(status.success(), "afconvert failed");
        let bytes = std::fs::read(&wav).unwrap();
        let data_at = bytes
            .windows(4)
            .position(|window| window == b"data")
            .expect("data chunk");
        let (pairs, _) = bytes[data_at + 8..].as_chunks::<2>();
        pairs
            .iter()
            .map(|pair| f32::from(i16::from_le_bytes(*pair)) / f32::from(i16::MAX))
            .collect()
    }
}
