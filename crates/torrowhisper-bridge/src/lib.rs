#[allow(dead_code)]
mod audio_export;
#[allow(dead_code)]
mod autostart;
pub mod benchmark;
mod cloud_transcription;
mod cohere;
mod diagnostics;
#[allow(dead_code)]
mod dictation;
mod dictionary;
mod fluid_runtime;
mod focus_probe;
mod history_store;
mod i18n;
mod latency;
mod llm;
#[allow(dead_code)]
mod llm_model_manager;
#[allow(dead_code)]
mod local_llm;
mod logging;
#[allow(dead_code)]
mod model_manager;
mod parakeet;
mod permission_diagnostics;
pub mod plugin_api;
pub mod plugin_log;
// Several pipeline types are scaffolding for plugins (#15):
// `StageRegistry::register`, the diagnostic `StageRecord`/context fields, the
// `Stop` short-circuit outcome. Allow until those consumers land.
#[allow(dead_code)]
mod pipeline;
mod remote_models;
mod resampler;
mod session_marker;
#[allow(dead_code)]
mod settings_store;
mod streaming_transcription;
#[allow(dead_code)]
mod text_inserter;
mod transcript_stabilizer;
mod voice_chat_mute;

use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use autostart::AutostartManager;
use dictation::{DictationController, DictationOutcome, DictationTiming, MicSwitchEvent};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use llm_model_manager::LlmModelDownloadManager;
use model_manager::ModelDownloadManager;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use torrowhisper_core::{
    AppSettings, CohereModelStatusDto, CustomLlmSource, CustomLlmStatusDto, DeviceDto,
    DiagnosticsDto, HistoryEntry, LlmModelStatusDto, LlmPreset, LlmRegistryEntryDto, ModelPreset,
    ModelStatusDto, ParakeetModelStatusDto, RecordingLevelsDto, RemoteModelBackend, RemoteModelDto,
    RuntimeStatusDto, StageTimingDto, StreamingTranscriptDto, TranscriptionBackend, TriggerMode,
    VoiceChatDeviceDto,
};

/// Parakeet runs only on Apple Silicon; elsewhere Whisper is recommended.
const PARAKEET_SUPPORTED: bool = fluid_runtime::SUPPORTED;

thread_local! {
    static RUNTIME: RefCell<BridgeRuntime> = RefCell::new(BridgeRuntime::new());
}

struct BridgeRuntime {
    autostart: AutostartManager,
    settings: AppSettings,
    dictation: DictationController,
    model_downloads: ModelDownloadManager,
    llm_downloads: LlmModelDownloadManager,
    hotkey: Option<HotKeyController>,
    post_processing_rx: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    pending_post_processing: Option<PendingPostProcessing>,
    /// When the current post-processing run started, so its duration can be
    /// folded into the per-dictation timing report (#43).
    post_processing_started: Option<std::time::Instant>,
    /// Whisper-side timing of the in-flight dictation, completed with
    /// post-processing + insertion once the transcript is delivered (#43).
    pending_timing: Option<DictationTiming>,
    /// Post-processing duration measured for the in-flight dictation.
    pending_post_secs: f32,
    /// Latency breakdown of the most recently completed dictation (#43).
    last_timing: StageTimingDto,
    dictation_trigger_count: u64,
    last_status: String,
    last_transcript: String,
    last_dictation_error: String,
    dictation_error_count: u64,
    dictation_success_count: u64,
    /// Bumped whenever a dictation ended up only in the clipboard (no text
    /// field focused, or "always copy" with auto-insert off).
    clipboard_notice_count: u64,
    last_clipboard_notice: String,
    /// Bumped per finished recording that was digital silence (#76).
    silent_recording_count: u64,
    silent_recording_device: String,
    cancelled: Arc<AtomicBool>,
    history: Vec<HistoryEntry>,
    history_revision: u64,
    /// Base name (e.g. "dictation-1781020800") under which the in-flight
    /// dictation's audio is being saved; the transcript file is written under
    /// the same name once ready. Set from DictationOutcome::PendingTranscriptSave.
    pending_transcript_save: Option<String>,
}

struct PendingPostProcessing {
    raw_transcript: String,
    mode_name: String,
    provider_label: String,
}

impl BridgeRuntime {
    fn new() -> Self {
        logging::init();
        let mut last_status = "Ready".to_owned();
        let mut settings = settings_store::load().unwrap_or_else(|err| {
            last_status = format!("Settings could not be loaded: {err}");
            AppSettings::default()
        });
        settings.normalize();

        // Parakeet and Cohere are compiled only for Apple Silicon. Keep the
        // universal app usable on Intel Macs by migrating the unsupported
        // engines to the existing Whisper backend before the onboarding state
        // is exposed.
        #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
        if matches!(
            settings.transcription_backend,
            TranscriptionBackend::Parakeet | TranscriptionBackend::Cohere
        ) {
            settings.transcription_backend = TranscriptionBackend::Whisper;
            if let Err(err) = settings_store::save(&settings) {
                last_status = format!("Settings could not be saved: {err}");
            }
        }

        let mut autostart = AutostartManager::new();
        let mut dictation = DictationController::new();
        let mut model_downloads = ModelDownloadManager::new();
        let mut llm_downloads = LlmModelDownloadManager::new();

        for message in dictation.refresh_input_devices(&mut settings) {
            last_status = message;
        }

        // On a configured installation the Core ML model is prepared at launch so the
        // first dictation is ready quickly. A fresh installation deliberately
        // waits until the user opens the onboarding transcription step; that
        // page owns the first download and communicates its progress.
        if settings.onboarding_completed {
            dictation.prepare_fluid_model(&settings);
        }

        // Older versions pinned the absolute default path of the then-active
        // preset into local_model_path. After a preset switch that stale pin
        // made transcription look for the wrong file while the UI reported
        // the new preset as downloaded. Clear such auto-pinned paths so the
        // path is resolved per preset again; genuinely custom paths (foreign
        // filenames) are kept.
        if Self::is_legacy_pinned_model_path(&settings.local_model_path) {
            log::info!(
                target: "bridge",
                "clearing legacy pinned model path '{}'",
                settings.local_model_path
            );
            settings.local_model_path = String::new();
            if let Err(err) = settings_store::save(&settings) {
                last_status = format!("Settings could not be saved: {err}");
            }
        }

        let removed_partials = model_manager::cleanup_partial_downloads()
            + llm_model_manager::cleanup_partial_downloads();
        if removed_partials > 0 {
            log::info!(
                target: "bridge",
                "removed {removed_partials} stale partial model download(s)"
            );
        }

        model_downloads.refresh_local_state(&settings);

        match llm_model_manager::purge_legacy_llm_files() {
            Ok(removed) if !removed.is_empty() => {
                last_status = format!(
                    "Removed old language models ({} file(s)). Gemma 4 is now used.",
                    removed.len()
                );
            }
            Ok(_) => {}
            Err(err) => {
                last_status = err;
            }
        }

        llm_downloads.refresh_local_state(&settings);

        log_settings_summary(&settings);
        model_manager::log_model_inventory(&settings);
        llm_model_manager::log_llm_inventory(&settings);

        if let Ok(Some(message)) = autostart.sync_saved_settings(&settings) {
            last_status = message;
        }

        let mut hotkey = HotKeyController::new().ok();
        if let Some(controller) = &mut hotkey
            && let Err(err) = controller.apply_settings(&settings)
        {
            last_status = err;
        }

        voice_chat_mute::configure(&settings, dictation.active_input_device_name());

        Self {
            autostart,
            settings,
            dictation,
            model_downloads,
            llm_downloads,
            hotkey,
            post_processing_rx: None,
            pending_post_processing: None,
            post_processing_started: None,
            pending_timing: None,
            pending_post_secs: 0.0,
            last_timing: StageTimingDto::default(),
            dictation_trigger_count: 0,
            last_status,
            last_transcript: String::new(),
            last_dictation_error: String::new(),
            dictation_error_count: 0,
            dictation_success_count: 0,
            clipboard_notice_count: 0,
            last_clipboard_notice: String::new(),
            silent_recording_count: 0,
            silent_recording_device: String::new(),
            cancelled: Arc::new(AtomicBool::new(false)),
            history: history_store::load().unwrap_or_default(),
            history_revision: 0,
            pending_transcript_save: None,
        }
    }

    /// Writes a full diagnostics block into the log file: version, settings
    /// summary, hotkey state, dictation state, and both model inventories.
    /// Triggered from Settings ("Write diagnostics to log") and meant to make
    /// a single user-submitted log file self-sufficient for support.
    fn write_diagnostics_snapshot(&mut self) -> String {
        self.poll();
        log::info!(
            target: "diag",
            "---- diagnostics snapshot (bridge {}) ----",
            env!("CARGO_PKG_VERSION")
        );
        log_settings_summary(&self.settings);
        log::info!(
            target: "diag",
            "hotkey: configured '{}', registered: {}",
            self.settings.hotkey,
            self.hotkey
                .as_ref()
                .is_some_and(HotKeyController::is_registered)
        );
        log::info!(target: "diag", "dictation: {}", self.dictation.summary());
        log::info!(target: "diag", "last status: {}", self.last_status);
        if !self.last_dictation_error.is_empty() {
            log::info!(
                target: "diag",
                "last dictation error: {} (count: {})",
                self.last_dictation_error,
                self.dictation_error_count
            );
        }
        model_manager::log_model_inventory(&self.settings);
        llm_model_manager::log_llm_inventory(&self.settings);
        log::info!(target: "diag", "---- end diagnostics snapshot ----");

        i18n::translate(i18n::lang(&self.settings), "Diagnostics written to log.")
    }

    /// Builds the unified local + cloud model registry (see `llm::registry`).
    fn llm_registry(&self) -> Vec<LlmRegistryEntryDto> {
        llm::registry::build(&self.settings, &self.llm_downloads)
    }

