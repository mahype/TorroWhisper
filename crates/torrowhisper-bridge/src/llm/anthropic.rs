//! Anthropic Messages API backend.
//!
//! Differs from the OpenAI-compatible shape: the system prompt is a top-level
//! `system` field (not a message), auth is `x-api-key` plus the
//! `anthropic-version` header, and the response is a `content` array of typed
//! blocks. `max_tokens` is required. Sampling parameters are never sent:
//! current models reject them.

use std::sync::{Arc, atomic::AtomicBool};

use serde_json::{Value, json};

use torrowhisper_core::LlmBackendKind;

use super::cloud_catalog::{self, Thinking};
use super::{LlmProvider, USER_AGENT, build_http_client, build_system_prompt};

const API_URL: &str = "https://api.anthropic.com/v1/messages";
const ANTHROPIC_VERSION: &str = "2023-06-01";
/// Thinking counts toward this limit too, so it leaves room for a long
/// dictation on models that always think.
const MAX_TOKENS: u32 = 16_000;

pub(super) struct AnthropicProvider {
    model_name: String,
    api_key: String,
}

impl AnthropicProvider {
    pub(super) fn new(model_name: String, api_key: String) -> Self {
        Self {
            model_name,
            api_key,
        }
    }
}

/// Builds the Messages body. Haiku 5.5 can switch thinking off; Sonnet 5.6
/// rejects that and takes the lowest effort instead (docs checked on
/// 2026-12-23, links in [`cloud_catalog`]). Older models only think on request.
fn request_body(
    model_name: &str,
    thinking: Thinking,
    system_message: &str,
    user_text: &str,
) -> Value {
    let mut body = json!({
        "model": model_name,
        "max_tokens": MAX_TOKENS,
        "system": system_message,
        "messages": [
            { "role": "user", "content": user_text },
        ]
    });
    match thinking {
        Thinking::Unset => {}
        Thinking::Off => body["thinking"] = json!({ "type": "disabled" }),
        Thinking::Lowest => body["output_config"] = json!({ "effort": "low" }),
    }
    body
}

impl AnthropicProvider {
    fn complete(&self, system_message: &str, user_text: &str) -> Result<String, String> {
        let backend = LlmBackendKind::Anthropic;
        let thinking = cloud_catalog::thinking_for_request(backend, &self.model_name)?;
        let client = build_http_client()?;

        let response = client
            .post(API_URL)
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .json(&request_body(
                &self.model_name,
                thinking,
                system_message,
                user_text,
            ))
            .send()
            .map_err(|err| format!("Anthropic request could not be started: {err}"))?;

        let status = response.status();
        if !status.is_success() {
            return Err(cloud_catalog::http_error(backend, &self.model_name, status));
        }
        let value: Value = response
            .json()
            .map_err(|err| format!("Anthropic response could not be read: {err}"))?;

        parse_messages_response(&value)
    }
}

impl LlmProvider for AnthropicProvider {
    fn generate(
        &self,
        role_prompt: &str,
        user_text: &str,
        _cancelled: &Arc<AtomicBool>,
    ) -> Result<String, String> {
        self.complete(&build_system_prompt(role_prompt), user_text)
    }

    fn chat(
        &self,
        system_prompt: &str,
        user_text: &str,
        _session_key: Option<&str>,
        _cancelled: &Arc<AtomicBool>,
    ) -> Result<String, String> {
        self.complete(system_prompt, user_text)
    }
}

/// Concatenates the `text` blocks from an Anthropic Messages response body.
/// A declined or cut-off answer is an error, so the caller keeps the raw
/// transcript instead of inserting half of the text.
fn parse_messages_response(value: &Value) -> Result<String, String> {
    match value.get("stop_reason").and_then(Value::as_str) {
        Some("refusal") => return Err("Anthropic declined to process this text.".to_owned()),
        Some("max_tokens") => return Err("Anthropic response was cut off.".to_owned()),
        _ => {}
    }

    let blocks = value
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| "Anthropic response contained no content.".to_owned())?;

    let text: String = blocks
        .iter()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect();

    if text.trim().is_empty() {
        Err("Anthropic response contained no processed text.".to_owned())
    } else {
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concatenates_text_blocks() {
        let body = json!({
            "content": [
                { "type": "text", "text": "Hello " },
                { "type": "text", "text": "world" },
            ]
        });
        assert_eq!(parse_messages_response(&body).unwrap(), "Hello world");
    }

    #[test]
    fn ignores_non_text_blocks() {
        let body = json!({
            "content": [
                { "type": "thinking", "thinking": "..." },
                { "type": "text", "text": "answer" },
            ]
        });
        assert_eq!(parse_messages_response(&body).unwrap(), "answer");
    }

    #[test]
    fn declined_or_cut_off_answers_are_errors() {
        for stop_reason in ["refusal", "max_tokens"] {
            let body = json!({
                "stop_reason": stop_reason,
                "content": [{ "type": "text", "text": "half of the" }]
            });
            assert!(parse_messages_response(&body).is_err(), "{stop_reason}");
        }
        let complete = json!({
            "stop_reason": "end_turn",
            "content": [{ "type": "text", "text": "all of it" }]
        });
        assert_eq!(parse_messages_response(&complete).unwrap(), "all of it");
    }

    /// Body for a catalog model exactly as `complete` would send it.
    fn body(model: &str) -> Value {
        let thinking =
            cloud_catalog::thinking_for_request(LlmBackendKind::Anthropic, model).unwrap();
        request_body(model, thinking, "system", "text")
    }

    #[test]
    fn haiku_does_not_think() {
        assert_eq!(
            body("claude-haiku-5-5"),
            json!({
                "model": "claude-haiku-5-5",
                "max_tokens": MAX_TOKENS,
                "system": "system",
                "messages": [{ "role": "user", "content": "text" }],
                "thinking": { "type": "disabled" },
            })
        );
    }

    #[test]
    fn sonnet_uses_the_lowest_effort() {
        let body = body("claude-sonnet-5-6");
        assert_eq!(body["output_config"], json!({ "effort": "low" }));
        assert!(body.get("thinking").is_none());
        assert!(body.get("temperature").is_none());
    }

    #[test]
    fn older_models_get_no_thinking_parameters() {
        for model in ["claude-opus-4-8", "claude-sonnet-4-6", "claude-haiku-4-5"] {
            let body = body(model);
            assert!(body.get("thinking").is_none(), "{model}");
            assert!(body.get("output_config").is_none(), "{model}");
        }
    }

    #[test]
    fn errors_on_empty_content() {
        let body = json!({ "content": [] });
        assert!(parse_messages_response(&body).is_err());
    }
}
