//! Mutes another voice chat's input while dictating (#106).
//!
//! Use case (Frank, #100/#101): a voice chat such as the ChatGPT desktop app
//! records from a *virtual* loopback input device (Rogue Amoeba Loopback,
//! BlackHole, …) that passes the real microphone through, while TorroWhisper
//! records from the real microphone. While a dictation runs, TorroWhisper
//! sets `kAudioDevicePropertyMute` (input scope) on that virtual device, so
//! the voice chat does not hear the dictation, and restores the previous
//! state as soon as the recording ends.
//!
//! This replaces the free shell commands of PR #101: nothing user-supplied
//! is executed, the app only flips one Core Audio property.
//!
//! Rules implemented here:
//! - Only elements we changed are restored. An element that was already
//!   muted stays untouched — a device the user muted by hand stays muted.
//! - All or nothing: if one element cannot be muted, the ones already muted
//!   are rolled back (same policy as `RecordingOutputVolumeController`).
//! - Idempotent: engaging twice never snapshots our own mute as the
//!   "previous" state.
//! - Crash safety: the snapshot is also written to a small JSON file next to
//!   the session marker; the next launch restores from it.
//! - The voice-chat device must never be TorroWhisper's own recording device
//!   (also when "System Default" resolves to it).
//!
//! The state machine is generic over [`MuteBackend`] so it is unit-tested
//! without audio hardware; the Core Audio backend exists only on macOS. On
//! other platforms the global API is a no-op.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use torrowhisper_core::{AppSettings, SYSTEM_DEFAULT_DEVICE_LABEL, VoiceChatDeviceDto};

const RECOVERY_FILE_NAME: &str = "torrowhisper.voice-chat-mute.json";

/// Core Audio's main element; channel elements are numbered from 1.
pub const ELEMENT_MAIN: u32 = 0;

/// One input device as seen by a [`MuteBackend`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioInputDevice {
    pub id: u32,
    pub uid: String,
    pub name: String,
}

/// Minimal audio-hardware surface the state machine needs.
pub trait MuteBackend {
    /// All devices with at least one input stream.
    fn input_devices(&self) -> Vec<AudioInputDevice>;
    /// The current system default input device, if any.
    fn default_input_device(&self) -> Option<u32>;
    /// Input-scope elements whose mute can be set: the main element when it
    /// is settable, otherwise every channel element with a settable mute.
    /// Empty when the device cannot be muted.
    fn mutable_elements(&self, device: u32) -> Vec<u32>;
    /// Current input mute of one element (`None` when unreadable).
    fn is_muted(&self, device: u32, element: u32) -> Option<bool>;
    /// Sets the input mute of one element; `true` on success.
    fn set_muted(&self, device: u32, element: u32, muted: bool) -> bool;
}

/// Mute state of one element before we changed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementState {
    pub element: u32,
    /// Core Audio mute value before we muted it (always 0: we only touch
    /// elements that were not muted).
    pub previous_value: u32,
}

/// What we changed on the device, persisted for crash recovery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MuteSnapshot {
    pub device_uid: String,
    pub device_name: String,
    pub elements: Vec<ElementState>,
}

/// Which voice-chat device to mute, from the settings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MuteConfig {
    pub enabled: bool,
    pub device_uid: Option<String>,
    pub device_name: String,
}

impl MuteConfig {
    pub fn from_settings(settings: &AppSettings) -> Self {
        Self {
            enabled: settings.mute_voice_chat_while_dictating,
            device_uid: settings
                .voice_chat_input_device_uid
                .as_ref()
                .map(|uid| uid.trim().to_owned())
                .filter(|uid| !uid.is_empty()),
            device_name: settings.voice_chat_input_device_name.trim().to_owned(),
        }
    }

    fn has_device(&self) -> bool {
        self.device_uid.is_some() || !self.device_name.is_empty()
    }
}

/// Who engaged the mute. A dictation mute ends with the recording; a test
/// mute (setup sheet, "Test") ends when the test ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MuteOwner {
    Dictation,
    Test,
}

#[derive(Debug)]
struct Engagement {
    owner: MuteOwner,
    /// `None` when the device was already fully muted — nothing to restore.
    snapshot: Option<MuteSnapshot>,
}

/// Result of an attempt to mute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngageOutcome {
    /// Setting off or no device configured.
    Disabled,
    /// A mute of this owner is already active (idempotent second call).
    AlreadyEngaged,
    /// Muted `n` elements.
    Muted(usize),
    /// The device was already muted; nothing changed, nothing to restore.
    AlreadyMuted,
    DeviceMissing,
    IsRecordingDevice,
    NotMutable,
    Failed,
}

/// Hint kinds surfaced to the user at most once until the device works again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum NoticeKind {
    DeviceMissing,
    IsRecordingDevice,
    NotMutable,
    Failed,
}

/// The mute state machine.
pub struct VoiceChatMute<B: MuteBackend> {
    backend: B,
    config: MuteConfig,
    /// TorroWhisper's own recording device as the dictation controller
    /// names it (a device name or `SYSTEM_DEFAULT_DEVICE_LABEL`).
    recording_device: String,
    engagement: Option<Engagement>,
    recovery_path: PathBuf,
    shown_notices: HashSet<NoticeKind>,
    notice_count: u64,
    last_notice: String,
}

impl<B: MuteBackend> VoiceChatMute<B> {
    pub fn new(backend: B, recovery_path: PathBuf) -> Self {
        Self {
            backend,
            config: MuteConfig::default(),
            recording_device: String::new(),
            engagement: None,
            recovery_path,
            shown_notices: HashSet::new(),
            notice_count: 0,
            last_notice: String::new(),
        }
    }

    pub fn notice_count(&self) -> u64 {
        self.notice_count
    }

    pub fn last_notice(&self) -> &str {
        &self.last_notice
    }

    #[cfg(test)]
    pub fn is_engaged(&self) -> bool {
        self.engagement.is_some()
    }

    /// Applies new settings and the current recording device. Turning the
    /// setting off (or switching the device) during a dictation restores
    /// immediately; turning it on takes effect with the next recording.
    pub fn configure(&mut self, config: MuteConfig, recording_device: &str) {
        let config_changed = config != self.config;
        self.config = config;
        self.recording_device = recording_device.to_owned();
        if config_changed {
            // A new device choice gets a fresh chance to show its hints.
            self.shown_notices.clear();
            if self.owner() == Some(MuteOwner::Dictation) {
                log::info!(target: "voice_chat_mute", "setting changed during dictation — restoring");
                self.release(MuteOwner::Dictation);
            }
        }
    }