    /// True when `path` points at one of the preset default model filenames —
    /// the signature of a path auto-pinned by older versions rather than a
    /// deliberately chosen custom model file.
    fn is_legacy_pinned_model_path(path: &str) -> bool {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return false;
        }
        let Some(filename) = std::path::Path::new(trimmed)
            .file_name()
            .and_then(|value| value.to_str())
        else {
            return false;
        };
        ModelPreset::ALL
            .iter()
            .any(|preset| preset.default_filename() == filename)
    }

    fn poll(&mut self) {
        for message in self.model_downloads.poll() {
            self.last_status = message;
        }

        for message in self.llm_downloads.poll() {
            self.last_status = message;
        }

        local_llm::maybe_unload_shared_runtime(self.settings.local_llm_auto_unload_secs);

        if let Some(rx) = &self.post_processing_rx {
            let result = rx.try_recv();
            // A terminal result arrived (success or failure) → record how long
            // post-processing ran for the timing report (#43).
            if !matches!(result, Err(std::sync::mpsc::TryRecvError::Empty)) {
                self.pending_post_secs = self
                    .post_processing_started
                    .take()
                    .map(|started| started.elapsed().as_secs_f32())
                    .unwrap_or(0.0);
            }
            match result {
                Ok(Ok(processed_text)) => {
                    self.post_processing_rx = None;
                    let was_cancelled = self.cancelled.load(Ordering::Relaxed);
                    let mode_name = self
                        .pending_post_processing
                        .as_ref()
                        .map(|pending| pending.mode_name.clone())
                        .unwrap_or_else(|| self.settings.active_mode_name().to_owned());
                    self.pending_post_processing = None;
                    self.finish_transcript(
                        processed_text,
                        &format!("Post-processing '{mode_name}' complete."),
                        was_cancelled,
                    );
                }
                Ok(Err(err)) => {
                    self.post_processing_rx = None;
                    let was_cancelled = self.cancelled.load(Ordering::Relaxed);
                    if let Some(pending) = self.pending_post_processing.take() {
                        let fallback_status = format!(
                            "Post-processing '{}' via {} failed. Using raw transcript. {err}",
                            pending.mode_name, pending.provider_label
                        );
                        log::warn!(target: "bridge", "{fallback_status}");
                        self.finish_transcript(
                            pending.raw_transcript,
                            &fallback_status,
                            was_cancelled,
                        );
                    } else if !was_cancelled {
                        log::warn!(target: "bridge", "post-processing failed: {err}");
                        self.last_status = err;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.post_processing_rx = None;
                    let was_cancelled = self.cancelled.load(Ordering::Relaxed);
                    if let Some(pending) = self.pending_post_processing.take() {
                        let fallback_status = format!(
                            "Post-processing '{}' stopped unexpectedly. Using raw transcript.",
                            pending.mode_name
                        );
                        log::warn!(target: "bridge", "{fallback_status}");
                        self.finish_transcript(
                            pending.raw_transcript,
                            &fallback_status,
                            was_cancelled,
                        );
                    } else if !was_cancelled {
                        log::warn!(target: "bridge", "post-processing worker stopped unexpectedly");
                        self.last_status =
                            "Post-processing worker stopped unexpectedly.".to_owned();
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        let pending_actions = self
            .hotkey
            .as_mut()
            .map(HotKeyController::poll_actions)
            .unwrap_or_default();
        for action in pending_actions {
            match action {
                HotKeyAction::Pressed => {
                    self.dictation_trigger_count += 1;
                    if !self.dictation.is_recording() && !self.dictation.is_transcribing() {
                        self.reset_cancellation();
                    }
                    // A press that starts a recording mutes the voice chat
                    // *before* the recording starts (#106). Usually the
                    // hotkey handler already did that at the key press; this
                    // is then a no-op.
                    let starts_recording = self.settings.trigger_mode == TriggerMode::PushToTalk
                        || !self.dictation.is_recording();
                    if starts_recording {
                        self.engage_voice_chat_mute();
                    }
                    let outcomes = self.dictation.handle_hotkey(&self.settings, true);
                    self.apply_dictation_outcomes(outcomes);
                }
                HotKeyAction::Released => {
                    let outcomes = self.dictation.handle_hotkey(&self.settings, false);
                    self.apply_dictation_outcomes(outcomes);
                }
            }
        }

        let previous_input_device = self.settings.input_device_name.clone();
        let outcomes = self.dictation.poll(&mut self.settings);
        self.apply_dictation_outcomes(outcomes);
        if self.settings.input_device_name != previous_input_device {
            let _ = settings_store::save(&self.settings);
        }

        self.sync_voice_chat_mute();
    }

    /// Mutes the voice-chat device right before a recording starts (#106).
    fn engage_voice_chat_mute(&mut self) {
        voice_chat_mute::configure(&self.settings, self.dictation.active_input_device_name());
        voice_chat_mute::engage_for_dictation();
    }

    /// Restores the voice-chat device as soon as no recording runs any more
    /// — whichever way it ended (#106) — and keeps its settings current.
    fn sync_voice_chat_mute(&mut self) {
        voice_chat_mute::configure(&self.settings, self.dictation.active_input_device_name());
        voice_chat_mute::reconcile(self.dictation.is_recording());
    }

    fn apply_dictation_outcomes(&mut self, outcomes: Vec<DictationOutcome>) {
        for outcome in outcomes {
            match outcome {
                DictationOutcome::Status(message) => {
                    if !self.cancelled.load(Ordering::Relaxed) {
                        self.last_status = message;
                    }
                }
                DictationOutcome::Error(message) => {
                    self.report_dictation_error(message);
                }
                DictationOutcome::SilentRecording { device } => {
                    // Bump the counter before the error so the app sees both in
                    // the same snapshot and can refine the message (#76).
                    self.silent_recording_count = self.silent_recording_count.wrapping_add(1);
                    self.silent_recording_device = device.clone();
                    self.report_dictation_error(format!(
                        "No audio signal from microphone '{device}'. Check System Settings › Privacy & Security › \
                         Microphone and Sound › Input, or the Mute button in Audio MIDI Setup."
                    ));
                }
                DictationOutcome::PendingTranscriptSave(base) => {
                    self.pending_transcript_save = Some(base);
                }
                DictationOutcome::TranscriptReady { transcript, timing } => {
                    self.pending_timing = timing;
                    self.pending_post_secs = 0.0;
                    let was_cancelled = self.cancelled.load(Ordering::Relaxed);
                    if was_cancelled {
                        self.finish_transcript(transcript, "Transcript ready.", true);
                    } else if self.settings.active_mode_post_processing_enabled() {
                        // The pipeline includes a (slow) LLM step — run off-thread.
                        let provider_label = self
                            .settings
                            .active_post_processing_backend
                            .label()
                            .to_owned();
                        let mode_name = self.settings.active_mode_name().to_owned();
                        let settings = self.settings.clone();
                        let raw_transcript = transcript.clone();
                        let cancelled = self.cancelled.clone();
                        let (tx, rx) = std::sync::mpsc::channel();
                        std::thread::spawn(move || {
                            let registry = pipeline::StageRegistry::with_builtins();
                            let result =
                                pipeline::run(&registry, &settings, &raw_transcript, &cancelled);
                            let _ = tx.send(result);
                        });
                        self.post_processing_rx = Some(rx);
                        self.post_processing_started = Some(std::time::Instant::now());
                        let status = format!("Whisper transcript ready. Processing '{mode_name}'.");
                        self.pending_post_processing = Some(PendingPostProcessing {
                            raw_transcript: transcript,
                            mode_name,
                            provider_label,
                        });
                        self.last_status = status;
                    } else {
                        // No LLM step — run the fast dictionary/auto-correct pipeline inline.
                        let pipeline_started = std::time::Instant::now();
                        let registry = pipeline::StageRegistry::with_builtins();
                        let processed =
                            pipeline::run(&registry, &self.settings, &transcript, &self.cancelled)
                                .unwrap_or(transcript);
                        self.pending_post_secs = pipeline_started.elapsed().as_secs_f32();
                        self.finish_transcript(processed, "Transcript ready.", false);
                    }
                }
            }
        }
    }

    fn reset_cancellation(&mut self) {
        self.cancelled = Arc::new(AtomicBool::new(false));
    }

    /// Records a dictation failure so the UI can surface it: bumps the error
    /// counter (polled by the app for the red bubble phase), keeps the
    /// message for display, and writes it to the log file.
    fn report_dictation_error(&mut self, message: String) {
        log::error!(target: "dictation", "{message}");
        self.dictation_error_count = self.dictation_error_count.wrapping_add(1);
        self.last_dictation_error = message.clone();
        if !self.cancelled.load(Ordering::Relaxed) {
            self.last_status = message;
        }
    }

    /// Marks a dictation as successfully delivered so the recording bubble can
    /// flash a brief green "done" state. Called only from the success branches
    /// of `finish_transcript` (never on cancel or insertion failure).
    fn note_dictation_success(&mut self) {
        self.dictation_success_count = self.dictation_success_count.wrapping_add(1);
    }

    /// Records that the transcript was parked in the clipboard instead of
    /// being inserted, so the bubble can say where the text went.
    fn note_clipboard_notice(&mut self, message: &str) {
        self.clipboard_notice_count = self.clipboard_notice_count.wrapping_add(1);
        self.last_clipboard_notice = message.to_owned();
        self.last_status = message.to_owned();
    }

    /// Puts the transcript into the clipboard without pasting it. A failure is
    /// reported as a dictation error; the text is still in the history.
    fn park_transcript_in_clipboard(&mut self, transcript: &str, notice: &str) {
        match text_inserter::copy_to_clipboard(transcript) {
            Ok(()) => {
                log::info!(target: "bridge", "transcript copied to clipboard ({} chars)", transcript.chars().count());
                self.note_dictation_success();
                self.note_clipboard_notice(notice);
            }
            Err(err) => {
                self.report_dictation_error(format!(
                    "Text could not be copied to the clipboard: {err}"
                ));
            }
        }
    }

    fn cancel_dictation(&mut self) -> Result<String, String> {
        let was_recording = self.dictation.is_recording();
        let was_transcribing = self.dictation.is_transcribing();
        let was_post_processing = self.post_processing_rx.is_some();
        let was_blocked = self
            .dictation
            .is_blocked(std::time::Instant::now(), std::time::Duration::from_secs(6));

        if !was_recording && !was_transcribing && !was_post_processing && !was_blocked {
            return Ok(self.last_status.clone());
        }

        log::info!(
            target: "dictation",
            "dictation cancelled (recording: {was_recording}, transcribing: {was_transcribing}, post-processing: {was_post_processing})"
        );
        self.cancelled.store(true, Ordering::Relaxed);
        self.dictation.clear_blocked();

        if was_recording {
            // Abbruch während der Aufnahme: das bereits aufgenommene Audio NICHT
            // verwerfen. Es wird transkribiert und (als abgebrochen) in der
            // Historie abgelegt; der gesetzte cancelled-Flag verhindert das
            // Einfügen in andere Apps. So geht ein versehentlich mit Escape
            // beendetes Diktat nicht mehr verloren. Sehr kurze/leere Aufnahmen
            // erzeugen keinen Eintrag (Mindestlänge in stop_recording_and_transcribe,
            // leerer Text in record_history_entry).
            match self.dictation.stop_recording_and_transcribe(
                &self.settings,
                "cancelled",
                dictation::RecordingCue::Cancel,
            ) {
                Ok(outcomes) => self.apply_dictation_outcomes(outcomes),
                Err(_) => {
                    self.dictation.cancel_recording();
                    dictation::play_cancel_cue();
                }
            }
        } else if was_post_processing && let Some(pending) = self.pending_post_processing.take() {
            // Post-processing was running: we already have the raw Whisper
            // transcript. Save it to history now and skip the slow LLM result.
            self.post_processing_rx = None;
            self.finish_transcript(pending.raw_transcript, "Dictation cancelled.", true);
            dictation::play_cancel_cue();
        } else {
            // Whisper still transcribing (let it finish so TranscriptReady
            // arrives and is saved with was_cancelled = true), or blocked.
            dictation::play_cancel_cue();
        }

        if !self.last_status.starts_with("Dictation cancelled") {
            self.last_status = "Dictation cancelled.".to_owned();
        }
        self.sync_voice_chat_mute();
        Ok(self.last_status.clone())
    }

    fn finish_transcript(&mut self, transcript: String, ready_status: &str, was_cancelled: bool) {
        self.last_transcript = transcript.clone();
        self.record_history_entry(&transcript, was_cancelled);

        // Save the transcript next to its MP3 (same base name) for completed
        // dictations only. Cancelled ones never carry a pending save, but clear
        // it defensively so it can't leak into the next dictation.
        if let Some(base) = self.pending_transcript_save.take()
            && !was_cancelled
            && !transcript.trim().is_empty()
            && let Err(err) = audio_export::write_transcript(&self.settings, &base, &transcript)
        {
            log::warn!(target: "bridge", "transcript export failed: {err}");
        }

        if was_cancelled {
            // Cancelled dictations get no timing report; drop the in-flight
            // measurement so it can't leak into the next dictation.
            self.pending_timing = None;
            self.pending_post_secs = 0.0;
            self.last_status = if self.settings.history_enabled && !transcript.trim().is_empty() {
                "Dictation cancelled — saved to history.".to_owned()
            } else {
                "Dictation cancelled.".to_owned()
            };
            return;
        }

        let insertion_started = std::time::Instant::now();
        if self.settings.insert_text_automatically
            && focus_probe::focused_text_target() == focus_probe::FocusTarget::NotEditable
        {
            // A known non-text control (e.g. a button or list) has focus.
            // Keep the text in the clipboard instead of sending ⌘V into it.
            // Missing accessibility focus stays Unknown and still allows paste.
            self.park_transcript_in_clipboard(
                &transcript,
                "No text field focused – text copied to clipboard.",
            );
        } else if self.settings.insert_text_automatically {
            match text_inserter::insert_text_into_active_app(&transcript, &self.settings) {
                Ok(message) => {
                    log::info!(target: "bridge", "transcript inserted ({} chars)", transcript.chars().count());
                    self.note_dictation_success();
                    if ready_status.is_empty() {
                        self.last_status = message;
                    } else {
                        self.last_status = format!("{ready_status} {message}");
                    }
                }
                Err(err) => match text_inserter::copy_to_clipboard(&transcript) {
                    Ok(()) => {
                        log::error!(target: "bridge", "text insertion failed, copied to clipboard instead: {err}");
                        self.report_dictation_error(
                            "Insertion failed – text copied to clipboard.".to_owned(),
                        );
                    }
                    Err(clip_err) => {
                        self.report_dictation_error(format!(
                            "{err} Clipboard fallback: {clip_err}"
                        ));
                    }
                },
            }
        } else if self.settings.always_copy_to_clipboard {
            self.park_transcript_in_clipboard(&transcript, "Text copied to clipboard.");
        } else {
            self.note_dictation_success();
            self.last_status = ready_status.to_owned();
        }
        self.finalize_timing(insertion_started.elapsed().as_secs_f32());
    }

    /// Completes the per-dictation timing report (#43): folds the whisper-side
    /// stages (seeded at recording stop) together with the post-processing and
    /// insertion durations measured here, logs a single consolidated line, and
    /// stores the result for the diagnostics UI. No-op when no measurement was
    /// in flight (e.g. a dictation started before this build).
    fn finalize_timing(&mut self, insertion_secs: f32) {
        let Some(t) = self.pending_timing.take() else {
            return;
        };
        let post_secs = std::mem::take(&mut self.pending_post_secs);
        let total = t.stop_instant.elapsed().as_secs_f32();
        let rtf = if t.audio_secs > 0.0 {
            t.inference_secs / t.audio_secs
        } else {
            0.0
        };
        let timing = StageTimingDto {
            audio_secs: t.audio_secs,
            whisper_load_secs: t.whisper_load_secs,
            resample_secs: t.resample_secs,
            state_secs: t.state_secs,
            inference_secs: t.inference_secs,
            post_processing_secs: post_secs,
            insertion_secs,
            total_after_stop_secs: total,
            real_time_factor: rtf,
            revision: self.last_timing.revision.wrapping_add(1),
        };
        log::info!(
            target: "dictation",
            "timing report — audio {:.1}s | whisper: load {:.2}s, resample {:.2}s, \
             state {:.2}s, inference {:.2}s | post-processing {:.2}s | insertion {:.2}s | \
             total after stop {:.2}s | real-time factor {:.2}",
            timing.audio_secs,
            timing.whisper_load_secs,
            timing.resample_secs,
            timing.state_secs,
            timing.inference_secs,
            timing.post_processing_secs,
            timing.insertion_secs,
            timing.total_after_stop_secs,
            timing.real_time_factor
        );
        self.last_timing = timing;
    }

    fn last_timing(&mut self) -> StageTimingDto {
        self.last_timing
    }

    /// Starts a background preload of the active whisper model (#43).
    fn warm_up_active_model(&mut self) {
        self.dictation.start_model_warmup(&self.settings);
    }

    fn record_history_entry(&mut self, transcript: &str, was_cancelled: bool) {
        if !self.settings.history_enabled {
            return;
        }
        if transcript.trim().is_empty() {
            return;
        }

        let mode = self.settings.active_mode().clone();
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| format!("h-{}", d.as_nanos()))
            .unwrap_or_else(|_| format!("h-{}", self.history.len()));

        let entry = HistoryEntry {
            id,
            text: transcript.to_owned(),
            timestamp,
            mode_id: mode.id,
            mode_name: mode.name,
            was_cancelled,
        };

        history_store::append(
            &mut self.history,
            entry,
            self.settings.history_max_entries as usize,
        );
        self.history_revision = self.history_revision.wrapping_add(1);
        let _ = history_store::save(&self.history);
    }

    fn load_settings(&mut self) -> AppSettings {
        self.poll();
        self.settings.normalize();
        self.settings.clone()
    }

    fn save_settings(&mut self, mut next_settings: AppSettings) -> Result<String, String> {
        let previous_path = self.settings.local_model_path.clone();
        let previous_model = self.settings.local_model;
        let previous_transcription_backend = self.settings.transcription_backend;
        let previous_parakeet_model = self.settings.parakeet_model;
        let previous_input_device_name = self.settings.input_device_name.clone();
        next_settings.normalize();

        // Defensive: never persist an auto-pinned preset default path again
        // (older app versions and old UI snapshots may still send one).
        if Self::is_legacy_pinned_model_path(&next_settings.local_model_path) {
            next_settings.local_model_path = String::new();
        }

        if next_settings.input_device_name != previous_input_device_name
            && !next_settings.input_device_name.trim().is_empty()
        {
            let now = current_unix_seconds();
            let chosen_name = next_settings.input_device_name.clone();
            next_settings.record_input_device_choice(&chosen_name, None, now);
            self.dictation.clear_mic_switch_message();
        }

        for message in self.dictation.refresh_input_devices(&mut next_settings) {
            self.last_status = message;
        }

        settings_store::save(&next_settings)
            .map_err(|err| format!("Settings could not be saved: {err}"))?;
        self.settings = next_settings;
        // Turning the mute off during a recording restores right away (#106).
        self.sync_voice_chat_mute();

        match self.autostart.sync_saved_settings(&self.settings) {
            Ok(Some(message)) => self.last_status = message,
            Ok(None) => {}
            Err(err) => self.last_status = err,
        }

        if let Some(hotkey) = &mut self.hotkey
            && let Err(err) = hotkey.apply_settings(&self.settings)
        {
            self.last_status = err;
        }

        self.model_downloads.refresh_local_state(&self.settings);

        if previous_path != self.settings.local_model_path
            || previous_model != self.settings.local_model
            || previous_transcription_backend != self.settings.transcription_backend
            || previous_parakeet_model != self.settings.parakeet_model
        {
            self.dictation.invalidate_model_cache();
            match self.settings.transcription_backend {
                TranscriptionBackend::Parakeet | TranscriptionBackend::Cohere => {
                    self.dictation.prepare_fluid_model(&self.settings);
                }
                TranscriptionBackend::Whisper => {
                    self.dictation.release_fluid_model();
                    // Warm the newly selected model in the background so the
                    // next dictation doesn't pay the load cost inline (#43).
                    self.dictation.start_model_warmup(&self.settings);
                }
                // Cloud models have nothing to load locally.
                TranscriptionBackend::Cloud => self.dictation.release_fluid_model(),
            }
        }

        Ok(self.last_status.clone())
    }

    fn list_input_devices(&mut self) -> Vec<DeviceDto> {
        self.poll();
        for message in self.dictation.refresh_input_devices(&mut self.settings) {
            self.last_status = message;
        }

        let active = self.dictation.active_input_device_name().to_owned();
        self.dictation
            .available_input_devices()
            .iter()
            .map(|device| DeviceDto {
                name: device.clone(),
                is_selected: *device == self.settings.input_device_name || *device == active,
                uid: None,
            })
            .collect()
    }

    fn reregister_hotkey(&mut self) -> Result<String, String> {
        if let Some(hotkey) = &mut self.hotkey {
            hotkey.force_reapply(&self.settings)?;
        }
        Ok(self.last_status.clone())
    }

    fn suspend_hotkey(&mut self) -> Result<String, String> {
        if let Some(hotkey) = &mut self.hotkey {
            hotkey.suspend();
        }
        Ok(self.last_status.clone())
    }

    fn notify_device_change(&mut self) -> Option<MicSwitchEvent> {
        self.poll();
        let previous_input_device = self.settings.input_device_name.clone();
        let event = self.dictation.handle_device_change(&mut self.settings);
        if let Some(event) = &event {
            self.last_status = event.message.clone();
        }
        if self.settings.input_device_name != previous_input_device {
            let _ = settings_store::save(&self.settings);
        }
        // A failed mic switch ends the recording: restore the voice chat.
        self.sync_voice_chat_mute();
        let lang = i18n::lang(&self.settings);
        event.map(|mut event| {
            event.message = i18n::translate(lang, &event.message);
            event
        })
    }

    fn model_status(&mut self) -> ModelStatusDto {
        self.poll();
        self.model_downloads.refresh_local_state(&self.settings);

        let path = model_manager::resolve_model_path(&self.settings)
            .ok()
            .map(|value| value.display().to_string())
            .unwrap_or_else(|| self.settings.local_model_path.clone());

        let is_downloaded = model_manager::validated_model_path(&self.settings).is_ok();
        let is_corrupt = self.model_downloads.is_corrupt();
        let progress_basis_points = self
            .model_downloads
            .progress_fraction()
            .map(|progress| (progress.clamp(0.0, 1.0) * 10_000.0).round() as u16);

        ModelStatusDto {
            preset_label: self.settings.local_model.display_label().to_owned(),
            backend_model_name: self.settings.local_model.whisper_model().to_owned(),
            path,
            summary: i18n::translate(
                i18n::lang(&self.settings),
                &self.model_downloads.summary(&self.settings),
            ),
            is_downloaded,
            is_downloading: self.model_downloads.is_downloading(),
            is_corrupt,
            progress_basis_points,
            expected_size_bytes: self.settings.local_model.download_size_bytes(),
            tier: self.settings.local_model.tier(PARAKEET_SUPPORTED),
        }
    }

    fn parakeet_status(&mut self) -> ParakeetModelStatusDto {
        self.dictation.parakeet_status(&self.settings)
    }

    fn prepare_parakeet(&mut self) -> String {
        self.dictation.prepare_fluid_model(&self.settings);
        "Parakeet preparation started.".to_owned()
    }

    fn cohere_status(&mut self) -> CohereModelStatusDto {
        self.dictation.cohere_status()
    }

    /// Retries a failed preparation of Cohere Transcribe 2 (#71).
    fn prepare_cohere(&mut self) -> String {
        self.dictation.prepare_fluid_model(&self.settings);
        "Cohere Transcribe 2 preparation started.".to_owned()
    }

    fn delete_cohere(&mut self) -> Result<String, String> {
        if self.settings.transcription_backend == TranscriptionBackend::Cohere {
            return Err(
                "Cohere Transcribe 2 is in use. Select another transcription model first."
                    .to_owned(),
            );
        }
        self.dictation.delete_cohere()?;
        let message = "Cohere Transcribe 2 deleted.".to_owned();
        self.last_status = message.clone();
        Ok(message)
    }

    /// Deletes the removed Parakeet TDT v3 from FluidAudio's cache, on the
    /// user's request (#67 follow-up).
    fn delete_legacy_parakeet_v3(&mut self) -> Result<String, String> {
        parakeet::delete_legacy_v3()?;
        let message = "Parakeet TDT v3 deleted.".to_owned();
        self.last_status = message.clone();
        Ok(message)
    }

    fn start_model_download(&mut self, preset: Option<ModelPreset>) -> Result<String, String> {
        self.poll();
        let target = preset.unwrap_or(self.settings.local_model);
        let message = self.model_downloads.start_download_for(target)?;
        self.last_status = message.clone();
        Ok(message)
    }

    fn delete_model(&mut self, preset: Option<ModelPreset>) -> Result<String, String> {
        self.poll();
        let target = preset.unwrap_or(self.settings.local_model);
        let message = self.model_downloads.delete_preset(target)?;
        self.last_status = message.clone();
        self.dictation.invalidate_model_cache();
        Ok(message)
    }

    fn model_status_list(&mut self) -> Vec<ModelStatusDto> {
        self.poll();
        self.model_downloads.refresh_local_state(&self.settings);

        let active_download = self.model_downloads.active_download_preset();
        let active_progress = self.model_downloads.progress_basis_points();
        let lang = i18n::lang(&self.settings);

        ModelPreset::ALL
            .iter()
            .copied()
            .map(|preset| {
                let path = model_manager::default_model_path(preset)
                    .map(|value| value.display().to_string())
                    .unwrap_or_default();
                let integrity = model_manager::preset_model_integrity(preset);
                let is_downloaded = integrity == model_manager::ModelIntegrity::Valid;
                let is_corrupt = matches!(integrity, model_manager::ModelIntegrity::Corrupt { .. });
                let is_downloading = active_download == Some(preset);
                let progress_basis_points = if is_downloading {
                    active_progress
                } else {
                    None
                };
                let summary = if is_downloading {
                    format!("Download for {} in progress.", preset.display_label())
                } else if is_downloaded {
                    format!("{} ready.", preset.display_label())
                } else if is_corrupt {
                    format!(
                        "{} is damaged or incomplete. Please download it again.",
                        preset.display_label()
                    )
                } else {
                    format!(
                        "{} ({}) not loaded yet.",
                        preset.display_label(),
                        model_manager::human_readable_size(preset.download_size_bytes()),
                    )
                };

                ModelStatusDto {
                    preset_label: preset.label().to_owned(),
                    backend_model_name: preset.whisper_model().to_owned(),
                    path,
                    summary: i18n::translate(lang, &summary),
                    is_downloaded,
                    is_downloading,
                    is_corrupt,
                    progress_basis_points,
                    expected_size_bytes: preset.download_size_bytes(),
                    tier: preset.tier(PARAKEET_SUPPORTED),
                }
            })
            .collect()
    }

    fn llm_status_list(&mut self) -> Vec<LlmModelStatusDto> {
        self.poll();
        self.llm_downloads.refresh_local_state(&self.settings);

        let loaded_preset = local_llm::shared_runtime()
            .try_lock()
            .ok()
            .and_then(|runtime| runtime.loaded_preset());
        let active_download = self.llm_downloads.active_download_preset();
        let active_progress = self.llm_downloads.progress_basis_points();
        let lang = i18n::lang(&self.settings);

        LlmPreset::ALL
            .iter()
            .copied()
            .map(|preset| {
                let path = llm_model_manager::default_llm_model_path(preset)
                    .map(|value| value.display().to_string())
                    .unwrap_or_default();
                let is_downloaded = llm_model_manager::default_llm_model_path(preset)
                    .map(|value| value.exists())
                    .unwrap_or(false);
                let is_downloading = active_download == Some(preset);
                let progress_basis_points = if is_downloading {
                    active_progress
                } else {
                    None
                };
                let summary = if is_downloading {
                    format!("Download for {} in progress.", preset.display_label())
                } else if is_downloaded {
                    format!("{} ready.", preset.display_label())
                } else {
                    format!("{} not loaded yet.", preset.display_label())
                };

                LlmModelStatusDto {
                    preset_label: preset.label().to_owned(),
                    display_label: preset.display_label().to_owned(),
                    path,
                    summary: i18n::translate(lang, &summary),
                    is_downloaded,
                    is_downloading,
                    is_loaded: loaded_preset == Some(preset),
                    progress_basis_points,
                    expected_size_bytes: preset.download_size_bytes(),
                    tier: preset.tier(PARAKEET_SUPPORTED),
                    successor_label: preset
                        .successor()
                        .map(|next| next.display_label().to_owned()),
                }
            })
            .collect()
    }

    fn start_llm_download(&mut self, preset: LlmPreset) -> Result<String, String> {
        self.poll();
        let message = self.llm_downloads.start_download_for(preset)?;
        self.last_status = message.clone();
        Ok(message)
    }

    fn custom_llm_status_list(&mut self) -> Vec<CustomLlmStatusDto> {
        self.poll();

        let loaded_custom_id = local_llm::shared_runtime()
            .try_lock()
            .ok()
            .and_then(|runtime| runtime.loaded_custom_id());
        let active_custom_download = self.llm_downloads.active_download_custom_id();
        let active_progress = self.llm_downloads.progress_basis_points();
        let lang = i18n::lang(&self.settings);

        self.settings
            .custom_llm_models
            .iter()
            .map(|entry| {
                let (path_buf, needs_download, source_label) = match &entry.source {
                    CustomLlmSource::LocalPath { path } => (
                        Some(std::path::PathBuf::from(path)),
                        false,
                        format!("Local file: {path}"),
                    ),
                    CustomLlmSource::DownloadUrl { url, .. } => (
                        llm_model_manager::default_custom_llm_path(&entry.id).ok(),
                        true,
                        format!("Download URL: {url}"),
                    ),
                };
                let path_display = path_buf
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                let is_downloaded = path_buf.as_ref().map(|p| p.exists()).unwrap_or(false);
                let is_downloading = active_custom_download.as_deref() == Some(entry.id.as_str());
                let progress_basis_points = if is_downloading {
                    active_progress
                } else {
                    None
                };

                CustomLlmStatusDto {
                    id: entry.id.clone(),
                    name: entry.name.clone(),
                    source_label: i18n::translate(lang, &source_label),
                    path: path_display,
                    is_downloaded,
                    is_downloading,
                    is_loaded: loaded_custom_id.as_deref() == Some(entry.id.as_str()),
                    needs_download,
                    progress_basis_points,
                }
            })
            .collect()
    }

    fn start_custom_llm_download(&mut self, id: &str) -> Result<String, String> {
        self.poll();
        let entry = self
            .settings
            .custom_llm_models
            .iter()
            .find(|entry| entry.id == id)
            .ok_or_else(|| format!("Custom language model '{id}' not found."))?
            .clone();
        let url = match &entry.source {
            CustomLlmSource::DownloadUrl { url, .. } => url.clone(),
            CustomLlmSource::LocalPath { .. } => {
                return Err(format!(
                    "'{}' is a locally selected model — no download needed.",
                    entry.name
                ));
            }
        };
        let message = self
            .llm_downloads
            .start_custom_download(&entry.id, &entry.name, &url)?;
        self.last_status = message.clone();
        Ok(message)
    }

    fn delete_custom_llm_download(&mut self, id: &str) -> Result<String, String> {
        self.poll();
        let Some(entry) = self
            .settings
            .custom_llm_models
            .iter()
            .find(|entry| entry.id == id)
            .cloned()
        else {
            return Err(format!("Custom language model '{id}' not found."));
        };
        match &entry.source {
            CustomLlmSource::DownloadUrl { .. } => {
                let message = self
                    .llm_downloads
                    .delete_custom_file(&entry.id, &entry.name)?;
                self.last_status = message.clone();
                Ok(message)
            }
            CustomLlmSource::LocalPath { .. } => Ok(format!(
                "'{}' is an external file and will not be deleted.",
                entry.name
            )),
        }
    }

    fn delete_llm_model(&mut self, preset: LlmPreset) -> Result<String, String> {
        self.poll();
        let message = self.llm_downloads.delete_preset(preset)?;
        self.last_status = message.clone();
        Ok(message)
    }

    fn list_remote_models(
        &mut self,
        backend: RemoteModelBackend,
    ) -> Result<Vec<RemoteModelDto>, String> {
        self.poll();
        let provider = match backend {
            RemoteModelBackend::Ollama => &self.settings.ollama,
            RemoteModelBackend::LmStudio => &self.settings.lm_studio,
        };
        remote_models::list_remote_models(backend, provider)
    }

    fn run_permission_diagnostics(&mut self) -> DiagnosticsDto {
        self.poll();
        let mut diagnostics = permission_diagnostics::collect(
            &self.settings,
            &self.dictation,
            self.hotkey.as_ref(),
            self.autostart.summary(),
        );
        let lang = i18n::lang(&self.settings);
        diagnostics.summary = i18n::translate(lang, &diagnostics.summary);
        for item in &mut diagnostics.items {
            item.title = i18n::translate(lang, &item.title);
            item.problem = i18n::translate(lang, &item.problem);
            item.recommendation = i18n::translate(lang, &item.recommendation);
        }
        diagnostics
    }

    fn start_dictation(&mut self) -> Result<String, String> {
        self.poll();
        self.reset_cancellation();
        // Menu / `ow_start_dictation`: mute before the recording starts (#106).
        if !self.dictation.is_recording() {
            self.engage_voice_chat_mute();
        }
        let result = self.dictation.start_recording(&self.settings);
        // A start that failed after the mute restores immediately.
        self.sync_voice_chat_mute();
        let message = result?;
        self.last_status = message.clone();
        Ok(message)
    }

    fn stop_dictation(&mut self) -> Result<String, String> {
        self.poll();
        let result = self.dictation.stop_recording_and_transcribe(
            &self.settings,
            "menu bar action",
            dictation::RecordingCue::Stop,
        );
        // Restore at the end of the recording, not after transcription.
        self.sync_voice_chat_mute();
        self.apply_dictation_outcomes(result?);
        Ok(self.last_status.clone())
    }

    fn list_voice_chat_devices(&mut self) -> Vec<VoiceChatDeviceDto> {
        self.poll();
        voice_chat_mute::list_devices()
    }

    fn set_voice_chat_test_mute(&mut self, uid: &str, muted: bool) -> Result<String, String> {
        self.poll();
        let lang = i18n::lang(&self.settings);
        voice_chat_mute::set_test_mute(uid, muted)
            .map(|message| i18n::translate(lang, &message))
            .map_err(|err| i18n::translate(lang, &err))
    }

    fn recording_levels(&mut self) -> RecordingLevelsDto {
        self.dictation.current_levels()
    }

    /// Live-transcript snapshot for the overlay's dedicated poll (#41).
    /// Deliberately does NOT call `self.poll()` — this endpoint is hit several
    /// times a second and must stay a cheap read; the 350 ms status poll pumps
    /// the state machine.
    fn streaming_transcript(&mut self) -> StreamingTranscriptDto {
        self.dictation.streaming_transcript()
    }

    fn runtime_status(&mut self) -> RuntimeStatusDto {
        self.poll();

        let blocked_ttl = std::time::Duration::from_secs(6);
        let now = std::time::Instant::now();

        let mut is_blocked = self.dictation.is_blocked(now, blocked_ttl);
        if is_blocked && model_manager::validated_model_path(&self.settings).is_ok() {
            self.dictation.clear_blocked();
            is_blocked = false;
        }

        let (blocked_label, blocked_is_downloading, blocked_progress) = if is_blocked {
            let preset = self.settings.local_model;
            let is_downloading = self.model_downloads.is_downloading_preset(preset);
            let progress = if is_downloading {
                self.model_downloads.progress_basis_points()
            } else {
                None
            };
            (preset.display_label().to_owned(), is_downloading, progress)
        } else {
            (String::new(), false, None)
        };

        let is_transcribing = self.dictation.is_transcribing();
        let is_post_processing = self.post_processing_rx.is_some();
        let lang = i18n::lang(&self.settings);
        let (voice_chat_mute_notice_count, voice_chat_mute_notice) = voice_chat_mute::notice();
        RuntimeStatusDto {
            last_dictation_error: i18n::translate(lang, &self.last_dictation_error),
            dictation_error_count: self.dictation_error_count,
            dictation_success_count: self.dictation_success_count,
            clipboard_notice_count: self.clipboard_notice_count,
            last_clipboard_notice: i18n::translate(lang, &self.last_clipboard_notice),
            is_recording: self.dictation.is_recording(),
            is_transcribing,
            is_post_processing,
            is_cancelling: self.cancelled.load(Ordering::Relaxed)
                && (is_transcribing || is_post_processing),
            last_status: i18n::translate(lang, &self.last_status),
            last_transcript: self.last_transcript.clone(),
            dictation_trigger_count: self.dictation_trigger_count,
            hotkey_registered: self
                .hotkey
                .as_ref()
                .is_some_and(HotKeyController::is_registered),
            hotkey_text: self
                .hotkey
                .as_ref()
                .and_then(HotKeyController::registered_text)
                .unwrap_or_else(|| self.settings.hotkey.clone()),
            startup_summary: i18n::translate(lang, self.autostart.summary()),
            provider_summary: i18n::translate(lang, &self.settings.active_provider_summary()),
            active_mode_name: self.settings.active_mode_name().to_owned(),
            onboarding_completed: self.settings.onboarding_completed,
            dictation_blocked_by_missing_model: is_blocked,
            blocked_model_label: blocked_label,
            blocked_model_is_downloading: blocked_is_downloading,
            blocked_model_progress_basis_points: blocked_progress,
            active_input_device_name: self.dictation.active_input_device_name().to_owned(),
            last_mic_switch_message: i18n::translate(
                lang,
                self.dictation.last_mic_switch_message(),
            ),
            mic_switch_event_count: self.dictation.mic_switch_event_count(),
            history_revision: self.history_revision,
            dictation_model_warming: self.dictation.is_model_warming(),
            silent_recording_count: self.silent_recording_count,
            silent_recording_device: self.silent_recording_device.clone(),
            voice_chat_mute_notice_count,
            last_voice_chat_mute_notice: i18n::translate(lang, &voice_chat_mute_notice),
        }
    }

    fn load_history(&mut self) -> Vec<HistoryEntry> {
        self.history.clone()
    }

    fn delete_history_entry(&mut self, id: &str) -> Result<String, String> {
        if history_store::delete(&mut self.history, id) {
            self.history_revision = self.history_revision.wrapping_add(1);
            history_store::save(&self.history)
                .map_err(|err| format!("History could not be saved: {err}"))?;
            Ok(format!("History entry {id} deleted."))
        } else {
            Err(format!("History entry {id} not found."))
        }
    }

    fn clear_history(&mut self) -> Result<String, String> {
        history_store::clear(&mut self.history);
        self.history_revision = self.history_revision.wrapping_add(1);
        history_store::save(&self.history)
            .map_err(|err| format!("History could not be saved: {err}"))?;
        Ok("History cleared.".to_owned())
    }
}

fn current_unix_seconds() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

mod hotkey {
    use super::*;
    use std::sync::mpsc::{Receiver, channel};
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;

    pub enum HotKeyAction {
        Pressed,
        Released,
    }

    pub struct HotKeyController {
        manager: GlobalHotKeyManager,
        registered_hotkey: Option<HotKey>,
        registered_text: Option<String>,
    }

    /// Id of the registered dictation hotkey for the event handler; `None`
    /// while no hotkey is registered (e.g. suspended for capture).
    static REGISTERED_ID: Mutex<Option<u32>> = Mutex::new(None);

    /// Hotkey events forwarded by the handler, drained by `poll_actions`.
    static EVENTS: OnceLock<Mutex<Receiver<GlobalHotKeyEvent>>> = OnceLock::new();

    /// Routes hotkey events through our own handler instead of the crate's
    /// channel. The handler runs the moment macOS delivers the key press
    /// and mutes the voice chat right there (#106) — without waiting for the
    /// app's next status poll (up to ~350 ms later), which is when the
    /// press is turned into a recording. Event semantics for `poll_actions`
    /// stay exactly as before: every event is forwarded unchanged.
    fn install_event_handler() {
        EVENTS.get_or_init(|| {
            let (tx, rx) = channel::<GlobalHotKeyEvent>();
            GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
                if event.state == HotKeyState::Pressed && is_registered_id(event.id) {
                    crate::voice_chat_mute::engage_from_hotkey(Instant::now());
                }
                let _ = tx.send(event);
            }));
            Mutex::new(rx)
        });
    }

    fn is_registered_id(id: u32) -> bool {
        REGISTERED_ID
            .lock()
            .map(|registered| *registered == Some(id))
            .unwrap_or(false)
    }

    fn set_registered_id(id: Option<u32>) {
        if let Ok(mut registered) = REGISTERED_ID.lock() {
            *registered = id;
        }
    }

    impl HotKeyController {
        pub fn new() -> Result<Self, String> {
            install_event_handler();
            let manager = GlobalHotKeyManager::new().map_err(|err| err.to_string())?;
            Ok(Self {
                manager,
                registered_hotkey: None,
                registered_text: None,
            })
        }

        pub fn apply_settings(&mut self, settings: &AppSettings) -> Result<(), String> {
            self.apply_dictation_hotkey(settings)
        }

        fn apply_dictation_hotkey(&mut self, settings: &AppSettings) -> Result<(), String> {
            if self.registered_text.as_deref() == Some(settings.hotkey.as_str()) {
                return Ok(());
            }

            if let Some(old) = self.registered_hotkey.take() {
                set_registered_id(None);
                self.manager
                    .unregister(old)
                    .map_err(|err| format!("Previous hotkey could not be unregistered: {err}"))?;
            }

            let parsed: HotKey = settings
                .hotkey
                .parse()
                .map_err(|err| format!("Hotkey '{}' is invalid: {err}", settings.hotkey))?;

            self.manager.register(parsed).map_err(|err| {
                format!(
                    "Hotkey '{}' could not be registered: {err}",
                    settings.hotkey
                )
            })?;

            set_registered_id(Some(parsed.id()));
            self.registered_hotkey = Some(parsed);
            self.registered_text = Some(settings.hotkey.clone());
            Ok(())
        }

        /// Re-registers the hotkey unconditionally — used when the keyboard
        /// hardware changes and the OS may have lost the prior registration.
        pub fn force_reapply(&mut self, settings: &AppSettings) -> Result<(), String> {
            self.registered_text = None;
            self.apply_settings(settings)
        }

        /// Temporarily unregisters all global shortcuts — used while the
        /// settings UI captures a new combo. Without this the current hotkey
        /// stays armed system-wide: pressing it starts dictation instead of
        /// reaching the capture field. `apply_settings`/`force_reapply`
        /// restores the registrations.
        pub fn suspend(&mut self) {
            set_registered_id(None);
            if let Some(old) = self.registered_hotkey.take() {
                let _ = self.manager.unregister(old);
            }
            self.registered_text = None;
        }

        pub fn poll_actions(&mut self) -> Vec<HotKeyAction> {
            let mut actions = Vec::new();

            let Some(events) = EVENTS.get() else {
                return actions;
            };
            let Ok(receiver) = events.lock() else {
                return actions;
            };
            while let Ok(event) = receiver.try_recv() {
                if self
                    .registered_hotkey
                    .as_ref()
                    .is_some_and(|registered| registered.id() == event.id)
                {
                    match event.state {
                        HotKeyState::Pressed => actions.push(HotKeyAction::Pressed),
                        HotKeyState::Released => actions.push(HotKeyAction::Released),
                    }
                }
            }

            actions
        }

        pub fn is_registered(&self) -> bool {
            self.registered_hotkey.is_some()
        }

        pub fn registered_text(&self) -> Option<String> {
            self.registered_text.clone()
        }
    }
}

