//! Parakeet transcription through FluidAudio/Core ML.
//!
//! Parakeet Ultra is the recommended model: moondream's post-training of
//! NVIDIA Parakeet TDT v3 with the same 25 languages, architecture and speed
//! but lower word error rates (FLEURS German 4.13 % → 3.61 %, English 4.25 %
//! → 3.55 %). Redux and v2 are experimental (#67). Parakeet TDT v3 itself was
//! removed: settings that still name it, and installations from before the
//! choice existed, use Ultra and download it like on any model switch. v3's
//! files are not loaded any more and only deleted when the user asks for it
//! ([`delete_legacy_v3`]).
//!
//! The models are owned and cached by FluidAudio. TorroWhisper only tracks the
//! coarse preparation state because FluidAudio intentionally exposes Parakeet
//! preparation as one operation (download, Core ML compile, load), without
//! byte-level progress callbacks. Loading and switching are shared with Cohere
//! Transcribe 2 in [`crate::fluid_runtime`].

use torrowhisper_core::{
    PARAKEET_V3_LEGACY_CACHE_DIR, PARAKEET_V3_LEGACY_SIZE_BYTES, ParakeetModel,
    ParakeetModelInfoDto, ParakeetModelStatusDto,
};

use crate::fluid_runtime::{FluidModel, FluidRuntime, SUPPORTED, models_dir};

/// `selected` is the model the settings resolve to; see
/// [`ParakeetModel::effective`] and [`effective_model`].
pub fn status(runtime: &FluidRuntime, selected: ParakeetModel) -> ParakeetModelStatusDto {
    let snapshot = runtime.snapshot();
    let active = parakeet_only(snapshot.active);
    let preparing = parakeet_only(snapshot.preparing);
    // Any loaded model can transcribe, also Cohere while switching from it.
    let is_ready = snapshot.active.is_some();
    let installed = installed_models();
    let shown = preparing.or(active).unwrap_or(selected);
    let error = snapshot
        .error
        .filter(|(model, _)| matches!(model, FluidModel::Parakeet(_)))
        .map(|(_, message)| message);
    let summary = if !SUPPORTED {
        "Parakeet requires an Apple-Silicon Mac.".to_owned()
    } else if let Some(model) = preparing {
        if is_ready {
            format!(
                "Downloading and preparing {} … dictation keeps using the current model.",
                model.display_label()
            )
        } else {
            "Downloading and preparing Parakeet for Apple Neural Engine…".to_owned()
        }
    } else if error.is_some() {
        "Parakeet could not be prepared. Retry from Settings.".to_owned()
    } else if active.is_some() {
        "Parakeet is ready.".to_owned()
    } else {
        "Parakeet will be downloaded and prepared automatically.".to_owned()
    };

    ParakeetModelStatusDto {
        display_label: shown.display_label().to_owned(),
        active_model: active,
        preparing_model: preparing,
        selected_model: selected,
        installed_models: installed.clone(),
        models: ParakeetModel::ALL
            .into_iter()
            .map(|model| ParakeetModelInfoDto {
                model,
                display_label: model.display_label().to_owned(),
                tier: model.tier(),
                approx_size_bytes: model.approx_size_bytes(),
                min_macos_major: model.min_macos_major(),
                is_installed: installed.contains(&model),
            })
            .collect(),
        summary,
        is_supported: SUPPORTED,
        is_ready,
        is_preparing: preparing.is_some(),
        error,
        expected_size_bytes: shown.approx_size_bytes(),
        legacy_v3_size_bytes: legacy_v3_installed().then_some(PARAKEET_V3_LEGACY_SIZE_BYTES),
    }
}