    fn owner(&self) -> Option<MuteOwner> {
        self.engagement.as_ref().map(|engagement| engagement.owner)
    }

    /// Mutes the configured voice-chat device for a dictation that is about
    /// to start. Never fails the dictation: problems become a hint + log.
    pub fn engage_for_dictation(&mut self) -> EngageOutcome {
        if !self.config.enabled || !self.config.has_device() {
            return EngageOutcome::Disabled;
        }
        match self.owner() {
            Some(MuteOwner::Dictation) => return EngageOutcome::AlreadyEngaged,
            // A dictation wins over a running test: end the test first so its
            // mute is not mistaken for the user's state.
            Some(MuteOwner::Test) => {
                self.release(MuteOwner::Test);
            }
            None => {}
        }
        let uid = self.config.device_uid.clone();
        let name = self.config.device_name.clone();
        let outcome = self.engage(uid.as_deref(), &name, MuteOwner::Dictation);
        self.note_outcome(&outcome, &name);
        outcome
    }

    /// Mutes `uid` for the setup sheet's "Test" button.
    pub fn engage_for_test(&mut self, uid: &str) -> EngageOutcome {
        match self.owner() {
            Some(MuteOwner::Dictation) => return EngageOutcome::Failed,
            Some(MuteOwner::Test) => return EngageOutcome::AlreadyEngaged,
            None => {}
        }
        self.engage(Some(uid), "", MuteOwner::Test)
    }

    fn engage(&mut self, uid: Option<&str>, name: &str, owner: MuteOwner) -> EngageOutcome {
        let Some(device) = self.find_device(uid, name) else {
            log::warn!(
                target: "voice_chat_mute",
                "voice chat device not found (uid {:?}, name '{name}') — not muted",
                uid
            );
            return EngageOutcome::DeviceMissing;
        };
        if self.is_recording_device(&device) {
            log::warn!(
                target: "voice_chat_mute",
                "voice chat device '{}' is the dictation input — not muted",
                device.name
            );
            return EngageOutcome::IsRecordingDevice;
        }
        let elements = self.backend.mutable_elements(device.id);
        if elements.is_empty() {
            log::warn!(
                target: "voice_chat_mute",
                "voice chat device '{}' has no settable input mute — not muted",
                device.name
            );
            return EngageOutcome::NotMutable;
        }

        // Only elements that are not muted yet are ours to mute (and later
        // to restore). Unreadable elements are treated as unmuted.
        let to_mute: Vec<u32> = elements
            .iter()
            .copied()
            .filter(|&element| self.backend.is_muted(device.id, element) != Some(true))
            .collect();

        if to_mute.is_empty() {
            log::info!(
                target: "voice_chat_mute",
                "voice chat device '{}' already muted — leaving it as it is",
                device.name
            );
            self.engagement = Some(Engagement {
                owner,
                snapshot: None,
            });
            return EngageOutcome::AlreadyMuted;
        }

        let snapshot = MuteSnapshot {
            device_uid: device.uid.clone(),
            device_name: device.name.clone(),
            elements: to_mute
                .iter()
                .map(|&element| ElementState {
                    element,
                    previous_value: 0,
                })
                .collect(),
        };
        // Persist before touching the device: a crash between the two
        // leaves at worst a file whose restore finds nothing muted.
        self.persist(&snapshot);

        let mut muted = Vec::new();
        for &element in &to_mute {
            if self.backend.set_muted(device.id, element, true) {
                muted.push(element);
            } else {
                // All or nothing: roll back what we already muted.
                for &done in &muted {
                    self.backend.set_muted(device.id, done, false);
                }
                self.remove_recovery_file();
                log::warn!(
                    target: "voice_chat_mute",
                    "voice chat device '{}': element {element} could not be muted — rolled back",
                    device.name
                );
                return EngageOutcome::Failed;
            }
        }

        log::info!(
            target: "voice_chat_mute",
            "muted voice chat device '{}' ({} element(s), {:?})",
            device.name,
            muted.len(),
            owner
        );
        self.engagement = Some(Engagement {
            owner,
            snapshot: Some(snapshot),
        });
        EngageOutcome::Muted(muted.len())
    }

    /// Restores what `owner` muted. No-op when someone else (or nobody)
    /// holds the mute.
    pub fn release(&mut self, owner: MuteOwner) -> bool {
        if self.owner() != Some(owner) {
            return false;
        }
        let engagement = self.engagement.take();
        if let Some(snapshot) = engagement.and_then(|engagement| engagement.snapshot) {
            self.restore_snapshot(&snapshot, "recording ended");
        }
        self.remove_recovery_file();
        true
    }

    /// Restores any mute regardless of owner (app quit, system sleep).
    pub fn release_all(&mut self) -> bool {
        match self.owner() {
            Some(owner) => self.release(owner),
            None => false,
        }
    }

    /// Level-triggered safety net, called after every state change of the
    /// dictation: a dictation mute without a running recording is restored.
    /// Covers every way a recording ends — stop, cancel, errors, a lost
    /// microphone, a start that failed after we muted.
    pub fn reconcile(&mut self, is_recording: bool) {
        if !is_recording && self.owner() == Some(MuteOwner::Dictation) {
            self.release(MuteOwner::Dictation);
        }
    }

    /// Restores a snapshot left behind by a session that died while muted.
    /// Only elements that are still muted are unmuted: if the user changed
    /// the state in between, theirs wins. Returns `true` when a file existed.
    pub fn recover_from_crash(&mut self) -> bool {
        if self.engagement.is_some() {
            // The file belongs to this session's own live mute.
            return false;
        }
        let Ok(contents) = fs::read_to_string(&self.recovery_path) else {
            return false;
        };
        match serde_json::from_str::<MuteSnapshot>(&contents) {
            Ok(snapshot) => {
                log::warn!(
                    target: "voice_chat_mute",
                    "found voice chat mute left by a previous session — restoring '{}'",
                    snapshot.device_name
                );
                self.restore_snapshot(&snapshot, "crash recovery");
            }
            Err(err) => log::warn!(
                target: "voice_chat_mute",
                "voice chat mute recovery file unreadable, discarding: {err}"
            ),
        }
        self.remove_recovery_file();
        true
    }