use hotkey::{HotKeyAction, HotKeyController};

#[derive(Serialize)]
struct BridgeResponse<T> {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Deserialize)]
struct ModelPresetRequest {
    preset: Option<ModelPreset>,
}

#[derive(Deserialize)]
struct LlmPresetRequest {
    preset: LlmPreset,
}

#[derive(Deserialize)]
struct HotkeyValidationRequest {
    hotkey: String,
}

#[derive(Deserialize)]
struct RemoteBackendRequest {
    backend: RemoteModelBackend,
}

#[derive(Deserialize)]
struct CustomLlmIdRequest {
    id: String,
}

fn with_runtime<T>(f: impl FnOnce(&mut BridgeRuntime) -> Result<T, String>) -> Result<T, String> {
    RUNTIME.with(|runtime| {
        let mut runtime = runtime.borrow_mut();
        let result = f(&mut runtime);
        let lang = i18n::lang(&runtime.settings);
        result.map_err(|err| i18n::translate(lang, &err))
    })
}

fn with_runtime_value<T>(f: impl FnOnce(&mut BridgeRuntime) -> T) -> T {
    RUNTIME.with(|runtime| {
        let mut runtime = runtime.borrow_mut();
        f(&mut runtime)
    })
}

fn response_ok<T: Serialize>(value: T) -> *mut c_char {
    response_from_result::<T>(Ok(value))
}

