import XCTest
@testable import TorroWhisper

/// Decisions of the "Mute other voice chats while dictating" setting (#106).
final class VoiceChatMuteSetupTests: XCTestCase {
    private let blackHole = VoiceChatDeviceDTO(
        uid: "BlackHole2ch_UID", name: "BlackHole 2ch", canMute: true, isRecordingDevice: false
    )
    private let microphone = VoiceChatDeviceDTO(
        uid: "BuiltInMic", name: "MacBook Pro Microphone", canMute: true, isRecordingDevice: true
    )
    private let aggregate = VoiceChatDeviceDTO(
        uid: "Aggregate", name: "Aggregate Device", canMute: false, isRecordingDevice: false
    )

    func testSettingIsOffByDefaultAndNeedsSetup() {
        XCTAssertFalse(AppSettings.default.muteVoiceChatWhileDictating)
        XCTAssertNil(AppSettings.default.voiceChatInputDeviceUid)
        XCTAssertTrue(VoiceChatMuteSetup.needsSetup(.default))
    }

    func testDictationMicrophoneAndUnmutableDevicesAreNotSelectable() {
        XCTAssertEqual(VoiceChatMuteSetup.availability(of: blackHole), .selectable)
        XCTAssertEqual(VoiceChatMuteSetup.availability(of: microphone), .isDictationMicrophone)
        XCTAssertEqual(VoiceChatMuteSetup.availability(of: aggregate), .cannotMute)
        // The dictation microphone is blocked even when it could be muted.
        XCTAssertTrue(microphone.canMute)
    }

    func testConfirmingADeviceStoresItAndTurnsTheSettingOn() {
        let next = VoiceChatMuteSetup.applying(blackHole, to: .default)
        XCTAssertTrue(next.muteVoiceChatWhileDictating)
        XCTAssertEqual(next.voiceChatInputDeviceUid, "BlackHole2ch_UID")
        XCTAssertEqual(next.voiceChatInputDeviceName, "BlackHole 2ch")
        XCTAssertFalse(VoiceChatMuteSetup.needsSetup(next))
    }

    func testInitialSelectionPrefersStoredSelectableDevice() {
        var settings = VoiceChatMuteSetup.applying(blackHole, to: .default)
        let devices = [microphone, blackHole, aggregate]
        XCTAssertEqual(
            VoiceChatMuteSetup.initialSelection(devices: devices, settings: settings),
            "BlackHole2ch_UID"
        )

        // UID changed (e.g. device re-created): fall back to the name.
        settings.voiceChatInputDeviceUid = "stale"
        XCTAssertEqual(
            VoiceChatMuteSetup.initialSelection(devices: devices, settings: settings),
            "BlackHole2ch_UID"
        )

        // A stored device that became the dictation microphone is not preselected.
        let asMicrophone = VoiceChatDeviceDTO(
            uid: "BlackHole2ch_UID", name: "BlackHole 2ch", canMute: true, isRecordingDevice: true
        )
        XCTAssertNil(VoiceChatMuteSetup.initialSelection(devices: [asMicrophone], settings: settings))
    }

    func testSettingsRoundTripThroughJSON() throws {
        let configured = VoiceChatMuteSetup.applying(blackHole, to: .default)
        let roundTrip = try JSONDecoder().decode(
            AppSettings.self, from: JSONEncoder().encode(configured)
        )
        XCTAssertEqual(roundTrip, configured)
    }
}
