use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum StartupBehavior {
    #[default]
    AskOnFirstLaunch,
    LaunchAtLogin,
    ManualLaunch,
}

impl StartupBehavior {
    pub const ALL: [Self; 3] = [
        Self::AskOnFirstLaunch,
        Self::LaunchAtLogin,
        Self::ManualLaunch,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::AskOnFirstLaunch => "Ask on first launch",
            Self::LaunchAtLogin => "Launch at login",
            Self::ManualLaunch => "Launch manually only",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum TriggerMode {
    #[default]
    PushToTalk,
    Toggle,
}

impl TriggerMode {
    pub const ALL: [Self; 2] = [Self::PushToTalk, Self::Toggle];

    pub fn label(self) -> &'static str {
        match self {
            Self::PushToTalk => "Push-to-talk",
            Self::Toggle => "Toggle",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum WaveformStyle {
    #[default]
    CenteredBars,
    Line,
    Envelope,
}

impl WaveformStyle {
    pub const ALL: [Self; 3] = [Self::CenteredBars, Self::Line, Self::Envelope];

    pub fn label(self) -> &'static str {
        match self {
            Self::CenteredBars => "Centered bars",
            Self::Line => "Line",
            Self::Envelope => "Envelope",
        }
    }
}

impl<'de> serde::Deserialize<'de> for WaveformStyle {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.as_str() {
            "centered_bars" => Self::CenteredBars,
            "line" => Self::Line,
            "envelope" => Self::Envelope,
            _ => Self::default(),
        })
    }
}

/// Size step of the recording indicator, toasts included (#117, part of #10).
/// Fonts and every measurement of the indicator grow together with
/// [`Self::factor`].
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum RecordingIndicatorSize {
    #[default]
    Normal,
    Large,
    Xlarge,
}

impl RecordingIndicatorSize {
    pub const ALL: [Self; 3] = [Self::Normal, Self::Large, Self::Xlarge];

    pub fn factor(self) -> f64 {
        match self {
            Self::Normal => 1.0,
            Self::Large => 1.5,
            Self::Xlarge => 2.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Large => "Large",
            Self::Xlarge => "Extra large",
        }
    }
}

impl<'de> serde::Deserialize<'de> for RecordingIndicatorSize {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.as_str() {
            "large" => Self::Large,
            "xlarge" => Self::Xlarge,
            _ => Self::Normal,
        })
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum WaveformColor {
    #[default]
    Accent,
    Blue,
    Green,
    Teal,
    Orange,
    Red,
    Pink,
    Purple,
}

impl WaveformColor {
    pub const ALL: [Self; 8] = [
        Self::Accent,
        Self::Blue,
        Self::Green,
        Self::Teal,
        Self::Orange,
        Self::Red,
        Self::Pink,
        Self::Purple,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Accent => "System accent",
            Self::Blue => "Blue",
            Self::Green => "Green",
            Self::Teal => "Teal",
            Self::Orange => "Orange",
            Self::Red => "Red",
            Self::Pink => "Pink",
            Self::Purple => "Purple",
        }
    }
}

impl<'de> serde::Deserialize<'de> for WaveformColor {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Ok(match raw.as_str() {
            "accent" => Self::Accent,
            "blue" => Self::Blue,
            "green" => Self::Green,
            "teal" => Self::Teal,
            "orange" => Self::Orange,
            "red" => Self::Red,
            "pink" => Self::Pink,
            "purple" => Self::Purple,
            _ => Self::default(),
        })
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum TranscriptionBackend {
    #[default]
    Parakeet,
    Whisper,
    /// Audio is sent to a cloud speech-to-text API; the model is chosen in
    /// [`AppSettings::cloud_transcription`].
    Cloud,
    /// Cohere Transcribe 2 through Core ML, experimental (#71). Apple Silicon.
    Cohere,
}

impl TranscriptionBackend {
    pub fn label(self) -> &'static str {
        match self {
            Self::Parakeet => "Parakeet Ultra",
            Self::Whisper => "OpenAI Whisper",
            Self::Cloud => "Cloud transcription",
            Self::Cohere => COHERE_DISPLAY_LABEL,
        }
    }
}

/// Name of Cohere Transcribe 2 in the UI.
pub const COHERE_DISPLAY_LABEL: &str = "Cohere Transcribe 2";

/// Download size of the files TorroWhisper uses: FP16 encoder (3.95 GB),
/// decoder and cross-attention model (0.3 GB).
pub const COHERE_SIZE_BYTES: u64 = 4_260_000_000;

/// FluidAudio's cache directory of Cohere Transcribe 2, below
/// `~/Library/Application Support/FluidAudio/Models/`.
pub const COHERE_CACHE_DIR: &str = "cohere-transcribe-2.0";

/// Languages Cohere Transcribe 2 supports, besides automatic detection.
pub const COHERE_LANGUAGES: [&str; 14] = [
    "ar", "de", "el", "en", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt", "vi", "zh",
];

/// Providers that offer cloud speech-to-text. Both accept a multipart upload
/// at `/v1/audio/transcriptions` with a bearer key; they differ in the fields
/// for language and vocabulary (see `torrowhisper-bridge::cloud_transcription`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum CloudTranscriptionProvider {
    OpenAi,
    /// Mistral AI (EU). Uses the same Keychain key as Mistral post-processing.
    Mistral,
}

impl CloudTranscriptionProvider {
    pub fn label(self) -> &'static str {
        match self {
            Self::OpenAi => "OpenAI",
            Self::Mistral => "Mistral",
        }
    }

    /// The Keychain slot this provider's key lives in. Shared with the
    /// post-processing backend of the same vendor, so one key covers both.
    pub fn llm_backend(self) -> LlmBackendKind {
        match self {
            Self::OpenAi => LlmBackendKind::OpenAi,
            Self::Mistral => LlmBackendKind::Mistral,
        }
    }
}

/// One entry of the cloud transcription catalog as shown in the model manager.
/// `has_key` is a boolean only; the key itself never crosses the FFI boundary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudTranscriptionModelDto {
    pub provider: CloudTranscriptionProvider,
    pub model_name: String,
    pub label: String,
    pub has_key: bool,
}

/// A cloud transcription model selected by the user. Its API key lives in the
/// Keychain slot of the matching provider, never in `settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudTranscriptionModel {
    pub provider: CloudTranscriptionProvider,
    pub model_name: String,
}

/// Curated cloud transcription models as `(provider, model_name, label)`, in
/// display order. Model names are the exact API IDs from the provider docs.
pub const CLOUD_TRANSCRIPTION_CATALOG: &[(CloudTranscriptionProvider, &str, &str)] = &[
    // OpenAI's recommended file-transcription model; takes `keywords[]` and
    // `languages[]` instead of `prompt` and `language`.
    (
        CloudTranscriptionProvider::OpenAi,
        "gpt-transcribe",
        "GPT Transcribe",
    ),
    // Mistral's most accurate offline model (Voxtral 3, about $0.004/min).
    (
        CloudTranscriptionProvider::Mistral,
        "voxtral-small-transcribe-3",
        "Voxtral Small Transcribe 3",
    ),
    (
        CloudTranscriptionProvider::OpenAi,
        "gpt-4o-transcribe",
        "GPT-4o Transcribe",
    ),
    (
        CloudTranscriptionProvider::OpenAi,
        "gpt-4o-mini-transcribe",
        "GPT-4o mini Transcribe",
    ),
    (
        CloudTranscriptionProvider::OpenAi,
        "whisper-1",
        "Whisper (OpenAI API)",
    ),
];

/// How strongly a model is recommended. Settings and the model manager group
/// their lists by tier, in this order (#67).
#[derive(
    Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum ModelTier {
    /// Our default for this platform.
    Recommended,
    /// Released, tested by us, supported long term.
    #[default]
    Stable,
    /// Upstream beta or barely tested by us; may change or go away.
    Experimental,
    /// Superseded by a better model; still usable and downloadable.
    Deprecated,
}

/// Parakeet models FluidAudio runs on Apple Silicon through Core ML.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum ParakeetModel {
    /// moondream's post-training of NVIDIA Parakeet TDT v3: same 25 languages
    /// and speed, fewer errors.
    ///
    /// Also reads the former `v3`: Parakeet TDT v3 was removed (it had been
    /// deprecated since 0.11 with Ultra as its successor), and settings that
    /// still name it move to Ultra instead of failing to load.
    #[default]
    #[serde(alias = "v3")]
    Ultra,
    /// 2-bit re-training of TDT v3, about 220 MB; needs macOS 15.
    Redux,
    /// English-only predecessor of TDT v3.
    V2,
}

/// FluidAudio's cache directory of the removed Parakeet TDT v3, below
/// `~/Library/Application Support/FluidAudio/Models/`. TorroWhisper no longer
/// loads it; Settings offers to delete it while it is still on disk.
pub const PARAKEET_V3_LEGACY_CACHE_DIR: &str = "parakeet-tdt-0.6b-v3";

/// Approximate size of [`PARAKEET_V3_LEGACY_CACHE_DIR`], for the UI.
pub const PARAKEET_V3_LEGACY_SIZE_BYTES: u64 = 460_000_000;

impl ParakeetModel {
    pub const ALL: [Self; 3] = [Self::Ultra, Self::Redux, Self::V2];