fn response_from_result<T: Serialize>(result: Result<T, String>) -> *mut c_char {
    let payload = match result {
        Ok(value) => BridgeResponse {
            ok: true,
            value: Some(value),
            error: None,
        },
        Err(error) => BridgeResponse::<T> {
            ok: false,
            value: None,
            error: Some(error),
        },
    };

    let json = serde_json::to_string(&payload).unwrap_or_else(|err| {
        format!(
            "{{\"ok\":false,\"error\":\"Bridge-Serialisierung fehlgeschlagen: {}\"}}",
            err
        )
    });
    CString::new(json)
        .expect("bridge json must not contain interior nul bytes")
        .into_raw()
}

fn parse_json_arg<T: DeserializeOwned>(raw: *const c_char, label: &str) -> Result<T, String> {
    if raw.is_null() {
        return Err(format!("{label} fehlt."));
    }

    let text = unsafe { CStr::from_ptr(raw) }
        .to_str()
        .map_err(|err| format!("{label} ist kein gueltiges UTF-8: {err}"))?;
    serde_json::from_str(text).map_err(|err| format!("{label} ist ungueltig: {err}"))
}

fn parse_optional_preset(raw: *const c_char) -> Result<Option<ModelPreset>, String> {
    if raw.is_null() {
        return Ok(None);
    }

    let request: ModelPresetRequest = parse_json_arg(raw, "ModelPresetRequest")?;
    Ok(request.preset)
}