    fn restore_snapshot(&self, snapshot: &MuteSnapshot, reason: &str) {
        let Some(device) = self.find_device(Some(&snapshot.device_uid), &snapshot.device_name)
        else {
            log::warn!(
                target: "voice_chat_mute",
                "cannot restore voice chat device '{}' ({reason}): device not found",
                snapshot.device_name
            );
            return;
        };
        let mut restored = 0;
        for state in &snapshot.elements {
            // Only undo what is still our mute (muted now, unmuted before).
            if state.previous_value == 0
                && self.backend.is_muted(device.id, state.element) == Some(true)
            {
                if self.backend.set_muted(device.id, state.element, false) {
                    restored += 1;
                } else {
                    log::warn!(
                        target: "voice_chat_mute",
                        "voice chat device '{}': element {} could not be unmuted",
                        device.name,
                        state.element
                    );
                }
            }
        }
        log::info!(
            target: "voice_chat_mute",
            "restored voice chat device '{}' ({reason}, {restored} element(s) unmuted)",
            device.name
        );
    }

    /// Lists input devices for the setup sheet.
    pub fn list_devices(&self) -> Vec<VoiceChatDeviceDto> {
        let mut devices: Vec<VoiceChatDeviceDto> = self
            .backend
            .input_devices()
            .into_iter()
            .map(|device| VoiceChatDeviceDto {
                can_mute: !self.backend.mutable_elements(device.id).is_empty(),
                is_recording_device: self.is_recording_device(&device),
                uid: device.uid,
                name: device.name,
            })
            .collect();
        devices.sort_by_key(|device| device.name.to_lowercase());
        devices
    }

    fn find_device(&self, uid: Option<&str>, name: &str) -> Option<AudioInputDevice> {
        let devices = self.backend.input_devices();
        if let Some(uid) = uid.filter(|uid| !uid.is_empty())
            && let Some(device) = devices.iter().find(|device| device.uid == uid)
        {
            return Some(device.clone());
        }
        if name.is_empty() {
            return None;
        }
        devices.into_iter().find(|device| device.name == name)
    }

    fn is_recording_device(&self, device: &AudioInputDevice) -> bool {
        let recording = self.recording_device.trim();
        if recording.is_empty() || recording == SYSTEM_DEFAULT_DEVICE_LABEL {
            // TorroWhisper records from the system default input (also when
            // nothing was resolved yet).
            return self.backend.default_input_device() == Some(device.id);
        }
        device.name == recording
    }

    fn note_outcome(&mut self, outcome: &EngageOutcome, name: &str) {
        let kind = match outcome {
            EngageOutcome::Muted(_) | EngageOutcome::AlreadyMuted => {
                // The device works again: show hints anew next time.
                self.shown_notices.clear();
                return;
            }
            EngageOutcome::Disabled | EngageOutcome::AlreadyEngaged => return,
            EngageOutcome::DeviceMissing => NoticeKind::DeviceMissing,
            EngageOutcome::IsRecordingDevice => NoticeKind::IsRecordingDevice,
            EngageOutcome::NotMutable => NoticeKind::NotMutable,
            EngageOutcome::Failed => NoticeKind::Failed,
        };
        if !self.shown_notices.insert(kind) {
            return;
        }
        let label = if name.is_empty() {
            self.config.device_uid.clone().unwrap_or_default()
        } else {
            name.to_owned()
        };
        self.last_notice = match kind {
            NoticeKind::DeviceMissing => {
                format!("Voice chat device '{label}' not found — not muted.")
            }
            NoticeKind::IsRecordingDevice => {
                format!("Voice chat device '{label}' is your dictation microphone — not muted.")
            }
            NoticeKind::NotMutable => format!("Voice chat device '{label}' cannot be muted."),
            NoticeKind::Failed => format!("Voice chat device '{label}' could not be muted."),
        };
        self.notice_count = self.notice_count.wrapping_add(1);
    }

    fn persist(&self, snapshot: &MuteSnapshot) {
        if let Some(dir) = self.recovery_path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        match serde_json::to_string(snapshot) {
            Ok(json) => {
                if let Err(err) = fs::write(&self.recovery_path, json) {
                    log::warn!(
                        target: "voice_chat_mute",
                        "voice chat mute recovery file could not be written: {err}"
                    );
                }
            }
            Err(err) => log::warn!(
                target: "voice_chat_mute",
                "voice chat mute snapshot could not be serialized: {err}"
            ),
        }
    }

    fn remove_recovery_file(&self) {
        let _ = fs::remove_file(&self.recovery_path);
    }
}

fn recovery_path() -> PathBuf {
    crate::logging::log_dir().join(RECOVERY_FILE_NAME)
}

// ---------------------------------------------------------------------------
// Process-wide instance
// ---------------------------------------------------------------------------
//
// The mute lives outside the thread-local `BridgeRuntime`, because the
// global-hotkey event handler mutes straight from the key press (before the
// next status poll picks the press up) and cannot reach the runtime.

#[cfg(target_os = "macos")]
type PlatformBackend = core_audio::CoreAudioBackend;
#[cfg(not(target_os = "macos"))]
type PlatformBackend = NoopBackend;

static GLOBAL: Mutex<Option<VoiceChatMute<PlatformBackend>>> = Mutex::new(None);

fn with_global<T>(f: impl FnOnce(&mut VoiceChatMute<PlatformBackend>) -> T) -> T {
    let mut guard = GLOBAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mute = guard
        .get_or_insert_with(|| VoiceChatMute::new(PlatformBackend::default(), recovery_path()));
    f(mute)
}

/// Keeps the global instance in step with the settings and the device
/// TorroWhisper records from.
pub fn configure(settings: &AppSettings, recording_device: &str) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let config = MuteConfig::from_settings(settings);
    with_global(|mute| mute.configure(config, recording_device));
}

/// Mutes the voice chat right before a dictation starts.
pub fn engage_for_dictation() -> EngageOutcome {
    if !cfg!(target_os = "macos") {
        return EngageOutcome::Disabled;
    }
    with_global(VoiceChatMute::engage_for_dictation)
}

