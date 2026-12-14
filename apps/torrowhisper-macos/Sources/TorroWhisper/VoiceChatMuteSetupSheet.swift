import SwiftUI

/// Pure decisions of the "Mute other voice chats while dictating" setting
/// (#106), kept out of the views so they are unit-testable.
///
/// TorroWhisper mutes the voice chat by setting the input mute of the
/// *virtual* device the voice chat records from (Loopback, BlackHole, …). It
/// never runs commands; the bridge flips one Core Audio property.
enum VoiceChatMuteSetup {
    /// Whether a device can be chosen as the voice-chat device.
    enum Availability: Equatable {
        case selectable
        /// TorroWhisper records from it — muting would silence the dictation.
        case isDictationMicrophone
        /// The device has no settable input mute.
        case cannotMute
    }

    static func availability(of device: VoiceChatDeviceDTO) -> Availability {
        if device.isRecordingDevice {
            return .isDictationMicrophone
        }
        return device.canMute ? .selectable : .cannotMute
    }

    /// True while no voice-chat device has been chosen yet: turning the
    /// setting on must open the setup first.
    static func needsSetup(_ settings: AppSettings) -> Bool {
        let uid = settings.voiceChatInputDeviceUid?.trimmingCharacters(in: .whitespaces) ?? ""
        let name = settings.voiceChatInputDeviceName.trimmingCharacters(in: .whitespaces)
        return uid.isEmpty && name.isEmpty
    }

    /// Settings after confirming `device` in the setup: device stored and the
    /// mute turned on.
    static func applying(_ device: VoiceChatDeviceDTO, to settings: AppSettings) -> AppSettings {
        var next = settings
        next.voiceChatInputDeviceUid = device.uid
        next.voiceChatInputDeviceName = device.name
        next.muteVoiceChatWhileDictating = true
        return next
    }

    /// Preselection when the setup opens: the stored device if it can still
    /// be chosen, otherwise nothing.
    static func initialSelection(devices: [VoiceChatDeviceDTO], settings: AppSettings) -> String? {
        let selectable = devices.filter { availability(of: $0) == .selectable }
        if let uid = settings.voiceChatInputDeviceUid,
           selectable.contains(where: { $0.uid == uid }) {
            return uid
        }
        let name = settings.voiceChatInputDeviceName
        if !name.isEmpty, let match = selectable.first(where: { $0.name == name }) {
            return match.uid
        }
        return nil
    }

    /// How long the "Test" button keeps the device muted.
    static let testDurationSeconds: UInt64 = 3
}

/// The "Voice chats" section under Settings › Recording (#106): the toggle,
/// the chosen device and the button into the setup.
struct VoiceChatMuteSettingsSection: View {
    @ObservedObject var model: AppModel
    @Binding var isSettingUp: Bool
    @Environment(\.locale) private var locale

    var body: some View {
        Section {
            Toggle(isOn: enabledBinding) {
                Text("Mute other voice chats while dictating", bundle: .module)
            }

            if model.settings.muteVoiceChatWhileDictating {
                LabeledContent {
                    HStack(spacing: 10) {
                        Text(deviceLabel)
                            .foregroundStyle(.secondary)
                        Button {
                            isSettingUp = true
                        } label: {
                            if VoiceChatMuteSetup.needsSetup(model.settings) {
                                Text("Set up…", bundle: .module)
                            } else {
                                Text("Change…", bundle: .module)
                            }
                        }
                    }
                } label: {
                    Text("Voice chat microphone", bundle: .module)
                }
            }
        } header: {
            Text("Voice chats", bundle: .module)
        } footer: {
            Text(
                "While you dictate, your microphone is muted in the selected voice chat. Afterwards you can keep talking there right away.",
                bundle: .module
            )
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
        }
    }

    /// Turning the mute on without a chosen device opens the setup instead;
    /// the toggle only turns on once a device is confirmed there.
    private var enabledBinding: Binding<Bool> {
        Binding(
            get: { model.settings.muteVoiceChatWhileDictating },
            set: { enabled in
                if enabled && VoiceChatMuteSetup.needsSetup(model.settings) {
                    isSettingUp = true
                } else {
                    model.setMuteVoiceChatWhileDictating(enabled)
                }
            }
        )
    }

    private var deviceLabel: String {
        let name = model.settings.voiceChatInputDeviceName
        return name.isEmpty ? L("Not set up", locale: locale) : name
    }
}

/// One-time setup for muting another voice chat while dictating (#106).
///
/// A wizard in the design guide's sense: it commits (device + setting), so it
/// has the fixed 520 × 420 frame, Cancel and exactly one primary button.
/// Cancel changes nothing — the setting stays off when it was off.
struct VoiceChatMuteSetupSheet: View {
    @ObservedObject var model: AppModel
    var onCancel: () -> Void
    var onConfirm: (VoiceChatDeviceDTO) -> Void

    @State private var devices: [VoiceChatDeviceDTO] = []
    @State private var selectedUID: String?
    @State private var errorText: String?
    @State private var testState: TestState = .idle
    @State private var testTask: Task<Void, Never>?

    private enum TestState: Equatable {
        case idle
        case running(String)
        case finished(String)
    }

