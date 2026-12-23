//! LLM post-processing stage — runs the active mode's prompt over the text
//! through the shared provider layer (#14). Replaces the old
//! `post_processing::process_text` LLM dispatch.

use std::time::Instant;

use serde_json::json;
use torrowhisper_core::{AppSettings, LlmModelRef, STAGE_LLM};

use crate::pipeline::PipelineStage;
use crate::pipeline::context::{PipelineContext, StageError, StageOutcome};
use crate::plugin_api::BridgeHost;
use crate::vocabulary;

pub(crate) struct LlmStage {
    settings: AppSettings,
    role_prompt: String,
    /// Preferred spellings from the dictionary; empty when the mode has it off.
    vocabulary: Vec<String>,
    model_ref: LlmModelRef,
}

impl LlmStage {
    /// Resolves the effective model: a registry-selected model takes precedence,
    /// else the legacy `PostProcessingChoice` resolution.
    pub(crate) fn new(settings: &AppSettings, role_prompt: String) -> Self {
        let mode = settings.active_mode();
        // Apple is the zero-download default, but it must not silently override
        // a legacy explicit Gemma/Ollama/LM-Studio or per-mode selection after
        // an upgrade. Any non-Apple registry selection remains authoritative.
        let legacy_is_explicit = mode.post_processing_choice.is_some()
            || settings.active_post_processing_backend
                != torrowhisper_core::PostProcessingBackend::Local
            || !settings.active_custom_llm_id.trim().is_empty()
            || settings.local_llm != torrowhisper_core::LlmPreset::default();
        let model_ref = match &settings.active_post_processing_model {
            Some(LlmModelRef::AppleSystem) if legacy_is_explicit => {
                LlmModelRef::from(settings.effective_post_processing_choice(mode))
            }
            Some(selected) => selected.clone(),
            None => LlmModelRef::from(settings.effective_post_processing_choice(mode)),
        };
        let vocabulary = if mode.dictionary_active() {
            vocabulary::prompt_terms(&settings.dictionary)
        } else {
            Vec::new()
        };
        Self {
            settings: settings.clone(),
            role_prompt,
            vocabulary,
            model_ref,
        }
    }
}

impl PipelineStage for LlmStage {
    fn id(&self) -> &str {
        STAGE_LLM
    }

    fn run(&self, ctx: &mut PipelineContext) -> Result<StageOutcome, StageError> {
        let backend_label = self.model_ref.backend_kind().label();
        let started = Instant::now();
        log::info!(
            target: "post_processing",
            "llm stage via {backend_label} ({} chars in)",
            ctx.text.chars().count()
        );

        // Route through the shared plugin host so post-processing and plugins
        // resolve + run models the same way.
        let host = BridgeHost::new("post_processing", self.settings.clone());
        let output = host
            .generate_with_vocabulary(
                &self.model_ref,
                &self.role_prompt,
                &self.vocabulary,
                &ctx.text,
                ctx.cancel_flag(),
            )
            .map_err(|err| StageError::new(STAGE_LLM, err))?;

        let trimmed = output.trim();
        if trimmed.is_empty() {
            return Err(StageError::new(
                STAGE_LLM,
                "Post-processing returned no text.",
            ));
        }

        log::info!(
            target: "post_processing",
            "llm stage via {backend_label} done in {:.1}s ({} chars out)",
            started.elapsed().as_secs_f32(),
            trimmed.chars().count()
        );

        ctx.set_var("llm.model_used", json!(backend_label));
        ctx.set_var("llm.did_cleanup", json!(true));
        ctx.text = trimmed.to_owned();
        Ok(StageOutcome::cont(true, "post-processed"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use torrowhisper_core::{DictionaryEntry, PipelineStepConfig, STAGE_DICTIONARY};

    fn settings_with_dictionary() -> AppSettings {
        AppSettings {
            dictionary: vec![DictionaryEntry {
                pattern: "träfik".to_owned(),
                replacement: "Traefik".to_owned(),
                ..DictionaryEntry::default()
            }],
            ..AppSettings::default()
        }
    }

    fn step(stage_id: &str, enabled: bool) -> PipelineStepConfig {
        PipelineStepConfig {
            stage_id: stage_id.to_owned(),
            enabled,
            ..PipelineStepConfig::default()
        }
    }

    fn vocabulary(settings: &AppSettings) -> Vec<String> {
        LlmStage::new(settings, String::new()).vocabulary
    }

    #[test]
    fn active_dictionary_supplies_the_vocabulary() {
        assert_eq!(vocabulary(&settings_with_dictionary()), vec!["Traefik"]);
        assert!(vocabulary(&AppSettings::default()).is_empty());
    }

    #[test]
    fn dictionary_switched_off_in_the_mode_supplies_nothing() {
        let mut settings = settings_with_dictionary();
        for mode in &mut settings.modes {
            mode.dictionary_enabled = false;
        }
        assert!(vocabulary(&settings).is_empty());
    }

    #[test]
    fn explicit_pipeline_decides_over_the_legacy_flag() {
        let mut settings = settings_with_dictionary();
        for (pipeline, expected) in [
            (vec![step(STAGE_LLM, true)], 0),
            (
                vec![step(STAGE_DICTIONARY, false), step(STAGE_LLM, true)],
                0,
            ),
            (vec![step(STAGE_DICTIONARY, true), step(STAGE_LLM, true)], 1),
        ] {
            for mode in &mut settings.modes {
                mode.pipeline = pipeline.clone();
            }
            assert_eq!(vocabulary(&settings).len(), expected);
        }
    }
}
