//! Curated cloud language models: which ones the app offers, which older ones
//! it still accepts, and how much each may think.
//!
//! Every ID, shutdown date and thinking option comes from the vendor's own
//! documentation (checked on 2026-12-23), never from memory:
//!
//! - OpenAI: <https://developers.openai.com/api/docs/models>, `/deprecations`
//! - Anthropic: <https://platform.claude.com/docs/en/about-claude/model-deprecations>,
//!   `/build-with-claude/effort`, `/build-with-claude/thinking/turn-off`
//! - Gemini: <https://ai.google.dev/gemini-api/docs/deprecations>, `/thinking`
//! - Mistral: <https://docs.mistral.ai/models>,
//!   `/inference/conversations/reasoning`
//! - DeepSeek: <https://api-docs.deepseek.com/quick_start/pricing>, `/updates`,
//!   `/guides/thinking_mode`
//! - xAI: <https://docs.x.ai/developers/models>,
//!   `/developers/model-capabilities/text/reasoning`
//!
//! The job is smoothing short dictations, so each vendor gets a fast, cheap
//! model first and one stronger model, not its flagship.
//!
//! An entry that leaves the offer is never deleted: it moves to
//! [`Status::Outdated`] or [`Status::Retired`], so a stored selection keeps
//! its name and gets a clear message instead of vanishing.

use torrowhisper_core::{LlmBackendKind, LlmModelLifecycle, LlmModelRef, OpenAiCompatibleProvider};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    /// Offered to everyone.
    Current,
    /// No longer offered, but the vendor still serves it. `shutdown` is the
    /// announced date (ISO 8601), if there is one.
    Outdated { shutdown: Option<&'static str> },
    /// The vendor no longer serves this model. That includes IDs it silently
    /// routes to a different model: we never swap models behind the user's back.
    Retired,
}

/// How much the model may think before it answers. Each provider translates
/// this into its own request parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Thinking {
    /// Send nothing: the model does not think unless asked, or is unknown.
    Unset,
    /// Switched off.
    Off,
    /// Cannot be switched off; use the lowest documented level.
    Lowest,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct CloudModel {
    pub(super) backend: LlmBackendKind,
    pub(super) name: &'static str,
    pub(super) label: &'static str,
    pub(super) status: Status,
    pub(super) thinking: Thinking,
}

const fn current(
    backend: LlmBackendKind,
    name: &'static str,
    label: &'static str,
    thinking: Thinking,
) -> CloudModel {
    CloudModel {
        backend,
        name,
        label,
        status: Status::Current,
        thinking,
    }
}

/// An entry kept only for users who already selected or enabled it.
const fn legacy(
    backend: LlmBackendKind,
    name: &'static str,
    label: &'static str,
    status: Status,
) -> CloudModel {
    CloudModel {
        backend,
        name,
        label,
        status,
        thinking: Thinking::Unset,
    }
}

/// Still served, no shutdown date announced.
const OUTDATED: Status = Status::Outdated { shutdown: None };