/// Mutes straight from the hotkey handler. Uses `try_lock` so the handler
/// can never block on (or deadlock with) the runtime; when the lock is
/// busy the regular pre-start path mutes a moment later. Returns how long
/// the mute took when it ran.
pub fn engage_from_hotkey(pressed_at: Instant) -> Option<Duration> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let mut guard = GLOBAL.try_lock().ok()?;
    let mute = guard.as_mut()?;
    let outcome = mute.engage_for_dictation();
    let elapsed = pressed_at.elapsed();
    if matches!(outcome, EngageOutcome::Muted(_)) {
        log::info!(
            target: "voice_chat_mute",
            "muted from hotkey handler {:.1} ms after key press",
            elapsed.as_secs_f64() * 1000.0
        );
    }
    Some(elapsed)
}

/// Restores a dictation mute when no recording runs any more.
pub fn reconcile(is_recording: bool) {
    if !cfg!(target_os = "macos") {
        return;
    }
    with_global(|mute| mute.reconcile(is_recording));
}

/// Restores every mute (app quit, system sleep).
pub fn release_all() -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    with_global(VoiceChatMute::release_all)
}

/// Restores a mute left behind by a crashed session (called at launch).
pub fn recover_from_crash() -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    with_global(VoiceChatMute::recover_from_crash)
}

pub fn list_devices() -> Vec<VoiceChatDeviceDto> {
    if !cfg!(target_os = "macos") {
        return Vec::new();
    }
    with_global(|mute| mute.list_devices())
}

/// Starts (`muted = true`) or ends the setup sheet's test mute.
pub fn set_test_mute(uid: &str, muted: bool) -> Result<String, String> {
    if !cfg!(target_os = "macos") {
        return Err("Muting voice chats is only available on macOS.".to_owned());
    }
    with_global(|mute| {
        if !muted {
            mute.release(MuteOwner::Test);
            return Ok("Voice chat test finished.".to_owned());
        }
        match mute.engage_for_test(uid) {
            EngageOutcome::Muted(_) | EngageOutcome::AlreadyEngaged => {
                Ok("Voice chat device muted for the test.".to_owned())
            }
            EngageOutcome::AlreadyMuted => Ok("Voice chat device is already muted.".to_owned()),
            EngageOutcome::DeviceMissing => Err("Voice chat device not found.".to_owned()),
            EngageOutcome::IsRecordingDevice => Err(
                "This is your dictation microphone — TorroWhisper would mute itself.".to_owned(),
            ),
            EngageOutcome::NotMutable => Err("This device does not support muting.".to_owned()),
            EngageOutcome::Failed | EngageOutcome::Disabled => {
                Err("Voice chat device could not be muted.".to_owned())
            }
        }
    })
}

/// `(count, message)` of the most recent user hint.
pub fn notice() -> (u64, String) {
    if !cfg!(target_os = "macos") {
        return (0, String::new());
    }
    with_global(|mute| (mute.notice_count(), mute.last_notice().to_owned()))
}

#[cfg(not(target_os = "macos"))]
#[derive(Default)]
pub struct NoopBackend;

#[cfg(not(target_os = "macos"))]
impl MuteBackend for NoopBackend {
    fn input_devices(&self) -> Vec<AudioInputDevice> {
        Vec::new()
    }
    fn default_input_device(&self) -> Option<u32> {
        None
    }
    fn mutable_elements(&self, _device: u32) -> Vec<u32> {
        Vec::new()
    }
    fn is_muted(&self, _device: u32, _element: u32) -> Option<bool> {
        None
    }
    fn set_muted(&self, _device: u32, _element: u32, _muted: bool) -> bool {
        false
    }
}

// ---------------------------------------------------------------------------
// Core Audio backend
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
mod core_audio {
    //! Thin Core Audio HAL access. Declared directly against the CoreAudio
    //! framework (already linked through cpal), so no new crate is needed.

    use super::{AudioInputDevice, ELEMENT_MAIN, MuteBackend};
    use core_foundation::base::TCFType;
    use core_foundation::string::{CFString, CFStringRef};
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr;

    type AudioObjectId = u32;
    type OsStatus = i32;

    #[repr(C)]
    struct PropertyAddress {
        selector: u32,
        scope: u32,
        element: u32,
    }

    const fn fourcc(code: &[u8; 4]) -> u32 {
        ((code[0] as u32) << 24)
            | ((code[1] as u32) << 16)
            | ((code[2] as u32) << 8)
            | code[3] as u32
    }

    const SYSTEM_OBJECT: AudioObjectId = 1;
    const SCOPE_GLOBAL: u32 = fourcc(b"glob");
    const SCOPE_INPUT: u32 = fourcc(b"inpt");
    const HARDWARE_DEVICES: u32 = fourcc(b"dev#");
    const HARDWARE_DEFAULT_INPUT: u32 = fourcc(b"dIn ");
    const DEVICE_UID: u32 = fourcc(b"uid ");
    const OBJECT_NAME: u32 = fourcc(b"lnam");
    const DEVICE_STREAMS: u32 = fourcc(b"stm#");
    const DEVICE_STREAM_CONFIGURATION: u32 = fourcc(b"slay");
    const DEVICE_MUTE: u32 = fourcc(b"mute");

    #[link(name = "CoreAudio", kind = "framework")]
    unsafe extern "C" {
        fn AudioObjectHasProperty(id: AudioObjectId, address: *const PropertyAddress) -> u8;
        fn AudioObjectIsPropertySettable(
            id: AudioObjectId,
            address: *const PropertyAddress,
            out_settable: *mut u8,
        ) -> OsStatus;
        fn AudioObjectGetPropertyDataSize(
            id: AudioObjectId,
            address: *const PropertyAddress,
            qualifier_size: u32,
            qualifier: *const c_void,
            out_size: *mut u32,
        ) -> OsStatus;
        fn AudioObjectGetPropertyData(
            id: AudioObjectId,
            address: *const PropertyAddress,
            qualifier_size: u32,
            qualifier: *const c_void,
            io_size: *mut u32,
            out_data: *mut c_void,
        ) -> OsStatus;
        fn AudioObjectSetPropertyData(
            id: AudioObjectId,
            address: *const PropertyAddress,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: u32,
            data: *const c_void,
        ) -> OsStatus;
    }

    fn address(selector: u32, scope: u32, element: u32) -> PropertyAddress {
        PropertyAddress {
            selector,
            scope,
            element,
        }
    }

