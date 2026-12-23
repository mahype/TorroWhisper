# Architecture

TorroWhisper is split into a **shared Rust core**, an **FFI bridge** that exposes JSON-over-C to native UIs, and **platform-specific UI shells** (currently just macOS). The UI layers are kept thin: everything stateful — settings, dictation, model management, hotkeys — lives in the bridge.

## High-level diagram

```
┌─────────────────────────────────────────────────────────┐
│  apps/torrowhisper-macos  (SwiftUI + AppKit menu bar)   │
│                                                         │
│  TorroWhisperApp → AppDelegate → SettingsView, …      │
│       │                                                 │
│       ▼                                                 │
│  BridgeClient  (Swift wrapper around the C functions)   │
└───────────┬─────────────────────────────────────────────┘
            │   C FFI: JSON-in, JSON-out strings
            │   Header: Bridge/TorroWhisperBridgeFFI.h
            ▼
┌─────────────────────────────────────────────────────────┐
│  crates/torrowhisper-bridge  (staticlib + rlib)         │
│                                                         │
│  lib.rs          FFI entry points, BridgeRuntime        │
│  dictation.rs    cpal capture + backend routing         │
│  parakeet.rs     FluidAudio/Core ML transcription       │
│  cloud_trans…    OpenAI/Mistral speech-to-text (opt-in) │
│  streaming_…     live transcription while recording     │
│  model_manager   Whisper model download & cleanup       │
│  llm_model_…     Local LLM GGUF download & cleanup      │
│  local_llm.rs    client for the LLM helper process      │
│  llm/            providers, registry, Keychain          │
│  pipeline/       dictionary → auto-correct → LLM        │
│  plugin_api.rs   stable host→plugin contract            │
│  remote_models   Ollama / LM Studio model listing       │
│  autostart.rs    auto-launch wrapper (LaunchAgent)      │
│  settings_store  settings.json read/write               │
│  text_inserter   arboard + enigo (clipboard + paste)    │
│  permission_…    TCC / platform-specific probes         │
└──────┬────┬─────────────────────────────────────────────┘
       │    │ line-based JSON over stdin/stdout
       │    ▼
       │ ┌──────────────────────────────────────────────┐
       │ │  crates/torrowhisper-llm-helper (executable) │
       │ │  llama-cpp-2 (Gemma 4, Metal) in its own     │
       │ │  process — whisper-rs and llama-cpp-2 bundle │
       │ │  incompatible ggml revisions and must never  │
       │ │  be linked into the same binary              │
       │ └──────────────────────────────────────────────┘
       │ pure-Rust types & enums
       ▼
┌─────────────────────────────────────────────────────────┐
│  crates/torrowhisper-core  (pure domain types, no I/O)  │
│                                                         │
│  AppSettings, TranscriptionBackend, ParakeetModel,      │
│  ModelPreset, ModelTier, LlmPreset, LlmModelRef,        │
│  ProcessingMode, PostProcessingChoice,                  │
│  CustomLlmModel, StartupBehavior, TriggerMode,          │
│  WaveformStyle, WaveformColor, DeviceDto,               │
│  RuntimeStatusDto, …                                    │
└─────────────────────────────────────────────────────────┘
```

## Crates

### `torrowhisper-core`

Pure-Rust domain types shared between the bridge and any future shells or tools. No I/O, no OS calls — just `serde`-friendly DTOs, enums, and configuration structs.

Key types:

- `AppSettings` — the root of everything the user configures.
- `StartupBehavior` — `AskOnFirstLaunch`, `LaunchAtLogin`, `ManualLaunch`.
- `TriggerMode` — `PushToTalk`, `Toggle`.
- `TranscriptionBackend` — `Parakeet` (Apple-Silicon default), `Whisper` (Intel default and optional alternative), or `Cloud` (opt-in; the model is chosen in `AppSettings::cloud_transcription`).
- `CloudTranscriptionProvider` — `OpenAi` and `Mistral` (the latter shares the Keychain key with Mistral post-processing). The curated models live in `CLOUD_TRANSCRIPTION_CATALOG`: *GPT Transcribe*, *Voxtral Small Transcribe 3*, *GPT-4o Transcribe*, *GPT-4o mini Transcribe*, and *Whisper (OpenAI API)*.
- `ParakeetModel` — `Ultra` (default, recommended), `Redux` (experimental, macOS 15+), `V2` (English only, experimental). Parakeet TDT v3 was removed; a stored `v3` deserializes as `Ultra`.
- `ModelTier` — `Recommended`, `Stable`, `Experimental`, `Deprecated` (#67). Every model enum classifies itself through a `tier()` function, so all lists in the UI group models the same way.
- `ModelPreset` — the seven optional Whisper presets. Variant names are historical serde keys; the short name (`label`) is the Whisper model: `Tiny` → Tiny, `Light` → Base, `Standard` → Small, `Quality` → Medium, `LargeV3TurboQ5_0` → Large v3 Turbo Q5_0, `LargeV3Turbo` → Large v3 Turbo, `LargeV3` → Large v3. The display names add the size, e.g. *Whisper Base (148 MB)*.
- `LlmModelRef::AppleSystem` — the system-managed Apple Foundation Models post-processing backend.
- `LlmPreset` — downloadable Gemma 4 models: the current QAT Q4_0 builds `SmallQat` (E2B), `MediumQat` (E4B, recommended), and `LargeQat` (12B), plus the deprecated Q4_K_M presets `Small`, `Medium`, and `Large` (26B), each naming its QAT successor.
- `LlmBackendKind` / `LlmModelRef` — every post-processing model source: Apple Foundation Models, local GGUF (preset or custom), Ollama, LM Studio, and the cloud providers OpenAI, Mistral, DeepSeek, Grok, Anthropic, and Gemini.
- `ProcessingMode` — a user-defined post-processing template: `id`, `name`, `prompt`, an optional `post_processing_choice` that overrides the global model for this Mode, `dictionary_enabled`, and an ordered `pipeline` of stage steps (empty = the default order, see *Post-processing pipeline*).
- `PostProcessingChoice` — tagged enum: `LocalPreset { preset }`, `LocalCustom { id }`, `Ollama { model_name }`, `LmStudio { model_name }`.
- `CustomLlmModel` + `CustomLlmSource` — user-added local GGUF files (either `LocalPath` or `DownloadUrl`).
- `WaveformStyle`, `WaveformColor` — recording-indicator presentation.
- `DeviceDto`, `RuntimeStatusDto`, `RecordingLevelsDto`, `DiagnosticsDto`.

### `torrowhisper-bridge`

Built as both `staticlib` (for Swift linkage) and `rlib` (for Rust-side testing). All public surface goes through `extern "C"` functions in `src/lib.rs` that take and return UTF-8 JSON strings.

Module responsibilities:

| Module | Responsibility |
| --- | --- |
| [lib.rs](../crates/torrowhisper-bridge/src/lib.rs) | FFI entry points, the `BridgeRuntime` aggregate that owns all subsystems |
| [dictation.rs](../crates/torrowhisper-bridge/src/dictation.rs) | Mic capture via `cpal`, VAD-based silence detection, and routing to Parakeet, Whisper, or cloud transcription |
| [parakeet.rs](../crates/torrowhisper-bridge/src/parakeet.rs) | Parakeet models (Ultra, Redux, TDT v2) through FluidAudio, Core ML, and the Apple Neural Engine; first-run preparation and process-lifetime state |
| [cloud_transcription.rs](../crates/torrowhisper-bridge/src/cloud_transcription.rs) | Opt-in cloud speech-to-text over the `/audio/transcriptions` endpoint of OpenAI or Mistral; a failed request is reported, never retried locally |
| [streaming_transcription.rs](../crates/torrowhisper-bridge/src/streaming_transcription.rs) | Live transcription while recording (#41, Whisper only) |
| [transcript_stabilizer.rs](../crates/torrowhisper-bridge/src/transcript_stabilizer.rs) | Splits live hypotheses into committed and still-revising text for the recording bubble |
| [resampler.rs](../crates/torrowhisper-bridge/src/resampler.rs) | Incremental resampling of microphone audio to 16 kHz |
| [model_manager.rs](../crates/torrowhisper-bridge/src/model_manager.rs) | Download, list, and delete Whisper `.bin` models |
| [llm_model_manager.rs](../crates/torrowhisper-bridge/src/llm_model_manager.rs) | Download, list, and delete local LLM GGUF files (Gemma 4 presets and user-added custom models) |
| [local_llm.rs](../crates/torrowhisper-bridge/src/local_llm.rs) | Client for the `torrowhisper-llm-helper` process (line-based JSON over stdin/stdout); idle-based auto-unload and cancellation by killing the helper. llama-cpp-2 lives only in the helper: its bundled ggml is incompatible with whisper-rs's, and linking both into one binary mixes the duplicated symbols and crashes the app |
| [llm/](../crates/torrowhisper-bridge/src/llm/) | Post-processing providers: [apple_foundation.rs](../crates/torrowhisper-bridge/src/llm/apple_foundation.rs) (Apple Foundation Models), [ollama.rs](../crates/torrowhisper-bridge/src/llm/ollama.rs), [lm_studio.rs](../crates/torrowhisper-bridge/src/llm/lm_studio.rs), [anthropic.rs](../crates/torrowhisper-bridge/src/llm/anthropic.rs), [gemini.rs](../crates/torrowhisper-bridge/src/llm/gemini.rs), [openai_compatible.rs](../crates/torrowhisper-bridge/src/llm/openai_compatible.rs) (OpenAI, Mistral, DeepSeek, Grok); [registry.rs](../crates/torrowhisper-bridge/src/llm/registry.rs) builds one list of all local and cloud models; [keychain.rs](../crates/torrowhisper-bridge/src/llm/keychain.rs) stores API keys in the macOS Keychain; [context_budget.rs](../crates/torrowhisper-bridge/src/llm/context_budget.rs) splits long dictations for small context windows |
| [pipeline/](../crates/torrowhisper-bridge/src/pipeline/) | Post-processing pipeline: runner, `PipelineContext`, and the built-in stages [dictionary](../crates/torrowhisper-bridge/src/pipeline/stages/dictionary.rs), [auto_correct](../crates/torrowhisper-bridge/src/pipeline/stages/auto_correct.rs), and [llm](../crates/torrowhisper-bridge/src/pipeline/stages/llm.rs) |
| [dictionary.rs](../crates/torrowhisper-bridge/src/dictionary.rs) | User-defined word replacements (used by the dictionary stage) |
| [vocabulary.rs](../crates/torrowhisper-bridge/src/vocabulary.rs) | Dictionary as a list of preferred spellings, shared by cloud transcription and LLM post-processing |
| [plugin_api.rs](../crates/torrowhisper-bridge/src/plugin_api.rs) | Stable host→plugin API (`PluginHost`), see [PLUGIN_API.md](PLUGIN_API.md); [plugin_log.rs](../crates/torrowhisper-bridge/src/plugin_log.rs) is the logging facade for plugins |
| [remote_models.rs](../crates/torrowhisper-bridge/src/remote_models.rs) | Lists models exposed by a running Ollama or LM Studio endpoint for the model picker |
| [history_store.rs](../crates/torrowhisper-bridge/src/history_store.rs) | Dictation history (`history.json`) |
| [audio_export.rs](../crates/torrowhisper-bridge/src/audio_export.rs) | Optional export of dictations as MP3 and/or `.txt` |
| [focus_probe.rs](../crates/torrowhisper-bridge/src/focus_probe.rs) | Asks the accessibility API whether the focused element takes text; otherwise the dictation goes to the clipboard |
| [latency.rs](../crates/torrowhisper-bridge/src/latency.rs) | Privacy-safe timing diagnostics (counters only, no audio or transcripts) |
| [diagnostics.rs](../crates/torrowhisper-bridge/src/diagnostics.rs) | Runtime diagnostics for the log file |
| [logging.rs](../crates/torrowhisper-bridge/src/logging.rs) | File logging to `~/Library/Logs/TorroWhisper/torrowhisper.log`, with rotation |
| [session_marker.rs](../crates/torrowhisper-bridge/src/session_marker.rs) | Detects sessions that ended without a clean shutdown |
| [benchmark.rs](../crates/torrowhisper-bridge/src/benchmark.rs) | Whisper model and thread-count benchmark (#43) |
| [i18n.rs](../crates/torrowhisper-bridge/src/i18n.rs) | Translates user-visible bridge strings at the FFI boundary |
| [autostart.rs](../crates/torrowhisper-bridge/src/autostart.rs) | `auto-launch` crate wrapper: writes a per-user `LaunchAgent` plist on macOS (XDG autostart on Linux, registry on Windows) and refreshes a stale program path on launch. See [Autostart](#autostart). |
| [settings_store.rs](../crates/torrowhisper-bridge/src/settings_store.rs) | Reads/writes `settings.json` in the app's Application Support folder |
| [text_inserter.rs](../crates/torrowhisper-bridge/src/text_inserter.rs) | `arboard` (clipboard) + `enigo` (simulated paste); clipboard fallback when paste fails |
| [permission_diagnostics.rs](../crates/torrowhisper-bridge/src/permission_diagnostics.rs) | Platform-specific permission probing (TCC on macOS) |

### `apps/torrowhisper-macos`

Swift Package (SPM) producing a single executable, `TorroWhisper`. Uses SwiftUI for onboarding/settings windows, AppKit for the menu bar integration. Links to `libtorrowhisper_bridge.a` from the target directory via unsafe linker flags in `Package.swift`.

Key files:

| File | Responsibility |
| --- | --- |
| [TorroWhisperApp.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/TorroWhisperApp.swift) | `@main` entry point |
| [AppDelegate.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/AppDelegate.swift) | Menu bar icon, window lifecycle |
| [BridgeClient.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/BridgeClient.swift) | Typed wrapper around every `ow_*` FFI call |
| [BridgeModels.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/BridgeModels.swift) | `Codable` DTOs matching the Rust side |
| [AppModel.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/AppModel.swift) | Observable state for the UI |
| [SettingsView.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/SettingsView.swift) | Settings window with a sidebar-driven `SettingsSection` switch (Overview, Recording, Post-processing, Dictionary, History, Language models, Start & behavior, Updates, Diagnostics, Help) |
| [AppUIComponents.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/AppUIComponents.swift) | Shared settings primitives and the Mode-Editor sheet (create / edit / delete a `ProcessingMode`) |
| [LanguageModelsManagerSheet.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/LanguageModelsManagerSheet.swift) | Unified model management for transcription and post-processing models, grouped by tier (download / delete / import custom GGUF) |
| [CloudModelsSheet.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/CloudModelsSheet.swift) | Cloud models and API-key entry (Keychain-backed) |
| [SingleInstanceGuard.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/SingleInstanceGuard.swift) | Refuses to start a second app instance |
| [RecordingIndicatorView.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/RecordingIndicatorView.swift) | Floating live waveform indicator with phase-specific styling (recording / transcribing / post-processing / model-not-ready) |
| [HotkeyRecorderField.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/HotkeyRecorderField.swift) / [HotkeyAssignmentAdvisor.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/HotkeyAssignmentAdvisor.swift) | Inline hotkey capture with collision and single-key warnings |
| [UpdaterController.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/UpdaterController.swift), [UpdatesSettingsView.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/UpdatesSettingsView.swift) | Sparkle integration (see *Auto-updates* below) |
| [OnboardingView.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/OnboardingView.swift) | First-run guided setup; re-launchable from the Help tab |
| [Localization.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/Localization.swift) | `L(_:locale:)` string helper, `LocalizedRoot` environment wrapper, and `AppSettings.effectiveLocale` — drives the DE/EN UI (see *Localization* below) |
| [FeedbackView.swift](../apps/torrowhisper-macos/Sources/TorroWhisper/FeedbackView.swift) | Feedback dialog surfaced from the Help tab |

## FFI contract

All functions in [TorroWhisperBridgeFFI.h](../apps/torrowhisper-macos/Bridge/TorroWhisperBridgeFFI.h) follow the same shape:

```c
char *ow_do_something(const char *input_json);   // or no args
void  ow_string_free(char *raw);
```

- **Input**: a UTF-8 `char *` to JSON, or `NULL` if the function takes no args.
- **Output**: a newly allocated UTF-8 `char *` to JSON. Ownership transfers to the caller.
- **Freeing**: the caller **must** call `ow_string_free` with the returned pointer. Don't use `free(3)` — the allocator may differ.
- **Errors**: errors are encoded inside the JSON response (typically a top-level `error` or `status` field), not via a separate error channel.

### Thread-safety

The `BridgeRuntime` lives in a `thread_local! RefCell` on the bridge side. All FFI calls from Swift must happen from the **same thread** (today: the Swift main thread / AppKit event loop). If you need concurrent access from Swift, serialize the calls on a single queue.

## Runtime state and persistence

| Location | Content |
| --- | --- |
| `~/Library/Application Support/com.gettorro.TorroWhisper/settings.json` | `AppSettings` — hotkey, input device, models, Modes, post-processing backend, startup behavior, waveform, VAD |
| `~/Library/Application Support/com.gettorro.TorroWhisper/history.json` | Dictation history (if enabled) |
| `~/Library/Application Support/com.gettorro.TorroWhisper/models/` | Optional Whisper `.bin` files |
| `~/Library/Application Support/com.gettorro.TorroWhisper/llm-models/` | Local LLM `.gguf` files (Gemma 4 presets; user-added models under `custom/`) |
| `~/Library/Application Support/FluidAudio/Models/` | Downloaded and Core-ML-compiled Parakeet assets on Apple Silicon |
| `~/Library/Application Support/torrowhisper/instance.lock` | Single-instance lock (see [DEVELOPMENT.md](DEVELOPMENT.md#running-tests)) |
| `~/Library/Logs/TorroWhisper/torrowhisper.log` | Log file |
| macOS Keychain | API keys for cloud providers — never in `settings.json` |
| `~/Library/LaunchAgents/TorroWhisper.plist` | Autostart entry, written by the `auto-launch` crate |

The bridge is the source of truth for settings; the Swift UI reads via `ow_load_settings` and writes via `ow_save_settings`. The UI does not keep its own copy.

## Autostart

Autostart has a single mechanism: the Rust `auto-launch` crate ([autostart.rs](../crates/torrowhisper-bridge/src/autostart.rs)) writes a per-user **LaunchAgent** to `~/Library/LaunchAgents/TorroWhisper.plist`. Its program path is the running executable (`env::current_exe()`) plus the `--hidden` flag, so the app starts in the menu bar only. This applies to the installed `.app` and to development builds alike — there is no separate `SMAppService` path.

- Settings shows a plain *Launch at login* toggle that maps to `StartupBehavior::LaunchAtLogin` / `ManualLaunch` (`AskOnFirstLaunch` remains as a legacy value that leaves the OS state unchanged).
- On every launch with autostart enabled, the bridge compares the program path in the plist with the current executable and re-registers it if they differ. Moving the app therefore keeps autostart working — but it also means a development build launched with the shared settings rewrites the entry to its own path. [AGENTS.md](../AGENTS.md#testinstanzen-der-app-starten) describes how to handle that.

## Post-processing pipeline

After a raw transcript is produced, the bridge runs the **active** `ProcessingMode` through an ordered pipeline of stages ([pipeline/](../crates/torrowhisper-bridge/src/pipeline/), #16):

1. **`dictionary`** — the user's word replacements.
2. **`auto_correct`** — optional cleanup; modes `off` and `llm` (a `spell_check` mode is a placeholder that is skipped for now).
3. **`llm`** — applies the Mode's prompt through the resolved model provider. If the dictionary is active in the Mode, its replacement texts are added to the prompt as preferred spellings ([vocabulary.rs](../crates/torrowhisper-bridge/src/vocabulary.rs)); when the context is tight, the list is shortened, never the text. Apple Foundation Models reacts badly to any word list in the request, so there [misheard_terms.rs](../crates/torrowhisper-bridge/src/llm/misheard_terms.rs) corrects similar-looking words before the edit, asking the model yes or no per word, and puts back listed spellings the edit changed.

A Mode may store its own ordered list of steps (each with `enabled` and stage config). If the list is empty, the pipeline is synthesized from the legacy fields in the order above, so the global post-processing switch keeps working. Unknown stage ids are skipped. If the pipeline fails, the raw transcript is used.

Which model the `llm` stage uses is resolved in two layers:

1. **Which Mode?** Exactly one Mode is active at any time; users switch Modes from the menu bar or the Post-processing tab. Modes are pure prompt templates — removing a Mode does not remove its model.
2. **Which model?** A Mode may carry its own model choice. If set, that choice wins; otherwise the global post-processing model from settings is used. Post-processing can also be *off*, in which case the raw transcript is returned unchanged.

| Model source | Backend |
| --- | --- |
| Apple Foundation Models | On-device system model on supported Macs (macOS 26 SDK build); long dictations are split to fit the context window |
| Local preset / custom GGUF | Runs in the separate `torrowhisper-llm-helper` process (llama-cpp-2, Metal). The helper stays resident and auto-unloads after the `local_llm_auto_unload_secs` idle window. Its chat format is currently fixed to Gemma's |
| Ollama | HTTP to the configured endpoint (default `http://127.0.0.1:11434`) |
| LM Studio | HTTP to the configured endpoint (default `http://127.0.0.1:1234`, OpenAI-compatible) |
| Cloud (OpenAI, Mistral, DeepSeek, Grok, Anthropic, Gemini) | HTTPS to the vendor API, authenticated with the key from the macOS Keychain |

HTTP requests use a **45-second timeout**, and a shared cancellation flag lets the UI abort post-processing if the user cancels dictation mid-run.

## Auto-updates (Sparkle)

TorroWhisper embeds [Sparkle 2.x](https://sparkle-project.org) as a Swift Package Manager dependency. The framework is copied into `TorroWhisper.app/Contents/Frameworks/` during `scripts/build-macos-app.sh`.

- `UpdaterController.swift` is a thin wrapper around `SPUStandardUpdaterController`. It refuses to start when Sparkle would otherwise show *"Unable to check for updates"* — specifically when the process is not running from a `.app` bundle (dev runs) or when `SUFeedURL` is missing from the `Info.plist`.
- `UpdatesSettingsView.swift` drives the Updates tab: a *Check Now* button, an *Automatically check for updates* toggle, and a read-out of the current feed URL and version. A *Check for Updates…* entry is also available from the menu bar.
- Relevant `Info.plist` keys:
  - `SUFeedURL` → `https://mahype.github.io/TorroWhisper/appcast.xml`
  - `SUPublicEDKey` → the Ed25519 public key bundled with the app
  - `SUEnableAutomaticChecks` → `true`
  - `SUScheduledCheckInterval` → `86400` (24 h)
- The appcast is hosted on the repository's `gh-pages` branch. Release publishing and signing live in [scripts/update-appcast.sh](../scripts/update-appcast.sh); see [RELEASING.md](RELEASING.md#sparkle-auto-updates) for the maintainer workflow.

## Localization

The app ships with **English (source)** and **German** translations. The Rust bridge emits English-only status and error strings; the Swift layer owns all user-visible translation.

- String catalogs live next to the Swift sources: `Resources/Localizable.xcstrings` is the source of truth; the `en.lproj` and `de.lproj` `Localizable.strings` files are generated siblings. `InfoPlist.strings` per-locale handles the permission prompt copy.
- `Localization.swift` exposes `L(_:locale:)` for imperative lookups and `LocalizedRoot` for setting the SwiftUI `\.locale` environment on every hosting root (Settings, Onboarding, Feedback, the recording indicator panel).
- Enum `label(locale:)` functions on core types (`StartupBehavior`, `TriggerMode`, `WaveformStyle`, `WaveformColor`, `ModelPreset`, `LlmPreset`, `PostProcessingBackend`, `DiagnosticStatus`, `PostProcessingChoice`, …) produce localized display strings on demand — no pre-computed labels live in state.
- Language selection: `AppSettings.ui_language` is a `UiLanguage` enum (`System` / `En` / `De`). `TorroWhisperApp.init` writes `AppleLanguages` into `UserDefaults` on launch so the bundle resolves the right `.lproj`. Changing the picker requires an app restart; system-language detection at launch is transparent.

## Cross-platform outlook

The bridge already has `#[cfg(target_os = …)]` blocks for Linux and Windows in `autostart.rs` and `permission_diagnostics.rs`. What's missing is a UI shell for each; a Rust desktop UI for Windows and Linux is in planning in [#99](https://github.com/mahype/TorroWhisper/issues/99). The same `libtorrowhisper_bridge` static library and the same FFI contract will back those shells — only the UI layer changes.