fn validate_hotkey_text(raw_hotkey: &str) -> Result<String, String> {
    let hotkey = raw_hotkey.trim();
    if hotkey.is_empty() {
        return Err("Hotkey must not be empty.".to_owned());
    }

    let _: HotKey = hotkey.parse().map_err(|err| {
        let normalized = hotkey.to_ascii_lowercase();
        let tokens: Vec<_> = normalized.split('+').map(str::trim).collect();
        let modifier_only = !tokens.is_empty()
            && tokens.iter().all(|token| {
                matches!(
                    *token,
                    "shift"
                        | "ctrl"
                        | "control"
                        | "cmd"
                        | "command"
                        | "super"
                        | "option"
                        | "alt"
                        | "cmdorctrl"
                        | "commandorcontrol"
                        | "commandorctrl"
                        | "cmdorcontrol"
                )
            });

        if modifier_only {
            "Hotkey needs a real key like Space, R, or F8 in addition to modifier keys.".to_owned()
        } else {
            format!("Hotkey '{hotkey}' is invalid: {err}")
        }
    })?;

    Ok(hotkey.to_owned())
}

/// One compact, non-sensitive settings line for startup and diagnostics logs.
fn log_settings_summary(settings: &AppSettings) {
    let override_path = settings.local_model_path.trim();
    log::info!(
        target: "bridge",
        "settings: preset '{}', model path override: {}, input device '{}', ui language {:?}, vad: {}, post-processing: {} ('{}')",
        settings.local_model.display_label(),
        if override_path.is_empty() {
            "none".to_owned()
        } else {
            format!("'{override_path}'")
        },
        if settings.input_device_name.trim().is_empty() {
            "system default"
        } else {
            &settings.input_device_name
        },
        settings.ui_language,
        settings.vad_enabled,
        settings.post_processing_enabled,
        settings.active_provider_summary()
    );
    log::info!(
        target: "bridge",
        "whisper decoding: threads {}, single_segment {}, language '{}'",
        if settings.whisper_thread_count == 0 {
            "auto".to_owned()
        } else {
            settings.whisper_thread_count.to_string()
        },
        settings.whisper_single_segment,
        settings.transcription_language
    );
}

