# Development

## Prerequisites

You need a Mac running macOS 14+ with:

- **Xcode 26.x** (Swift 6) — CI uses Xcode 26.5. The macOS 26 SDK is needed to build the real Apple Foundation Models post-processing backend; with an older SDK the `foundation-models` crate builds as a stub and that backend is unavailable. The app itself still runs on macOS 14+. Verify with `swift --version`.
- **Xcode Command Line Tools** — `xcode-select --install`
- **Rust toolchain** — current **stable** via [rustup.rs](https://rustup.rs/) (CI uses `dtolnay/rust-toolchain@stable`). The workspace uses edition 2024 and pins no `rust-version`; dependencies may require a recent stable compiler, so keep it up to date with `rustup update`.
- **CMake** — required to build the bundled `whisper.cpp` and `llama.cpp`: `brew install cmake`.
- For universal binaries (release builds): full Xcode (not just Command Line Tools) and both Rust targets installed:
  ```bash
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  ```

Optional but recommended:
- `create-dmg` (for local DMG packaging): `brew install create-dmg`

## Clone and run

```bash
git clone git@github.com:mahype/TorroWhisper.git
cd TorroWhisper
./scripts/dev.sh
```

`dev.sh` is the fast iteration loop:

1. `cargo build -p torrowhisper-bridge -p torrowhisper-llm-helper` — produces `target/debug/libtorrowhisper_bridge.a` and the LLM helper binary (passed to the app via `OW_LLM_HELPER`)
2. `swift build --package-path apps/torrowhisper-macos --product TorroWhisper` — builds the app
3. Copies the localization tables (and the brand font, if present) next to the binary and launches it

The Swift package links against `target/debug/libtorrowhisper_bridge.a` via the hard-coded linker flag in [Package.swift](../apps/torrowhisper-macos/Package.swift). Release builds go through the build script below instead.

CI additionally passes the FluidAudio bridge to the linker (`swift build … -Xlinker "$FLUIDAUDIO_BRIDGE"`, see [CI.md](CI.md#ci-workflow-ciyml)); `dev.sh` does not.

> **Heads-up:** the dev build runs outside a `.app` bundle but shares settings, hotkey, and the autostart LaunchAgent with an installed copy. If *Launch at login* is on, starting the dev build rewrites the LaunchAgent to point at the dev binary. Read the rules for test instances in [AGENTS.md](../AGENTS.md#testinstanzen-der-app-starten) before launching one (German).

## Build a local `.app` bundle

```bash
./scripts/build-macos-app.sh
open dist/TorroWhisper.app
```

This produces a **universal** (Apple Silicon + Intel), **release** build, and assembles a complete bundle at `dist/TorroWhisper.app` with Info.plist, entitlements, and resources. The bundle is signed **ad-hoc** by default — good enough to run on your own machine, but Gatekeeper will flag it on other Macs. For a proper signed + notarized build, see [RELEASING.md](RELEASING.md).

## Project layout

```
apps/torrowhisper-macos/
├── Package.swift                       # SPM manifest
├── Bridge/TorroWhisperBridgeFFI.h      # C header for the Rust FFI surface
├── Resources/                          # Info.plist, entitlements, AppIcon.icns, brand vectors
├── Sources/TorroWhisper/               # Swift UI and AppDelegate
└── Tests/TorroWhisperTests/            # Swift unit tests

crates/
├── torrowhisper-bridge/                # staticlib + rlib; cdylib-free
│   └── src/
│       ├── lib.rs                      # FFI entry points, runtime wiring
│       ├── dictation.rs                # Audio capture + transcription routing
│       ├── fluid_runtime.rs            # Loads/switches FluidAudio / Core ML models
│       ├── parakeet.rs                 # Parakeet via FluidAudio
│       ├── cohere.rs                   # Cohere Transcribe 2 via FluidAudio
│       ├── cloud_transcription.rs      # Opt-in OpenAI/Mistral speech-to-text
│       ├── model_manager.rs            # Whisper model download & bookkeeping
│       ├── llm/                        # Post-processing providers, registry, Keychain
│       ├── pipeline/                   # Dictionary → auto-correct → LLM stages
│       ├── plugin_api.rs               # Stable host→plugin contract
│       ├── autostart.rs                # auto-launch crate wrapper (LaunchAgent)
│       ├── permission_diagnostics.rs   # Platform-specific permission probes
│       ├── settings_store.rs           # settings.json read/write
│       └── text_inserter.rs            # Clipboard + simulated paste
├── torrowhisper-core/                  # Pure-Rust shared types (no I/O)
│   └── src/lib.rs                      # AppSettings, presets, enums
└── torrowhisper-llm-helper/            # Separate process for local LLMs (llama-cpp-2)
    └── src/main.rs

scripts/
├── dev.sh                              # Fast dev loop (debug build, launches the binary)
├── build-macos-app.sh                  # Build universal .app bundle
├── codesign-macos.sh                   # Sign + notarize (requires Apple creds)
├── build-dmg.sh                        # Package .app into a distribution DMG
└── tests/                              # Single-instance process tests
```

The full module list is in [ARCHITECTURE.md](ARCHITECTURE.md).

## FFI header

The C header at [apps/torrowhisper-macos/Bridge/TorroWhisperBridgeFFI.h](../apps/torrowhisper-macos/Bridge/TorroWhisperBridgeFFI.h) is **hand-maintained** — we don't currently auto-generate it with cbindgen. When you add or change an `extern "C"` function in `crates/torrowhisper-bridge/src/lib.rs`, update the header by hand and keep the shape in sync.

Convention: every function takes UTF-8 JSON strings and returns a newly allocated UTF-8 JSON string owned by the caller. The caller must free it via `ow_string_free`.

## Debugging

### Rust logs

Set `RUST_LOG` before launching:

```bash
RUST_LOG=info ./scripts/dev.sh
RUST_LOG=torrowhisper_bridge=debug ./scripts/dev.sh
```

Logs go to stderr and to the log file `~/Library/Logs/TorroWhisper/torrowhisper.log` (also reachable from the Help tab).

### Swift side

Attach a debugger with Xcode:

1. Run `./scripts/dev.sh` to produce the build artifacts.
2. In Xcode, **Debug → Attach to Process by PID or Name…** → `TorroWhisper`.

Or add breakpoints and launch from Xcode directly by opening the Swift package folder.

### Settings and model files

Runtime data is written to:

- `~/Library/Application Support/com.gettorro.TorroWhisper/settings.json` (plus `history.json`)
- `~/Library/Application Support/com.gettorro.TorroWhisper/models/*.bin` (Whisper)
- `~/Library/Application Support/com.gettorro.TorroWhisper/llm-models/` (Gemma and custom GGUF)
- `~/Library/Application Support/FluidAudio/Models/` (Parakeet, Cohere Transcribe 2)

Deleting the settings file resets the app to a fresh-install state — handy for testing onboarding. Cloud API keys live in the macOS Keychain.

## Running tests

For a repeatable CPU/Metal comparison with cold/warm runs, model/thread sweeps,
raw JSON and measured default-setting rationale, see
[Whisper performance validation](WHISPER-PERFORMANCE.md).

```bash
cargo test --workspace
swift test --package-path apps/torrowhisper-macos
python3 scripts/tests/test_single_instance.py
```

The single-instance tests compile the production startup guard with a headless
probe and run separate processes against temporary lock paths. They cover
simultaneous launches, app copies, normal shutdown, SIGKILL, lock errors, and
helper-process inheritance without starting the GUI or touching user settings.
They also run with Command Line Tools alone.

The app acquires `~/Library/Application Support/torrowhisper/instance.lock`
before constructing SwiftUI or the bridge. The file intentionally remains after
exit; ownership is an OS file lock, not the file's presence. Do not delete it
while the app is running. Installed and development builds share this identity.
When switching from a version without this guard, quit the old version first:
older binaries do not participate in the lock protocol.

Swift tests require Xcode.app (not only CommandLineTools) because `XCTest` ships with the Xcode developer toolchain. CI selects Xcode 26.5 via `maxim-lobanov/setup-xcode` and runs the Swift tests without the native bridge (`TORROWHISPER_SKIP_NATIVE_BRIDGE=1`); see [CI.md](CI.md#swift-tests).

## Style and CI

- Rust: `cargo fmt` + `cargo clippy --workspace -- -D warnings`
- Swift: [SwiftLint](https://github.com/realm/SwiftLint) + `swift format lint` (configs at [`.swiftlint.yml`](../.swiftlint.yml) and [`.swift-format`](../.swift-format)). Install locally: `brew install swiftlint`.
- Branches, commits, and pull requests follow the conventions in [AGENTS.md](../AGENTS.md#arbeitsablauf-branches-commits-prs) (Conventional Commits, one branch per issue).

Optional local pre-commit hook that mirrors the CI checks:

```bash
brew install lefthook
lefthook install
```

See [`lefthook.yml`](../lefthook.yml) for the hook config.

For a full description of every workflow, what each check does, when it runs, and how to respond to failures, see [**CI.md**](./CI.md).
