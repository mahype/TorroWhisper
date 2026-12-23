//! OpenAI-compatible Chat-Completions backend.
//!
//! One implementation for every vendor that speaks the OpenAI Chat-Completions
//! wire format — OpenAI, Mistral, DeepSeek and Grok (xAI). They differ only in
//! base URL and which Keychain key authenticates the `Authorization: Bearer`
//! header.

use std::sync::{Arc, atomic::AtomicBool};

use serde_json::{Value, json};
use torrowhisper_core::OpenAiCompatibleProvider;

use super::cloud_catalog::{self, Thinking};
use super::{
    LlmProvider, USER_AGENT, build_http_client, build_system_prompt, stream_chat_completion,
};

pub(super) struct OpenAiCompatibleProviderImpl {
    provider: OpenAiCompatibleProvider,
    model_name: String,
    api_key: String,
}

impl OpenAiCompatibleProviderImpl {
    pub(super) fn new(
        provider: OpenAiCompatibleProvider,
        model_name: String,
        api_key: String,
    ) -> Self {
        Self {
            provider,
            model_name,
            api_key,
        }
    }
}

/// Base URL (without the trailing `/chat/completions`) for each vendor.
fn base_url(provider: OpenAiCompatibleProvider) -> &'static str {
    match provider {
        OpenAiCompatibleProvider::OpenAi => "https://api.openai.com/v1",
        OpenAiCompatibleProvider::Mistral => "https://api.mistral.ai/v1",
        OpenAiCompatibleProvider::DeepSeek => "https://api.deepseek.com",
        OpenAiCompatibleProvider::Grok => "https://api.x.ai/v1",
    }
}

/// Builds the Chat-Completions body, including the vendor's own parameter for
/// switching thinking off or down. Checked against the vendor docs on
/// 2026-12-23 (links in [`cloud_catalog`]).
fn request_body(
    provider: OpenAiCompatibleProvider,
    model_name: &str,
    thinking: Thinking,
    system_message: &str,
    user_text: &str,
    temperature: f32,
    stream: bool,
) -> Value {
    let mut body = json!({
        "model": model_name,
        "messages": [
            { "role": "system", "content": system_message },
            { "role": "user", "content": user_text },
        ]
    });

    let temperature = match provider {
        // Newer OpenAI models reject a custom temperature as soon as they
        // reason. Only the GPT-4 generation gets one.
        OpenAiCompatibleProvider::OpenAi => model_name.starts_with("gpt-4").then_some(temperature),
        // xAI: "Set temperature to 0.7 [...] and don't deviate far".
        OpenAiCompatibleProvider::Grok => Some(0.7),
        OpenAiCompatibleProvider::Mistral | OpenAiCompatibleProvider::DeepSeek => Some(temperature),
    };
    if let Some(temperature) = temperature {
        body["temperature"] = json!(temperature);
    }

    match (provider, thinking) {
        (_, Thinking::Unset) => {}
        (OpenAiCompatibleProvider::DeepSeek, Thinking::Off) => {
            body["thinking"] = json!({ "type": "disabled" });
        }
        (_, Thinking::Off) => body["reasoning_effort"] = json!("none"),
        (_, Thinking::Lowest) => body["reasoning_effort"] = json!("low"),
    }

    if stream {
        body["stream"] = json!(true);
    }
    body
}

impl OpenAiCompatibleProviderImpl {
    fn complete(
        &self,
        system_message: &str,
        user_text: &str,
        temperature: f32,
    ) -> Result<String, String> {
        let backend = self.provider.backend_kind();
        let thinking = cloud_catalog::thinking_for_request(backend, &self.model_name)?;
        let client = build_http_client()?;
        let url = format!("{}/chat/completions", base_url(self.provider));

        let response = client
            .post(&url)
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .bearer_auth(&self.api_key)
            .json(&request_body(
                self.provider,
                &self.model_name,
                thinking,
                system_message,
                user_text,
                temperature,
                false,
            ))
            .send()
            .map_err(|err| format!("Cloud request could not be started: {err}"))?;

        let status = response.status();
        if !status.is_success() {
            return Err(cloud_catalog::http_error(backend, &self.model_name, status));
        }
        let value: Value = response
            .json()
            .map_err(|err| format!("Cloud response could not be read: {err}"))?;

        parse_chat_completion(&value)
    }

