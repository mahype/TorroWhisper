//! Runtime for the speech models that run through FluidAudio/Core ML on Apple
//! Silicon: the Parakeet models ([`crate::parakeet`]) and Cohere Transcribe 2
//! ([`crate::cohere`]).
//!
//! At most one of them is kept in memory. Switching never interrupts
//! dictation: the new model is prepared in a second FluidAudio instance while
//! the active one keeps transcribing, takes over once it is ready, and the
//! previous one is released then. That also holds across the two families,
//! which is why they share this runtime.

use std::sync::{Arc, Mutex};

use torrowhisper_core::ParakeetModel;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
type Engine = fluidaudio_rs::FluidAudio;
/// Never constructed: elsewhere nothing can be loaded.
#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
enum Engine {}

/// Whether this build can run FluidAudio models at all.
pub const SUPPORTED: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));

/// A model this runtime can load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FluidModel {
    Parakeet(ParakeetModel),
    Cohere,
}

impl FluidModel {
    pub fn display_label(self) -> &'static str {
        match self {
            Self::Parakeet(model) => model.display_label(),
            Self::Cohere => torrowhisper_core::COHERE_DISPLAY_LABEL,
        }
    }
}

/// A loaded model. Holding it keeps the model in memory, so a transcription
/// that has started finishes even if the user switches models meanwhile.
#[derive(Clone)]
pub struct LoadedModel {
    pub model: FluidModel,
    engine: Arc<Engine>,
}

impl LoadedModel {
    /// `language` is a normalized code or `None` for automatic detection.
    /// Parakeet always detects the language itself.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    pub fn transcribe(
        &self,
        samples_16khz: &[f32],
        language: Option<&str>,
    ) -> Result<String, String> {
        match self.model {
            FluidModel::Parakeet(_) => crate::parakeet::transcribe(&self.engine, samples_16khz),
            FluidModel::Cohere => crate::cohere::transcribe(&self.engine, samples_16khz, language),
        }
    }

    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    pub fn transcribe(&self, _: &[f32], _: Option<&str>) -> Result<String, String> {
        match *self.engine {}
    }
}

#[derive(Default)]
struct State {
    active: Option<LoadedModel>,
    /// The model that shall become active once it is prepared.
    preparing: Option<FluidModel>,
    /// Download progress of `preparing`; `None` while it loads or when the
    /// model reports none.
    progress_basis_points: Option<u16>,
    /// The last failure and the model it belongs to, cleared by the next attempt.
    error: Option<(FluidModel, String)>,
    /// Models a worker thread is busy with. Can contain more than `preparing`:
    /// an abandoned worker needs a moment to stop. Each model has one worker
    /// at most, so two never write the same files.
    workers: Vec<FluidModel>,
}

/// What a status endpoint needs to know, taken under one lock.
pub struct Snapshot {
    pub active: Option<FluidModel>,
    pub preparing: Option<FluidModel>,
    pub progress_basis_points: Option<u16>,
    pub error: Option<(FluidModel, String)>,
}

/// Process-lifetime runtime. Cloning it only clones the shared state.
#[derive(Clone, Default)]
pub struct FluidRuntime {
    state: Arc<Mutex<State>>,
}

impl FluidRuntime {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The model transcription uses right now.
    pub fn active(&self) -> Option<LoadedModel> {
        self.lock().active.clone()
    }

    pub fn is_ready(&self) -> bool {
        self.lock().active.is_some()
    }

    pub fn snapshot(&self) -> Snapshot {
        let state = self.lock();
        Snapshot {
            active: state.active.as_ref().map(|loaded| loaded.model),
            preparing: state.preparing,
            progress_basis_points: state.progress_basis_points,
            error: state.error.clone(),
        }
    }

    /// Whether `model` is loaded or a worker is using its files.
    pub fn is_in_use(&self, model: FluidModel) -> bool {
        let state = self.lock();
        state.workers.contains(&model)
            || state
                .active
                .as_ref()
                .is_some_and(|loaded| loaded.model == model)
    }

