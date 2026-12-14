import Foundation

/// Texts that only VoiceOver speaks (#115). Kept as pure functions so they can
/// be tested without AppKit, a window or a running bridge.

/// What the menu-bar icon reports to VoiceOver. The icon itself only switches
/// between an outlined and a filled megaphone, which a screen-reader user
/// cannot see.
enum MenuBarIconState: Equatable {
    case ready
    case recording
    case processing
    case error

    /// Recording wins over everything else: it is the state the user must
    /// never miss. Work in progress comes before a stale error.
    static func resolve(
        isRecording: Bool,
        isTranscribing: Bool,
        isPostProcessing: Bool,
        hasError: Bool
    ) -> MenuBarIconState {
        if isRecording { return .recording }
        if isTranscribing || isPostProcessing { return .processing }
        if hasError { return .error }
        return .ready
    }

    func accessibilityDescription(locale: Locale) -> String {
        switch self {
        case .ready:
            return L("TorroWhisper — ready", locale: locale)
        case .recording:
            return L("TorroWhisper — recording", locale: locale)
        case .processing:
            return L("TorroWhisper — processing", locale: locale)
        case .error:
            return L("TorroWhisper — error", locale: locale)
        }
    }
}

/// Spells a stored hotkey ("Ctrl+Shift+Space") out in words for VoiceOver
/// ("Control + Shift + Space"). The symbol form of `hotkeyDisplayString`
/// (⌃ ⇧ Space) is read inconsistently or not at all by screen readers.
func hotkeySpokenString(_ hotkey: String, locale: Locale) -> String {
    hotkey
        .split(separator: "+")
        .map { token -> String in
            switch hotkeyNormalizedToken(String(token)) {
            case "cmd", "command", "super":
                return L("Command", locale: locale)
            case "ctrl", "control":
                return L("Control", locale: locale)
            case "option", "alt":
                return L("Option", locale: locale)
            case "shift":
                return L("Shift", locale: locale)
            case "space":
                return L("Space", locale: locale)
            case "enter", "return":
                return L("Return", locale: locale)
            case "backspace":
                return L("Backspace", locale: locale)
            case "escape", "esc":
                return L("Escape", locale: locale)
            default:
                return String(token).trimmingCharacters(in: .whitespaces)
            }
        }
        .filter { !$0.isEmpty }
        .joined(separator: " + ")
}

/// "Recording started." plus how to stop it with the hotkey that is actually
/// registered. Hold-to-dictate stops on release, toggle mode on a second press.
func recordingStartedAnnouncement(hotkey: String, triggerMode: TriggerMode, locale: Locale) -> String {
    let started = L("Recording started.", locale: locale)
    let spoken = hotkeySpokenString(hotkey.trimmingCharacters(in: .whitespacesAndNewlines), locale: locale)
    guard !spoken.isEmpty else { return started }
    let stopFormat: String
    switch triggerMode {
    case .pushToTalk:
        stopFormat = L("Release %@ to stop.", locale: locale)
    case .toggle:
        stopFormat = L("Press %@ to stop.", locale: locale)
    }
    return "\(started) \(String(format: stopFormat, spoken))"
}

/// Spoken when the wizard moves to another step, e.g. "Step 2 of 4: Transcription".
func onboardingStepAnnouncement(step: Int, total: Int, title: String, locale: Locale) -> String {
    String(format: L("Step %d of %d: %@", locale: locale), step + 1, total, title)
}
