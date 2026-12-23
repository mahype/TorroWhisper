//! Cohere Transcribe 2 through FluidAudio/Core ML (#71), experimental.
//!
//! More accurate than Parakeet Ultra in German on read speech, but slower and
//! much larger. Core ML gets the FP16 weights; quantizing this model's encoder
//! to INT8 destroys its output. FluidAudio downloads exactly one of the three
//! encoders in the model repository, without the word timestamp heads.
//!
//! Unlike Parakeet it is told the language, and it covers 14 of them. Loading
//! and switching are shared with Parakeet in [`crate::fluid_runtime`].

use torrowhisper_core::{
    COHERE_CACHE_DIR, COHERE_DISPLAY_LABEL, COHERE_LANGUAGES, COHERE_SIZE_BYTES,
    CohereModelStatusDto, ModelTier,
};

use crate::fluid_runtime::{FluidModel, FluidRuntime, SUPPORTED, models_dir};

/// Fails for a language the model does not know. Without this check the model
/// would write something in one of its own languages instead. `None` is
/// automatic detection.
pub fn check_language(language: Option<&str>) -> Result<(), String> {
    match language {
        Some(code) if !COHERE_LANGUAGES.contains(&code) => Err(format!(
            "{COHERE_DISPLAY_LABEL} does not support the selected language ({code}). Choose another language or model in Settings."
        )),
        _ => Ok(()),
    }
}

pub fn status(runtime: &FluidRuntime) -> CohereModelStatusDto {
    let snapshot = runtime.snapshot();
    let is_active = snapshot.active == Some(FluidModel::Cohere);
    let is_preparing = snapshot.preparing == Some(FluidModel::Cohere);
    let error = snapshot
        .error
        .filter(|(model, _)| *model == FluidModel::Cohere)
        .map(|(_, message)| message);
    let progress_basis_points = snapshot.progress_basis_points.filter(|_| is_preparing);
    let summary = if !SUPPORTED {
        "Cohere Transcribe 2 requires an Apple-Silicon Mac."
    } else if progress_basis_points.is_some() {
        "Cohere Transcribe 2 is being downloaded."
    } else if is_preparing {
        "Cohere Transcribe 2 is being prepared for the Apple Neural Engine. The first time can take a while."
    } else if error.is_some() {
        "Cohere Transcribe 2 could not be prepared. Retry from Settings."
    } else if is_active {
        "Cohere Transcribe 2 is ready."
    } else {
        "Cohere Transcribe 2 is not loaded."
    };
    CohereModelStatusDto {
        display_label: COHERE_DISPLAY_LABEL.to_owned(),
        tier: ModelTier::Experimental,
        summary: summary.to_owned(),
        is_supported: SUPPORTED,
        is_installed: is_installed(),
        is_active,
        is_ready: snapshot.active.is_some(),
        is_preparing,
        progress_basis_points,
        error,
        expected_size_bytes: COHERE_SIZE_BYTES,
        has_files: cache_dir().is_some_and(|dir| dir.is_dir()),
        supported_languages: COHERE_LANGUAGES.map(str::to_owned).to_vec(),
    }
}

fn is_installed() -> bool {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        fluidaudio_rs::FluidAudio::cohere_is_downloaded()
    }
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    {
        false
    }
}

fn cache_dir() -> Option<std::path::PathBuf> {
    models_dir().map(|dir| dir.join(COHERE_CACHE_DIR))
}

/// Deletes the model files, including those of an interrupted download.
/// Refused while the model is loaded or being prepared.
pub fn delete(runtime: &FluidRuntime) -> Result<(), String> {
    if runtime.is_in_use(FluidModel::Cohere) {
        return Err(
            "Cohere Transcribe 2 is in use. Select another transcription model first.".to_owned(),
        );
    }
    let Some(dir) = cache_dir().filter(|dir| dir.is_dir()) else {
        return Ok(());
    };
    std::fs::remove_dir_all(&dir).map_err(|err| {
        log::warn!(target: "models", "could not delete {COHERE_DISPLAY_LABEL}: {err}");
        format!("{COHERE_DISPLAY_LABEL} could not be deleted: {err}")
    })?;
    log::info!(target: "models", "deleted {COHERE_DISPLAY_LABEL}");
    Ok(())
}