    fn data_size(id: AudioObjectId, address: &PropertyAddress) -> Option<u32> {
        let mut size = 0u32;
        // SAFETY: valid address struct and out pointer; no qualifier.
        let status =
            unsafe { AudioObjectGetPropertyDataSize(id, address, 0, ptr::null(), &mut size) };
        (status == 0).then_some(size)
    }

    fn read_u32(id: AudioObjectId, address: &PropertyAddress) -> Option<u32> {
        let mut value = 0u32;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: `value` is a u32 buffer of exactly `size` bytes.
        let status = unsafe {
            AudioObjectGetPropertyData(
                id,
                address,
                0,
                ptr::null(),
                &mut size,
                (&mut value as *mut u32).cast(),
            )
        };
        (status == 0).then_some(value)
    }

    fn read_string(id: AudioObjectId, selector: u32) -> Option<String> {
        let address = address(selector, SCOPE_GLOBAL, ELEMENT_MAIN);
        let mut value: CFStringRef = ptr::null();
        let mut size = size_of::<CFStringRef>() as u32;
        // SAFETY: the HAL writes one retained CFStringRef into `value`.
        let status = unsafe {
            AudioObjectGetPropertyData(
                id,
                &address,
                0,
                ptr::null(),
                &mut size,
                (&mut value as *mut CFStringRef).cast(),
            )
        };
        if status != 0 || value.is_null() {
            return None;
        }
        // SAFETY: the HAL returns the string retained (create rule).
        let string = unsafe { CFString::wrap_under_create_rule(value) };
        Some(string.to_string())
    }

    fn has_input_streams(id: AudioObjectId) -> bool {
        data_size(id, &address(DEVICE_STREAMS, SCOPE_INPUT, ELEMENT_MAIN))
            .is_some_and(|size| size > 0)
    }

    /// Number of input channels from the input stream configuration
    /// (an `AudioBufferList`: u32 count, then {u32 channels, u32 bytes, ptr}).
    fn input_channel_count(id: AudioObjectId) -> u32 {
        let address = address(DEVICE_STREAM_CONFIGURATION, SCOPE_INPUT, ELEMENT_MAIN);
        let Some(size) = data_size(id, &address) else {
            return 0;
        };
        if (size as usize) < size_of::<u32>() {
            return 0;
        }
        // u64 storage keeps the buffer list's pointers aligned.
        let mut storage = vec![0u64; (size as usize).div_ceil(size_of::<u64>())];
        let mut io_size = size;
        // SAFETY: `storage` holds at least `size` bytes.
        let status = unsafe {
            AudioObjectGetPropertyData(
                id,
                &address,
                0,
                ptr::null(),
                &mut io_size,
                storage.as_mut_ptr().cast(),
            )
        };
        if status != 0 {
            return 0;
        }
        let bytes: &[u8] = unsafe {
            // SAFETY: reinterpreting initialized u64 storage as bytes.
            std::slice::from_raw_parts(storage.as_ptr().cast(), io_size as usize)
        };
        let buffer_count = u32::from_ne_bytes(bytes[0..4].try_into().unwrap_or([0; 4]));
        // AudioBuffer is 16 bytes on 64-bit, starting at offset 8 (aligned).
        let buffer_size = 16usize;
        let mut channels = 0u32;
        for index in 0..buffer_count as usize {
            let offset = 8 + index * buffer_size;
            if offset + 4 > bytes.len() {
                break;
            }
            channels += u32::from_ne_bytes(bytes[offset..offset + 4].try_into().unwrap_or([0; 4]));
        }
        channels
    }

    fn mute_address(element: u32) -> PropertyAddress {
        address(DEVICE_MUTE, SCOPE_INPUT, element)
    }

    fn is_mute_settable(id: AudioObjectId, element: u32) -> bool {
        let address = mute_address(element);
        // SAFETY: valid address struct.
        if unsafe { AudioObjectHasProperty(id, &address) } == 0 {
            return false;
        }
        let mut settable = 0u8;
        // SAFETY: valid address and out pointer.
        let status = unsafe { AudioObjectIsPropertySettable(id, &address, &mut settable) };
        status == 0 && settable != 0
    }

    #[derive(Default)]
    pub struct CoreAudioBackend;

    impl MuteBackend for CoreAudioBackend {
        fn input_devices(&self) -> Vec<AudioInputDevice> {
            let address = address(HARDWARE_DEVICES, SCOPE_GLOBAL, ELEMENT_MAIN);
            let Some(size) = data_size(SYSTEM_OBJECT, &address) else {
                return Vec::new();
            };
            let count = size as usize / size_of::<AudioObjectId>();
            let mut ids = vec![0 as AudioObjectId; count];
            let mut io_size = size;
            // SAFETY: `ids` holds `size` bytes of AudioObjectIDs.
            let status = unsafe {
                AudioObjectGetPropertyData(
                    SYSTEM_OBJECT,
                    &address,
                    0,
                    ptr::null(),
                    &mut io_size,
                    ids.as_mut_ptr().cast(),
                )
            };
            if status != 0 {
                return Vec::new();
            }
            ids.truncate(io_size as usize / size_of::<AudioObjectId>());
            ids.into_iter()
                .filter(|&id| has_input_streams(id))
                .filter_map(|id| {
                    Some(AudioInputDevice {
                        id,
                        uid: read_string(id, DEVICE_UID)?,
                        name: read_string(id, OBJECT_NAME).unwrap_or_default(),
                    })
                })
                .collect()
        }

        fn default_input_device(&self) -> Option<u32> {
            read_u32(
                SYSTEM_OBJECT,
                &address(HARDWARE_DEFAULT_INPUT, SCOPE_GLOBAL, ELEMENT_MAIN),
            )
            .filter(|&id| id != 0)
        }

        fn mutable_elements(&self, device: u32) -> Vec<u32> {
            if is_mute_settable(device, ELEMENT_MAIN) {
                return vec![ELEMENT_MAIN];
            }
            let channels = input_channel_count(device);
            let elements: Vec<u32> = (1..=channels)
                .filter(|&channel| is_mute_settable(device, channel))
                .collect();
            // All or nothing: a device whose channels can only be partly
            // muted would still leak audio, so it counts as not mutable.
            if channels > 0 && elements.len() == channels as usize {
                elements
            } else {
                Vec::new()
            }
        }

        fn is_muted(&self, device: u32, element: u32) -> Option<bool> {
            read_u32(device, &mute_address(element)).map(|value| value != 0)
        }