/// All known models in display order.
pub(super) const CLOUD_CATALOG: &[CloudModel] = &[
    current(
        LlmBackendKind::Anthropic,
        "claude-haiku-5-5",
        "Claude Haiku 5.5",
        Thinking::Off,
    ),
    current(
        LlmBackendKind::Anthropic,
        "claude-sonnet-5-6",
        "Claude Sonnet 5.6",
        Thinking::Lowest,
    ),
    legacy(
        LlmBackendKind::Anthropic,
        "claude-opus-4-8",
        "Claude Opus 4.8",
        OUTDATED,
    ),
    legacy(
        LlmBackendKind::Anthropic,
        "claude-sonnet-4-6",
        "Claude Sonnet 4.6",
        OUTDATED,
    ),
    legacy(
        LlmBackendKind::Anthropic,
        "claude-haiku-4-5",
        "Claude Haiku 4.5",
        OUTDATED,
    ),
    current(
        LlmBackendKind::OpenAi,
        "gpt-6-luna",
        "GPT-6 Luna",
        Thinking::Off,
    ),
    current(
        LlmBackendKind::OpenAi,
        "gpt-6.1-terra",
        "GPT-6.1 Terra",
        Thinking::Off,
    ),
    legacy(
        LlmBackendKind::OpenAi,
        "gpt-4o",
        "GPT-4o",
        Status::Outdated {
            shutdown: Some("2027-01-14"),
        },
    ),
    legacy(
        LlmBackendKind::OpenAi,
        "gpt-4o-mini",
        "GPT-4o mini",
        Status::Outdated {
            shutdown: Some("2027-01-14"),
        },
    ),
    // The `-latest` aliases currently point to Mistral Small 4 and Large 4.
    current(
        LlmBackendKind::Mistral,
        "mistral-small-latest",
        "Mistral Small",
        Thinking::Off,
    ),
    current(
        LlmBackendKind::Mistral,
        "mistral-large-latest",
        "Mistral Large",
        Thinking::Lowest,
    ),
    current(
        LlmBackendKind::DeepSeek,
        "deepseek-flash",
        "DeepSeek Flash",
        Thinking::Off,
    ),
    current(
        LlmBackendKind::DeepSeek,
        "deepseek-v4-pro",
        "DeepSeek V4 Pro",
        Thinking::Off,
    ),
    // Discontinued on 2026-07-24.
    legacy(
        LlmBackendKind::DeepSeek,
        "deepseek-chat",
        "DeepSeek Chat",
        Status::Retired,
    ),
    current(LlmBackendKind::Grok, "grok-4.3", "Grok 4.3", Thinking::Off),
    current(
        LlmBackendKind::Grok,
        "grok-4.7",
        "Grok 4.7",
        Thinking::Lowest,
    ),
    // Gone from xAI's model list; xAI publishes no shutdown date for it.
    legacy(
        LlmBackendKind::Grok,
        "grok-2-latest",
        "Grok 2",
        Status::Retired,
    ),
    current(
        LlmBackendKind::Gemini,
        "gemini-3.5-flash-lite",
        "Gemini 3.5 Flash-Lite",
        Thinking::Lowest,
    ),
    current(
        LlmBackendKind::Gemini,
        "gemini-helium",
        "Gemini Helium",
        Thinking::Lowest,
    ),
    // Shut down on 2026-12-01: Google answers both IDs with a different model
    // (3.5 Flash-Lite and 3.8 Flash) at that model's price.
    legacy(
        LlmBackendKind::Gemini,
        "gemini-2.5-flash",
        "Gemini 2.5 Flash",
        Status::Retired,
    ),
    legacy(
        LlmBackendKind::Gemini,
        "gemini-2.5-pro",
        "Gemini 2.5 Pro",
        Status::Retired,
    ),
];

impl CloudModel {
    pub(super) fn model_ref(&self) -> LlmModelRef {
        let model_name = self.name.to_owned();
        let compatible = |provider| LlmModelRef::OpenAiCompatible {
            provider,
            model_name: self.name.to_owned(),
        };
        match self.backend {
            LlmBackendKind::Anthropic => LlmModelRef::Anthropic { model_name },
            LlmBackendKind::Gemini => LlmModelRef::Gemini { model_name },
            LlmBackendKind::OpenAi => compatible(OpenAiCompatibleProvider::OpenAi),
            LlmBackendKind::Mistral => compatible(OpenAiCompatibleProvider::Mistral),
            LlmBackendKind::DeepSeek => compatible(OpenAiCompatibleProvider::DeepSeek),
            LlmBackendKind::Grok => compatible(OpenAiCompatibleProvider::Grok),
            LlmBackendKind::AppleFoundation
            | LlmBackendKind::LocalGguf
            | LlmBackendKind::Ollama
            | LlmBackendKind::LmStudio => unreachable!("the catalog only holds cloud models"),
        }
    }

    pub(super) fn lifecycle(&self) -> LlmModelLifecycle {
        match self.status {
            Status::Current => LlmModelLifecycle::Current,
            Status::Outdated { .. } => LlmModelLifecycle::Outdated,
            Status::Retired => LlmModelLifecycle::Retired,
        }
    }

    pub(super) fn shutdown_date(&self) -> Option<&'static str> {
        match self.status {
            Status::Outdated { shutdown } => shutdown,
            Status::Current | Status::Retired => None,
        }
    }
}

fn find(backend: LlmBackendKind, name: &str) -> Option<&'static CloudModel> {
    CLOUD_CATALOG
        .iter()
        .find(|model| model.backend == backend && model.name == name)
}

/// Checks a model right before a request and returns its thinking setting.
/// A retired model fails here, without a request, because some vendors would
/// answer with (and bill) a different model. Names we don't know pass through
/// with the vendor's defaults.
pub(super) fn thinking_for_request(
    backend: LlmBackendKind,
    name: &str,
) -> Result<Thinking, String> {
    match find(backend, name) {
        Some(model) if model.status == Status::Retired => {
            Err(no_longer_offered(backend, model.label))
        }
        Some(model) => Ok(model.thinking),
        None => Ok(Thinking::Unset),
    }
}

