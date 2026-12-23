//! Google Gemini backend (`generateContent`).
//!
//! The system prompt goes in `systemInstruction`; the user turn in `contents`.
//! Auth is the `x-goog-api-key` header (preferred over `?key=` so the key stays
//! out of URLs/logs). The response is `candidates[].content.parts[].text`.

use std::sync::{Arc, atomic::AtomicBool};

use serde_json::{Value, json};

use torrowhisper_core::LlmBackendKind;

use super::cloud_catalog::{self, Thinking};
use super::{LlmProvider, USER_AGENT, build_http_client, build_system_prompt};

const API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta/models";

pub(super) struct GeminiProvider {
    model_name: String,
    api_key: String,
}

impl GeminiProvider {
    pub(super) fn new(model_name: String, api_key: String) -> Self {
        Self {
            model_name,
            api_key,
        }
    }
}

/// Builds the `generateContent` body. Gemini 3 and later cannot switch thinking
/// off; `MINIMAL` is the lowest level ("little to no thinking"). Sampling
/// parameters are deprecated there and never sent (docs checked on 2026-12-23,
/// links in [`cloud_catalog`]).
fn request_body(thinking: Thinking, system_message: &str, user_text: &str) -> Value {
    let mut body = json!({
        "systemInstruction": { "parts": [{ "text": system_message }] },
        "contents": [
            { "role": "user", "parts": [{ "text": user_text }] },
        ]
    });
    match thinking {
        Thinking::Unset => {}
        Thinking::Off | Thinking::Lowest => {
            body["generationConfig"] = json!({ "thinkingConfig": { "thinkingLevel": "MINIMAL" } });
        }
    }
    body
}

impl GeminiProvider {
    fn complete(&self, system_message: &str, user_text: &str) -> Result<String, String> {
        let backend = LlmBackendKind::Gemini;
        let thinking = cloud_catalog::thinking_for_request(backend, &self.model_name)?;
        let client = build_http_client()?;
        let url = format!("{API_BASE}/{}:generateContent", self.model_name);

        let response = client
            .post(&url)
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .header("x-goog-api-key", &self.api_key)
            .json(&request_body(thinking, system_message, user_text))
            .send()
            .map_err(|err| format!("Gemini request could not be started: {err}"))?;

        let status = response.status();
        if !status.is_success() {
            return Err(cloud_catalog::http_error(backend, &self.model_name, status));
        }
        let value: Value = response
            .json()
            .map_err(|err| format!("Gemini response could not be read: {err}"))?;

        parse_generate_content(&value)
    }
}

impl LlmProvider for GeminiProvider {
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

/// Concatenates the text parts from the first candidate of a Gemini response.
fn parse_generate_content(value: &Value) -> Result<String, String> {
    let parts = value
        .get("candidates")
        .and_then(Value::as_array)
        .and_then(|candidates| candidates.first())
        .and_then(|candidate| candidate.get("content"))
        .and_then(|content| content.get("parts"))
        .and_then(Value::as_array)
        .ok_or_else(|| "Gemini response contained no content.".to_owned())?;

    let text: String = parts
        .iter()
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .collect();

    if text.trim().is_empty() {
        Err("Gemini response contained no processed text.".to_owned())
    } else {
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concatenates_candidate_parts() {
        let body = json!({
            "candidates": [{
                "content": { "parts": [{ "text": "cleaned " }, { "text": "text" }] }
            }]
        });
        assert_eq!(parse_generate_content(&body).unwrap(), "cleaned text");
    }

    #[test]
    fn current_models_use_minimal_thinking() {
        for model in ["gemini-3.5-flash-lite", "gemini-helium"] {
            let thinking =
                cloud_catalog::thinking_for_request(LlmBackendKind::Gemini, model).unwrap();
            assert_eq!(
                request_body(thinking, "system", "text"),
                json!({
                    "systemInstruction": { "parts": [{ "text": "system" }] },
                    "contents": [{ "role": "user", "parts": [{ "text": "text" }] }],
                    "generationConfig": { "thinkingConfig": { "thinkingLevel": "MINIMAL" } },
                })
            );
        }
    }

    /// Google would answer these IDs with a different model.
    #[test]
    fn retired_models_fail_without_a_request() {
        for model in ["gemini-2.5-flash", "gemini-2.5-pro"] {
            let provider = GeminiProvider::new(model.to_owned(), "test-key".to_owned());
            let err = provider.complete("system", "text").unwrap_err();
            assert!(err.contains("no longer offered by Google"), "{err}");
        }
    }

    #[test]
    fn errors_on_missing_candidates() {
        let body = json!({ "candidates": [] });
        assert!(parse_generate_content(&body).is_err());
    }
}