    pub fn display_label(self) -> &'static str {
        match self {
            Self::Ultra => "Parakeet Ultra",
            Self::Redux => "Parakeet Redux",
            Self::V2 => "Parakeet TDT v2",
        }
    }

    pub fn tier(self) -> ModelTier {
        match self {
            Self::Ultra => ModelTier::Recommended,
            Self::Redux | Self::V2 => ModelTier::Experimental,
        }
    }

    /// Directory FluidAudio caches the model in, below
    /// `~/Library/Application Support/FluidAudio/Models/`.
    pub fn cache_dir_name(self) -> &'static str {
        match self {
            Self::Ultra => "parakeet-ultra",
            Self::Redux => "parakeet-redux",
            Self::V2 => "parakeet-tdt-0.6b-v2",
        }
    }

    /// Approximate size on disk, for the UI.
    pub fn approx_size_bytes(self) -> u64 {
        match self {
            Self::Ultra => 630_000_000,
            Self::Redux => 220_000_000,
            Self::V2 => 460_000_000,
        }
    }

    /// Oldest macOS major version the model runs on.
    pub fn min_macos_major(self) -> u32 {
        match self {
            Self::Redux => 15,
            Self::Ultra | Self::V2 => 14,
        }
    }

    /// Which Parakeet model to use: the user's choice, otherwise the
    /// recommended one. Installations from before the choice existed ran
    /// Parakeet TDT v3; since v3 was removed they get Ultra too and download it
    /// like on any model switch.
    pub fn effective(chosen: Option<Self>) -> Self {
        chosen.unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum ModelPreset {
    Tiny,
    Light,
    #[default]
    Standard,
    LargeV3TurboQ5_0,
    Quality,
    LargeV3Turbo,
    LargeV3,
}

impl ModelPreset {
    pub const ALL: [Self; 7] = [
        Self::Tiny,
        Self::Light,
        Self::Standard,
        Self::Quality,
        Self::LargeV3TurboQ5_0,
        Self::LargeV3Turbo,
        Self::LargeV3,
    ];

    /// Whisper Large v3 Turbo Q5_0 is the recommendation where Parakeet cannot
    /// run (Intel); on Apple Silicon every Whisper preset is a stable
    /// alternative to Parakeet.
    pub fn tier(self, parakeet_supported: bool) -> ModelTier {
        if !parakeet_supported && self == Self::LargeV3TurboQ5_0 {
            ModelTier::Recommended
        } else {
            ModelTier::Stable
        }
    }

    /// Short name of the Whisper model: [`Self::display_label`] without the
    /// "Whisper" prefix and the size, so both always name the same model.
    pub fn label(self) -> &'static str {
        match self {
            Self::Tiny => "Tiny",
            Self::Light => "Base",
            Self::Standard => "Small",
            Self::LargeV3TurboQ5_0 => "Large v3 Turbo Q5_0",
            Self::Quality => "Medium",
            Self::LargeV3Turbo => "Large v3 Turbo",
            Self::LargeV3 => "Large v3",
        }
    }

    pub fn display_label(self) -> &'static str {
        match self {
            Self::Tiny => "Whisper Tiny (78 MB)",
            Self::Light => "Whisper Base (148 MB)",
            Self::Standard => "Whisper Small (488 MB)",
            Self::Quality => "Whisper Medium (1.5 GB)",
            Self::LargeV3TurboQ5_0 => "Whisper Large v3 Turbo Q5_0 (574 MB)",
            Self::LargeV3Turbo => "Whisper Large v3 Turbo (1.6 GB)",
            Self::LargeV3 => "Whisper Large v3 (3.1 GB)",
        }
    }

    pub fn whisper_model(self) -> &'static str {
        match self {
            Self::Tiny => "tiny",
            Self::Light => "base",
            Self::Standard => "small",
            Self::LargeV3TurboQ5_0 => "large-v3-turbo-q5_0",
            Self::Quality => "medium",
            Self::LargeV3Turbo => "large-v3-turbo",
            Self::LargeV3 => "large-v3",
        }
    }

    pub fn default_filename(self) -> &'static str {
        match self {
            Self::Tiny => "ggml-tiny.bin",
            Self::Light => "ggml-base.bin",
            Self::Standard => "ggml-small.bin",
            Self::LargeV3TurboQ5_0 => "ggml-large-v3-turbo-q5_0.bin",
            Self::Quality => "ggml-medium.bin",
            Self::LargeV3Turbo => "ggml-large-v3-turbo.bin",
            Self::LargeV3 => "ggml-large-v3.bin",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Tiny => "Tiny model for very weak machines with minimal latency.",
            Self::Light => "Small local model for weaker machines with quick response.",
            Self::Standard => "Mid-size local model — solid default for daily use and accuracy.",
            Self::LargeV3TurboQ5_0 => {
                "Quantized Turbo variant: large-v3 quality at a compact size."
            }
            Self::Quality => "Large local model with higher accuracy — needs more CPU/RAM.",
            Self::LargeV3Turbo => {
                "Fast Large-v3 Turbo with high accuracy — great balance for recent Macs."
            }
            Self::LargeV3 => "Maximum accuracy. Large download and high RAM demand.",
        }
    }

    pub fn download_url(self) -> &'static str {
        match self {
            Self::Tiny => "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin",
            Self::Light => {
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin"
            }
            Self::Standard => {
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin"
            }
            Self::LargeV3TurboQ5_0 => {
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin"
            }
            Self::Quality => {
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-medium.bin"
            }
            Self::LargeV3Turbo => {
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin"
            }
            Self::LargeV3 => {
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3.bin"
            }
        }
    }

    pub fn download_size_bytes(self) -> u64 {
        match self {
            Self::Tiny => 77_691_713,
            Self::Light => 147_951_465,
            Self::Standard => 487_601_967,
            Self::LargeV3TurboQ5_0 => 574_041_195,
            Self::Quality => 1_533_763_059,
            Self::LargeV3Turbo => 1_624_555_275,
            Self::LargeV3 => 3_095_033_483,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum LlmPreset {
    /// Gemma 4 E2B as Google's official quantization-aware-trained Q4_0 file.
    SmallQat,
    /// Gemma 4 E4B, QAT Q4_0 — the recommended downloadable model.
    #[default]
    MediumQat,
    /// Gemma 4 12B, QAT Q4_0 — best quality among the downloads.
    LargeQat,
    /// Gemma 4 E2B as bartowski's Q4_K_M, used up to 0.10. Deprecated (#62);
    /// the serde names of these three stay unchanged so existing settings
    /// keep pointing at the files their users already downloaded.
    Small,
    /// Gemma 4 E4B as bartowski's Q4_K_M, used up to 0.10. Deprecated.
    Medium,
    /// Gemma 4 26B-A4B as bartowski's Q4_K_M, used up to 0.10. Deprecated:
    /// the 12B comes close in quality at 40 % of the size.
    Large,
}

impl LlmPreset {
    pub const ALL: [Self; 6] = [
        Self::SmallQat,
        Self::MediumQat,
        Self::LargeQat,
        Self::Small,
        Self::Medium,
        Self::Large,
    ];

    /// Also the token in registry ids (`local_preset:<label>`); must stay
    /// stable and match `LlmPreset.stableToken` in Swift.
    pub fn label(self) -> &'static str {
        match self {
            Self::SmallQat => "SmallQat",
            Self::MediumQat => "MediumQat",
            Self::LargeQat => "LargeQat",
            Self::Small => "Small",
            Self::Medium => "Medium",
            Self::Large => "Large",
        }
    }

    pub fn display_label(self) -> &'static str {
        match self {
            Self::SmallQat => "Gemma 4 E2B (3.3 GB)",
            Self::MediumQat => "Gemma 4 E4B (5.2 GB)",
            Self::LargeQat => "Gemma 4 12B (7.0 GB)",
            Self::Small => "Gemma 4 E2B Q4_K_M (3.5 GB)",
            Self::Medium => "Gemma 4 E4B Q4_K_M (5.4 GB)",
            Self::Large => "Gemma 4 26B (17 GB)",
        }
    }

    pub fn default_filename(self) -> &'static str {
        match self {
            Self::SmallQat => "gemma-4-E2B_q4_0-it.gguf",
            Self::MediumQat => "gemma-4-E4B_q4_0-it.gguf",
            Self::LargeQat => "gemma-4-12b-it-qat-q4_0.gguf",
            Self::Small => "google_gemma-4-E2B-it-Q4_K_M.gguf",
            Self::Medium => "google_gemma-4-E4B-it-Q4_K_M.gguf",
            Self::Large => "google_gemma-4-26B-A4B-it-Q4_K_M.gguf",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::SmallQat => {
                "Small language model (Gemma 4 E2B, Google QAT). Fast and lean, runs on 8 GB of RAM."
            }
            Self::MediumQat => {
                "Mid-size language model (Gemma 4 E4B, Google QAT) — solid default for 16 GB of RAM or more."
            }
            Self::LargeQat => {
                "Large language model (Gemma 4 12B, Google QAT) with the best quality among the downloads — 16 GB of RAM or more."
            }
            Self::Small => "Previous Gemma 4 E2B file. Replaced by the Google QAT version.",
            Self::Medium => "Previous Gemma 4 E4B file. Replaced by the Google QAT version.",
            Self::Large => {
                "Gemma 4 26B A4B (Mixture-of-Experts), needs 32 GB of RAM. Replaced by Gemma 4 12B."
            }
        }
    }

    pub fn approx_size_label(self) -> &'static str {
        match self {
            Self::SmallQat => "approx. 3.3 GB",
            Self::MediumQat => "approx. 5.2 GB",
            Self::LargeQat => "approx. 7.0 GB",
            Self::Small => "approx. 3.5 GB",
            Self::Medium => "approx. 5.4 GB",
            Self::Large => "approx. 17 GB",
        }
    }

    pub fn approx_ram_mb(self) -> u64 {
        match self {
            Self::SmallQat | Self::Small => 4_096,
            Self::MediumQat | Self::Medium => 8_192,
            Self::LargeQat => 12_288,
            Self::Large => 20_480,
        }
    }

    /// E4B QAT is the recommended download; the bartowski files and the 26B
    /// are deprecated in favour of Google's QAT files (#62, #67).
    pub fn tier(self, _parakeet_supported: bool) -> ModelTier {
        match self {
            Self::MediumQat => ModelTier::Recommended,
            Self::SmallQat | Self::LargeQat => ModelTier::Stable,
            Self::Small | Self::Medium | Self::Large => ModelTier::Deprecated,
        }
    }

    /// The model that replaces a deprecated one.
    pub fn successor(self) -> Option<Self> {
        match self {
            Self::Small => Some(Self::SmallQat),
            Self::Medium => Some(Self::MediumQat),
            Self::Large => Some(Self::LargeQat),
            Self::SmallQat | Self::MediumQat | Self::LargeQat => None,
        }
    }

    pub fn context_size(self) -> u32 {
        match self {
            Self::SmallQat | Self::MediumQat | Self::Small | Self::Medium => 2_048,
            Self::LargeQat | Self::Large => 4_096,
        }
    }

    /// Download URLs are pinned to a repository commit, so the file (and with
    /// it the expected size below) cannot change underneath us — bartowski
    /// re-uploaded the Q4_K_M files once, which made every later download fail
    /// the size check.
    pub fn download_url(self) -> &'static str {
        match self {
            Self::SmallQat => {
                "https://huggingface.co/google/gemma-4-E2B-it-qat-q4_0-gguf/resolve/675cff42a74c774d6cb76f76d8eacb49b48c9b93/gemma-4-E2B_q4_0-it.gguf"
            }
            Self::MediumQat => {
                "https://huggingface.co/google/gemma-4-E4B-it-qat-q4_0-gguf/resolve/4b4a2c1d584be7264f87aac328a1bc739ce81b6c/gemma-4-E4B_q4_0-it.gguf"
            }
            Self::LargeQat => {
                "https://huggingface.co/google/gemma-4-12B-it-qat-q4_0-gguf/resolve/29d097773436b69ff9feafd636ab4cf873786537/gemma-4-12b-it-qat-q4_0.gguf"
            }
            Self::Small => {
                "https://huggingface.co/bartowski/google_gemma-4-E2B-it-GGUF/resolve/81012ba3538e061d5ee003f11f25335b17f82e2d/google_gemma-4-E2B-it-Q4_K_M.gguf"
            }
            Self::Medium => {
                "https://huggingface.co/bartowski/google_gemma-4-E4B-it-GGUF/resolve/029e94146666900b08caf49a3b47b413dfa8ec66/google_gemma-4-E4B-it-Q4_K_M.gguf"
            }
            Self::Large => {
                "https://huggingface.co/bartowski/google_gemma-4-26B-A4B-it-GGUF/resolve/10f3b41bcf8d3047f4e136e7197ffc2dd1654c9d/google_gemma-4-26B-A4B-it-Q4_K_M.gguf"
            }
        }
    }

    /// Exact size of the file at the pinned `download_url`.
    pub fn download_size_bytes(self) -> u64 {
        self.accepted_sizes()[0]
    }

    /// Sizes a file on disk may have and still be intact: the pinned download
    /// first, then earlier uploads of the same file that users downloaded
    /// before the URLs were pinned.
    pub fn accepted_sizes(self) -> &'static [u64] {
        match self {
            Self::SmallQat => &[3_349_516_256],
            Self::MediumQat => &[5_154_941_280],
            Self::LargeQat => &[6_975_879_296],
            Self::Small => &[3_462_680_032, 3_462_678_272, 3_462_677_760],
            Self::Medium => &[5_405_170_144, 5_405_167_904],
            Self::Large => &[17_035_039_872, 17_035_037_632],
        }
    }
}

pub const LEGACY_LLM_FILENAMES: &[&str] = &[
    "Qwen2.5-1.5B-Instruct-Q4_K_M.gguf",
    "Qwen2.5-3B-Instruct-Q4_K_M.gguf",
    "Qwen2.5-7B-Instruct-Q4_K_M.gguf",
    "google_gemma-3-1b-it-Q4_K_M.gguf",
    "google_gemma-3-4b-it-Q4_K_M.gguf",
    "google_gemma-3-12b-it-Q4_K_M.gguf",
];

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum ProviderKind {
    #[default]
    LocalWhisper,
    Ollama,
    LmStudio,
}

