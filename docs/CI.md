# Continuous Integration

This document describes the automated checks that run against the repository. It is meant both as a reference for what to expect when opening a PR and as a starting point for maintaining or extending the pipeline.

## Overview

| Workflow | File | Trigger | Purpose |
| --- | --- | --- | --- |
| CI | [.github/workflows/ci.yml](../.github/workflows/ci.yml) | push to `main`, all PRs | Format, lint, test, build, dependency audit |
| CodeQL | [.github/workflows/codeql.yml](../.github/workflows/codeql.yml) | push to `main`, manual dispatch, weekly cron (not on PRs) | Static security analysis (SAST) for Swift |
| Release | [.github/workflows/release.yml](../.github/workflows/release.yml) | push of tag `v*` | Build universal `.app`, sign, notarize, smoke-test the DMG, publish release + appcast |
| Dependabot | [.github/dependabot.yml](../.github/dependabot.yml) | GitHub-side weekly scheduler | Open PRs for outdated Cargo and GitHub Actions dependencies |

A red CI run is a merge blocker. CodeQL does not run on pull requests; treat new findings on `main` as something to fix before the next release.

## CI workflow (`ci.yml`)

Runs on `macos-26` with a 45-minute timeout (a cold build after a new stable `rustc` takes about 30 minutes; the headroom lets the Rust cache be saved). Concurrency is grouped by branch; pushing a new commit cancels an in-flight run on the same ref. The job sets `SOURCE_DATE_EPOCH=1`, which opts whisper.cpp's CMake out of `-mcpu=native`.

Steps, in order:

1. **Checkout** — `actions/checkout@v7`.
2. **Select Xcode 26.5** — `maxim-lobanov/setup-xcode@v1`. Xcode 26.5 ships the macOS 26.4+ SDK that the real Apple Foundation Models backend needs (`foundation-models` 0.12); older SDKs build that crate as stubs.
3. **Configure Swift runtime path** — sets `SWIFT_RUNTIME_DIR=/usr/lib/swift`, used as rpath for the Rust test binaries that link the Swift bridge.
4. **Rust toolchain** — `dtolnay/rust-toolchain@stable` with `rustfmt` + `clippy`.
5. **Rust cache** — `Swatinem/rust-cache@v2`.
6. **`cargo fmt --all -- --check`** — fails on any unformatted Rust file.
7. **`cargo clippy --workspace --all-targets -- -D warnings`** — clippy with warnings as errors.
8. **`cargo test --workspace`** — runs the Rust tests in all three crates (`torrowhisper-core`, `torrowhisper-bridge`, `torrowhisper-llm-helper`), with the Swift runtime rpath from step 3.
9. **`cargo audit`** — `rustsec/audit-check@v2`. Fails on any unpatched advisory in the dependency graph.
10. **`cargo deny`** — `cargo-deny` is installed via `taiki-e/install-action@v2` (the official `EmbarkStudios/cargo-deny-action` is a container action and therefore Linux-only, which does not fit our macOS runner). Runs `check bans licenses sources` against [`deny.toml`](../deny.toml). Fails on license violations, banned crates, or unknown registries.
11. **SwiftLint** — installed via `brew install swiftlint`, runs against `apps/torrowhisper-macos/Sources`. Configured in [`.swiftlint.yml`](../.swiftlint.yml). Currently **non-strict** — warnings do not fail the build. See [Strictness roadmap](#strictness-roadmap) below.
12. **`swift format lint --recursive`** — Apple's swift-format (bundled with the selected Xcode), configured in [`.swift-format`](../.swift-format). Also non-strict for now.
13. **`cargo build -p torrowhisper-bridge`** — produces the static lib that the Swift package links against. It runs with `--message-format=json-render-diagnostics` and keeps the JSON messages in `$RUNNER_TEMP/bridge-build.jsonl`.
14. **Locate FluidAudio bridge** — reads the `out_dir` of the `fluidaudio-rs` build script from those `build-script-executed` messages, picks the `libFluidAudioBridge.a` for the runner's architecture, and exports its path as `FLUIDAUDIO_BRIDGE`. Do not search `target/debug/build/fluidaudio-rs-*` instead: since Cargo 1.100 the build-dir layout is different and that path no longer exists.
15. **`swift build --package-path apps/torrowhisper-macos -Xlinker "$FLUIDAUDIO_BRIDGE"`** — compiles the Swift app against the Rust bridge and the FluidAudio bridge.
16. **Single-instance process tests** — `python3 scripts/tests/test_single_instance.py` compiles the startup guard with a headless probe and runs it in separate processes.
17. **`swift test`** — runs the `TorroWhisperTests` target **without** the native bridge (`TORROWHISPER_SKIP_NATIVE_BRIDGE=1`, own scratch path, unresolved symbols allowed via `-undefined dynamic_lookup`). See [Swift tests](#swift-tests).

### Strictness roadmap

SwiftLint and swift-format are intentionally lenient on the first pass so the pipeline is not flooded with pre-existing violations. Once the Swift sources have been cleaned up, flip to strict:

- `swiftlint lint --strict ...` — treats warnings as errors.
- `swift format lint --strict ...` — same.

Until then, warnings show up as annotations on the PR (via the `github-actions-logging` reporter) without blocking merge.

### Swift tests

The package has one test target, `TorroWhisperTests`, at [apps/torrowhisper-macos/Tests/TorroWhisperTests/](../apps/torrowhisper-macos/Tests/TorroWhisperTests/). It covers the smoke harness, Mode editing and deletion, the recording-level feed, and the FFI contract (`BridgeIntegrationTests.swift`, which calls bridge functions and checks the JSON envelope).

With `TORROWHISPER_SKIP_NATIVE_BRIDGE=1`, [Package.swift](../apps/torrowhisper-macos/Package.swift) drops the linker flags for `target/debug/libtorrowhisper_bridge.a`, and `BridgeIntegrationTests` skips itself. CI runs the Swift tests this way; the Rust tests and the app build still validate the real bridge. Without the variable, the test target links the Rust static lib like the app does — run `cargo build -p torrowhisper-bridge` first.

Locally, `swift test` requires **Xcode.app** (not just Command Line Tools) because `XCTest` ships with the Xcode developer toolchain:

```bash
DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer \
    xcrun swift test --package-path apps/torrowhisper-macos
```

In CI, `maxim-lobanov/setup-xcode@v1` handles this automatically.

## CodeQL workflow (`codeql.yml`)

Static analysis for Swift, run on `macos-26` with Xcode 26.5 and a 45-minute timeout. It runs on pushes to `main`, on manual dispatch, and weekly — not on pull requests, because the traced Swift build takes about 15 minutes. CodeQL analyzes first-party Swift sources only: the app is built with `TORROWHISPER_SKIP_NATIVE_BRIDGE=1` and unresolved native symbols, so no Rust build is needed here.

Findings appear under **Security → Code scanning** in the GitHub UI. A scheduled run happens every Monday at 04:00 UTC so advisories that appear after the last commit still surface.

Rust language support in CodeQL is in public preview and is intentionally not enabled yet. Revisit once it reaches GA.

## Release workflow (`release.yml`)

Runs only on `v*` tags (e.g. `v0.2.2`, `v0.3.0-rc.1`), on `macos-26` with Xcode 26.5 and a 90-minute timeout. See [RELEASING.md](./RELEASING.md) for the maintainer-facing release procedure and the required secrets.

Relevant verification steps inside the release pipeline:

- **Tag / Cargo.toml version match** — fails early if the tag does not match the workspace version.
- **Codesign + notarization** — via [`scripts/codesign-macos.sh`](../scripts/codesign-macos.sh), including hardened runtime and stapling.
- **DMG smoke test** — [`scripts/smoke-test-dmg.sh`](../scripts/smoke-test-dmg.sh) mounts the finished DMG and runs:
  - `codesign --verify --deep --strict`
  - `spctl --assess --type execute` (Gatekeeper check)
  - `xcrun stapler validate` (notarization ticket intact)

If the smoke test fails, the release halts **before** the appcast update and the GitHub Release creation — broken DMGs never reach users.

## Dependabot

Configured in [.github/dependabot.yml](../.github/dependabot.yml):

- **`cargo`** ecosystem, weekly, up to 5 PRs. Grouped by patch/minor into a single "rust-deps" PR to reduce noise.
- **`github-actions`** ecosystem, weekly, up to 5 PRs. Grouped into one "actions" PR.

Every Dependabot PR runs the full CI workflow. Green CI is necessary but not always sufficient: grouped Rust updates can bring breaking API changes — for example, `llama-cpp-2` 0.1.161 required the LLM helper (`torrowhisper-llm-helper`) to move to the new vocabulary API (Dependabot [PR #105](https://github.com/mahype/TorroWhisper/pull/105), adapted in [PR #110](https://github.com/mahype/TorroWhisper/pull/110)). Review such PRs like any other code change.

Swift SPM updates (Sparkle) are **not** covered automatically — SPM dependabot requires a checked-in `Package.resolved`, which this repo does not use. Review Sparkle manually every few months.

## Local pre-commit hook (`lefthook.yml`)

Optional but recommended. Mirrors the CI checks locally, so a bad commit is caught before it reaches GitHub:

```bash
brew install lefthook
lefthook install
```

The hook runs on `pre-commit` for the staged files:

- `cargo fmt --check` on any staged `*.rs`.
- `swiftlint lint --quiet --strict` on staged Swift sources under `apps/torrowhisper-macos/Sources`.
- `swift format lint` on the same set.

Configuration: [`lefthook.yml`](../lefthook.yml). Uninstall: `lefthook uninstall`.

## Triggering checks manually

| Task | Command |
| --- | --- |
| Run the full CI suite on a branch | Open a PR — `ci.yml` fires automatically |
| Re-run a failed workflow | Actions tab → click the run → "Re-run all jobs" |
| Ad-hoc CodeQL run | Actions tab → CodeQL → "Run workflow" |
| Dry-run a release | Create an rc tag: `git tag v0.2.2-rc.1 && git push origin v0.2.2-rc.1` |

## When a check fails

- **`cargo fmt --check`** — run `cargo fmt --all` and commit.
- **`cargo clippy`** — fix the reported lints. Avoid blanket `#[allow(clippy::...)]` unless the lint is genuinely wrong; prefer a code change.
- **`cargo test`** — fix the test. Never merge a disabled test.
- **`cargo audit`** — bump the affected dependency. If no patched version exists, evaluate whether the advisory is exploitable for this app and document the decision in the PR.
- **`cargo deny` license failure** — either update [`deny.toml`](../deny.toml) to add the license to the `allow` list (if it is compatible with this project's license) or replace the offending crate.
- **`cargo deny` bans / sources** — investigate whether the new crate or git source is intentional.
- **SwiftLint / swift-format** — currently non-strict; warnings are informational. Once strict mode is on, run the tools locally and apply the auto-fix where possible (`swift format --in-place --recursive`).
- **Locate FluidAudio bridge** — no `fluidaudio-rs` build-script output or no `libFluidAudioBridge.a` for the runner's architecture was found in the JSON messages of the bridge build; usually the `fluidaudio-rs` build changed its output.
- **Single-instance process tests** — run `python3 scripts/tests/test_single_instance.py` locally (works with Command Line Tools alone).
- **`swift test`** — fix the test. Locally (with the native bridge), the FFI integration test fails when a Rust symbol is renamed or a JSON envelope shape changes; update the matching C header at [apps/torrowhisper-macos/Bridge/TorroWhisperBridgeFFI.h](../apps/torrowhisper-macos/Bridge/TorroWhisperBridgeFFI.h) and the Swift call site together.
- **CodeQL** — treat findings as real. Resolve in code or, if a false positive, dismiss with justification in the Code scanning UI.
- **Release smoke test** — inspect `codesign`, `spctl`, or `stapler` output in the Actions log. Usually a signing identity problem (see [RELEASING.md](./RELEASING.md) §Troubleshooting) or a notarization delay.