        fn set_muted(&self, device: u32, element: u32, muted: bool) -> bool {
            let value: u32 = u32::from(muted);
            let address = mute_address(element);
            // SAFETY: `value` is a u32 of the declared size.
            let status = unsafe {
                AudioObjectSetPropertyData(
                    device,
                    &address,
                    0,
                    ptr::null(),
                    size_of::<u32>() as u32,
                    (&value as *const u32).cast(),
                )
            };
            status == 0
        }
    }
}

/// Read-only timing probe against the real Core Audio HAL: lists the input
/// devices and reads every mutable element's state, i.e. everything the
/// mute path does except the final write. Never changes a device. Run with
/// `cargo test -p torrowhisper-bridge voice_chat_mute_hal_probe -- --ignored --nocapture`.
#[cfg(all(test, target_os = "macos"))]
mod hal_probe {
    use super::*;

    #[test]
    #[ignore = "touches real audio hardware (read-only)"]
    fn voice_chat_mute_hal_probe() {
        let backend = core_audio::CoreAudioBackend;
        for _ in 0..3 {
            let started = Instant::now();
            let devices = backend.input_devices();
            let _ = backend.default_input_device();
            let mut reads = 0;
            for device in &devices {
                for element in backend.mutable_elements(device.id) {
                    let _ = backend.is_muted(device.id, element);
                    reads += 1;
                }
            }
            println!(
                "{} input device(s), {reads} mute read(s) in {:.2} ms",
                devices.len(),
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
        for device in backend.input_devices() {
            println!(
                "  {} — mutable elements {:?}",
                device.name,
                backend.mutable_elements(device.id)
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// In-memory audio hardware.
    #[derive(Default)]
    struct FakeBackend {
        devices: RefCell<Vec<AudioInputDevice>>,
        default_input: RefCell<Option<u32>>,
        /// device -> element -> muted
        mutes: RefCell<HashMap<u32, HashMap<u32, bool>>>,
        /// (device, element) that refuse to be set.
        broken: RefCell<HashSet<(u32, u32)>>,
        set_calls: RefCell<usize>,
    }

    impl FakeBackend {
        fn add(&self, id: u32, uid: &str, name: &str, elements: &[u32]) {
            self.devices.borrow_mut().push(AudioInputDevice {
                id,
                uid: uid.to_owned(),
                name: name.to_owned(),
            });
            self.mutes
                .borrow_mut()
                .insert(id, elements.iter().map(|&e| (e, false)).collect());
        }

        fn muted(&self, id: u32, element: u32) -> bool {
            self.mutes.borrow()[&id][&element]
        }

        fn set(&self, id: u32, element: u32, muted: bool) {
            self.mutes
                .borrow_mut()
                .get_mut(&id)
                .unwrap()
                .insert(element, muted);
        }
    }

    impl MuteBackend for &FakeBackend {
        fn input_devices(&self) -> Vec<AudioInputDevice> {
            self.devices.borrow().clone()
        }
        fn default_input_device(&self) -> Option<u32> {
            *self.default_input.borrow()
        }
        fn mutable_elements(&self, device: u32) -> Vec<u32> {
            let mut elements: Vec<u32> = self
                .mutes
                .borrow()
                .get(&device)
                .map(|m| m.keys().copied().collect())
                .unwrap_or_default();
            elements.sort_unstable();
            elements
        }
        fn is_muted(&self, device: u32, element: u32) -> Option<bool> {
            self.mutes.borrow().get(&device)?.get(&element).copied()
        }
        fn set_muted(&self, device: u32, element: u32, muted: bool) -> bool {
            *self.set_calls.borrow_mut() += 1;
            if self.broken.borrow().contains(&(device, element)) {
                return false;
            }
            FakeBackend::set(self, device, element, muted);
            true
        }
    }

    struct Fixture {
        dir: PathBuf,
    }

    impl Fixture {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("ow-voice-chat-mute-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self { dir }
        }

        fn path(&self) -> PathBuf {
            self.dir.join(RECOVERY_FILE_NAME)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn config(uid: &str, name: &str) -> MuteConfig {
        MuteConfig {
            enabled: true,
            device_uid: Some(uid.to_owned()),
            device_name: name.to_owned(),
        }
    }

    /// Mic (id 1, default input) + BlackHole (id 2, main element mutable).
    fn hardware() -> FakeBackend {
        let hw = FakeBackend::default();
        hw.add(1, "MIC_UID", "MacBook Pro Microphone", &[ELEMENT_MAIN]);
        hw.add(2, "BH_UID", "BlackHole 2ch", &[ELEMENT_MAIN]);
        *hw.default_input.borrow_mut() = Some(1);
        hw
    }

    #[test]
    fn mutes_before_dictation_and_restores_at_the_end() {
        let fx = Fixture::new("basic");
        let hw = hardware();
        let mut mute = VoiceChatMute::new(&hw, fx.path());
        mute.configure(
            config("BH_UID", "BlackHole 2ch"),
            SYSTEM_DEFAULT_DEVICE_LABEL,
        );

        assert_eq!(mute.engage_for_dictation(), EngageOutcome::Muted(1));
        assert!(hw.muted(2, ELEMENT_MAIN));
        assert!(!hw.muted(1, ELEMENT_MAIN));
        assert!(fx.path().exists(), "snapshot persisted while muted");

        mute.reconcile(true);
        assert!(hw.muted(2, ELEMENT_MAIN), "still recording: stays muted");

        mute.reconcile(false);
        assert!(!hw.muted(2, ELEMENT_MAIN));
        assert!(!fx.path().exists(), "recovery file removed on restore");
        assert!(!mute.is_engaged());
    }

    #[test]
    fn disabled_or_unconfigured_does_nothing() {
        let fx = Fixture::new("disabled");
        let hw = hardware();
        let mut mute = VoiceChatMute::new(&hw, fx.path());
        let mut cfg = config("BH_UID", "BlackHole 2ch");
        cfg.enabled = false;
        mute.configure(cfg, SYSTEM_DEFAULT_DEVICE_LABEL);
        assert_eq!(mute.engage_for_dictation(), EngageOutcome::Disabled);

        mute.configure(
            MuteConfig {
                enabled: true,
                device_uid: None,
                device_name: String::new(),
            },
            SYSTEM_DEFAULT_DEVICE_LABEL,
        );
        assert_eq!(mute.engage_for_dictation(), EngageOutcome::Disabled);
        assert_eq!(*hw.set_calls.borrow(), 0);
    }

    #[test]
    fn engaging_twice_does_not_snapshot_our_own_mute() {
        let fx = Fixture::new("idempotent");
        let hw = hardware();
        let mut mute = VoiceChatMute::new(&hw, fx.path());
        mute.configure(
            config("BH_UID", "BlackHole 2ch"),
            SYSTEM_DEFAULT_DEVICE_LABEL,
        );

        assert_eq!(mute.engage_for_dictation(), EngageOutcome::Muted(1));
        assert_eq!(mute.engage_for_dictation(), EngageOutcome::AlreadyEngaged);
        mute.reconcile(false);
        assert!(
            !hw.muted(2, ELEMENT_MAIN),
            "second engage must not freeze the mute"
        );
        // A second release is a no-op.
        assert!(!mute.release(MuteOwner::Dictation));
    }

    #[test]
    fn already_muted_device_stays_muted_after_dictation() {
        let fx = Fixture::new("already-muted");
        let hw = hardware();
        hw.set(2, ELEMENT_MAIN, true);
        let mut mute = VoiceChatMute::new(&hw, fx.path());
        mute.configure(
            config("BH_UID", "BlackHole 2ch"),
            SYSTEM_DEFAULT_DEVICE_LABEL,
        );

        assert_eq!(mute.engage_for_dictation(), EngageOutcome::AlreadyMuted);
        assert!(!fx.path().exists(), "nothing changed, nothing to recover");
        mute.reconcile(false);
        assert!(hw.muted(2, ELEMENT_MAIN));
    }

    #[test]
    fn user_unmuting_during_dictation_wins() {
        let fx = Fixture::new("user-wins");
        let hw = hardware();
        let mut mute = VoiceChatMute::new(&hw, fx.path());
        mute.configure(
            config("BH_UID", "BlackHole 2ch"),
            SYSTEM_DEFAULT_DEVICE_LABEL,
        );
        mute.engage_for_dictation();
        hw.set(2, ELEMENT_MAIN, false);
        let calls = *hw.set_calls.borrow();
        mute.reconcile(false);
        assert_eq!(*hw.set_calls.borrow(), calls, "nothing to undo");
    }

    #[test]
    fn missing_device_is_skipped_with_one_notice() {
        let fx = Fixture::new("missing");
        let hw = hardware();
        let mut mute = VoiceChatMute::new(&hw, fx.path());
        mute.configure(
            config("GONE_UID", "Loopback Audio"),
            SYSTEM_DEFAULT_DEVICE_LABEL,
        );

        assert_eq!(mute.engage_for_dictation(), EngageOutcome::DeviceMissing);
        assert_eq!(mute.notice_count(), 1);
        assert!(mute.last_notice().contains("Loopback Audio"));
        mute.reconcile(false);
        // Second dictation: same problem, no second notice.
        assert_eq!(mute.engage_for_dictation(), EngageOutcome::DeviceMissing);
        assert_eq!(mute.notice_count(), 1);
        assert!(!hw.muted(1, ELEMENT_MAIN));
        assert!(!fx.path().exists());

        // The device appears again: works, and a later loss notifies again.
        hw.add(3, "GONE_UID", "Loopback Audio", &[ELEMENT_MAIN]);
        assert_eq!(mute.engage_for_dictation(), EngageOutcome::Muted(1));
        mute.reconcile(false);
        hw.devices.borrow_mut().retain(|d| d.id != 3);
        assert_eq!(mute.engage_for_dictation(), EngageOutcome::DeviceMissing);
        assert_eq!(mute.notice_count(), 2);
    }

    #[test]
    fn falls_back_to_the_name_when_the_uid_changed() {
        let fx = Fixture::new("name-fallback");
        let hw = hardware();
        let mut mute = VoiceChatMute::new(&hw, fx.path());
        mute.configure(
            config("OLD_UID", "BlackHole 2ch"),
            SYSTEM_DEFAULT_DEVICE_LABEL,
        );
        assert_eq!(mute.engage_for_dictation(), EngageOutcome::Muted(1));
        assert!(hw.muted(2, ELEMENT_MAIN));
    }

    #[test]
    fn never_mutes_the_recording_device() {
        let fx = Fixture::new("own-mic");
        let hw = hardware();
        let mut mute = VoiceChatMute::new(&hw, fx.path());

        // Named recording device.
        mute.configure(config("BH_UID", "BlackHole 2ch"), "BlackHole 2ch");
        assert_eq!(
            mute.engage_for_dictation(),
            EngageOutcome::IsRecordingDevice
        );
        assert!(!hw.muted(2, ELEMENT_MAIN));

        // "System Default" resolving to the chosen device.
        *hw.default_input.borrow_mut() = Some(2);
        mute.configure(
            config("BH_UID", "BlackHole 2ch"),
            SYSTEM_DEFAULT_DEVICE_LABEL,
        );
        assert_eq!(
            mute.engage_for_dictation(),
            EngageOutcome::IsRecordingDevice
        );
        assert!(!hw.muted(2, ELEMENT_MAIN));
        assert!(mute.last_notice().contains("dictation microphone"));

        let devices = mute.list_devices();
        let blackhole = devices.iter().find(|d| d.uid == "BH_UID").unwrap();
        assert!(blackhole.is_recording_device);
        assert!(blackhole.can_mute);
    }

    #[test]
    fn channel_mutes_are_all_or_nothing() {
        let fx = Fixture::new("channels");
        let hw = FakeBackend::default();
        hw.add(1, "MIC_UID", "Mic", &[ELEMENT_MAIN]);
        hw.add(5, "LB_UID", "Loopback", &[1, 2]);
        *hw.default_input.borrow_mut() = Some(1);
        hw.broken.borrow_mut().insert((5, 2));
        let mut mute = VoiceChatMute::new(&hw, fx.path());
        mute.configure(config("LB_UID", "Loopback"), SYSTEM_DEFAULT_DEVICE_LABEL);

        assert_eq!(mute.engage_for_dictation(), EngageOutcome::Failed);
        assert!(!hw.muted(5, 1), "channel 1 rolled back");
        assert!(!fx.path().exists());
        assert!(!mute.is_engaged());

        hw.broken.borrow_mut().clear();
        assert_eq!(mute.engage_for_dictation(), EngageOutcome::Muted(2));
        assert!(hw.muted(5, 1) && hw.muted(5, 2));
        mute.reconcile(false);
        assert!(!hw.muted(5, 1) && !hw.muted(5, 2));
    }

    #[test]
    fn only_unmuted_channels_are_snapshotted() {
        let fx = Fixture::new("partial");
        let hw = FakeBackend::default();
        hw.add(5, "LB_UID", "Loopback", &[1, 2]);
        hw.set(5, 2, true);
        let mut mute = VoiceChatMute::new(&hw, fx.path());
        mute.configure(config("LB_UID", "Loopback"), "Some Mic");
        assert_eq!(mute.engage_for_dictation(), EngageOutcome::Muted(1));
        mute.reconcile(false);
        assert!(!hw.muted(5, 1));
        assert!(hw.muted(5, 2), "channel the user had muted stays muted");
    }

    #[test]
    fn turning_the_setting_off_during_dictation_restores_immediately() {
        let fx = Fixture::new("toggle-off");
        let hw = hardware();
        let mut mute = VoiceChatMute::new(&hw, fx.path());
        mute.configure(
            config("BH_UID", "BlackHole 2ch"),
            SYSTEM_DEFAULT_DEVICE_LABEL,
        );
        mute.engage_for_dictation();
        let mut off = config("BH_UID", "BlackHole 2ch");
        off.enabled = false;
        mute.configure(off, SYSTEM_DEFAULT_DEVICE_LABEL);
        assert!(!hw.muted(2, ELEMENT_MAIN));
        assert!(!mute.is_engaged());

        // Re-configuring with the same values must not release anything.
        mute.configure(
            config("BH_UID", "BlackHole 2ch"),
            SYSTEM_DEFAULT_DEVICE_LABEL,
        );
        mute.engage_for_dictation();
        mute.configure(
            config("BH_UID", "BlackHole 2ch"),
            SYSTEM_DEFAULT_DEVICE_LABEL,
        );
        assert!(hw.muted(2, ELEMENT_MAIN));
    }

    #[test]
    fn crash_recovery_restores_only_our_mute() {
        let fx = Fixture::new("recovery");
        let hw = hardware();
        {
            let mut crashed = VoiceChatMute::new(&hw, fx.path());
            crashed.configure(
                config("BH_UID", "BlackHole 2ch"),
                SYSTEM_DEFAULT_DEVICE_LABEL,
            );
            crashed.engage_for_dictation();
            // Dropped without release: simulates kill -9.
        }
        assert!(hw.muted(2, ELEMENT_MAIN));
        assert!(fx.path().exists());

        let mut next = VoiceChatMute::new(&hw, fx.path());
        assert!(next.recover_from_crash());
        assert!(!hw.muted(2, ELEMENT_MAIN));
        assert!(!fx.path().exists());
        assert!(!next.recover_from_crash(), "nothing left to recover");
    }

    #[test]
    fn crash_recovery_keeps_a_mute_the_user_set_since() {
        let fx = Fixture::new("recovery-user");
        let hw = hardware();
        let snapshot = MuteSnapshot {
            device_uid: "BH_UID".to_owned(),
            device_name: "BlackHole 2ch".to_owned(),
            elements: vec![ElementState {
                element: ELEMENT_MAIN,
                previous_value: 0,
            }],
        };
        fs::create_dir_all(&fx.dir).unwrap();
        fs::write(fx.path(), serde_json::to_string(&snapshot).unwrap()).unwrap();
        // The user unmuted by hand since the crash: nothing to do.
        let mut next = VoiceChatMute::new(&hw, fx.path());
        let calls = *hw.set_calls.borrow();
        assert!(next.recover_from_crash());
        assert_eq!(*hw.set_calls.borrow(), calls);
        assert!(!fx.path().exists());
    }

    #[test]
    fn corrupt_recovery_file_is_discarded() {
        let fx = Fixture::new("recovery-corrupt");
        let hw = hardware();
        fs::create_dir_all(&fx.dir).unwrap();
        fs::write(fx.path(), "not json").unwrap();
        let mut next = VoiceChatMute::new(&hw, fx.path());
        assert!(next.recover_from_crash());
        assert!(!fx.path().exists());
    }

    #[test]
    fn test_mute_is_separate_from_dictation() {
        let fx = Fixture::new("test-mute");
        let hw = hardware();
        let mut mute = VoiceChatMute::new(&hw, fx.path());
        mute.configure(
            config("BH_UID", "BlackHole 2ch"),
            SYSTEM_DEFAULT_DEVICE_LABEL,
        );

        assert_eq!(mute.engage_for_test("BH_UID"), EngageOutcome::Muted(1));
        // The poll's reconcile must not end a test mute.
        mute.reconcile(false);
        assert!(hw.muted(2, ELEMENT_MAIN));
        assert!(mute.release(MuteOwner::Test));
        assert!(!hw.muted(2, ELEMENT_MAIN));

        // A dictation takes over from a running test without freezing the
        // test's mute as the "previous" state.
        mute.engage_for_test("BH_UID");
        assert_eq!(mute.engage_for_dictation(), EngageOutcome::Muted(1));
        mute.reconcile(false);
        assert!(!hw.muted(2, ELEMENT_MAIN));

        // No test while a dictation holds the mute.
        mute.engage_for_dictation();
        assert_eq!(mute.engage_for_test("BH_UID"), EngageOutcome::Failed);
        assert!(mute.release_all());
        assert!(!hw.muted(2, ELEMENT_MAIN));

        // Testing the dictation microphone is refused.
        assert_eq!(
            mute.engage_for_test("MIC_UID"),
            EngageOutcome::IsRecordingDevice
        );
    }

    #[test]
    fn list_devices_reports_mute_capability() {
        let fx = Fixture::new("list");
        let hw = hardware();
        hw.add(7, "AGG_UID", "Aggregate", &[]);
        let mut mute = VoiceChatMute::new(&hw, fx.path());
        mute.configure(MuteConfig::default(), SYSTEM_DEFAULT_DEVICE_LABEL);
        let devices = mute.list_devices();
        assert_eq!(devices.len(), 3);
        let aggregate = devices.iter().find(|d| d.uid == "AGG_UID").unwrap();
        assert!(!aggregate.can_mute);
        let mic = devices.iter().find(|d| d.uid == "MIC_UID").unwrap();
        assert!(mic.is_recording_device);
    }
}