impl ProviderKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::LocalWhisper => "Local Whisper",
            Self::Ollama => "Ollama",
            Self::LmStudio => "LM Studio",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum PostProcessingBackend {
    #[default]
    Local,
    Ollama,
    LmStudio,
}

impl PostProcessingBackend {
    pub const ALL: [Self; 3] = [Self::Local, Self::Ollama, Self::LmStudio];

    pub fn label(self) -> &'static str {
        match self {
            Self::Local => "Local model",
            Self::Ollama => "Ollama",
            Self::LmStudio => "LM Studio",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExternalProviderSettings {
    pub endpoint: String,
    pub model_name: String,
}

impl ExternalProviderSettings {
    pub fn ollama_defaults() -> Self {
        Self {
            endpoint: "http://127.0.0.1:11434".to_owned(),
            model_name: "whisper".to_owned(),
        }
    }

    pub fn lm_studio_defaults() -> Self {
        Self {
            endpoint: "http://127.0.0.1:1234".to_owned(),
            model_name: "openai/whisper-small".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CustomLlmSource {
    LocalPath { path: String },
    DownloadUrl { url: String, filename: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomLlmModel {
    pub id: String,
    pub name: String,
    pub source: CustomLlmSource,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PostProcessingChoice {
    LocalPreset { preset: LlmPreset },
    LocalCustom { id: String },
    Ollama { model_name: String },
    LmStudio { model_name: String },
}

/// The concrete cloud vendor behind an OpenAI-compatible Chat-Completions API.
/// All four speak the same wire format and differ only in base URL and which
/// Keychain API key they use.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum OpenAiCompatibleProvider {
    OpenAi,
    Mistral,
    DeepSeek,
    Grok,
}

/// Which backend serves a given model. Distinguishes the individual cloud
/// vendors (not just "OpenAI-compatible") because each one has its own API key
/// in the Keychain.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum LlmBackendKind {
    AppleFoundation,
    LocalGguf,
    Ollama,
    LmStudio,
    OpenAi,
    Mistral,
    DeepSeek,
    Grok,
    Anthropic,
    Gemini,
}

impl LlmBackendKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::AppleFoundation => "Apple Foundation Models",
            Self::LocalGguf => "local model",
            Self::Ollama => "Ollama",
            Self::LmStudio => "LM Studio",
            Self::OpenAi => "OpenAI",
            Self::Mistral => "Mistral",
            Self::DeepSeek => "DeepSeek",
            Self::Grok => "Grok (xAI)",
            Self::Anthropic => "Anthropic",
            Self::Gemini => "Gemini",
        }
    }

    /// Cloud backends require an API key (stored in the Keychain).
    pub fn is_cloud(self) -> bool {
        matches!(
            self,
            Self::OpenAi
                | Self::Mistral
                | Self::DeepSeek
                | Self::Grok
                | Self::Anthropic
                | Self::Gemini
        )
    }
}

impl OpenAiCompatibleProvider {
    pub fn backend_kind(self) -> LlmBackendKind {
        match self {
            Self::OpenAi => LlmBackendKind::OpenAi,
            Self::Mistral => LlmBackendKind::Mistral,
            Self::DeepSeek => LlmBackendKind::DeepSeek,
            Self::Grok => LlmBackendKind::Grok,
        }
    }
}

/// Backend-independent identity of a language model that any feature
/// can reference. Replaces the scattered
/// [`PostProcessingChoice`] dispatch with a single typed reference that the
/// provider layer (`bridge::llm::provider_for`) turns into a runnable provider.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LlmModelRef {
    AppleSystem,
    LocalPreset {
        preset: LlmPreset,
    },
    LocalCustom {
        id: String,
    },
    Ollama {
        model_name: String,
    },
    LmStudio {
        model_name: String,
    },
    /// OpenAI / Mistral / DeepSeek / Grok — one wire format, different vendor.
    OpenAiCompatible {
        provider: OpenAiCompatibleProvider,
        model_name: String,
    },
    Anthropic {
        model_name: String,
    },
    Gemini {
        model_name: String,
    },
}

impl LlmModelRef {
    pub fn backend_kind(&self) -> LlmBackendKind {
        match self {
            Self::AppleSystem => LlmBackendKind::AppleFoundation,
            Self::LocalPreset { .. } | Self::LocalCustom { .. } => LlmBackendKind::LocalGguf,
            Self::Ollama { .. } => LlmBackendKind::Ollama,
            Self::LmStudio { .. } => LlmBackendKind::LmStudio,
            Self::OpenAiCompatible { provider, .. } => provider.backend_kind(),
            Self::Anthropic { .. } => LlmBackendKind::Anthropic,
            Self::Gemini { .. } => LlmBackendKind::Gemini,
        }
    }

    pub fn is_cloud(&self) -> bool {
        self.backend_kind().is_cloud()
    }

    pub fn requires_api_key(&self) -> bool {
        self.is_cloud()
    }

    /// Stable, human-readable identifier used as a UI selection token and as the
    /// registry key, e.g. `local_preset:medium`, `ollama:llama3.1`,
    /// `openai:gpt-4o-mini`, `anthropic:claude-opus-4-8`.
    pub fn stable_id(&self) -> String {
        match self {
            Self::AppleSystem => "apple_foundation:system".to_owned(),
            Self::LocalPreset { preset } => format!("local_preset:{}", preset.label()),
            Self::LocalCustom { id } => format!("local_custom:{id}"),
            Self::Ollama { model_name } => format!("ollama:{model_name}"),
            Self::LmStudio { model_name } => format!("lmstudio:{model_name}"),
            Self::OpenAiCompatible {
                provider,
                model_name,
            } => format!("{}:{model_name}", provider.backend_kind().label_id()),
            Self::Anthropic { model_name } => format!("anthropic:{model_name}"),
            Self::Gemini { model_name } => format!("gemini:{model_name}"),
        }
    }
}

impl LlmBackendKind {
    /// Lowercase token form used in [`LlmModelRef::stable_id`].
    fn label_id(self) -> &'static str {
        match self {
            Self::AppleFoundation => "apple_foundation",
            Self::LocalGguf => "local",
            Self::Ollama => "ollama",
            Self::LmStudio => "lmstudio",
            Self::OpenAi => "openai",
            Self::Mistral => "mistral",
            Self::DeepSeek => "deepseek",
            Self::Grok => "grok",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
        }
    }
}

impl From<PostProcessingChoice> for LlmModelRef {
    fn from(choice: PostProcessingChoice) -> Self {
        match choice {
            PostProcessingChoice::LocalPreset { preset } => Self::LocalPreset { preset },
            PostProcessingChoice::LocalCustom { id } => Self::LocalCustom { id },
            PostProcessingChoice::Ollama { model_name } => Self::Ollama { model_name },
            PostProcessingChoice::LmStudio { model_name } => Self::LmStudio { model_name },
        }
    }
}

/// Whether a cloud backend currently has an API key stored in the Keychain.
/// Returned by the FFI key-status endpoint — only the boolean crosses the
/// boundary, never the secret itself.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiKeyStatusDto {
    pub backend: LlmBackendKind,
    pub has_key: bool,
}

/// Availability of a model in the unified registry.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LlmAvailability {
    /// Local file present + valid, or cloud key present.
    Ready,
    /// Local preset/custom not on disk yet (can be downloaded).
    Downloadable,
    /// A download is in progress.
    Downloading,
    /// Local file failed the GGUF integrity check.
    Corrupt,
    /// Cloud backend with no API key configured.
    NeedsApiKey,
    /// System-provided model is unavailable on this Mac or in its current
    /// Apple Intelligence configuration. It cannot be downloaded by the app.
    Unavailable,
}

/// One entry in the unified model registry that the UI and plugins query.
/// Post-processing picks a model from this single list, so a model that is
/// already downloaded is offered once and reused — never re-downloaded.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LlmRegistryEntryDto {
    /// Canonical selection token ([`LlmModelRef::stable_id`]).
    pub stable_id: String,
    pub model_ref: LlmModelRef,
    pub backend_kind: LlmBackendKind,
    pub display_name: String,
    /// Secondary line: size / quant / "Cloud · needs API key".
    pub detail: String,
    pub availability: LlmAvailability,
    /// Whether the user enabled this model app-wide ([`AppSettings::enabled_model_ids`]).
    /// Literal membership — the "empty = show all" fallback lives in the consuming
    /// pickers (post-processing), not here, so the management UI reflects the
    /// true toggle state.
    #[serde(default)]
    pub enabled: bool,
    /// Download progress in basis points (0..=10000) when downloading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress_basis_points: Option<u16>,
}

/// Built-in pipeline stage identifiers. Plugin stages use `plugin:<id>.<name>`.
pub const STAGE_DICTIONARY: &str = "dictionary";
pub const STAGE_AUTO_CORRECT: &str = "auto_correct";
pub const STAGE_LLM: &str = "llm";

/// What a mode does with the transcript: insert it (dictation) or feed it to a
/// chat LLM (chat). Introduced now so the chat plugin (#17) is non-breaking.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ModeKind {
    #[default]
    Dictation,
    Chat,
}

/// One ordered step in a mode's post-processing pipeline. `config` is opaque
/// per-stage JSON (e.g. `{"mode":"llm"}` for auto-correct); plugin stages use
/// it freely.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PipelineStepConfig {
    pub stage_id: String,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub config: serde_json::Value,
}