#[derive(Deserialize)]
struct LogMessageRequest {
    level: String,
    message: String,
}

#[derive(Deserialize)]
struct PluginLogRequest {
    plugin_id: String,
    level: String,
    message: String,
}

#[derive(Deserialize)]
struct ApiKeySetRequest {
    backend: torrowhisper_core::LlmBackendKind,
    key: String,
}

#[derive(Deserialize)]
struct ApiKeyBackendRequest {
    backend: torrowhisper_core::LlmBackendKind,
}

#[derive(Deserialize)]
struct VoiceChatTestMuteRequest {
    uid: String,
    muted: bool,
}

#[derive(Serialize)]
struct SessionStartResponse {
    previous_ended_abnormally: bool,
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_get_log_path() -> *mut c_char {
    logging::init();
    response_ok(logging::log_path().display().to_string())
}

/// Lets the Swift host app write into the shared log file. Levels: "error",
/// "warn", "debug"; anything else logs at info.
#[unsafe(no_mangle)]
pub extern "C" fn ow_log_message(request_json: *const c_char) -> *mut c_char {
    logging::init();
    let result =
        parse_json_arg::<LogMessageRequest>(request_json, "LogMessageRequest").map(|request| {
            let level = match request.level.as_str() {
                "error" => log::Level::Error,
                "warn" => log::Level::Warn,
                "debug" => log::Level::Debug,
                _ => log::Level::Info,
            };
            log::log!(target: "app", level, "{}", request.message);
            "ok".to_owned()
        });
    response_from_result(result)
}

/// Central plugin logging from the Swift host (#15): routes a plugin's log line
/// through the shared `plugin_log` facade so Swift-side plugin code lands in the
/// same `plugin:<id>` log as the Rust side. Levels: "error", "warn", "debug";
/// anything else logs at info.
#[unsafe(no_mangle)]
pub extern "C" fn ow_plugin_log(request_json: *const c_char) -> *mut c_char {
    logging::init();
    let result =
        parse_json_arg::<PluginLogRequest>(request_json, "PluginLogRequest").map(|request| {
            match request.level.as_str() {
                "error" => plugin_log::error(&request.plugin_id, &request.message),
                "warn" => plugin_log::warn(&request.plugin_id, &request.message),
                "debug" => plugin_log::debug(&request.plugin_id, &request.message),
                _ => plugin_log::info(&request.plugin_id, &request.message),
            }
            "ok".to_owned()
        });
    response_from_result(result)
}

/// Records the start of an app session. Detects and logs a previous session
/// that ended without a clean shutdown (crash, abort, kill); the returned
/// flag mirrors that so the host app can surface it if desired.
#[unsafe(no_mangle)]
pub extern "C" fn ow_session_started() -> *mut c_char {
    logging::init();
    let previous_ended_abnormally = session_marker::session_started();
    // A voice chat muted by a session that died mid-dictation is restored
    // before anything else can mute again (#106).
    voice_chat_mute::recover_from_crash();
    // Start the once-per-minute diagnostics heartbeat now that a session is
    // live (#39, Part B). Idempotent, so repeated calls spawn no extra thread.
    diagnostics::start_heartbeat();
    // Preload the active whisper model in the background so the first dictation
    // of the session is already warm (#43).
    with_runtime_value(BridgeRuntime::warm_up_active_model);
    response_ok(SessionStartResponse {
        previous_ended_abnormally,
    })
}

/// Records a clean shutdown. The host app calls this from
/// `applicationWillTerminate` so the next launch does not report an
/// abnormal end.
/// Input devices for the voice-chat mute setup (#106), with mute capability
/// and whether TorroWhisper records from them.
#[unsafe(no_mangle)]
pub extern "C" fn ow_list_voice_chat_devices() -> *mut c_char {
    response_ok(with_runtime_value(BridgeRuntime::list_voice_chat_devices))
}

/// Starts (`muted: true`) or ends (`muted: false`) the setup sheet's test
/// mute of one device (#106).
#[unsafe(no_mangle)]
pub extern "C" fn ow_set_voice_chat_test_mute(request_json: *const c_char) -> *mut c_char {
    let result =
        parse_json_arg::<VoiceChatTestMuteRequest>(request_json, "VoiceChatTestMuteRequest")
            .and_then(|request| {
                with_runtime(|runtime| {
                    runtime.set_voice_chat_test_mute(&request.uid, request.muted)
                })
            });
    response_from_result(result)
}

/// Restores a voice chat muted by TorroWhisper right away — called by the
/// host app on quit and before system sleep (#106).
#[unsafe(no_mangle)]
pub extern "C" fn ow_release_voice_chat_mute() -> *mut c_char {
    logging::init();
    response_ok(voice_chat_mute::release_all())
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_session_ended_cleanly() -> *mut c_char {
    logging::init();
    session_marker::session_ended_cleanly();
    response_ok("ok".to_owned())
}

/// Writes a diagnostics snapshot (settings, hotkey, model inventories) into
/// the shared log file. Returns a localized confirmation message.
#[unsafe(no_mangle)]
pub extern "C" fn ow_write_diagnostics_log() -> *mut c_char {
    response_ok(with_runtime_value(
        BridgeRuntime::write_diagnostics_snapshot,
    ))
}

/// Stores a cloud-provider API key in the macOS Keychain. The secret crosses
/// the FFI boundary only on this explicit set; it is never read back out.
#[unsafe(no_mangle)]
pub extern "C" fn ow_set_llm_api_key(request_json: *const c_char) -> *mut c_char {
    let result =
        parse_json_arg::<ApiKeySetRequest>(request_json, "ApiKeySetRequest").and_then(|req| {
            llm::keychain::set_api_key(req.backend, &req.key).map(|()| "ok".to_owned())
        });
    response_from_result(result)
}

/// Removes a cloud-provider API key from the Keychain.
#[unsafe(no_mangle)]
pub extern "C" fn ow_delete_llm_api_key(request_json: *const c_char) -> *mut c_char {
    let result = parse_json_arg::<ApiKeyBackendRequest>(request_json, "ApiKeyBackendRequest")
        .and_then(|req| llm::keychain::delete_api_key(req.backend).map(|()| "ok".to_owned()));
    response_from_result(result)
}

/// Reports which cloud backends currently have a key stored — booleans only,
/// never the secrets themselves.
#[unsafe(no_mangle)]
pub extern "C" fn ow_get_llm_api_key_status() -> *mut c_char {
    use torrowhisper_core::{ApiKeyStatusDto, LlmBackendKind};
    let statuses: Vec<ApiKeyStatusDto> = [
        LlmBackendKind::OpenAi,
        LlmBackendKind::Mistral,
        LlmBackendKind::DeepSeek,
        LlmBackendKind::Grok,
        LlmBackendKind::Anthropic,
        LlmBackendKind::Gemini,
    ]
    .into_iter()
    .map(|backend| ApiKeyStatusDto {
        backend,
        has_key: llm::keychain::has_api_key(backend),
    })
    .collect();
    response_ok(statuses)
}

/// Lists the curated cloud transcription models with whether their provider's
/// key is stored. Booleans only, the key never leaves the Keychain here.
#[unsafe(no_mangle)]
pub extern "C" fn ow_cloud_transcription_models() -> *mut c_char {
    use torrowhisper_core::{CLOUD_TRANSCRIPTION_CATALOG, CloudTranscriptionModelDto};
    let models: Vec<CloudTranscriptionModelDto> = CLOUD_TRANSCRIPTION_CATALOG
        .iter()
        .map(|(provider, model_name, label)| CloudTranscriptionModelDto {
            provider: *provider,
            model_name: (*model_name).to_owned(),
            label: (*label).to_owned(),
            has_key: llm::keychain::has_api_key(provider.llm_backend()),
        })
        .collect();
    response_ok(models)
}

/// Returns the unified local + cloud model registry. Remote Ollama / LM Studio
/// models are fetched separately via `ow_list_remote_models` and merged in the UI.
#[unsafe(no_mangle)]
pub extern "C" fn ow_get_llm_registry() -> *mut c_char {
    response_ok(with_runtime_value(|runtime| runtime.llm_registry()))
}

/// Lists the available post-processing pipeline stages (built-in plus, later,
/// plugin-contributed) for the per-mode pipeline editor.
#[unsafe(no_mangle)]
pub extern "C" fn ow_list_pipeline_stages() -> *mut c_char {
    response_ok(pipeline::StageRegistry::with_builtins().catalog())
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_load_settings() -> *mut c_char {
    response_ok(with_runtime_value(BridgeRuntime::load_settings))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_save_settings(settings_json: *const c_char) -> *mut c_char {
    let settings = match parse_json_arg::<AppSettings>(settings_json, "AppSettings") {
        Ok(settings) => settings,
        Err(err) => return response_from_result::<String>(Err(err)),
    };

    response_from_result(with_runtime(|runtime| runtime.save_settings(settings)))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_list_input_devices() -> *mut c_char {
    response_ok(with_runtime_value(BridgeRuntime::list_input_devices))
}

#[derive(Serialize)]
struct MicSwitchEventDto {
    from: String,
    to: String,
    was_recording: bool,
    message: String,
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_notify_device_change() -> *mut c_char {
    let event = with_runtime_value(BridgeRuntime::notify_device_change);
    response_ok(event.map(|event| MicSwitchEventDto {
        from: event.from,
        to: event.to,
        was_recording: event.was_recording,
        message: event.message,
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_get_model_status() -> *mut c_char {
    response_ok(with_runtime_value(BridgeRuntime::model_status))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_get_model_status_list() -> *mut c_char {
    response_ok(with_runtime_value(BridgeRuntime::model_status_list))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_get_parakeet_status() -> *mut c_char {
    response_ok(with_runtime_value(BridgeRuntime::parakeet_status))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_prepare_parakeet() -> *mut c_char {
    response_ok(with_runtime_value(BridgeRuntime::prepare_parakeet))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_delete_legacy_parakeet_v3() -> *mut c_char {
    response_from_result(with_runtime(BridgeRuntime::delete_legacy_parakeet_v3))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_get_cohere_status() -> *mut c_char {
    response_ok(with_runtime_value(BridgeRuntime::cohere_status))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_prepare_cohere() -> *mut c_char {
    response_ok(with_runtime_value(BridgeRuntime::prepare_cohere))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_delete_cohere() -> *mut c_char {
    response_from_result(with_runtime(BridgeRuntime::delete_cohere))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_start_model_download(request_json: *const c_char) -> *mut c_char {
    let preset = match parse_optional_preset(request_json) {
        Ok(value) => value,
        Err(err) => return response_from_result::<String>(Err(err)),
    };

    response_from_result(with_runtime(|runtime| runtime.start_model_download(preset)))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_delete_model(request_json: *const c_char) -> *mut c_char {
    let preset = match parse_optional_preset(request_json) {
        Ok(value) => value,
        Err(err) => return response_from_result::<String>(Err(err)),
    };

    response_from_result(with_runtime(|runtime| runtime.delete_model(preset)))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_get_llm_status_list() -> *mut c_char {
    response_ok(with_runtime_value(BridgeRuntime::llm_status_list))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_start_llm_download(request_json: *const c_char) -> *mut c_char {
    let preset = match parse_json_arg::<LlmPresetRequest>(request_json, "LlmPresetRequest") {
        Ok(request) => request.preset,
        Err(err) => return response_from_result::<String>(Err(err)),
    };

    response_from_result(with_runtime(|runtime| runtime.start_llm_download(preset)))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_delete_llm_model(request_json: *const c_char) -> *mut c_char {
    let preset = match parse_json_arg::<LlmPresetRequest>(request_json, "LlmPresetRequest") {
        Ok(request) => request.preset,
        Err(err) => return response_from_result::<String>(Err(err)),
    };

    response_from_result(with_runtime(|runtime| runtime.delete_llm_model(preset)))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_get_custom_llm_status_list() -> *mut c_char {
    response_ok(with_runtime_value(BridgeRuntime::custom_llm_status_list))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_start_custom_llm_download(request_json: *const c_char) -> *mut c_char {
    let id = match parse_json_arg::<CustomLlmIdRequest>(request_json, "CustomLlmIdRequest") {
        Ok(request) => request.id,
        Err(err) => return response_from_result::<String>(Err(err)),
    };

    response_from_result(with_runtime(|runtime| {
        runtime.start_custom_llm_download(&id)
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_delete_custom_llm_model(request_json: *const c_char) -> *mut c_char {
    let id = match parse_json_arg::<CustomLlmIdRequest>(request_json, "CustomLlmIdRequest") {
        Ok(request) => request.id,
        Err(err) => return response_from_result::<String>(Err(err)),
    };

    response_from_result(with_runtime(|runtime| {
        runtime.delete_custom_llm_download(&id)
    }))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_list_remote_models(request_json: *const c_char) -> *mut c_char {
    let backend = match parse_json_arg::<RemoteBackendRequest>(request_json, "RemoteBackendRequest")
    {
        Ok(request) => request.backend,
        Err(err) => return response_from_result::<Vec<RemoteModelDto>>(Err(err)),
    };

    response_from_result(with_runtime(|runtime| runtime.list_remote_models(backend)))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_run_permission_diagnostics() -> *mut c_char {
    response_ok(with_runtime_value(
        BridgeRuntime::run_permission_diagnostics,
    ))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_start_dictation() -> *mut c_char {
    response_from_result(with_runtime(BridgeRuntime::start_dictation))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_stop_dictation() -> *mut c_char {
    response_from_result(with_runtime(BridgeRuntime::stop_dictation))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_cancel_dictation() -> *mut c_char {
    response_from_result(with_runtime(BridgeRuntime::cancel_dictation))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_get_runtime_status() -> *mut c_char {
    response_ok(with_runtime_value(BridgeRuntime::runtime_status))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_get_recording_levels() -> *mut c_char {
    let started = std::time::Instant::now();
    let diagnostics = with_runtime_value(|runtime| runtime.dictation.recording_diagnostics());
    let response = response_ok(with_runtime_value(BridgeRuntime::recording_levels));
    if let Some(diagnostics) = diagnostics {
        diagnostics.bridge.record(started.elapsed());
    }
    response
}

/// Live transcription while recording (#41): committed/pending text plus a
/// monotonic revision. Polled by the overlay independently of the status poll.
#[unsafe(no_mangle)]
pub extern "C" fn ow_get_streaming_transcript() -> *mut c_char {
    response_ok(with_runtime_value(BridgeRuntime::streaming_transcript))
}

/// Latency breakdown of the most recently completed dictation (#43). Returns a
/// `StageTimingDto`; `revision == 0` means no dictation has been measured yet.
#[unsafe(no_mangle)]
pub extern "C" fn ow_get_last_timing() -> *mut c_char {
    response_ok(with_runtime_value(BridgeRuntime::last_timing))
}

/// Runs the whisper model & thread benchmark over the embedded reference clip
/// (#43) and returns a `BenchmarkReportDto`. Deliberately bypasses the shared
/// `thread_local` runtime — it loads settings from disk and its own contexts —
/// so the caller can run it on a background thread without freezing the UI or
/// spinning up a second runtime with conflicting side effects.
#[unsafe(no_mangle)]
pub extern "C" fn ow_run_whisper_benchmark(request_json: *const c_char) -> *mut c_char {
    // An absent/empty/invalid payload just means "default sweep".
    let request = parse_json_arg::<torrowhisper_core::BenchmarkRequestDto>(
        request_json,
        "BenchmarkRequestDto",
    )
    .unwrap_or_default();
    let mut settings = settings_store::load().unwrap_or_default();
    settings.normalize();
    response_from_result(benchmark::run_benchmark(&settings, &request))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_validate_hotkey(request_json: *const c_char) -> *mut c_char {
    let request =
        match parse_json_arg::<HotkeyValidationRequest>(request_json, "HotkeyValidationRequest") {
            Ok(request) => request,
            Err(err) => return response_from_result::<String>(Err(err)),
        };

    response_from_result(validate_hotkey_text(&request.hotkey))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_reregister_hotkey() -> *mut c_char {
    response_from_result(with_runtime(BridgeRuntime::reregister_hotkey))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_suspend_hotkey() -> *mut c_char {
    response_from_result(with_runtime(BridgeRuntime::suspend_hotkey))
}

#[derive(Deserialize)]
struct HistoryIdRequest {
    id: String,
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_load_history() -> *mut c_char {
    response_ok(with_runtime_value(BridgeRuntime::load_history))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_delete_history_entry(request_json: *const c_char) -> *mut c_char {
    let id = match parse_json_arg::<HistoryIdRequest>(request_json, "HistoryIdRequest") {
        Ok(request) => request.id,
        Err(err) => return response_from_result::<String>(Err(err)),
    };

    response_from_result(with_runtime(|runtime| runtime.delete_history_entry(&id)))
}

#[unsafe(no_mangle)]
pub extern "C" fn ow_clear_history() -> *mut c_char {
    response_from_result(with_runtime(BridgeRuntime::clear_history))
}

/// Frees a C string returned by any `ow_*` function.
///
/// # Safety
///
/// `raw` must either be null or a pointer previously returned by an `ow_*`
/// function in this crate (i.e. produced via `CString::into_raw`). The pointer
/// must not have been freed before and must not be used after this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ow_string_free(raw: *mut c_char) {
    if raw.is_null() {
        return;
    }

    let _ = unsafe { CString::from_raw(raw) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use torrowhisper_core::DiagnosticStatus;

    #[test]
    fn bridge_response_serializes_success_shape() {
        let payload = BridgeResponse {
            ok: true,
            value: Some("ok"),
            error: None,
        };

        let json = serde_json::to_string(&payload).unwrap();
        assert!(json.contains("\"ok\":true"));
        assert!(json.contains("\"value\":\"ok\""));
    }

    #[test]
    fn model_preset_request_parses() {
        let parsed: ModelPresetRequest = serde_json::from_str("{\"preset\":\"quality\"}").unwrap();
        assert_eq!(parsed.preset, Some(ModelPreset::Quality));
    }

    #[test]
    fn diagnostics_status_is_stable_for_swift() {
        assert_eq!(DiagnosticStatus::Warning.label(), "Warning");
    }

    #[test]
    fn validate_hotkey_rejects_modifier_only_combo() {
        let error = validate_hotkey_text("Ctrl+Shift").unwrap_err();
        assert!(error.contains("real key") || error.contains("echte Taste"));
    }

    #[test]
    fn validate_hotkey_accepts_trimmed_combo() {
        let validated = validate_hotkey_text("  Cmd+Shift+Space  ").unwrap();
        assert_eq!(validated, "Cmd+Shift+Space");
    }

    #[test]
    fn validate_hotkey_accepts_single_key() {
        let validated = validate_hotkey_text("F8").unwrap();
        assert_eq!(validated, "F8");
    }
}