    /// Makes `target` the active model, downloading it on first use. Runs in
    /// the background; while it runs, a previously active model keeps
    /// transcribing. Safe to call repeatedly: a model already being prepared
    /// is a no-op, and a failure can be retried. Asking for the active model
    /// abandons a switch in progress.
    pub fn prepare(&self, target: FluidModel) {
        if !SUPPORTED {
            return;
        }
        if self.lock().request(target) {
            let runtime = self.clone();
            std::thread::spawn(move || runtime.work(target));
        }
    }

    /// Removes the loaded model from memory and abandons any preparation;
    /// called when another transcription engine is selected.
    pub fn release(&self) {
        let released = {
            let mut state = self.lock();
            state.preparing = None;
            state.progress_basis_points = None;
            state.error = None;
            state.active.take()
        };
        // Dropped outside the lock: unloading a model takes a moment.
        if let Some(loaded) = released {
            log::info!(target: "models", "released {}", loaded.model.display_label());
        }
    }

    fn work(&self, target: FluidModel) {
        log::info!(
            target: "models",
            "preparing {} (download on first run)",
            target.display_label()
        );
        loop {
            let result = self.load(target);
            let mut state = self.lock();
            // Abandoned, and wanted again before this worker had stopped.
            if matches!(result, Ok(None)) && state.preparing == Some(target) {
                continue;
            }
            state.workers.retain(|model| *model != target);
            if state.preparing != Some(target) {
                // A newer request replaced this one; its result wins.
                log::info!(target: "models", "stopped preparing {}", target.display_label());
                return;
            }
            state.preparing = None;
            state.progress_basis_points = None;
            let previous = match result {
                Ok(loaded) => {
                    log::info!(target: "models", "{} is ready", target.display_label());
                    std::mem::replace(&mut state.active, loaded)
                }
                Err(err) => {
                    log::error!(
                        target: "models",
                        "{} preparation failed: {err}",
                        target.display_label()
                    );
                    state.error = Some((target, err));
                    None
                }
            };
            drop(state);
            drop(previous);
            return;
        }
    }

    /// Downloads and loads `target`. `Ok(None)` when it was abandoned.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    fn load(&self, target: FluidModel) -> Result<Option<LoadedModel>, String> {
        let engine = Engine::new().map_err(|err| err.to_string())?;
        let loaded = match target {
            FluidModel::Parakeet(model) => crate::parakeet::load(&engine, model).map(|()| true),
            FluidModel::Cohere => {
                crate::cohere::load(&engine, |progress| self.report_progress(target, progress))
            }
        }?;
        Ok(loaded.then(|| LoadedModel {
            model: target,
            engine: Arc::new(engine),
        }))
    }

    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    fn load(&self, _: FluidModel) -> Result<Option<LoadedModel>, String> {
        Ok(None)
    }

    /// Publishes a worker's download progress (`None` once it is loading).
    /// Returns whether the model is still wanted.
    #[cfg_attr(
        not(all(target_os = "macos", target_arch = "aarch64")),
        allow(dead_code)
    )]
    fn report_progress(&self, target: FluidModel, fraction: Option<f64>) -> bool {
        let mut state = self.lock();
        if state.preparing != Some(target) {
            return false;
        }
        state.progress_basis_points =
            fraction.map(|value| (value.clamp(0.0, 1.0) * 10_000.0).round() as u16);
        true
    }
}

impl State {
    /// Records that `target` shall become active. Returns whether a new worker
    /// has to be started for it.
    fn request(&mut self, target: FluidModel) -> bool {
        if self.preparing == Some(target) {
            return false;
        }
        self.error = None;
        self.progress_basis_points = None;
        if self
            .active
            .as_ref()
            .is_some_and(|loaded| loaded.model == target)
        {
            self.preparing = None;
            return false;
        }
        self.preparing = Some(target);
        if self.workers.contains(&target) {
            return false;
        }
        self.workers.push(target);
        true
    }
}