    /// Streaming counterpart of [`complete`]: requests `stream: true` and
    /// forwards SSE deltas to `on_chunk`.
    fn complete_stream(
        &self,
        system_message: &str,
        user_text: &str,
        temperature: f32,
        cancelled: &Arc<AtomicBool>,
        on_chunk: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        let backend = self.provider.backend_kind();
        let thinking = cloud_catalog::thinking_for_request(backend, &self.model_name)?;
        let client = build_http_client()?;
        let url = format!("{}/chat/completions", base_url(self.provider));

        let response = client
            .post(&url)
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .bearer_auth(&self.api_key)
            .json(&request_body(
                self.provider,
                &self.model_name,
                thinking,
                system_message,
                user_text,
                temperature,
                true,
            ))
            .send()
            .map_err(|err| format!("Cloud request could not be started: {err}"))?;

        let status = response.status();
        if !status.is_success() {
            return Err(cloud_catalog::http_error(backend, &self.model_name, status));
        }
        stream_chat_completion(response, backend.label(), cancelled, on_chunk)
    }
}

impl LlmProvider for OpenAiCompatibleProviderImpl {
    fn generate(
        &self,
        role_prompt: &str,
        user_text: &str,
        _cancelled: &Arc<AtomicBool>,
    ) -> Result<String, String> {
        // Low temperature: post-processing should be deterministic.
        self.complete(&build_system_prompt(role_prompt), user_text, 0.1)
    }

    fn chat(
        &self,
        system_prompt: &str,
        user_text: &str,
        _session_key: Option<&str>,
        _cancelled: &Arc<AtomicBool>,
    ) -> Result<String, String> {
        // Higher temperature: chat should feel natural, not robotic.
        self.complete(system_prompt, user_text, 0.7)
    }

    fn chat_stream(
        &self,
        system_prompt: &str,
        user_text: &str,
        _session_key: Option<&str>,
        cancelled: &Arc<AtomicBool>,
        on_chunk: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        self.complete_stream(system_prompt, user_text, 0.7, cancelled, on_chunk)
    }
}