impl Default for PipelineStepConfig {
    fn default() -> Self {
        Self {
            stage_id: String::new(),
            enabled: true,
            config: serde_json::Value::Null,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ProcessingMode {
    pub id: String,
    pub name: String,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_processing_choice: Option<PostProcessingChoice>,
    #[serde(default = "default_dictionary_enabled")]
    pub dictionary_enabled: bool,
    /// dictation | chat. Drives whether the result is inserted or sent to the
    /// chat LLM (chat is wired in #17).
    #[serde(default)]
    pub kind: ModeKind,
    /// Ordered post-processing pipeline. Empty = synthesized from the legacy
    /// `dictionary_enabled` + post-processing settings in `normalize()`.
    #[serde(default)]
    pub pipeline: Vec<PipelineStepConfig>,
}

fn default_dictionary_enabled() -> bool {
    true
}

impl ProcessingMode {
    pub fn cleanup() -> Self {
        Self {
            id: "cleanup".to_owned(),
            name: "Cleanup".to_owned(),
            prompt: "Fix punctuation, capitalization, and obvious recognition errors in the dictated text without changing its content. Return only the cleaned-up text.".to_owned(),
            post_processing_choice: None,
            dictionary_enabled: true,
            kind: ModeKind::Dictation,
            pipeline: Vec::new(),
        }
    }

    /// Synthesizes the default pipeline from the legacy fields when none is set,
    /// preserving the established order: dictionary → auto-correct(off) → LLM.
    /// Keeps existing users on identical behaviour while exposing the steps.
    pub fn synthesized_pipeline(&self, post_processing_enabled: bool) -> Vec<PipelineStepConfig> {
        vec![
            PipelineStepConfig {
                stage_id: STAGE_DICTIONARY.to_owned(),
                enabled: self.dictionary_enabled,
                config: serde_json::Value::Null,
            },
            PipelineStepConfig {
                stage_id: STAGE_AUTO_CORRECT.to_owned(),
                enabled: false,
                config: serde_json::json!({ "mode": "off" }),
            },
            PipelineStepConfig {
                stage_id: STAGE_LLM.to_owned(),
                enabled: post_processing_enabled,
                config: serde_json::Value::Null,
            },
        ]
    }
}

impl Default for ProcessingMode {
    fn default() -> Self {
        Self::cleanup()
    }
}

/// A stage available to the per-mode pipeline editor (built-in or plugin).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StageCatalogEntryDto {
    pub stage_id: String,
    pub display_name: String,
    pub is_configurable: bool,
    pub is_plugin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DictionaryEntry {
    pub id: String,
    pub pattern: String,
    pub replacement: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
}

impl Default for DictionaryEntry {
    fn default() -> Self {
        Self {
            id: String::new(),
            pattern: String::new(),
            replacement: String::new(),
            case_sensitive: false,
            whole_word: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
#[derive(Default)]
pub struct HistoryEntry {
    pub id: String,
    pub text: String,
    pub timestamp: i64,
    pub mode_id: String,
    pub mode_name: String,
    pub was_cancelled: bool,
}

pub const HISTORY_MAX_ENTRIES_DEFAULT: u32 = 100;
pub const HISTORY_MAX_ENTRIES_MIN: u32 = 10;
pub const HISTORY_MAX_ENTRIES_LIMIT: u32 = 1000;

fn default_history_enabled() -> bool {
    true
}

fn default_history_max_entries() -> u32 {
    HISTORY_MAX_ENTRIES_DEFAULT
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
#[derive(Default)]
pub struct PreferredDevice {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<String>,
    pub last_selected_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppSettings {
    pub onboarding_completed: bool,
    pub startup_behavior: StartupBehavior,
    pub input_device_name: String,
    pub preferred_input_devices: Vec<PreferredDevice>,
    pub auto_switch_mic_on_hotplug: bool,
    pub show_mic_switch_notifications: bool,
    pub hotkey: String,
    pub trigger_mode: TriggerMode,
    /// System output volume while recording, relative to the volume that was
    /// active when the recording started. `100` leaves it unchanged; `0` mutes.
    pub recording_output_volume_percent: u32,
    /// Mute the input of another voice chat (e.g. a virtual loopback device
    /// that the ChatGPT desktop app records from) while dictating (#106).
    /// TorroWhisper sets `kAudioDevicePropertyMute` on that device itself;
    /// it never runs user-supplied commands.
    pub mute_voice_chat_while_dictating: bool,
    /// Core Audio UID of the voice-chat input device to mute (#106). Looked
    /// up first; `voice_chat_input_device_name` is the fallback.
    pub voice_chat_input_device_uid: Option<String>,
    /// Display name of the voice-chat input device, also used as lookup
    /// fallback when the UID is missing or no longer present (#106).
    pub voice_chat_input_device_name: String,
    pub transcription_language: String,
    pub insert_text_automatically: bool,
    pub insert_delay_ms: u32,
    pub restore_clipboard_after_insert: bool,
    /// Leave every transcript in the clipboard, also after a successful
    /// insert (and when auto-insert is off). Overrides
    /// `restore_clipboard_after_insert`. Without it the clipboard is only used
    /// as a fallback when no text field has focus.
    pub always_copy_to_clipboard: bool,
    pub vad_enabled: bool,
    pub vad_threshold: f32,
    pub vad_silence_ms: u32,
    pub show_recording_indicator: bool,
    pub waveform_style: WaveformStyle,
    pub waveform_color: WaveformColor,
    /// Size step of the recording indicator and the toasts (#117): normal,
    /// large or extra large (1.0x / 1.5x / 2.0x).
    pub recording_indicator_size: RecordingIndicatorSize,
    /// Former on/off "large view" (about 1.7x), replaced by
    /// `recording_indicator_size`. Only read, never written: an old `true` is
    /// migrated to [`RecordingIndicatorSize::Xlarge`] in [`Self::normalize`]
    /// so nobody ends up smaller than before.
    #[serde(skip_serializing)]
    pub large_recording_indicator: Option<bool>,
    /// Higher-contrast recording bubble (stronger background, bolder text,
    /// more saturated waveform/dot colors). Independent of the large toggle.
    pub high_contrast_recording_indicator: bool,
    /// Live transcription while recording (#41): a streaming worker keeps
    /// transcribing the growing take and the bubble shows committed/pending
    /// text as the user speaks. Only the final pass is ever inserted.
    ///
    /// Off by default. Whisper has no incremental decoding — every preview is a
    /// re-decode — so the text always trails what is being said by a sentence or
    /// two, and the lag grows with the length of the take. Reading it while
    /// speaking competes with forming the next sentence, so the waveform is the
    /// better default; this stays for those who want it.
    pub live_transcription_enabled: bool,
    /// Save each (non-cancelled) dictation's audio as an MP3 into `save_directory`.
    pub save_audio_recordings: bool,
    /// Save each (non-cancelled) dictation's transcript as a .txt into `save_directory`.
    pub save_transcripts: bool,
    /// Destination folder for saved recordings/transcripts. Empty = unset.
    pub save_directory: String,
    /// Speech-to-text engine. Parakeet is the Apple-Silicon default; Whisper
    /// remains available as the portable fallback and for additional languages.
    pub transcription_backend: TranscriptionBackend,
    /// Cloud model used when `transcription_backend` is `Cloud`. `None` until the
    /// user picks one; older settings files simply don't have the key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cloud_transcription: Option<CloudTranscriptionModel>,
    /// Parakeet model chosen by the user. `None` on installations from before
    /// the choice existed; see [`ParakeetModel::effective`]. A stored `v3`
    /// (removed model) reads as Ultra.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parakeet_model: Option<ParakeetModel>,
    /// The one-time notice that Parakeet TDT v3 was removed, shown while its
    /// files are still on disk, was answered. Replaces the former
    /// `parakeet_upgrade_offer_dismissed`, which serde now ignores: everyone
    /// who still has v3 on disk sees the notice once.
    pub parakeet_v3_removal_notice_dismissed: bool,
    pub local_model: ModelPreset,
    pub local_model_path: String,
    pub local_llm: LlmPreset,
    pub local_llm_path: String,
    pub local_llm_auto_unload_secs: u32,
    pub active_provider: ProviderKind,
    pub active_post_processing_backend: PostProcessingBackend,
    pub active_custom_llm_id: String,
    pub custom_llm_models: Vec<CustomLlmModel>,
    /// Registry-selected post-processing model. When set, it overrides the
    /// legacy `PostProcessingChoice` resolution and is the path through which
    /// cloud models become selectable. `None` keeps the legacy behaviour.
    pub active_post_processing_model: Option<LlmModelRef>,
    /// Stable IDs ([`LlmModelRef::stable_id`]) of models the user enabled
    /// app-wide. Every model picker (post-processing) shows only enabled
    /// models; an empty list means "show all" (handled by the pickers,
    /// not here). Remote Ollama/LM Studio models exist in the registry *only* via
    /// this list — enabling one in the management UI is what makes it discoverable
    /// without a network call. Seeded from legacy selections in [`Self::normalize`].
    #[serde(default)]
    pub enabled_model_ids: Vec<String>,
    /// Per-role curation for transcription (Whisper) models — stable IDs the user
    /// enabled app-wide. Empty = "show all" (same fallback as
    /// [`Self::enabled_model_ids`]). Separate list per the #28 AP1 decision
    /// ("Freigabe pro Rolle"). `enabled_model_ids` stays the general/post-processing
    /// LLM role's list.
    #[serde(default)]
    pub enabled_transcription_ids: Vec<String>,
    pub ollama: ExternalProviderSettings,
    pub lm_studio: ExternalProviderSettings,
    pub post_processing_enabled: bool,
    pub modes: Vec<ProcessingMode>,
    pub active_mode_id: String,
    pub ui_language: UiLanguage,
    pub dictionary: Vec<DictionaryEntry>,
    #[serde(default = "default_history_enabled")]
    pub history_enabled: bool,
    #[serde(default = "default_history_max_entries")]
    pub history_max_entries: u32,
    /// Whisper inference thread count. `0` = auto (available parallelism capped
    /// at 6). An expert override; benchmark-informed (#43). Clamped to 1..=16
    /// when non-zero by the transcriber.
    #[serde(default)]
    pub whisper_thread_count: u32,
    /// Force Whisper to emit a single segment. Faster on very short dictations
    /// but can hurt punctuation on longer ones, so it stays opt-in (#43). Ignored
    /// for final-pass takes over 30 s, where it would drop text (#92).
    #[serde(default)]
    pub whisper_single_segment: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiLanguage {
    #[default]
    System,
    En,
    De,
}

pub const MAX_PREFERRED_INPUT_DEVICES: usize = 10;
pub const SYSTEM_DEFAULT_DEVICE_LABEL: &str = "System Default";

impl AppSettings {
    pub fn record_input_device_choice(&mut self, name: &str, uid: Option<String>, now_unix: i64) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        self.preferred_input_devices
            .retain(|entry| entry.name != trimmed);
        self.preferred_input_devices.insert(
            0,
            PreferredDevice {
                name: trimmed.to_owned(),
                uid,
                last_selected_at: now_unix,
            },
        );
        if self.preferred_input_devices.len() > MAX_PREFERRED_INPUT_DEVICES {
            self.preferred_input_devices
                .truncate(MAX_PREFERRED_INPUT_DEVICES);
        }
    }

    pub fn preferred_input_devices_sorted(&self) -> Vec<&PreferredDevice> {
        let mut list: Vec<&PreferredDevice> = self.preferred_input_devices.iter().collect();
        list.sort_by_key(|device| std::cmp::Reverse(device.last_selected_at));
        list
    }

    pub fn normalize(&mut self) {
        if self.preferred_input_devices.is_empty() && !self.input_device_name.trim().is_empty() {
            self.preferred_input_devices.push(PreferredDevice {
                name: self.input_device_name.clone(),
                uid: None,
                last_selected_at: 0,
            });
        }

        let had_standard = self.modes.iter().any(|mode| mode.id == "standard");
        if had_standard {
            self.post_processing_enabled = self.active_mode_id != "standard";
            self.modes.retain(|mode| mode.id != "standard");
            if self.active_mode_id == "standard" {
                self.active_mode_id.clear();
            }
        }

        if self.modes.is_empty() {
            self.modes.push(ProcessingMode::cleanup());
        }

        if self.active_mode_id.trim().is_empty()
            || !self.modes.iter().any(|mode| mode.id == self.active_mode_id)
        {
            self.active_mode_id = self
                .modes
                .first()
                .map(|mode| mode.id.clone())
                .unwrap_or_default();
        }

        for mode in &mut self.modes {
            if mode.name.trim().is_empty() {
                mode.name = "New post-processing".to_owned();
            }
        }

        self.history_max_entries = self
            .history_max_entries
            .clamp(HISTORY_MAX_ENTRIES_MIN, HISTORY_MAX_ENTRIES_LIMIT);
        self.recording_output_volume_percent = self.recording_output_volume_percent.min(100);

        // The old "large view" was about 1.7x; "extra large" (2.0x) is the
        // smallest step that does not shrink it. An explicit size wins.
        if self.large_recording_indicator.take() == Some(true)
            && self.recording_indicator_size == RecordingIndicatorSize::Normal
        {
            self.recording_indicator_size = RecordingIndicatorSize::Xlarge;
        }

        self.seed_enabled_models_from_legacy();
    }

    /// Seeds [`Self::enabled_model_ids`] from the user's *explicit* prior model
    /// selections so an upgrade never makes a previously-chosen model vanish from
    /// the new app-wide pickers.
    ///
    /// Only runs while the list is still empty: once the user has curated
    /// anything, the list is the source of truth and we never re-add behind their
    /// back (so disabling a model in the management UI sticks). We deliberately do
    /// *not* seed the plain default local preset — an empty list is treated as
    /// "show all" by the pickers ([`Self::is_model_enabled`]), and a fresh install
    /// should start in that show-all state, not pre-curated down to one model.
    fn seed_enabled_models_from_legacy(&mut self) {
        if !self.enabled_model_ids.is_empty() {
            return;
        }

        let mut seeds: Vec<String> = Vec::new();

        // Registry-based post-processing selection (incl. cloud) — always explicit.
        if let Some(model_ref) = &self.active_post_processing_model
            && !matches!(model_ref, LlmModelRef::AppleSystem)
        {
            seeds.push(model_ref.stable_id());
        }
        // Legacy backend choice, but only when it represents a real pick (a remote
        // model or a custom GGUF), never the plain default local preset.
        match self.active_post_processing_backend {
            PostProcessingBackend::Ollama if !self.ollama.model_name.trim().is_empty() => {
                seeds.push(
                    LlmModelRef::Ollama {
                        model_name: self.ollama.model_name.clone(),
                    }
                    .stable_id(),
                );
            }
            PostProcessingBackend::LmStudio if !self.lm_studio.model_name.trim().is_empty() => {
                seeds.push(
                    LlmModelRef::LmStudio {
                        model_name: self.lm_studio.model_name.clone(),
                    }
                    .stable_id(),
                );
            }
            PostProcessingBackend::Local if !self.active_custom_llm_id.trim().is_empty() => {
                seeds.push(
                    LlmModelRef::LocalCustom {
                        id: self.active_custom_llm_id.clone(),
                    }
                    .stable_id(),
                );
            }
            _ => {}
        }

        for id in seeds {
            if !self
                .enabled_model_ids
                .iter()
                .any(|existing| existing == &id)
            {
                self.enabled_model_ids.push(id);
            }
        }
    }

    /// Whether `stable_id` is enabled app-wide. An empty enabled list means the
    /// user has curated nothing yet, so everything counts as enabled (the
    /// "show all" fallback the pickers rely on).
    pub fn is_model_enabled(&self, stable_id: &str) -> bool {
        self.enabled_model_ids.is_empty() || self.enabled_model_ids.iter().any(|id| id == stable_id)
    }

    /// Whether a transcription (Whisper) model `stable_id` is enabled app-wide.
    /// Empty list = "show all" — the per-role fallback (#28 AP1).
    pub fn is_transcription_enabled(&self, stable_id: &str) -> bool {
        self.enabled_transcription_ids.is_empty()
            || self
                .enabled_transcription_ids
                .iter()
                .any(|id| id == stable_id)
    }

    pub fn active_mode(&self) -> &ProcessingMode {
        self.modes
            .iter()
            .find(|mode| mode.id == self.active_mode_id)
            .or_else(|| self.modes.first())
            .expect("normalized settings must always contain at least one mode")
    }

    pub fn active_mode_name(&self) -> &str {
        &self.active_mode().name
    }

    pub fn active_mode_post_processing_enabled(&self) -> bool {
        self.post_processing_enabled
    }

    pub fn active_custom_llm(&self) -> Option<&CustomLlmModel> {
        if self.active_custom_llm_id.trim().is_empty() {
            return None;
        }
        self.custom_llm_models
            .iter()
            .find(|entry| entry.id == self.active_custom_llm_id)
    }

    pub fn global_post_processing_choice(&self) -> PostProcessingChoice {
        match self.active_post_processing_backend {
            PostProcessingBackend::Local => {
                if let Some(custom) = self.active_custom_llm() {
                    PostProcessingChoice::LocalCustom {
                        id: custom.id.clone(),
                    }
                } else {
                    PostProcessingChoice::LocalPreset {
                        preset: self.local_llm,
                    }
                }
            }
            PostProcessingBackend::Ollama => PostProcessingChoice::Ollama {
                model_name: self.ollama.model_name.clone(),
            },
            PostProcessingBackend::LmStudio => PostProcessingChoice::LmStudio {
                model_name: self.lm_studio.model_name.clone(),
            },
        }
    }

    pub fn effective_post_processing_choice(&self, mode: &ProcessingMode) -> PostProcessingChoice {
        mode.post_processing_choice
            .clone()
            .unwrap_or_else(|| self.global_post_processing_choice())
    }

    pub fn active_provider_summary(&self) -> String {
        let transcription = self.transcription_backend.label();
        if !self.post_processing_enabled {
            return match self.transcription_backend {
                TranscriptionBackend::Parakeet
                | TranscriptionBackend::Cloud
                | TranscriptionBackend::Cohere => transcription.to_owned(),
                TranscriptionBackend::Whisper => {
                    format!("{transcription} with {}", self.local_model.display_label())
                }
            };
        }
        let mode = self.active_mode();
        let legacy_post_processing_is_default = self.active_post_processing_backend
            == PostProcessingBackend::Local
            && self.active_custom_llm_id.trim().is_empty()
            && self.local_llm == LlmPreset::default()
            && mode.post_processing_choice.is_none();
        if legacy_post_processing_is_default
            && matches!(
                self.active_post_processing_model,
                Some(LlmModelRef::AppleSystem)
            )
        {
            return format!("{transcription} + Apple Foundation Models ({})", mode.name);
        }
        match self.active_post_processing_backend {
            PostProcessingBackend::Local => {
                let label = self
                    .active_custom_llm()
                    .map(|entry| entry.name.clone())
                    .unwrap_or_else(|| self.local_llm.display_label().to_owned());
                format!("{transcription} + {} ({})", label, mode.name)
            }
            PostProcessingBackend::Ollama => {
                format!("{transcription} + Ollama ({})", mode.name)
            }
            PostProcessingBackend::LmStudio => {
                format!("{transcription} + LM Studio ({})", mode.name)
            }
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            onboarding_completed: false,
            startup_behavior: StartupBehavior::default(),
            input_device_name: "System Default".to_owned(),
            preferred_input_devices: Vec::new(),
            auto_switch_mic_on_hotplug: true,
            show_mic_switch_notifications: true,
            hotkey: "Ctrl+Shift+Space".to_owned(),
            trigger_mode: TriggerMode::default(),
            recording_output_volume_percent: 100,
            mute_voice_chat_while_dictating: false,
            voice_chat_input_device_uid: None,
            voice_chat_input_device_name: String::new(),
            transcription_language: "auto".to_owned(),
            insert_text_automatically: true,
            insert_delay_ms: 120,
            restore_clipboard_after_insert: true,
            always_copy_to_clipboard: false,
            vad_enabled: false,
            vad_threshold: 0.014,
            vad_silence_ms: 900,
            show_recording_indicator: true,
            waveform_style: WaveformStyle::default(),
            waveform_color: WaveformColor::default(),
            recording_indicator_size: RecordingIndicatorSize::default(),
            large_recording_indicator: None,
            high_contrast_recording_indicator: false,
            live_transcription_enabled: false,
            save_audio_recordings: false,
            save_transcripts: false,
            save_directory: String::new(),
            transcription_backend: TranscriptionBackend::default(),
            cloud_transcription: None,
            parakeet_model: None,
            parakeet_v3_removal_notice_dismissed: false,
            local_model: ModelPreset::default(),
            local_model_path: String::new(),
            local_llm: LlmPreset::default(),
            local_llm_path: String::new(),
            local_llm_auto_unload_secs: 180,
            active_provider: ProviderKind::default(),
            active_post_processing_backend: PostProcessingBackend::default(),
            active_custom_llm_id: String::new(),
            // Onboarding configures transcription only. Post-processing stays
            // opt-in and gets an explicit model later in Settings.
            active_post_processing_model: None,
            enabled_model_ids: Vec::new(),
            enabled_transcription_ids: Vec::new(),
            custom_llm_models: Vec::new(),
            ollama: ExternalProviderSettings::ollama_defaults(),
            lm_studio: ExternalProviderSettings::lm_studio_defaults(),
            post_processing_enabled: false,
            modes: vec![ProcessingMode::cleanup()],
            active_mode_id: "cleanup".to_owned(),
            ui_language: UiLanguage::default(),
            dictionary: Vec::new(),
            history_enabled: true,
            history_max_entries: HISTORY_MAX_ENTRIES_DEFAULT,
            whisper_thread_count: 0,
            whisper_single_segment: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceDto {
    pub name: String,
    pub is_selected: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelStatusDto {
    pub preset_label: String,
    pub backend_model_name: String,
    pub path: String,
    pub summary: String,
    pub is_downloaded: bool,
    pub is_downloading: bool,
    /// File exists but failed verification (wrong size or bad header) —
    /// typically an interrupted or damaged download.
    pub is_corrupt: bool,
    pub progress_basis_points: Option<u16>,
    pub expected_size_bytes: u64,
    /// Grouping in the model lists (#67).
    #[serde(default)]
    pub tier: ModelTier,
}

/// One Parakeet model as the model lists show it (#67).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParakeetModelInfoDto {
    pub model: ParakeetModel,
    pub display_label: String,
    pub tier: ModelTier,
    pub approx_size_bytes: u64,
    pub min_macos_major: u32,
    pub is_installed: bool,
}

/// Runtime/download state for the system-default Parakeet/Core ML engine.
/// FluidAudio owns the model cache, so there is deliberately no user-selected
/// file path and no exact byte-progress value to expose.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParakeetModelStatusDto {
    /// Label of the loaded model, or of the one being prepared.
    pub display_label: String,
    /// The model currently used for transcription, once one is loaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_model: Option<ParakeetModel>,
    /// A model being downloaded and prepared; transcription keeps using
    /// `active_model` until it is ready.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preparing_model: Option<ParakeetModel>,
    /// The model the settings resolve to ([`ParakeetModel::effective`]).
    pub selected_model: ParakeetModel,
    /// Models whose files are in FluidAudio's cache.
    #[serde(default)]
    pub installed_models: Vec<ParakeetModel>,
    /// Every Parakeet model with its tier and metadata, for the model lists.
    #[serde(default)]
    pub models: Vec<ParakeetModelInfoDto>,
    pub summary: String,
    pub is_supported: bool,
    pub is_ready: bool,
    pub is_preparing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub expected_size_bytes: u64,
    /// Approximate size of the removed Parakeet TDT v3 while its files are
    /// still in FluidAudio's cache ([`PARAKEET_V3_LEGACY_CACHE_DIR`]); `None`
    /// once they are gone. Settings offers to delete them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_v3_size_bytes: Option<u64>,
}

/// Runtime/download state of Cohere Transcribe 2 (#71).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CohereModelStatusDto {
    pub display_label: String,
    /// Grouping in the model lists (#67).
    pub tier: ModelTier,
    pub summary: String,
    pub is_supported: bool,
    /// All files are there; an interrupted download does not count.
    pub is_installed: bool,
    /// Something is on disk that can be deleted, also a partial download.
    pub has_files: bool,
    /// Loaded and used for transcription.
    pub is_active: bool,
    /// Dictation works right now. While Cohere is being prepared that is the
    /// case if the previous model is still loaded.
    pub is_ready: bool,
    pub is_preparing: bool,
    /// Download progress. `None` while the model is loaded into memory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress_basis_points: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub expected_size_bytes: u64,
    /// Codes from [`COHERE_LANGUAGES`], for the language picker.
    pub supported_languages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomLlmStatusDto {
    pub id: String,
    pub name: String,
    pub source_label: String,
    pub path: String,
    pub is_downloaded: bool,
    pub is_downloading: bool,
    pub is_loaded: bool,
    pub needs_download: bool,
    pub progress_basis_points: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LlmModelStatusDto {
    pub preset_label: String,
    pub display_label: String,
    pub path: String,
    pub summary: String,
    pub is_downloaded: bool,
    pub is_downloading: bool,
    pub is_loaded: bool,
    pub progress_basis_points: Option<u16>,
    pub expected_size_bytes: u64,
    /// Grouping in the model lists (#67).
    #[serde(default)]
    pub tier: ModelTier,
    /// Display label of the model that replaces a deprecated one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub successor_label: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticStatus {
    Ok,
    Info,
    Warning,
    Error,
}

impl DiagnosticStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Info => "Note",
            Self::Warning => "Warning",
            Self::Error => "Error",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiagnosticItemDto {
    pub title: String,
    pub status: DiagnosticStatus,
    pub problem: String,
    pub recommendation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiagnosticsDto {
    pub summary: String,
    pub items: Vec<DiagnosticItemDto>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RemoteModelBackend {
    Ollama,
    LmStudio,
}

impl RemoteModelBackend {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama",
            Self::LmStudio => "LM Studio",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RemoteModelDto {
    pub backend: RemoteModelBackend,
    pub name: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RecordingLevelsDto {
    pub levels: Vec<f32>,
    /// Process-local correlation only; never an audio/device/user identifier.
    #[serde(default)]
    pub recording_id: Option<u64>,
}

/// Snapshot of the live transcription while a recording is running (#41).
/// `committed` never shrinks within a session; `pending` is the still-unstable
/// tail and is rendered dimmed. `revision` is globally monotonic (never reset
/// across sessions) so consumers can simply ignore anything not newer than the
/// last revision they saw. `is_final` marks the result of the full post-stop
/// Whisper pass — the text that (after post-processing) actually gets inserted.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StreamingTranscriptDto {
    pub revision: u64,
    pub committed: String,
    pub pending: String,
    pub is_final: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeStatusDto {
    pub is_recording: bool,
    pub is_transcribing: bool,
    pub is_post_processing: bool,
    /// True while a cancelled dictation is still finishing transcription /
    /// post-processing — the result will be archived to history but not
    /// inserted. Drives the "being cancelled" hint in the recording bubble.
    pub is_cancelling: bool,
    pub last_status: String,
    pub last_transcript: String,
    /// Message of the most recent dictation failure (recording could not
    /// start, transcription error, worker panic, insertion failure).
    pub last_dictation_error: String,
    /// Bumped on every dictation failure; the app compares it against the
    /// last seen value to drive the error state of the recording bubble.
    pub dictation_error_count: u64,
    /// Bumped on every successfully delivered dictation (transcript inserted or
    /// readied with auto-insert off). The app compares it against the last seen
    /// value to flash a brief green "done" state in the recording bubble so a
    /// fast completion doesn't look like the bubble crashing.
    pub dictation_success_count: u64,
    /// Bumped whenever a delivered dictation went only to the clipboard (no
    /// text field had focus, or "always copy" with auto-insert off). Such a
    /// dictation also bumps `dictation_success_count`; the app shows the
    /// clipboard notice instead of the plain "done" state.
    #[serde(default)]
    pub clipboard_notice_count: u64,
    /// Localized message for the most recent clipboard notice.
    #[serde(default)]
    pub last_clipboard_notice: String,
    pub dictation_trigger_count: u64,
    pub hotkey_registered: bool,
    pub hotkey_text: String,
    pub startup_summary: String,
    pub provider_summary: String,
    pub active_mode_name: String,
    pub onboarding_completed: bool,
    pub dictation_blocked_by_missing_model: bool,
    pub blocked_model_label: String,
    pub blocked_model_is_downloading: bool,
    pub blocked_model_progress_basis_points: Option<u16>,
    pub active_input_device_name: String,
    pub last_mic_switch_message: String,
    pub mic_switch_event_count: u64,
    pub history_revision: u64,
    /// True while the active whisper model is being preloaded in the background
    /// (#43). The UI can show a brief "model loading" hint so a dictation begun
    /// during warmup isn't mistaken for a hang. Defaulted for wire compatibility.
    #[serde(default)]
    pub dictation_model_warming: bool,
    /// Bumped whenever a finished recording turned out to be digital silence —
    /// the microphone delivered only zeros (muted device, missing microphone
    /// permission, disconnected hardware). The app compares it against the last
    /// seen value to check the device's mute state and offer to unmute it (#76).
    #[serde(default)]
    pub silent_recording_count: u64,
    /// Input device of the most recent silent recording (#76).
    #[serde(default)]
    pub silent_recording_device: String,
    /// Bumped whenever muting the voice-chat device was skipped (device not
    /// found, or it is TorroWhisper's own recording device) and the user
    /// should get a non-blocking hint (#106). At most once per app session
    /// and problem, until the device is usable again.
    #[serde(default)]
    pub voice_chat_mute_notice_count: u64,
    /// Localized message for the most recent voice-chat mute hint (#106).
    #[serde(default)]
    pub last_voice_chat_mute_notice: String,
}

/// An input device as offered in the voice-chat mute setup (#106).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VoiceChatDeviceDto {
    pub uid: String,
    pub name: String,
    /// True when the device has a settable input mute (main element or every
    /// channel), i.e. TorroWhisper can mute it.
    pub can_mute: bool,
    /// True when this is the device TorroWhisper itself records from (also
    /// when "System Default" resolves to it) — it must not be chosen.
    pub is_recording_device: bool,
}

/// Per-stage latency breakdown of the most recent dictation, from recording
/// stop to inserted text (#43). Every field is in seconds. Whisper stages and
/// LLM post-processing are kept separate so the diagnostics can tell which one
/// dominates. `revision` bumps on each new measurement so the UI can tell a
/// fresh timing from a stale one; `0` means "no dictation measured yet".
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub struct StageTimingDto {
    /// Length of the captured audio (basis for the real-time factor).
    pub audio_secs: f32,
    /// Model load time — `0` on a cache hit (the common warm case).
    pub whisper_load_secs: f32,
    /// Band-limited resample of the captured audio to 16 kHz mono (#89).
    pub resample_secs: f32,
    /// `WhisperContext::create_state` for this run.
    pub state_secs: f32,
    /// Whisper inference proper (`state.full`).
    pub inference_secs: f32,
    /// LLM/dictionary/auto-correct post-processing pipeline. `0` when disabled.
    pub post_processing_secs: f32,
    /// Text insertion / clipboard paste into the active app.
    pub insertion_secs: f32,
    /// Wall-clock from recording stop to the fully delivered transcript.
    pub total_after_stop_secs: f32,
    /// `inference_secs / audio_secs` — whisper throughput (lower is faster than
    /// real time). `0` when the audio length is unknown.
    pub real_time_factor: f32,
    pub revision: u64,
}

/// Request for `ow_run_whisper_benchmark` (#43). All fields optional; an empty
/// object runs the default sweep (all locally available models at auto threads,
/// plus a 1/2/4/6/8 thread sweep on the active model).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct BenchmarkRequestDto {
    /// Thread counts to sweep on the active model. Empty = `[1, 2, 4, 6, 8]`.
    pub thread_counts: Vec<u32>,
}

/// One measured benchmark run over the fixed reference audio (#43).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BenchmarkRowDto {
    /// Which sweep this row belongs to: `"model"` or `"threads"`.
    pub kind: String,
    pub model_label: String,
    /// `false` when the model is not downloaded — the row then only carries a
    /// note and no measurements (never silently omitted).
    pub model_available: bool,
    pub thread_count: u32,
    pub load_secs: f32,
    pub inference_secs: f32,
    pub real_time_factor: f32,
    /// Resident-memory increase caused by loading this model, in MB.
    pub load_rss_mb: f32,
    /// Rough quality: fraction of reference words recognised (0.0..=1.0).
    pub quality_score: f32,
    pub transcript: String,
    pub note: String,
}

/// Result of a benchmark run (#43).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BenchmarkReportDto {
    pub audio_secs: f32,
    pub reference_text: String,
    pub rows: Vec<BenchmarkRowDto>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_select_parakeet_without_post_processing_model() {
        let settings = AppSettings::default();

        assert_eq!(settings.active_provider, ProviderKind::LocalWhisper);
        assert_eq!(
            settings.transcription_backend,
            TranscriptionBackend::Parakeet
        );
        assert_eq!(settings.local_model, ModelPreset::Standard);
        assert_eq!(settings.active_post_processing_model, None);
        assert!(!settings.onboarding_completed);
        assert!(settings.insert_text_automatically);
        assert!(settings.restore_clipboard_after_insert);
        assert!(!settings.always_copy_to_clipboard);
        assert_eq!(settings.trigger_mode, TriggerMode::PushToTalk);
        assert_eq!(settings.recording_output_volume_percent, 100);
        assert!(!settings.vad_enabled);
        assert!(!settings.post_processing_enabled);
        assert_eq!(settings.active_mode_name(), "Cleanup");
    }

    #[test]
    fn live_transcription_defaults_off_and_survives_legacy_settings() {
        assert!(!AppSettings::default().live_transcription_enabled);

        // Settings files written before #41 lack the field; the container-level
        // #[serde(default)] must fill it from Default (= disabled).
        let legacy: AppSettings = serde_json::from_str("{}").expect("legacy settings parse");
        assert!(!legacy.live_transcription_enabled);
        assert_eq!(legacy.transcription_backend, TranscriptionBackend::Parakeet);
        assert_eq!(legacy.active_post_processing_model, None);
    }

    #[test]
    fn recording_indicator_size_migrates_the_old_large_view() {
        let mut fresh: AppSettings = serde_json::from_str("{}").expect("legacy settings parse");
        fresh.normalize();
        assert_eq!(
            fresh.recording_indicator_size,
            RecordingIndicatorSize::Normal
        );

        let mut off: AppSettings =
            serde_json::from_str(r#"{"large_recording_indicator":false}"#).expect("parse");
        off.normalize();
        assert_eq!(off.recording_indicator_size, RecordingIndicatorSize::Normal);

        let mut on: AppSettings =
            serde_json::from_str(r#"{"large_recording_indicator":true}"#).expect("parse");
        on.normalize();
        assert_eq!(on.recording_indicator_size, RecordingIndicatorSize::Xlarge);
        assert_eq!(on.large_recording_indicator, None);

        // The legacy key is never written back.
        let saved = serde_json::to_value(&on).expect("serialize");
        assert!(saved.get("large_recording_indicator").is_none());
        assert_eq!(saved["recording_indicator_size"], "xlarge");

        // An explicit size wins over a stale legacy flag.
        let mut both: AppSettings = serde_json::from_str(
            r#"{"large_recording_indicator":true,"recording_indicator_size":"large"}"#,
        )
        .expect("parse");
        both.normalize();
        assert_eq!(both.recording_indicator_size, RecordingIndicatorSize::Large);

        // Unknown values fall back to normal instead of failing the whole file.
        let unknown: AppSettings =
            serde_json::from_str(r#"{"recording_indicator_size":"huge"}"#).expect("parse");
        assert_eq!(
            unknown.recording_indicator_size,
            RecordingIndicatorSize::Normal
        );
    }

    #[test]
    fn recording_indicator_size_factors() {
        let factors: Vec<f64> = RecordingIndicatorSize::ALL
            .iter()
            .map(|size| size.factor())
            .collect();
        assert_eq!(factors, vec![1.0, 1.5, 2.0]);
    }

    #[test]
    fn trigger_mode_defaults_to_push_to_talk_without_overwriting_a_saved_choice() {
        let legacy: AppSettings = serde_json::from_str("{}").expect("legacy settings parse");
        assert_eq!(legacy.trigger_mode, TriggerMode::PushToTalk);

        let configured: AppSettings = serde_json::from_str(r#"{"trigger_mode":"toggle"}"#)
            .expect("configured settings parse");
        assert_eq!(configured.trigger_mode, TriggerMode::Toggle);
    }

    #[test]
    fn voice_chat_mute_defaults_off_for_legacy_settings_and_round_trips() {
        let defaults = AppSettings::default();
        assert!(!defaults.mute_voice_chat_while_dictating);
        assert_eq!(defaults.voice_chat_input_device_uid, None);
        assert!(defaults.voice_chat_input_device_name.is_empty());

        // Settings files written before #106 lack all three fields.
        let legacy: AppSettings = serde_json::from_str("{}").expect("legacy settings parse");
        assert!(!legacy.mute_voice_chat_while_dictating);
        assert_eq!(legacy.voice_chat_input_device_uid, None);
        assert!(legacy.voice_chat_input_device_name.is_empty());

        let configured = AppSettings {
            mute_voice_chat_while_dictating: true,
            voice_chat_input_device_uid: Some("BlackHole2ch_UID".to_owned()),
            voice_chat_input_device_name: "BlackHole 2ch".to_owned(),
            ..AppSettings::default()
        };
        let json = serde_json::to_string(&configured).expect("serialize");
        let parsed: AppSettings = serde_json::from_str(&json).expect("round trip");
        assert!(parsed.mute_voice_chat_while_dictating);
        assert_eq!(
            parsed.voice_chat_input_device_uid.as_deref(),
            Some("BlackHole2ch_UID")
        );
        assert_eq!(parsed.voice_chat_input_device_name, "BlackHole 2ch");
    }

    #[test]
    fn recording_output_volume_defaults_to_unchanged_and_is_clamped() {
        let legacy: AppSettings = serde_json::from_str("{}").expect("legacy settings parse");
        assert_eq!(legacy.recording_output_volume_percent, 100);

        let mut configured: AppSettings =
            serde_json::from_str(r#"{"recording_output_volume_percent":250}"#)
                .expect("configured settings parse");
        configured.normalize();
        assert_eq!(configured.recording_output_volume_percent, 100);
    }

    #[test]
    fn parakeet_uses_the_choice_or_the_recommended_model() {
        // Fresh installations and those from before the choice existed (which
        // ran the removed v3) both get the recommended model.
        assert_eq!(ParakeetModel::effective(None), ParakeetModel::Ultra);
        // An explicit choice always wins.
        assert_eq!(
            ParakeetModel::effective(Some(ParakeetModel::V2)),
            ParakeetModel::V2
        );
        assert_eq!(
            ParakeetModel::effective(Some(ParakeetModel::Redux)),
            ParakeetModel::Redux
        );
    }

    #[test]
    fn model_tiers_match_the_agreed_classification() {
        assert_eq!(ParakeetModel::Ultra.tier(), ModelTier::Recommended);
        assert_eq!(ParakeetModel::Redux.tier(), ModelTier::Experimental);
        assert_eq!(ParakeetModel::V2.tier(), ModelTier::Experimental);
        assert_eq!(
            ModelPreset::LargeV3TurboQ5_0.tier(false),
            ModelTier::Recommended
        );
        assert_eq!(ModelPreset::LargeV3TurboQ5_0.tier(true), ModelTier::Stable);
        assert!(ModelTier::Recommended < ModelTier::Deprecated);
    }

    #[test]
    fn whisper_short_labels_name_the_same_model_as_the_display_label() {
        let mut seen = std::collections::HashSet::new();
        for preset in ModelPreset::ALL {
            let short = preset.label();
            let expected = format!("Whisper {short} (");
            assert!(
                preset.display_label().starts_with(&expected),
                "{short:?} does not match {:?}",
                preset.display_label()
            );
            assert!(seen.insert(short), "{short:?} is not unique");
        }
        assert_eq!(ModelPreset::Light.label(), "Base");
        assert_eq!(ModelPreset::Standard.label(), "Small");
        assert_eq!(ModelPreset::Quality.label(), "Medium");
    }

    #[test]
    fn legacy_settings_have_no_parakeet_choice() {
        let legacy: AppSettings = serde_json::from_str("{}").expect("legacy settings parse");
        assert_eq!(legacy.parakeet_model, None);
        assert!(!legacy.parakeet_v3_removal_notice_dismissed);
        let chosen: AppSettings = serde_json::from_str(r#"{"parakeet_model":"ultra"}"#)
            .expect("configured settings parse");
        assert_eq!(chosen.parakeet_model, Some(ParakeetModel::Ultra));
    }

    #[test]
    fn settings_naming_the_removed_parakeet_v3_load_as_ultra() {
        // v3 was chosen explicitly, and the former upgrade offer was dismissed.
        let stored: AppSettings = serde_json::from_str(
            r#"{"parakeet_model":"v3","parakeet_upgrade_offer_dismissed":true}"#,
        )
        .expect("settings with the removed v3 still parse");
        assert_eq!(stored.parakeet_model, Some(ParakeetModel::Ultra));
        // The new notice is not suppressed by the old dismissal.
        assert!(!stored.parakeet_v3_removal_notice_dismissed);
        // Saved again, the settings name Ultra.
        let saved = serde_json::to_value(&stored).expect("settings serialize");
        assert_eq!(saved["parakeet_model"], "ultra");
        assert!(saved.get("parakeet_upgrade_offer_dismissed").is_none());
    }

    #[test]
    fn cloud_transcription_choice_round_trips_and_defaults_to_none() {
        let legacy: AppSettings =
            serde_json::from_str(r#"{"transcription_backend":"whisper"}"#).expect("legacy parse");
        assert_eq!(legacy.cloud_transcription, None);

        let chosen = AppSettings {
            transcription_backend: TranscriptionBackend::Cloud,
            cloud_transcription: Some(CloudTranscriptionModel {
                provider: CloudTranscriptionProvider::OpenAi,
                model_name: "gpt-4o-transcribe".to_owned(),
            }),
            ..AppSettings::default()
        };
        let json = serde_json::to_string(&chosen).expect("serialize");
        assert!(json.contains(
            r#""cloud_transcription":{"provider":"open_ai","model_name":"gpt-4o-transcribe"}"#
        ));
        let parsed: AppSettings = serde_json::from_str(&json).expect("round trip");
        assert_eq!(parsed.transcription_backend, TranscriptionBackend::Cloud);
        assert_eq!(parsed.cloud_transcription, chosen.cloud_transcription);
    }

    #[test]
    fn cohere_transcription_choice_round_trips() {
        let chosen = AppSettings {
            transcription_backend: TranscriptionBackend::Cohere,
            ..AppSettings::default()
        };
        let json = serde_json::to_string(&chosen).expect("serialize");
        assert!(json.contains(r#""transcription_backend":"cohere""#));
        let parsed: AppSettings = serde_json::from_str(&json).expect("round trip");
        assert_eq!(parsed.transcription_backend, TranscriptionBackend::Cohere);
        assert_eq!(parsed.active_provider_summary(), "Cohere Transcribe 2");
    }

    #[test]
    fn mistral_cloud_transcription_choice_round_trips() {
        let chosen = CloudTranscriptionModel {
            provider: CloudTranscriptionProvider::Mistral,
            model_name: "voxtral-small-transcribe-3".to_owned(),
        };
        let json = serde_json::to_string(&chosen).expect("serialize");
        assert_eq!(
            json,
            r#"{"provider":"mistral","model_name":"voxtral-small-transcribe-3"}"#
        );
        let parsed: CloudTranscriptionModel = serde_json::from_str(&json).expect("round trip");
        assert_eq!(parsed, chosen);
    }

    #[test]
    fn cloud_transcription_catalog_lists_new_models_with_their_key_slot() {
        let find = |name: &str| {
            CLOUD_TRANSCRIPTION_CATALOG
                .iter()
                .find(|(_, model_name, _)| *model_name == name)
                .copied()
        };
        assert_eq!(
            find("gpt-transcribe"),
            Some((
                CloudTranscriptionProvider::OpenAi,
                "gpt-transcribe",
                "GPT Transcribe"
            ))
        );
        assert_eq!(
            find("voxtral-small-transcribe-3"),
            Some((
                CloudTranscriptionProvider::Mistral,
                "voxtral-small-transcribe-3",
                "Voxtral Small Transcribe 3"
            ))
        );
        // Existing selections stored in settings.json must stay valid.
        for legacy in ["gpt-4o-transcribe", "gpt-4o-mini-transcribe", "whisper-1"] {
            assert_eq!(
                find(legacy).map(|(provider, _, _)| provider),
                Some(CloudTranscriptionProvider::OpenAi)
            );
        }
        assert_eq!(
            CloudTranscriptionProvider::Mistral.llm_backend(),
            LlmBackendKind::Mistral
        );
        assert_eq!(
            CloudTranscriptionProvider::OpenAi.llm_backend(),
            LlmBackendKind::OpenAi
        );
    }

    #[test]
    fn cloud_transcription_catalog_has_unique_entries() {
        let mut seen = std::collections::HashSet::new();
        for (provider, model_name, label) in CLOUD_TRANSCRIPTION_CATALOG {
            assert!(
                seen.insert((*provider, *model_name)),
                "duplicate catalog entry {model_name}"
            );
            assert!(!label.trim().is_empty());
            assert_eq!(model_name.trim(), *model_name);
        }
    }

    #[test]
    fn apple_system_model_has_stable_registry_identity() {
        assert_eq!(
            LlmModelRef::AppleSystem.stable_id(),
            "apple_foundation:system"
        );
        assert_eq!(
            LlmModelRef::AppleSystem.backend_kind(),
            LlmBackendKind::AppleFoundation
        );
    }

    #[test]
    fn recording_levels_correlation_is_additive_and_uses_snake_case() {
        let old: RecordingLevelsDto = serde_json::from_str(r#"{"levels":[]}"#).unwrap();
        assert_eq!(old.recording_id, None);
        let dto = RecordingLevelsDto {
            levels: Vec::new(),
            recording_id: Some(17),
        };
        let json = serde_json::to_value(&dto).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "levels": [], "recording_id": 17 })
        );
        assert_eq!(
            serde_json::from_value::<RecordingLevelsDto>(json).unwrap(),
            dto
        );
    }

    #[test]
    fn streaming_transcript_dto_uses_snake_case_wire_names() {
        let dto = StreamingTranscriptDto {
            revision: 7,
            committed: "hello world".to_owned(),
            pending: "this is".to_owned(),
            is_final: false,
        };

        let json = serde_json::to_string(&dto).expect("serialize");
        // Swift decodes via convertFromSnakeCase; the wire names are the contract.
        assert!(json.contains("\"revision\":7"));
        assert!(json.contains("\"committed\":\"hello world\""));
        assert!(json.contains("\"pending\":\"this is\""));
        assert!(json.contains("\"is_final\":false"));

        let back: StreamingTranscriptDto = serde_json::from_str(&json).expect("roundtrip");
        assert_eq!(back, dto);
    }

    #[test]
    fn quality_maps_to_medium_model() {
        assert_eq!(ModelPreset::Quality.whisper_model(), "medium");
    }

    #[test]
    fn standard_preset_uses_small_model_filename() {
        assert_eq!(ModelPreset::Standard.default_filename(), "ggml-small.bin");
    }

    #[test]
    fn light_preset_uses_expected_download_url() {
        assert!(ModelPreset::Light.download_url().contains("ggml-base.bin"));
    }

    #[test]
    fn quality_label_names_whisper_medium() {
        // Quality downloads ggml-medium.bin, so its short name is "Medium".
        assert_eq!(ModelPreset::Quality.label(), "Medium");
    }

    #[test]
    fn remote_provider_summary_uses_backend_and_mode() {
        let mut settings = AppSettings {
            active_post_processing_backend: PostProcessingBackend::Ollama,
            post_processing_enabled: true,
            ..AppSettings::default()
        };
        settings.modes.push(ProcessingMode {
            id: "dev".to_owned(),
            name: "Entwickler".to_owned(),
            prompt: "Arbeite wie ein Entwickler.".to_owned(),
            post_processing_choice: None,
            dictionary_enabled: true,
            ..ProcessingMode::default()
        });
        settings.active_mode_id = "dev".to_owned();

        assert!(settings.active_provider_summary().contains("Ollama"));
        assert!(settings.active_provider_summary().contains("Entwickler"));
    }

    #[test]
    fn diagnostics_status_has_stable_label() {
        assert_eq!(DiagnosticStatus::Warning.label(), "Warning");
    }

    #[test]
    fn device_dto_marks_selection() {
        let dto = DeviceDto {
            name: "Mic".to_owned(),
            is_selected: true,
            uid: None,
        };

        assert!(dto.is_selected);
    }

    #[test]
    fn record_input_device_choice_promotes_existing() {
        let mut settings = AppSettings::default();
        settings.record_input_device_choice("USB Mic", None, 100);
        settings.record_input_device_choice("Bluetooth Mic", None, 200);
        settings.record_input_device_choice("USB Mic", None, 300);
        let names: Vec<&str> = settings
            .preferred_input_devices
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(names, vec!["USB Mic", "Bluetooth Mic"]);
        assert_eq!(settings.preferred_input_devices[0].last_selected_at, 300);
    }

    #[test]
    fn record_input_device_choice_accepts_system_default() {
        let mut settings = AppSettings {
            preferred_input_devices: Vec::new(),
            ..AppSettings::default()
        };
        settings.record_input_device_choice(SYSTEM_DEFAULT_DEVICE_LABEL, None, 100);
        assert_eq!(
            settings
                .preferred_input_devices
                .first()
                .map(|d| d.name.as_str()),
            Some(SYSTEM_DEFAULT_DEVICE_LABEL)
        );
    }

    #[test]
    fn normalize_seeds_preferred_from_input_device_name() {
        let mut settings = AppSettings {
            input_device_name: "USB Mic".to_owned(),
            preferred_input_devices: Vec::new(),
            ..AppSettings::default()
        };
        settings.normalize();
        assert_eq!(settings.preferred_input_devices.len(), 1);
        assert_eq!(settings.preferred_input_devices[0].name, "USB Mic");
    }

    #[test]
    fn normalize_recovers_missing_modes() {
        let mut settings = AppSettings {
            modes: Vec::new(),
            active_mode_id: String::new(),
            ..AppSettings::default()
        };

        settings.normalize();

        assert_eq!(settings.modes.len(), 1);
        assert_eq!(settings.modes[0].id, "cleanup");
        assert_eq!(settings.active_mode_id, "cleanup");
    }

    #[test]
    fn normalize_migrates_legacy_standard_active() {
        let mut settings = AppSettings {
            modes: vec![
                ProcessingMode {
                    id: "standard".to_owned(),
                    name: "Standard".to_owned(),
                    prompt: String::new(),
                    post_processing_choice: None,
                    dictionary_enabled: true,
                    ..ProcessingMode::default()
                },
                ProcessingMode::cleanup(),
            ],
            active_mode_id: "standard".to_owned(),
            post_processing_enabled: false,
            ..AppSettings::default()
        };

        settings.normalize();

        assert!(!settings.modes.iter().any(|mode| mode.id == "standard"));
        assert_eq!(settings.active_mode_id, "cleanup");
        assert!(!settings.post_processing_enabled);
    }

    #[test]
    fn normalize_migrates_legacy_custom_active() {
        let mut settings = AppSettings {
            modes: vec![
                ProcessingMode {
                    id: "standard".to_owned(),
                    name: "Standard".to_owned(),
                    prompt: String::new(),
                    post_processing_choice: None,
                    dictionary_enabled: true,
                    ..ProcessingMode::default()
                },
                ProcessingMode::cleanup(),
            ],
            active_mode_id: "cleanup".to_owned(),
            post_processing_enabled: false,
            ..AppSettings::default()
        };

        settings.normalize();

        assert!(!settings.modes.iter().any(|mode| mode.id == "standard"));
        assert_eq!(settings.active_mode_id, "cleanup");
        assert!(settings.post_processing_enabled);
    }

    #[test]
    fn cleanup_mode_is_default_processing_mode() {
        let cleanup = ProcessingMode::cleanup();
        assert_eq!(cleanup.id, "cleanup");
        assert!(!cleanup.prompt.is_empty());
    }

    #[test]
    fn llm_preset_medium_qat_is_default() {
        assert_eq!(LlmPreset::default(), LlmPreset::MediumQat);
    }

    #[test]
    fn existing_settings_keep_their_previous_gemma_file() {
        // Up to 0.10 the presets serialized as small/medium/large; those names
        // must still resolve to the files users already downloaded.
        let legacy: AppSettings =
            serde_json::from_str(r#"{"local_llm":"medium"}"#).expect("legacy settings parse");
        assert_eq!(legacy.local_llm, LlmPreset::Medium);
        assert_eq!(
            legacy.local_llm.default_filename(),
            "google_gemma-4-E4B-it-Q4_K_M.gguf"
        );
        assert_eq!(legacy.local_llm.tier(true), ModelTier::Deprecated);
        assert_eq!(legacy.local_llm.successor(), Some(LlmPreset::MediumQat));
        let fresh = AppSettings::default();
        assert_eq!(fresh.local_llm, LlmPreset::MediumQat);
    }

    #[test]
    fn gemma_downloads_are_pinned_and_sizes_accept_earlier_uploads() {
        for preset in LlmPreset::ALL {
            let url = preset.download_url();
            assert!(!url.contains("/resolve/main/"), "{url} must be pinned");
            assert!(url.ends_with(preset.default_filename()));
            assert_eq!(preset.download_size_bytes(), preset.accepted_sizes()[0]);
        }
        // The E4B file bartowski served before the re-upload stays valid.
        assert!(LlmPreset::Medium.accepted_sizes().contains(&5_405_167_904));
        assert!(LlmPreset::Medium.accepted_sizes().contains(&5_405_170_144));
    }

    #[test]
    fn llm_preset_small_download_url_contains_gemma_e2b() {
        assert!(LlmPreset::Small.download_url().contains("gemma-4-E2B"));
    }

    #[test]
    fn llm_preset_default_filename_is_gemma() {
        assert_eq!(
            LlmPreset::Medium.default_filename(),
            "google_gemma-4-E4B-it-Q4_K_M.gguf"
        );
    }

    #[test]
    fn legacy_llm_filenames_cover_previous_releases() {
        assert!(
            LEGACY_LLM_FILENAMES
                .iter()
                .any(|f| f.contains("Qwen2.5-3B"))
        );
        assert!(
            LEGACY_LLM_FILENAMES
                .iter()
                .any(|f| f.contains("gemma-3-4b"))
        );
    }

    #[test]
    fn local_llm_summary_uses_global_preset_when_mode_enabled() {
        let mut settings = AppSettings {
            local_llm: LlmPreset::Large,
            active_post_processing_backend: PostProcessingBackend::Local,
            post_processing_enabled: true,
            ..AppSettings::default()
        };
        settings.modes.push(ProcessingMode {
            id: "email".to_owned(),
            name: "Email".to_owned(),
            prompt: "Formatiere als Email.".to_owned(),
            post_processing_choice: None,
            dictionary_enabled: true,
            ..ProcessingMode::default()
        });
        settings.active_mode_id = "email".to_owned();

        let summary = settings.active_provider_summary();
        assert!(summary.contains("Email"));
        assert!(summary.contains("Gemma 4 26B"));
    }

    #[test]
    fn default_post_processing_backend_is_local() {
        let settings = AppSettings::default();
        assert_eq!(
            settings.active_post_processing_backend,
            PostProcessingBackend::Local
        );
    }

    /// Settings written by versions that still had the chat plugin (chat,
    /// speech_output, hermes_agents, plugins, enabled_speech_output_ids) must
    /// keep loading after its removal — serde ignores the unknown fields and
    /// `normalize()` must not trip over them (#34).
    #[test]
    fn settings_with_legacy_chat_fields_still_load() {
        let legacy_json = serde_json::json!({
            "hotkey": "Ctrl+Shift+Space",
            "chat": {
                "system_prompt": "Du bist ein Assistent.",
                "chat_hotkey": "Ctrl+Shift+C",
                "default_model_ref": { "kind": "ollama", "model_name": "llama3.1" },
                "tts": { "provider": "piper", "piper_voice": "de_DE-thorsten-high", "rate": 0.5 }
            },
            "speech_output": { "provider": "openai", "openai_voice": "alloy", "rate": 0.8 },
            "hermes_agents": [
                { "id": "abc", "name": "Local Agent", "base_url": "http://localhost:8642/v1" }
            ],
            "plugins": [ { "id": "chat", "enabled": false } ],
            "enabled_speech_output_ids": ["de_DE-thorsten-high"],
            "voices_default_language_only": true
        });

        let mut settings: AppSettings =
            serde_json::from_value(legacy_json).expect("legacy settings must deserialize");
        settings.normalize();
        assert_eq!(settings.hotkey, "Ctrl+Shift+Space");
        assert!(!settings.modes.is_empty());
    }

    /// A stored model reference of a removed backend kind (`hermes`) must not
    /// take the whole settings file down: the field is optional, so the file
    /// still loads once the unknown variant is dropped by the caller. This
    /// documents that `settings.json` as a whole never contains hermes refs in
    /// required positions.
    #[test]
    fn hermes_model_ref_is_no_longer_a_valid_variant() {
        let result: Result<LlmModelRef, _> =
            serde_json::from_value(serde_json::json!({ "kind": "hermes", "id": "abc" }));
        assert!(result.is_err());
    }

    #[test]
    fn fresh_settings_have_no_enabled_models_so_pickers_show_all() {
        let mut settings = AppSettings::default();
        settings.normalize();
        // No explicit legacy pick → empty list → "show all" fallback.
        assert!(settings.enabled_model_ids.is_empty());
        assert!(settings.is_model_enabled("anything:at-all"));
    }

    #[test]
    fn per_role_enable_lists_default_to_show_all() {
        let settings = AppSettings::default();
        assert!(settings.enabled_transcription_ids.is_empty());
        assert!(settings.is_transcription_enabled("local_preset:Standard"));
    }

    #[test]
    fn per_role_enable_lists_are_independent() {
        let settings = AppSettings {
            enabled_transcription_ids: vec!["local_preset:Standard".to_owned()],
            ..AppSettings::default()
        };
        // Curating transcription must not affect the general role's "show all".
        assert!(settings.is_transcription_enabled("local_preset:Standard"));
        assert!(!settings.is_transcription_enabled("local_preset:Tiny"));
        assert!(settings.is_model_enabled("anything"));
    }

    #[test]
    fn normalize_seeds_explicit_ollama_post_processing_choice() {
        let mut settings = AppSettings {
            active_post_processing_backend: PostProcessingBackend::Ollama,
            ollama: ExternalProviderSettings {
                model_name: "llama3.1:8b".to_owned(),
                ..ExternalProviderSettings::ollama_defaults()
            },
            ..AppSettings::default()
        };
        settings.normalize();
        assert!(
            settings
                .enabled_model_ids
                .contains(&"ollama:llama3.1:8b".to_owned()),
            "enabled = {:?}",
            settings.enabled_model_ids
        );
        assert!(settings.is_model_enabled("ollama:llama3.1:8b"));
        // Curation is now non-empty, so an unrelated model is NOT shown.
        assert!(!settings.is_model_enabled("anthropic:claude-opus-4-8"));
    }

    #[test]
    fn seeding_does_not_resurrect_a_user_disabled_model() {
        let mut settings = AppSettings {
            active_post_processing_backend: PostProcessingBackend::Ollama,
            ollama: ExternalProviderSettings {
                model_name: "mistral".to_owned(),
                ..ExternalProviderSettings::ollama_defaults()
            },
            ..AppSettings::default()
        };
        settings.normalize();
        assert!(settings.is_model_enabled("ollama:mistral"));

        // User disables it but keeps another model enabled (list stays non-empty).
        settings.enabled_model_ids = vec!["local_preset:Medium".to_owned()];
        settings.normalize();
        assert!(!settings.is_model_enabled("ollama:mistral"));
        assert!(settings.is_model_enabled("local_preset:Medium"));
    }

    #[test]
    fn enabled_model_ids_seeded_once_then_left_alone() {
        let mut settings = AppSettings {
            active_post_processing_model: Some(LlmModelRef::Anthropic {
                model_name: "claude-opus-4-8".to_owned(),
            }),
            ..AppSettings::default()
        };
        settings.normalize();
        let after_first = settings.enabled_model_ids.clone();
        assert_eq!(after_first, vec!["anthropic:claude-opus-4-8".to_owned()]);
        // Re-normalizing must not duplicate or change the curated list.
        settings.normalize();
        assert_eq!(settings.enabled_model_ids, after_first);
    }
}