/// FluidAudio caches each model in its own directory below this one.
pub fn models_dir() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(std::path::Path::new(&home).join("Library/Application Support/FluidAudio/Models"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ULTRA: FluidModel = FluidModel::Parakeet(ParakeetModel::Ultra);

    #[test]
    fn a_model_gets_one_worker_even_when_it_is_reselected() {
        let mut state = State::default();
        assert!(state.request(FluidModel::Cohere));
        assert!(!state.request(FluidModel::Cohere));
        // Switching away starts the other model; the first worker still runs.
        assert!(state.request(ULTRA));
        assert_eq!(state.preparing, Some(ULTRA));
        // Back again before it stopped: the running worker carries on.
        assert!(!state.request(FluidModel::Cohere));
        assert_eq!(state.preparing, Some(FluidModel::Cohere));
        assert_eq!(state.workers, [FluidModel::Cohere, ULTRA]);
    }

    #[test]
    fn a_new_request_clears_the_last_error() {
        let mut state = State {
            error: Some((FluidModel::Cohere, "offline".to_owned())),
            ..State::default()
        };
        assert!(state.request(ULTRA));
        assert_eq!(state.error, None);
    }

    #[test]
    fn progress_is_published_only_while_the_model_is_wanted() {
        let runtime = FluidRuntime::new();
        assert!(runtime.lock().request(FluidModel::Cohere));
        assert!(runtime.report_progress(FluidModel::Cohere, Some(0.4213)));
        assert_eq!(runtime.snapshot().progress_basis_points, Some(4213));
        assert!(runtime.report_progress(FluidModel::Cohere, None));
        assert_eq!(runtime.snapshot().progress_basis_points, None);
        assert!(runtime.is_in_use(FluidModel::Cohere));

        // Another engine was chosen: the download is told to stop, but its
        // files stay in use until the worker has.
        runtime.release();
        assert!(!runtime.report_progress(FluidModel::Cohere, Some(0.5)));
        assert_eq!(runtime.snapshot().progress_basis_points, None);
        assert!(runtime.is_in_use(FluidModel::Cohere));
    }

    /// Loads both families through the runtime and switches between them.
    /// Needs Apple Silicon and the installed models (about 5 GB):
    /// `cargo test -p torrowhisper-bridge fluid_models_switch -- --ignored --nocapture`
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    #[ignore = "needs the downloaded models"]
    fn fluid_models_switch_and_release_the_previous_one() {
        use std::time::{Duration, Instant};

        fn wait_for(runtime: &FluidRuntime, model: FluidModel) -> LoadedModel {
            let deadline = Instant::now() + Duration::from_secs(600);
            loop {
                let snapshot = runtime.snapshot();
                assert_eq!(snapshot.error, None);
                if let Some(loaded) = runtime.active().filter(|loaded| loaded.model == model) {
                    return loaded;
                }
                assert!(Instant::now() < deadline, "{model:?} took too long");
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        let (clip, sample_rate) = crate::benchmark::decode_reference_wav().expect("clip");
        assert_eq!(sample_rate, 16_000);
        let runtime = FluidRuntime::new();
        runtime.prepare(ULTRA);
        let ultra = wait_for(&runtime, ULTRA);
        assert!(ultra.transcribe(&clip, None).is_ok());

        // The old model stays available until the new one takes over.
        let previous = Arc::downgrade(&ultra.engine);
        runtime.prepare(FluidModel::Cohere);
        assert_eq!(runtime.active().map(|loaded| loaded.model), Some(ULTRA));
        let cohere = wait_for(&runtime, FluidModel::Cohere);
        // A dictation that started with it can still finish.
        assert!(ultra.transcribe(&clip, None).is_ok());
        drop(ultra);
        assert!(previous.upgrade().is_none(), "Parakeet is still in memory");

        let set = cohere.transcribe(&clip, Some("de")).expect("German");
        let detected = cohere.transcribe(&clip, None).expect("detection");
        println!("de:   {set}\nauto: {detected}");
        assert_eq!(set, detected);
        assert!(cohere.transcribe(&clip, Some("sv")).is_err());
        // Without padding this short silence becomes "Ja.".
        assert!(cohere.transcribe(&[0.0; 4_800], Some("de")).is_err());
        assert!(crate::cohere::delete(&runtime).is_err(), "in use");

        let previous = Arc::downgrade(&cohere.engine);
        drop(cohere);
        runtime.release();
        assert!(!runtime.is_ready());
        assert!(previous.upgrade().is_none(), "Cohere is still in memory");
    }
}
