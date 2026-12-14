import Foundation
import XCTest
@testable import TorroWhisper

/// VoiceOver texts from #115. In the test bundle `L()` finds no tables and
/// returns the key, so the expectations below are the English keys.
final class AccessibilityTextTests: XCTestCase {
    private let locale = Locale(identifier: "en")

    func testMenuBarIconStatePrefersRecordingThenWorkThenError() {
        XCTAssertEqual(
            MenuBarIconState.resolve(isRecording: true, isTranscribing: true, isPostProcessing: false, hasError: true),
            .recording
        )
        XCTAssertEqual(
            MenuBarIconState.resolve(isRecording: false, isTranscribing: true, isPostProcessing: false, hasError: true),
            .processing
        )
        XCTAssertEqual(
            MenuBarIconState.resolve(isRecording: false, isTranscribing: false, isPostProcessing: true, hasError: false),
            .processing
        )
        XCTAssertEqual(
            MenuBarIconState.resolve(isRecording: false, isTranscribing: false, isPostProcessing: false, hasError: true),
            .error
        )
        XCTAssertEqual(
            MenuBarIconState.resolve(isRecording: false, isTranscribing: false, isPostProcessing: false, hasError: false),
            .ready
        )
    }

    func testMenuBarIconDescriptionsDifferPerState() {
        let states: [MenuBarIconState] = [.ready, .recording, .processing, .error]
        let descriptions = Set(states.map { $0.accessibilityDescription(locale: locale) })
        XCTAssertEqual(descriptions.count, states.count)
        XCTAssertEqual(MenuBarIconState.recording.accessibilityDescription(locale: locale), "TorroWhisper — recording")
    }

    func testHotkeyIsSpelledOutInWords() {
        XCTAssertEqual(hotkeySpokenString("Ctrl+Shift+Space", locale: locale), "Control + Shift + Space")
        XCTAssertEqual(hotkeySpokenString("Cmd+Option+R", locale: locale), "Command + Option + R")
        XCTAssertEqual(hotkeySpokenString("F8", locale: locale), "F8")
        XCTAssertEqual(hotkeySpokenString("", locale: locale), "")
    }

    func testRecordingAnnouncementNamesStopHotkeyPerTriggerMode() {
        XCTAssertEqual(
            recordingStartedAnnouncement(hotkey: "Ctrl+Shift+Space", triggerMode: .toggle, locale: locale),
            "Recording started. Press Control + Shift + Space to stop."
        )
        XCTAssertEqual(
            recordingStartedAnnouncement(hotkey: "Option+S", triggerMode: .pushToTalk, locale: locale),
            "Recording started. Release Option + S to stop."
        )
    }

    func testRecordingAnnouncementWithoutHotkeyStaysShort() {
        XCTAssertEqual(
            recordingStartedAnnouncement(hotkey: "  ", triggerMode: .toggle, locale: locale),
            "Recording started."
        )
    }

    func testOnboardingStepAnnouncementCountsFromOne() {
        XCTAssertEqual(
            onboardingStepAnnouncement(step: 1, total: 4, title: "Transcription", locale: locale),
            "Step 2 of 4: Transcription"
        )
    }

    /// Every text added for #115 exists in both tables, with the same
    /// format placeholders.
    func testNewAccessibilityStringsAreLocalizedInGermanAndEnglish() throws {
        let keys = [
            "TorroWhisper — ready",
            "TorroWhisper — recording",
            "TorroWhisper — processing",
            "TorroWhisper — error",
            "Command", "Control", "Option", "Shift", "Space", "Return", "Backspace", "Escape",
            "Release %@ to stop.",
            "Press %@ to stop.",
            "Audio level visualization",
            "%d milliseconds",
            "Choose file…",
            "Load from URL",
            "API key",
            "Remove stored key for %@",
            "Hotkey recording field",
            "Recording hotkey.",
            "Press the new key combination. Escape cancels, Backspace clears.",
            "Recording started.",
            "Step %d of %d: %@",
            "Silence stop",
        ]
        let english = try Self.table("en")
        let german = try Self.table("de")
        for key in keys {
            let en = try XCTUnwrap(english[key], "missing in en: \(key)")
            let de = try XCTUnwrap(german[key], "missing in de: \(key)")
            XCTAssertEqual(Self.placeholders(en), Self.placeholders(key), "en placeholders: \(key)")
            XCTAssertEqual(Self.placeholders(de), Self.placeholders(key), "de placeholders: \(key)")
        }
    }

    private static func table(_ language: String) throws -> [String: String] {
        let url = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .appendingPathComponent("Sources/TorroWhisper/Resources/\(language).lproj/Localizable.strings")
        let data = try Data(contentsOf: url)
        let plist = try PropertyListSerialization.propertyList(from: data, format: nil)
        return try XCTUnwrap(plist as? [String: String])
    }

    private static func placeholders(_ text: String) -> [String] {
        let regex = try! NSRegularExpression(pattern: "%[@d]")
        return regex.matches(in: text, range: NSRange(text.startIndex..., in: text)).map {
            String(text[Range($0.range, in: text)!])
        }
    }
}
