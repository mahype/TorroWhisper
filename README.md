# TorroWhisper

[![CI](https://img.shields.io/github/actions/workflow/status/mahype/TorroWhisper/ci.yml?branch=main&label=CI&logo=githubactions&logoColor=white)](https://github.com/mahype/TorroWhisper/actions/workflows/ci.yml)
[![CodeQL](https://img.shields.io/github/actions/workflow/status/mahype/TorroWhisper/codeql.yml?branch=main&label=CodeQL&logo=github)](https://github.com/mahype/TorroWhisper/actions/workflows/codeql.yml)
[![Release build](https://img.shields.io/github/actions/workflow/status/mahype/TorroWhisper/release.yml?label=release%20build&logo=githubactions&logoColor=white)](https://github.com/mahype/TorroWhisper/actions/workflows/release.yml)
[![Release](https://img.shields.io/github/v/release/mahype/TorroWhisper?sort=semver&color=D50C0C)](https://github.com/mahype/TorroWhisper/releases/latest)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-macOS%2014%2B%20%7C%20Apple%20Silicon%20%26%20Intel-lightgrey?logo=apple)](#install-users)
[![Privacy](https://img.shields.io/badge/privacy-local%20by%20default-2E7D32)](#privacy)
[![Rust](https://img.shields.io/badge/Rust-stable%20%28edition%202024%29-000000?logo=rust)](Cargo.toml)
[![Swift](https://img.shields.io/badge/Swift-6-F05138?logo=swift&logoColor=white)](apps/torrowhisper-macos/Package.swift)

**Dictate anywhere on your Mac — local by default.**

<p align="center">
  <img src="docs/screenshots/overview.png" alt="TorroWhisper settings overview: the red Torro header, the dictation status with a Start dictation button, and at-a-glance cards for microphone, accessibility, the Parakeet transcription model, and the global hotkey" width="820">
</p>

Press a hotkey, speak, and your words land in whatever app has focus: mail, chat, your editor, the browser. On Apple Silicon, transcription uses Parakeet Ultra (a post-trained NVIDIA Parakeet TDT v3) through Core ML and the Apple Neural Engine; Intel Macs use [whisper.cpp](https://github.com/ggerganov/whisper.cpp). Nothing leaves your Mac unless you deliberately opt into a cloud service: cloud transcription (OpenAI or Mistral) or a cloud language model for post-processing.

> **Status:** macOS 14+ is stable. A desktop UI for Windows and Linux is in planning ([#99](https://github.com/mahype/TorroWhisper/issues/99)) — the Rust core and bridge already contain the platform-specific code paths.

---

## How it works

1. **Press** your global hotkey (push-to-talk or toggle).
2. **Speak** — TorroWhisper records from your chosen mic.
3. **Clean up** — an optional on-device language-model pass (Apple Foundation Models by default, with downloadable Gemma alternatives) fixes punctuation, capitalization, and recognition errors according to the active Mode's prompt.
4. **Done** — the result is pasted into the focused app, with a clipboard fallback if paste is blocked.

TorroWhisper lives in your menu bar. No Dock icon, no window clutter.

---

## Install (Users)

**Requires macOS 14+ on Apple Silicon or Intel.**

1. Download the [latest DMG](https://github.com/mahype/TorroWhisper/releases/latest).
2. Drag **TorroWhisper.app** into **Applications** and launch it.
3. Follow the onboarding — TorroWhisper downloads and prepares the compatible transcription model automatically.

Need permissions help, autostart setup, or uninstall steps? → [docs/INSTALL.md](docs/INSTALL.md)

| Platform | Status |
| --- | --- |
| macOS 14+ (Apple Silicon & Intel) | Stable — [download](https://github.com/mahype/TorroWhisper/releases/latest) |
| Windows | Planned — see [#99](https://github.com/mahype/TorroWhisper/issues/99) |
| Linux | Planned — see [#99](https://github.com/mahype/TorroWhisper/issues/99) |

---

## Features

### Dictation

- **Local transcription by default** with Parakeet Ultra on Apple Silicon and [whisper.cpp](https://github.com/ggerganov/whisper.cpp) on Intel — your voice stays on the machine unless you pick a cloud model.
- **Global hotkey** with push-to-talk or toggle mode, plus a built-in recorder that warns about risky single-key bindings.
- **Menu-bar-only** UI — no Dock icon, no window clutter.
- **Guided zero-choice model setup**: the required transcription model is downloaded automatically; alternative models stay in Settings.
- **Autostart at login** via a per-user LaunchAgent. The registered launch path is refreshed automatically on each start, so moving the app (e.g., after a reinstall into `/Applications`) doesn't break Launch-at-Login.

### Transcription models

Models are grouped into tiers — **Recommended**, **Stable**, **Experimental**, and **Deprecated** — in the model picker and the language-model manager. Deprecated models name their successor.

- **Parakeet** (Apple Silicon, via FluidAudio, Core ML, and the Apple Neural Engine):
  - **Parakeet Ultra (~630 MB)** — the default and recommended model. It is moondream's post-training of NVIDIA Parakeet TDT v3 — same 25 languages and speed, fewer recognition errors (FLEURS WER German 4.13 % → 3.61 %, English 4.25 % → 3.55 %).
  - **Parakeet Redux (~220 MB, macOS 15+)** and **Parakeet TDT v2** (English only) — experimental.
  - Parakeet TDT v3 has been removed; installations that still used it switch to Ultra and can delete the old files from a one-time notice.
- **Cohere Transcribe 2 (~4.3 GB)** (Apple Silicon, via FluidAudio and Core ML) — experimental. In our comparison on read speech (FLEURS) it made about 40 % fewer word errors than Parakeet Ultra in German (2.6 % vs. 4.4 %) and about 27 % fewer in English (4.0 % vs. 5.5 %), but it takes about 0.7 s instead of 0.05 s for a short dictation on an M4 Max and about 3 s for one and a half minutes. 14 languages: Arabic, Chinese, Dutch, English, French, German, Greek, Italian, Japanese, Korean, Polish, Portuguese, Spanish, and Vietnamese.
- **Whisper** ([whisper.cpp](https://github.com/ggerganov/whisper.cpp), the default on Intel) — seven optional presets: **Whisper Tiny (78 MB)**, **Base (148 MB)**, **Small (488 MB)**, **Medium (1.5 GB)**, **Large v3 Turbo Q5_0 (574 MB)**, **Large v3 Turbo (1.6 GB)**, and **Large v3 (3.1 GB)**. Live transcription while recording is available with Whisper.
- **Cloud transcription (opt-in)** — OpenAI *GPT Transcribe* and Mistral *Voxtral Small Transcribe 3*, plus the older OpenAI models *GPT-4o Transcribe*, *GPT-4o mini Transcribe*, and *Whisper (OpenAI API)*, which OpenAI shuts down on February 26, 2027. Audio is sent to the provider only while one of these models is selected; the API key is stored in the macOS Keychain.
- Built-in **Language Models** sheet to download, list, and delete models on demand.
- Per-session language override or fully automatic language detection.

### Post-processing with Modes

- **Modes** are prompt templates applied to the raw transcript. Create, edit, and delete them in-app; a default *Cleanup* Mode ships out of the box.
- **System model by default**: Apple Foundation Models provides on-device post-processing on supported Apple-Silicon Macs with Apple Intelligence; macOS manages it, so TorroWhisper does not present a separate download.
- Optional **Gemma 4** models in Google's official quantization-aware-trained (QAT) Q4_0 builds — **E2B** (3.3 GB), **E4B** (5.2 GB, recommended) and **12B** (7.0 GB) — run on-device via [llama-cpp-2](https://crates.io/crates/llama-cpp-2) with Metal acceleration and are downloaded only from Settings.
- **Custom GGUF models** — bring your own model from a local path or a download URL.
- **Local servers** — optional Ollama or LM Studio endpoints; models you already have there are reused instead of downloaded again.
- **Cloud language models (opt-in)** — Anthropic, OpenAI, Mistral, DeepSeek, Grok (xAI), and Google Gemini, with API keys stored in the macOS Keychain.
- **Per-Mode model choice** — a single Mode can use a different model than the global default.
- **Processing steps** — each Mode runs an ordered pipeline: **dictionary** replacements, optional **auto-correct**, then the language-model pass. Steps can be switched on and off per Mode.
- **Dictionary** — your own word replacements (e.g. "git hub" → "GitHub"), applied before any language model sees the text.

### Recording UX

- Live **Waveform indicator** in three styles (centered bars, line, envelope) and eight colors. Separate visual phases for recording, transcribing, post-processing, and "model not ready".
- **Voice-activity-based silence-stop** (VAD) with configurable threshold and silence duration.
- **Automatic paste** into the focused app via simulated keystroke, with a **clipboard fallback** if the app blocks synthetic input.
- **Automatic microphone fallback** — keeps a history of mics you've actively picked and switches to the next-best one when the current device disconnects, even mid-recording. Reconnects automatically when your preferred mic comes back. Optional toast notification can be disabled in Settings.

### System integration

- **Auto-updates** via [Sparkle](https://sparkle-project.org). The Updates tab lets users run a manual *Check Now* or disable background checks. Updates are cryptographically signed with an Ed25519 key.
- **Diagnostics** tab for microphone, accessibility, and input-monitoring permissions, with one-click access to System Settings.
- **Help** tab shows the running app version and bundle identifier and lets users re-run onboarding.
- **Mute other voice chats while dictating** (Settings → *Recording*, off by default): while you dictate, your microphone is muted in the selected voice chat, for example the ChatGPT desktop app's voice mode. The voice chat has to use a virtual input device such as [BlackHole](https://github.com/ExistentialAudio/BlackHole) or Rogue Amoeba Loopback that passes your real microphone through; TorroWhisper keeps recording from the real microphone, mutes the virtual device before each recording starts and restores it right afterwards. No commands are executed.
- **English and German UI**, picked automatically from your macOS system language; overridable in Settings → *Start & behavior*.

### Privacy

- Everything runs **locally by default** — transcription, post-processing, history, and settings all stay on-device.
- **Cloud services are strictly opt-in**: audio leaves your Mac only while a cloud transcription model is selected, and transcript text only when a Mode uses a cloud language model. API keys live in the macOS Keychain, never in the settings file.

---

## Screenshots

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/recording.png" alt="Recording settings: microphone with automatic fallback, default language, Hold to dictate or Press to start or stop, output volume while recording, and the global hotkey"></td>
    <td width="50%"><img src="docs/screenshots/language-models.png" alt="Language model settings: the Parakeet transcription model with the default language, Apple Foundation Models for post-processing, and cloud API keys"></td>
  </tr>
  <tr>
    <td align="center"><b>Recording</b> — microphone, trigger mode, and hotkey</td>
    <td align="center"><b>Language models</b> — transcription and post-processing, split by task</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/post-processing.png" alt="Post-processing settings: turn post-processing off or pick one of your profiles, here the active Cleanup profile with Edit and Delete buttons"></td>
    <td width="50%"><img src="docs/screenshots/mode-editor.png" alt="Post-processing editor: name and prompt on the left; language model, dictionary, and processing steps on the right; Cancel and Save at the bottom"></td>
  </tr>
  <tr>
    <td align="center"><b>Post-processing</b> — your cleanup profiles</td>
    <td align="center"><b>Profile editor</b> — prompt, model, dictionary, and steps at a glance</td>
  </tr>
</table>

---

## Run it locally (Developers)

Prereqs: **current stable Rust** (edition 2024), **Xcode 26.x** (Swift 6, macOS 26 SDK), and **CMake** (`brew install cmake`). Details: [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md#prerequisites).

```bash
git clone git@github.com:mahype/TorroWhisper.git
cd TorroWhisper
./scripts/dev.sh
```

`dev.sh` is the fast inner loop: it builds the Rust bridge and the LLM helper (`cargo build -p torrowhisper-bridge -p torrowhisper-llm-helper`) and launches the Swift app via SwiftPM. No bundle, no signing — ideal for iterating.

### Build a real `.app` bundle

```bash
./scripts/build-macos-app.sh
open "dist/TorroWhisper.app"
```

Universal (Apple Silicon + Intel), release build, ad-hoc signed — good for running on your own Mac. For signed + notarized releases, see [docs/RELEASING.md](docs/RELEASING.md).

Full toolchain, debugging tips, and project walk-through: → [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)

---

## Project layout

```
TorroWhisper/
├── apps/torrowhisper-macos/       # SwiftUI + AppKit menu bar app
├── crates/
│   ├── torrowhisper-bridge/       # JSON-over-FFI static library (staticlib + rlib)
│   ├── torrowhisper-core/         # Shared Rust domain types (settings, presets, DTOs)
│   └── torrowhisper-llm-helper/   # Separate process for local LLMs (llama-cpp-2)
├── scripts/                       # Dev, build, sign, DMG packaging, process tests
├── tests/                         # Python tests for helper scripts (TTS testbench)
└── docs/                          # Long-form documentation
```

How the Rust core, FFI bridge, and Swift UI fit together: → [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)

---

## Documentation

| Doc | What's inside |
| --- | --- |
| [INSTALL.md](docs/INSTALL.md) | Install, permissions, autostart, uninstall |
| [DEVELOPMENT.md](docs/DEVELOPMENT.md) | Dev setup, build scripts, debugging |
| [ARCHITECTURE.md](docs/ARCHITECTURE.md) | Rust core ↔ FFI bridge ↔ Swift UI |
| [RELEASING.md](docs/RELEASING.md) | Tagging, signing, notarization, publishing, Sparkle |
| [CI.md](docs/CI.md) | GitHub Actions workflows, SwiftLint, CodeQL, cargo-deny |
| [PLUGIN_API.md](docs/PLUGIN_API.md) | Plugin API contract (German) |
| [ACCESSIBILITY-AUDIT.md](docs/ACCESSIBILITY-AUDIT.md) | WCAG 2.1 code audit from June 2026 (German) |
| [AUDIO-LATENCY-DIAGNOSTICS.md](docs/AUDIO-LATENCY-DIAGNOSTICS.md) | Reading the audio timing diagnostics in the log |
| [WHISPER-PERFORMANCE.md](docs/WHISPER-PERFORMANCE.md) | Whisper CPU/Metal benchmarks and default-setting rationale |
| [TTS_TESTBENCH.md](docs/TTS_TESTBENCH.md) | *Archive:* local TTS experiment from the chat-plugin era |
| [docs/superpowers/](docs/superpowers/) | *Archive:* historical planning documents (Sparkle auto-updates) |
| [CHANGELOG.md](CHANGELOG.md) | Release-by-release summary of changes |
| [ROADMAP.md](ROADMAP.md) | What is done, in progress, and planned (German) |
| [AGENTS.md](AGENTS.md) | Rules for contributors and AI agents: workflow, branches, commits, PRs, design (German) |

---

## Roadmap

- [ ] Desktop UI for Windows and Linux on top of the existing Rust bridge — in planning ([#99](https://github.com/mahype/TorroWhisper/issues/99))

Everything else — what is done, in progress, next, and experimental — is tracked in [ROADMAP.md](ROADMAP.md) (German).

---

## License

Copyright (C) 2026 Sven Wagener.

TorroWhisper is free software: you can redistribute it and/or modify it under
the terms of the **GNU General Public License** as published by the Free
Software Foundation, either version 3 of the License, or (at your option) any
later version. See [LICENSE](LICENSE) for the full text.

It is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY;
without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR
PURPOSE. The MP3 export uses LAME via `mp3lame-encoder` (LGPL-3.0). Parakeet
Ultra (moondream, based on NVIDIA Parakeet TDT v3) is distributed under
CC BY 4.0 and Cohere Transcribe 2 under Apache-2.0; both are downloaded at runtime. The Core ML integration uses FluidAudio (Apache-2.0). Other software
dependencies are permissively licensed and GPL-compatible.
