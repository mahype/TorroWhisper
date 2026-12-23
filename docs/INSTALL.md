# Installation

## macOS

### Requirements

- macOS 14 (Sonoma) or later
- Apple Silicon (M1 or newer) or Intel x86_64

### Install

1. Download **`TorroWhisper-<version>.dmg`** from the [latest release](https://github.com/mahype/TorroWhisper/releases/latest).
2. Open the DMG and drag **TorroWhisper.app** into the **Applications** folder.
3. Launch TorroWhisper from Launchpad or Spotlight.
4. On first launch, macOS will verify the notarized signature. If you see a Gatekeeper warning instead of a regular launch, see [Troubleshooting](#troubleshooting) below.
5. Follow the in-app onboarding — it walks you through mic selection, permissions, hotkey, and startup behavior. The compatible transcription model is downloaded and prepared automatically: Parakeet on Apple Silicon, Whisper on Intel.

Optional Whisper alternatives and downloadable post-processing models are kept
out of onboarding. You can add or switch them later under **Settings → Language
Models**. Apple Foundation Models, when supported, are supplied by macOS and do
not need a separate TorroWhisper download.

**Optional cloud services.** By default everything runs on your Mac. If you
want, you can store an API key under **Settings → Language models → Cloud
models & API keys** and pick a cloud model:

- **Cloud transcription** (OpenAI *GPT Transcribe*, Mistral *Voxtral Small
  Transcribe 3*, and the older OpenAI models) — your audio leaves the Mac
  **only while such a model is selected** as the transcription model.
- **Cloud language models** for post-processing (Anthropic, OpenAI, Mistral,
  DeepSeek, Grok, Gemini) — the transcript text is sent only when a Mode uses
  such a model.

API keys are stored in the macOS Keychain, not in the settings file.

TorroWhisper runs as a **menu bar app**. Look for its icon in the top-right of your screen — there is no Dock icon.

### Permissions

TorroWhisper needs three macOS permissions. You'll be prompted for each the first time it's needed; grant all three for the full feature set.

| Permission | Why | Where to re-enable |
| --- | --- | --- |
| **Microphone** | Record what you say | System Settings → Privacy & Security → Microphone |
| **Accessibility** | Insert transcribed text into the active app via simulated paste | System Settings → Privacy & Security → Accessibility |
| **Input Monitoring** | Register the global hotkey | System Settings → Privacy & Security → Input Monitoring |

If you deny a permission by accident, quit TorroWhisper, flip the toggle in System Settings, and relaunch. The in-app **Permissions** panel shows the current status of each.

### Start at login (autostart)

Open Settings → *Start & behavior* and switch on **Launch at login**. TorroWhisper
then registers a per-user LaunchAgent (`~/Library/LaunchAgents/TorroWhisper.plist`)
and launches hidden (menu bar only) on every sign-in. Switch the toggle off to
remove it again.

> **Note:** If you move the app to a new location later (for example after a
> reinstall), the registered launch path is refreshed automatically on the next
> start — you don't need to re-toggle the setting. Recent macOS versions list
> such background items under System Settings → General → Login Items.

### Update

TorroWhisper updates itself via [Sparkle](https://sparkle-project.org). It checks
for new releases in the background (once a day by default); with the shipped
defaults it downloads and installs updates automatically (Sparkle's automatic
update mode). Under Settings → *Updates* you
can run *Check Now* or turn off automatic checks; *Check for Updates…* is also in
the menu bar menu. Updates are signed (Ed25519) and verified before installation.

You can also download the new DMG and drag the updated app over the old one.
Your settings (in `~/Library/Application Support/com.gettorro.TorroWhisper/`)
are preserved either way.

### Uninstall

1. Quit TorroWhisper (menu bar icon → *Quit*).
2. In Settings → *Start & behavior*, switch off **Launch at login** to remove the LaunchAgent (or delete `~/Library/LaunchAgents/TorroWhisper.plist`).
3. Move **TorroWhisper.app** from Applications to the Trash.
4. Optional — remove user data:
   ```bash
   rm -rf ~/Library/Application\ Support/com.gettorro.TorroWhisper   # settings, history, models
   rm -rf ~/Library/Application\ Support/torrowhisper                # instance lock
   rm -rf ~/Library/Logs/TorroWhisper                                # log files
   ```
   Parakeet models and Cohere Transcribe 2 are cached by FluidAudio under
   `~/Library/Application Support/FluidAudio/Models/` — remove the `parakeet-*`
   and `cohere-transcribe-2.0` folders there if no other app uses them. Cloud API keys can be removed in the
   app before uninstalling or with the Keychain Access app.
5. Optional — revoke permissions under System Settings → Privacy & Security.

### Troubleshooting

**"TorroWhisper can't be opened because Apple cannot check it for malicious software."**
This means you downloaded an unsigned development build (e.g., a CI artifact) instead of a notarized release. Either grab the official DMG from [GitHub Releases](https://github.com/mahype/TorroWhisper/releases), or right-click the app → *Open* → *Open* to bypass Gatekeeper for unsigned builds at your own risk.

**Hotkey doesn't trigger recording.**
Most often a missing **Input Monitoring** permission. Open System Settings → Privacy & Security → Input Monitoring and confirm TorroWhisper is listed and enabled. If it is and things still don't work, toggle it off and on again.

**Transcribed text doesn't appear in the target app.**
That's the **Accessibility** permission — the app needs it to simulate the paste shortcut. Same location in System Settings.

**App didn't start after login even though autostart is on.**
Check that `~/Library/LaunchAgents/TorroWhisper.plist` exists and points at the
app you actually use (`…/TorroWhisper.app/Contents/MacOS/TorroWhisper`). Starting
the app once rewrites a stale path; switching *Launch at login* off and on again
re-creates the entry. Also check that TorroWhisper is allowed under System
Settings → General → Login Items.

**Recording fails with "Input device not found" after switching between workstations.**
TorroWhisper now falls back to the next-best mic from your selection history when the configured device disappears, and to the system default if no preferred mic is plugged in. If you've never picked the desired mic explicitly, open Settings → Recording and select it once so it becomes part of the preference history.

---

## Windows and Linux

Not available yet. A desktop UI for Windows and Linux is in planning — see
[#99](https://github.com/mahype/TorroWhisper/issues/99). The Rust core and
bridge already contain the platform-specific code paths; the UI is the gating
piece.