fn parakeet_only(model: Option<FluidModel>) -> Option<ParakeetModel> {
    match model {
        Some(FluidModel::Parakeet(model)) => Some(model),
        Some(FluidModel::Cohere) | None => None,
    }
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub fn load(engine: &fluidaudio_rs::FluidAudio, model: ParakeetModel) -> Result<(), String> {
    engine
        .init_asr_with_version(fluid_version(model))
        .map_err(|err| err.to_string())
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub fn transcribe(
    engine: &fluidaudio_rs::FluidAudio,
    samples_16khz: &[f32],
) -> Result<String, String> {
    let result = engine
        .transcribe_samples(samples_16khz)
        .map_err(|err| format!("Parakeet transcription failed: {err}"))?;
    let text = normalize_transcript(&result.text);
    if text.is_empty() {
        return Err("Parakeet recognized no text.".to_owned());
    }
    Ok(text)
}

/// The Parakeet model the settings resolve to on this Mac.
pub fn effective_model(settings: &torrowhisper_core::AppSettings) -> ParakeetModel {
    ParakeetModel::effective(settings.parakeet_model)
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn fluid_version(model: ParakeetModel) -> fluidaudio_rs::AsrModelVersion {
    match model {
        ParakeetModel::Ultra => fluidaudio_rs::AsrModelVersion::Ultra,
        ParakeetModel::Redux => fluidaudio_rs::AsrModelVersion::Redux,
        ParakeetModel::V2 => fluidaudio_rs::AsrModelVersion::V2,
    }
}

fn installed_models() -> Vec<ParakeetModel> {
    let Some(dir) = models_dir() else {
        return Vec::new();
    };
    ParakeetModel::ALL
        .into_iter()
        .filter(|model| dir.join(model.cache_dir_name()).is_dir())
        .collect()
}

fn legacy_v3_dir() -> Option<std::path::PathBuf> {
    models_dir().map(|dir| dir.join(PARAKEET_V3_LEGACY_CACHE_DIR))
}

/// Whether the removed Parakeet TDT v3 is still in FluidAudio's cache.
fn legacy_v3_installed() -> bool {
    legacy_v3_dir().is_some_and(|dir| dir.is_dir())
}

/// Deletes the removed Parakeet TDT v3 from FluidAudio's cache (~460 MB).
/// Only called on the user's request, like deleting any other model; v3 is
/// never loaded any more, so nothing can be using the files. Succeeds when
/// they are already gone.
pub fn delete_legacy_v3() -> Result<(), String> {
    let Some(dir) = legacy_v3_dir() else {
        return Ok(());
    };
    if !dir.is_dir() {
        return Ok(());
    }
    std::fs::remove_dir_all(&dir).map_err(|err| {
        log::warn!(target: "models", "could not remove Parakeet TDT v3: {err}");
        format!("Parakeet TDT v3 could not be deleted: {err}")
    })?;
    log::info!(target: "models", "removed Parakeet TDT v3");
    Ok(())
}

/// Removes a punctuation-restoration artifact observed in Parakeet output:
/// some otherwise valid transcripts start with a standalone period and space.
/// Keep this deliberately narrow so ellipses, decimals, dotfiles, and quoted
/// sentence openings remain untouched.
#[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
fn normalize_transcript(text: &str) -> String {
    let trimmed = text.trim();
    if let Some(remainder) = trimmed.strip_prefix(". ")
        && remainder.chars().next().is_some_and(char::is_alphanumeric)
    {
        return remainder.to_owned();
    }
    trimmed.to_owned()
}

#[cfg(test)]
mod tests {
    use super::normalize_transcript;

    #[test]
    fn removes_spurious_standalone_leading_period() {
        assert_eq!(
            normalize_transcript(". Das ist der eigentliche Text."),
            "Das ist der eigentliche Text."
        );
        assert_eq!(
            normalize_transcript("  . 42 ist die Antwort.  "),
            "42 ist die Antwort."
        );
    }

    #[test]
    fn preserves_meaningful_leading_punctuation() {
        for text in [
            ".gitignore bleibt unverändert.",
            ".5 ist kleiner als eins.",
            "... und dann ging es weiter.",
            ". \"Ein Zitat beginnt.\"",
        ] {
            assert_eq!(normalize_transcript(text), text);
        }
    }

    #[test]
    fn still_trims_outer_whitespace() {
        assert_eq!(
            normalize_transcript("  Normaler Text. \n"),
            "Normaler Text."
        );
    }
}