/// Downloads (first use) and loads the model. `progress` gets the download
/// fraction, or `None` while Core ML loads, and returns whether to go on.
/// `Ok(false)` when it asked to stop; the download resumes next time.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub fn load(
    engine: &fluidaudio_rs::FluidAudio,
    progress: impl Fn(Option<f64>) -> bool + Send + Sync,
) -> Result<bool, String> {
    use fluidaudio_rs::CohereProgress;

    let loaded = engine
        .init_cohere(|update| {
            progress(match update {
                CohereProgress::Downloading(fraction) => Some(fraction),
                CohereProgress::Loading => None,
            })
        })
        .map_err(|err| err.to_string())?;
    if !loaded || !progress(None) {
        return Ok(false);
    }
    // The first prediction sets up the Neural Engine. Do that here, so the
    // first dictation does not wait for it.
    let started = std::time::Instant::now();
    if let Err(err) = engine.transcribe_cohere(&[0.0; 16_000], None) {
        return Err(format!("{COHERE_DISPLAY_LABEL} test run failed: {err}"));
    }
    log::info!(
        target: "models",
        "{COHERE_DISPLAY_LABEL} warmed up in {:.1}s",
        started.elapsed().as_secs_f32()
    );
    Ok(true)
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub fn transcribe(
    engine: &fluidaudio_rs::FluidAudio,
    samples_16khz: &[f32],
    language: Option<&str>,
) -> Result<String, String> {
    check_language(language)?;
    let result = engine
        .transcribe_cohere(&padded(samples_16khz), language)
        .map_err(|err| format!("{COHERE_DISPLAY_LABEL} transcription failed: {err}"))?;
    if result.truncated_windows > 0 {
        log::warn!(
            target: "dictation",
            "{} window(s) of very dense speech were cut off",
            result.truncated_windows
        );
    }
    let text = result.text.trim();
    if text.is_empty() {
        return Err(format!("{COHERE_DISPLAY_LABEL} recognized no text."));
    }
    Ok(text.to_owned())
}

/// Pads very short takes to one second with silence. Below that the model
/// invents a word ("So.", "Ja.") when the take holds no speech, for example
/// after an accidental hotkey press; one-word dictations are unaffected.
#[cfg(any(all(target_os = "macos", target_arch = "aarch64"), test))]
fn padded(samples_16khz: &[f32]) -> std::borrow::Cow<'_, [f32]> {
    const MIN_SAMPLES: usize = 16_000;
    if samples_16khz.len() >= MIN_SAMPLES {
        return samples_16khz.into();
    }
    let mut samples = samples_16khz.to_vec();
    samples.resize(MIN_SAMPLES, 0.0);
    samples.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_supported_languages_pass() {
        assert_eq!(check_language(None), Ok(()));
        for code in COHERE_LANGUAGES {
            assert_eq!(check_language(Some(code)), Ok(()));
        }
        let error = check_language(Some("sv")).expect_err("Swedish is not supported");
        assert!(error.contains("(sv)"), "{error}");
    }

    #[test]
    fn only_takes_below_one_second_are_padded() {
        let short = padded(&[0.5; 4_000]);
        assert_eq!(short.len(), 16_000);
        assert_eq!((short[3_999], short[4_000]), (0.5, 0.0));
        assert_eq!(padded(&[0.5; 20_000]).len(), 20_000);
    }

    #[test]
    fn every_language_is_known_to_fluidaudio() {
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        assert_eq!(COHERE_LANGUAGES, fluidaudio_rs::COHERE_LANGUAGES);
    }

    #[test]
    fn an_idle_runtime_reports_an_unloaded_experimental_model() {
        let status = status(&FluidRuntime::new());
        assert_eq!(status.tier, ModelTier::Experimental);
        assert_eq!(status.is_supported, SUPPORTED);
        assert!(!status.is_active && !status.is_ready && !status.is_preparing);
        assert_eq!(status.error, None);
    }
}