/// User-facing message for a failed request. A 404 (or 410) means the vendor
/// does not know the model (any more), for example after a shutdown date.
pub(super) fn http_error(
    backend: LlmBackendKind,
    name: &str,
    status: reqwest::StatusCode,
) -> String {
    if status == reqwest::StatusCode::NOT_FOUND || status == reqwest::StatusCode::GONE {
        let label = find(backend, name).map_or(name, |model| model.label);
        return no_longer_offered(backend, label);
    }
    format!("{} returned HTTP {status}.", backend.label())
}

/// Translated in `i18n::TEMPLATES_DE`.
fn no_longer_offered(backend: LlmBackendKind, label: &str) -> String {
    let vendor = match backend {
        LlmBackendKind::Gemini => "Google",
        LlmBackendKind::Grok => "xAI",
        other => other.label(),
    };
    format!("{label} is no longer offered by {vendor}. Choose another language model in Settings.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const CLOUD_BACKENDS: [LlmBackendKind; 6] = [
        LlmBackendKind::Anthropic,
        LlmBackendKind::OpenAi,
        LlmBackendKind::Mistral,
        LlmBackendKind::DeepSeek,
        LlmBackendKind::Grok,
        LlmBackendKind::Gemini,
    ];

    #[test]
    fn every_vendor_offers_two_or_three_current_models() {
        for backend in CLOUD_BACKENDS {
            let offered = CLOUD_CATALOG
                .iter()
                .filter(|m| m.backend == backend && m.status == Status::Current)
                .count();
            assert!((2..=3).contains(&offered), "{backend:?}: {offered}");
        }
    }

    #[test]
    fn entries_are_unique_and_keep_their_backend() {
        let mut ids = HashSet::new();
        for model in CLOUD_CATALOG {
            let model_ref = model.model_ref();
            assert_eq!(model_ref.backend_kind(), model.backend);
            assert!(ids.insert(model_ref.stable_id()), "{}", model.name);
        }
    }

    /// Everything the app offered up to 0.12.2. Users may have any of these
    /// stored, so none may drop out of the catalog.
    #[test]
    fn formerly_offered_models_stay_known() {
        let ids: HashSet<String> = CLOUD_CATALOG
            .iter()
            .map(|m| m.model_ref().stable_id())
            .collect();
        for id in [
            "anthropic:claude-opus-4-8",
            "anthropic:claude-sonnet-4-6",
            "anthropic:claude-haiku-4-5",
            "openai:gpt-4o",
            "openai:gpt-4o-mini",
            "mistral:mistral-large-latest",
            "mistral:mistral-small-latest",
            "deepseek:deepseek-chat",
            "grok:grok-2-latest",
            "gemini:gemini-2.5-flash",
            "gemini:gemini-2.5-pro",
        ] {
            assert!(ids.contains(id), "{id}");
        }
    }

    #[test]
    fn retired_models_fail_before_a_request() {
        for (backend, name) in [
            (LlmBackendKind::DeepSeek, "deepseek-chat"),
            (LlmBackendKind::Grok, "grok-2-latest"),
            (LlmBackendKind::Gemini, "gemini-2.5-flash"),
            (LlmBackendKind::Gemini, "gemini-2.5-pro"),
        ] {
            assert!(thinking_for_request(backend, name).is_err(), "{name}");
        }
        assert_eq!(
            thinking_for_request(LlmBackendKind::Gemini, "gemini-2.5-pro").unwrap_err(),
            "Gemini 2.5 Pro is no longer offered by Google. Choose another language model in Settings."
        );
    }

    #[test]
    fn outdated_and_unknown_models_are_still_requested() {
        for (backend, name) in [
            (LlmBackendKind::OpenAi, "gpt-4o"),
            (LlmBackendKind::Anthropic, "claude-opus-4-8"),
            (LlmBackendKind::OpenAi, "some-future-model"),
        ] {
            assert_eq!(thinking_for_request(backend, name), Ok(Thinking::Unset));
        }
    }

    #[test]
    fn not_found_names_the_model_other_errors_the_status() {
        assert_eq!(
            http_error(
                LlmBackendKind::OpenAi,
                "gpt-4o",
                reqwest::StatusCode::NOT_FOUND
            ),
            "GPT-4o is no longer offered by OpenAI. Choose another language model in Settings."
        );
        assert!(
            http_error(
                LlmBackendKind::OpenAi,
                "gpt-4o",
                reqwest::StatusCode::UNAUTHORIZED
            )
            .contains("HTTP 401")
        );
    }
}