/// Extracts the assistant text from an OpenAI Chat-Completions response body.
///
/// `content` is a plain string, except for Mistral models that think: they
/// return a list of `thinking` and `text` chunks, of which only the text counts.
fn parse_chat_completion(value: &Value) -> Result<String, String> {
    let content = value
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("content"));
    let text = match content {
        Some(Value::String(text)) => Some(text.clone()),
        Some(Value::Array(chunks)) => {
            let text: String = chunks
                .iter()
                .filter(|chunk| chunk.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|chunk| chunk.get("text").and_then(Value::as_str))
                .collect();
            (!text.trim().is_empty()).then_some(text)
        }
        _ => None,
    };
    text.ok_or_else(|| "Cloud response contained no processed text.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_assistant_content() {
        let body = json!({
            "choices": [{ "message": { "role": "assistant", "content": "cleaned up text" } }]
        });
        assert_eq!(parse_chat_completion(&body).unwrap(), "cleaned up text");
    }

    #[test]
    fn keeps_only_text_from_mistral_chunks() {
        let body = json!({
            "choices": [{ "message": { "role": "assistant", "content": [
                { "type": "thinking", "thinking": [{ "type": "text", "text": "hmm" }] },
                { "type": "text", "text": "Geglätteter Text." },
            ] } }]
        });
        assert_eq!(parse_chat_completion(&body).unwrap(), "Geglätteter Text.");

        let only_thinking = json!({
            "choices": [{ "message": { "content": [{ "type": "thinking", "thinking": [] }] } }]
        });
        assert!(parse_chat_completion(&only_thinking).is_err());
    }

    /// Body for a catalog model exactly as `complete` would send it.
    fn body(provider: OpenAiCompatibleProvider, model: &str) -> Value {
        let thinking = cloud_catalog::thinking_for_request(provider.backend_kind(), model).unwrap();
        request_body(provider, model, thinking, "system", "text", 0.5, false)
    }

    #[test]
    fn openai_models_do_not_reason_and_get_no_temperature() {
        for model in ["gpt-6-luna", "gpt-6.1-terra"] {
            assert_eq!(
                body(OpenAiCompatibleProvider::OpenAi, model),
                json!({
                    "model": model,
                    "messages": [
                        { "role": "system", "content": "system" },
                        { "role": "user", "content": "text" },
                    ],
                    "reasoning_effort": "none",
                })
            );
        }
    }

    #[test]
    fn older_openai_models_keep_their_request() {
        for model in ["gpt-4o", "gpt-4o-mini"] {
            let body = body(OpenAiCompatibleProvider::OpenAi, model);
            assert_eq!(body["temperature"], json!(0.5));
            assert!(body.get("reasoning_effort").is_none());
        }
    }

    #[test]
    fn mistral_small_does_not_reason_and_large_reasons_least() {
        let small = body(OpenAiCompatibleProvider::Mistral, "mistral-small-latest");
        assert_eq!(small["reasoning_effort"], json!("none"));
        assert_eq!(small["temperature"], json!(0.5));
        // Large 4 rejects "none".
        let large = body(OpenAiCompatibleProvider::Mistral, "mistral-large-latest");
        assert_eq!(large["reasoning_effort"], json!("low"));
    }

    #[test]
    fn deepseek_thinking_is_disabled() {
        for model in ["deepseek-flash", "deepseek-v4-pro"] {
            let body = body(OpenAiCompatibleProvider::DeepSeek, model);
            assert_eq!(body["thinking"], json!({ "type": "disabled" }));
            assert!(body.get("reasoning_effort").is_none());
            assert_eq!(body["temperature"], json!(0.5));
        }
    }

    #[test]
    fn grok_reasons_as_little_as_each_model_allows() {
        let grok_43 = body(OpenAiCompatibleProvider::Grok, "grok-4.3");
        assert_eq!(grok_43["reasoning_effort"], json!("none"));
        // Grok 4.7 answers "none" with HTTP 400.
        let grok_47 = body(OpenAiCompatibleProvider::Grok, "grok-4.7");
        assert_eq!(grok_47["reasoning_effort"], json!("low"));
        for body in [grok_43, grok_47] {
            let temperature = body["temperature"].as_f64().unwrap();
            assert!((temperature - 0.7).abs() < 1e-6);
        }
    }

    #[test]
    fn streaming_only_adds_the_stream_flag() {
        let provider = OpenAiCompatibleProvider::OpenAi;
        let mut plain = request_body(provider, "gpt-6-luna", Thinking::Off, "s", "u", 0.5, false);
        let streamed = request_body(provider, "gpt-6-luna", Thinking::Off, "s", "u", 0.5, true);
        assert!(plain.get("stream").is_none());
        plain["stream"] = json!(true);
        assert_eq!(plain, streamed);
    }

    #[test]
    fn retired_model_fails_without_a_request() {
        let provider = OpenAiCompatibleProviderImpl::new(
            OpenAiCompatibleProvider::DeepSeek,
            "deepseek-chat".to_owned(),
            "test-key".to_owned(),
        );
        assert_eq!(
            provider.complete("s", "u", 0.1).unwrap_err(),
            "DeepSeek Chat is no longer offered by DeepSeek. Choose another language model in Settings."
        );
    }

    #[test]
    fn errors_on_missing_content() {
        let body = json!({ "choices": [] });
        assert!(parse_chat_completion(&body).is_err());
    }

    #[test]
    fn base_urls_are_https() {
        for provider in [
            OpenAiCompatibleProvider::OpenAi,
            OpenAiCompatibleProvider::Mistral,
            OpenAiCompatibleProvider::DeepSeek,
            OpenAiCompatibleProvider::Grok,
        ] {
            assert!(base_url(provider).starts_with("https://"));
        }
    }
}