    var body: some View {
        TorroSheetFrame(
            symbol: "mic.slash",
            title: Text("Mute other voice chats", bundle: .module),
            subtitle: Text("One-time setup", bundle: .module),
            errorText: errorText
        ) {
            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    Text(
                        "Your voice chat (for example ChatGPT) has to use a virtual device as its microphone — for example Rogue Amoeba Loopback or BlackHole — that passes your real microphone through. TorroWhisper keeps recording from your real microphone.",
                        bundle: .module
                    )
                    .font(.callout)
                    .fixedSize(horizontal: false, vertical: true)

                    HStack {
                        Text("Voice chat microphone", bundle: .module)
                            .font(.headline)
                        Spacer()
                        Button {
                            reloadDevices()
                        } label: {
                            Text("Refresh devices", bundle: .module)
                        }
                        .controlSize(.small)
                    }

                    deviceList

                    testRow
                }
                .padding(20)
            }
        } footer: {
            Button {
                endTest()
                onCancel()
            } label: {
                Text("Cancel", bundle: .module)
            }
            .keyboardShortcut(.cancelAction)

            Button {
                guard let device = selectedDevice else { return }
                endTest()
                onConfirm(device)
            } label: {
                Text("Use device", bundle: .module)
            }
            .buttonStyle(.borderedProminent)
            .keyboardShortcut(.defaultAction)
            .disabled(selectedDevice == nil)
        }
        .frame(width: 520, height: 420)
        .onAppear(perform: reloadDevices)
        .onDisappear(perform: endTest)
    }

    @ViewBuilder
    private var deviceList: some View {
        if devices.isEmpty {
            Text("No input devices found.", bundle: .module)
                .font(.callout)
                .foregroundStyle(.secondary)
        } else {
            VStack(alignment: .leading, spacing: 2) {
                ForEach(devices) { device in
                    deviceRow(device)
                }
            }
        }
    }

    private func deviceRow(_ device: VoiceChatDeviceDTO) -> some View {
        let availability = VoiceChatMuteSetup.availability(of: device)
        let isSelected = selectedUID == device.uid
        return Button {
            guard availability == .selectable else { return }
            if selectedUID != device.uid {
                endTest()
            }
            selectedUID = device.uid
            errorText = nil
        } label: {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Image(systemName: isSelected ? "largecircle.fill.circle" : "circle")
                    .foregroundStyle(isSelected ? Color.torroAccent : .secondary)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(device.name)
                    switch availability {
                    case .selectable:
                        EmptyView()
                    case .isDictationMicrophone:
                        Text(
                            "This is your dictation microphone — TorroWhisper would mute itself.",
                            bundle: .module
                        )
                        .font(.caption)
                        .foregroundStyle(.secondary)
                    case .cannotMute:
                        Text("Does not support muting", bundle: .module)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }
                Spacer(minLength: 0)
            }
            .contentShape(Rectangle())
            .padding(.vertical, 4)
        }
        .buttonStyle(.plain)
        .disabled(availability != .selectable)
        .opacity(availability == .selectable ? 1 : 0.55)
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }

    private var testRow: some View {
        HStack(spacing: 10) {
            Button {
                startTest()
            } label: {
                Text("Test", bundle: .module)
            }
            .disabled(selectedDevice == nil || isTestRunning)

            switch testState {
            case .idle:
                Text("Mutes the device for about 3 seconds.", bundle: .module)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            case .running(let message):
                ProgressView()
                    .controlSize(.small)
                Text(message)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            case .finished(let message):
                Image(systemName: "checkmark.circle.fill")
                    .foregroundStyle(.green)
                    .accessibilityHidden(true)
                Text(message)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
    }

    private var selectedDevice: VoiceChatDeviceDTO? {
        guard let selectedUID else { return nil }
        return devices.first {
            $0.uid == selectedUID && VoiceChatMuteSetup.availability(of: $0) == .selectable
        }
    }

    private var isTestRunning: Bool {
        if case .running = testState { return true }
        return false
    }

    private func reloadDevices() {
        devices = model.listVoiceChatDevices()
        if selectedDevice == nil {
            selectedUID = VoiceChatMuteSetup.initialSelection(devices: devices, settings: model.settings)
        }
    }

    private func startTest() {
        guard let device = selectedDevice else { return }
        errorText = nil
        do {
            let message = try model.setVoiceChatTestMute(uid: device.uid, muted: true)
            testState = .running(message)
        } catch {
            errorText = error.localizedDescription
            testState = .idle
            return
        }
        let uid = device.uid
        testTask = Task { @MainActor in
            try? await Task.sleep(nanoseconds: VoiceChatMuteSetup.testDurationSeconds * 1_000_000_000)
            guard !Task.isCancelled else { return }
            _ = try? model.setVoiceChatTestMute(uid: uid, muted: false)
            testState = .finished(
                String(localized: "Test finished — the device is unmuted again.", bundle: .module)
            )
            testTask = nil
        }
    }

    /// Ends a running test immediately (device switch, closing the sheet).
    private func endTest() {
        guard let task = testTask else { return }
        task.cancel()
        testTask = nil
        if let uid = selectedUID {
            _ = try? model.setVoiceChatTestMute(uid: uid, muted: false)
        }
        testState = .idle
    }
}
