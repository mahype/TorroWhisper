import AppKit
import AVFoundation
import SwiftUI

struct SettingsView: View {
    @ObservedObject var model: AppModel
    let updaterController: UpdaterController
    let onReopenOnboarding: () -> Void
    @State private var selectedSection: SettingsSection? = .overview
    @State private var editingMode: ProcessingMode?
    @State private var isManagingLanguageModels: Bool = false
    @State private var managerTab: LanguageModelsManagerTab = .transcription
    @State private var isManagingCloudModels: Bool = false
    @State private var isSettingUpVoiceChatMute: Bool = false
    @State private var columnVisibility: NavigationSplitViewVisibility = .all
    @State private var isConfirmingHistoryClear: Bool = false
    @State private var isConfirmingAccessibilityReset: Bool = false
    @State private var modePendingDeletion: ProcessingMode?
    @State private var diagnosticsLogConfirmation: String?
    @Environment(\.locale) private var locale

    var body: some View {
        NavigationSplitView(columnVisibility: $columnVisibility) {
            List(SettingsSection.allCases, selection: $selectedSection) { section in
                Label(section.title(locale: locale), systemImage: section.symbolName)
                    .tag(section)
            }
            .listStyle(.sidebar)
            // Design guide §Fenster: 200–280, ideal 220 — and resizable, the
            // same range TorroMail uses. A fixed width is not in the spec.
            .navigationSplitViewColumnWidth(min: 200, ideal: 220, max: 280)
            .safeAreaInset(edge: .bottom) {
                // The still wordmark foot (design guide §Wortmarke im Produkt) —
                // theme-aware, without its own ground, centered with equal margins
                // left and right and a touch larger than a footnote: the quiet
                // signature. The red is reserved for the hero. Same recipe and
                // measurements as TorroMail's `SidebarBrandFooter`, including the
                // installed version underneath; no opacity of its own — the
                // `.still` style already carries the quiet tone.
                VStack(spacing: 4) {
                    TorroWordmark(product: "WHISPER", capHeight: 11, style: .still)
                    Text(verbatim: "\(L("Version", locale: locale)) \(appVersionString)")
                        .font(.caption2)
                        .foregroundStyle(.smallText)
                        .monospacedDigit()
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 12)
            }
            // The sidebar is an opaque surface, not translucent material
            // (design guide §Fenster): the sidebar material blends against what
            // is behind the window and falls back to exactly this grey whenever
            // the compositor cannot sample — first frames after the window
            // opens, window not key, Mission Control, screen capture. The
            // surface flickered between two states anyway; we take the stable
            // one. Applied after the wordmark inset so list and foot share one
            // ground, and it reads as a panel in front of the content column —
            // a soft edge shadow, not a border.
            .scrollContentBackground(.hidden)
            .background(Color(nsColor: .windowBackgroundColor))
            .shadow(color: .black.opacity(0.12), radius: 6, x: 2, y: 0)
        } detail: {
            Group {
                if detailSection == .overview {
                    OverviewView(model: model)
                } else if detailSection == .modes {
                    Form { modesContent }
                        .formStyle(.grouped)
                        .safeAreaInset(edge: .top, spacing: 0) {
                            HStack(alignment: .center, spacing: 16) {
                                VStack(alignment: .leading, spacing: 4) {
                                    Text("Post-processing", bundle: .module).font(.title2.bold())
                                    Text("Choose how your dictation is refined.", bundle: .module)
                                        .font(.callout).foregroundStyle(.smallText)
                                }
                                Spacer()
                                Button {
                                    editingMode = model.makeModeDraft()
                                } label: {
                                    Text("New post-processing", bundle: .module)
                                }
                            }
                            .padding(20)
                            .background(.background)
                        }
                } else {
                    Form {
                        detailContent(for: detailSection)
                    }
                    .formStyle(.grouped)
                    .navigationTitle(detailSection.title(locale: locale))
                }
            }
            .sheet(item: $editingMode) { mode in
                ModeEditorSheet(
                    model: model,
                    mode: mode,
                    onCancel: { editingMode = nil },
                    onSave: { draft in
                        try model.commitModeDraft(draft)
                        editingMode = nil
                    }
                )
            }
            .sheet(isPresented: $isManagingLanguageModels) {
                LanguageModelsManagerSheet(
                    model: model,
                    selectedTab: $managerTab
                ) {
                    isManagingLanguageModels = false
                }
            }
            .sheet(isPresented: $isManagingCloudModels) {
                CloudModelsSheet(model: model) {
                    isManagingCloudModels = false
                }
            }
            .sheet(isPresented: $isSettingUpVoiceChatMute) {
                VoiceChatMuteSetupSheet(
                    model: model,
                    onCancel: { isSettingUpVoiceChatMute = false },
                    onConfirm: { device in
                        model.useVoiceChatDevice(device)
                        isSettingUpVoiceChatMute = false
                    }
                )
            }
            .alert(
                Text("Clear history?", bundle: .module),
                isPresented: $isConfirmingHistoryClear
            ) {
                Button(role: .destructive) {
                    model.clearHistory()
                } label: {
                    Text("Clear all", bundle: .module)
                }
                Button(role: .cancel) {} label: {
                    Text("Cancel", bundle: .module)
                }
            } message: {
                Text("This will permanently delete all entries.", bundle: .module)
            }
            .alert(
                Text("Reset accessibility permission?", bundle: .module),
                isPresented: $isConfirmingAccessibilityReset
            ) {
                Button(role: .destructive) {
                    model.resetAccessibilityPermission()
                } label: {
                    Text("Reset and reopen settings", bundle: .module)
                }
                Button(role: .cancel) {} label: {
                    Text("Cancel", bundle: .module)
                }
            } message: {
                Text("This removes TorroWhisper from the Accessibility list so you can add it again. You will need to re-grant access afterwards.", bundle: .module)
            }
            .alert(
                Text("Delete post-processing?", bundle: .module),
                isPresented: Binding(
                    get: { modePendingDeletion != nil },
                    set: { if !$0 { modePendingDeletion = nil } }
                ),
                presenting: modePendingDeletion
            ) { mode in
                Button(role: .destructive) {
                    model.deleteMode(mode.id)
                } label: {
                    Text("Delete", bundle: .module)
                }
                Button(role: .cancel) {} label: {
                    Text("Cancel", bundle: .module)
                }
            } message: { mode in
                // Deleting the last entry flips post-processing off and leaves
                // the restored default in the list (the bridge re-creates it on
                // the next normalize anyway) — say so, or the reappearing
                // default reads as "delete did nothing".
                if model.availableModes.count == 1 {
                    Text(
                        "'\(mode.name)' will be permanently deleted. Post-processing will be turned off; the default post-processing stays available as a template.",
                        bundle: .module
                    )
                } else {
                    Text("'\(mode.name)' will be permanently deleted.", bundle: .module)
                }
            }
        }
        // No `.navigationSplitViewStyle(...)`: the default is what TorroMail
        // uses, and `.balanced` was the reason the sidebar's reveal chevron ended
        // up floating free in the hero's red.
        // Design guide §Fenster: at least 1080 × 660. Below that the 720-wide
        // content column cannot fit beside the sidebar at all.
        .frame(minWidth: 1080, minHeight: 660)
    }

    private var detailSection: SettingsSection {
        selectedSection ?? .overview
    }

    @ViewBuilder
    private func detailContent(for section: SettingsSection) -> some View {
        switch section {
        case .overview:
            // The overview is rendered outside the grouped form (it carries the
            // edge-to-edge hero), so nothing goes here.
            EmptyView()
        case .recording:
            recordingContent
        case .modes:
            EmptyView()
        case .dictionary:
            dictionaryContent
        case .history:
            historyContent
        case .languageModels:
            languageModelsContent
        case .startup:
            startupContent
        case .updates:
            UpdatesSettingsView(updaterController: updaterController)
        case .diagnostics:
            diagnosticsContent
        case .help:
            helpContent
        }
    }

    @ViewBuilder
    private var recordingContent: some View {
        Section {
            Picker(selection: model.binding(for: \.inputDeviceName)) {
                ForEach(deviceNames, id: \.self) { device in
                    Text(device).tag(device)
                }
            } label: {
                Text("Microphone", bundle: .module)
            }

            Button {
                model.refreshDevices()
            } label: {
                Text("Refresh devices", bundle: .module)
            }

            Toggle(isOn: model.binding(for: \.autoSwitchMicOnHotplug)) {
                Text("Switch microphone automatically when unplugged", bundle: .module)
            }
            Toggle(isOn: model.binding(for: \.showMicSwitchNotifications)) {
                Text("Show notification when microphone changes", bundle: .module)
            }
            .disabled(!model.settings.autoSwitchMicOnHotplug)
        } header: {
            Text("Audio source", bundle: .module)
        }

        // Deliberately the same picker as under Language models: the spoken
        // language is looked for here as often as there, and the duplicate
        // costs nothing — one binding, one stored value, no sync to maintain.
        Section {
            Picker(selection: model.languageBinding()) {
                ForEach(model.availableLanguageOptions) { option in
                    Text(option.label(locale: locale)).tag(option.code)
                }
            } label: {
                Text("Default language", bundle: .module)
            }
            unsupportedLanguageHint
        } header: {
            Text("Language", bundle: .module)
        } footer: {
            Text("Applies app-wide — the same setting as under “Language models”.", bundle: .module)
                .font(.caption)
                .foregroundStyle(.smallText)
                .fixedSize(horizontal: false, vertical: true)
        }

        Section {
            Picker(selection: model.binding(for: \.triggerMode)) {
                ForEach(TriggerMode.allCases) { mode in
                    Text(mode.label(locale: locale)).tag(mode)
                }
            } label: {
                Text("Mode", bundle: .module)
            }
            .pickerStyle(.segmented)
        } header: {
            Text("Trigger", bundle: .module)
        } footer: {
            Text(model.settings.triggerMode.helpText(locale: locale))
        }

        Section {
            LabeledContent {
                HStack(spacing: 12) {
                    Slider(
                        value: recordingOutputVolumeBinding,
                        in: 0 ... 100,
                        step: 5
                    )
                    .frame(width: 220)
                    .accessibilityLabel(Text("Output volume while recording", bundle: .module))
                    .accessibilityValue(recordingOutputVolumeLabel)

                    Text(recordingOutputVolumeLabel)
                        .monospacedDigit()
                        .foregroundStyle(.smallText)
                        .frame(width: 92, alignment: .trailing)
                }
            } label: {
                Text("Output volume while recording", bundle: .module)
            }
        } header: {
            Text("Other audio", bundle: .module)
        } footer: {
            Text("During a recording, TorroWhisper sets the system output to this percentage of its previous volume and restores it afterwards. 0% mutes it. Some output devices do not support software volume control.", bundle: .module)
                .font(.caption)
                .foregroundStyle(.smallText)
                .fixedSize(horizontal: false, vertical: true)
        }

        VoiceChatMuteSettingsSection(model: model, isSettingUp: $isSettingUpVoiceChatMute)

        Section {
            HotkeyRecorderField(
                title: model.hotkeyFieldTitle,
                currentHotkey: model.settings.hotkey,
                isCapturing: model.isCapturingHotkey,
                preview: model.hotkeyCapturePreview,
                errorText: model.hotkeyCaptureError,
                warningText: model.hotkeyRiskHint,
                warningDetails: model.hotkeyRiskHintDetails,
                onStartCapture: { model.startHotkeyCapture() },
                onCommit: { model.commitCapturedHotkey($0) },
                onCancel: { model.cancelHotkeyCapture() },
                onClear: { model.clearHotkeyCapture() },
                onPreview: { model.updateHotkeyCapturePreview($0) },
                onInvalid: { model.failHotkeyCapture($0) }
            )
        } header: {
            Text("Global hotkey", bundle: .module)
        }

        Section {
            Toggle(isOn: model.binding(for: \.insertTextAutomatically)) {
                Text("Insert text automatically", bundle: .module)
            }
            Toggle(isOn: model.binding(for: \.restoreClipboardAfterInsert)) {
                Text("Restore clipboard after inserting", bundle: .module)
            }
            .disabled(model.settings.alwaysCopyToClipboard)
            Toggle(isOn: model.binding(for: \.alwaysCopyToClipboard)) {
                Text("Always keep text in the clipboard", bundle: .module)
            }
        } header: {
            Text("Text output", bundle: .module)
        } footer: {
            Text("If no text field is focused, the text is copied to the clipboard instead of being inserted. With \"Always keep text in the clipboard\", every dictation stays in the clipboard, also after it was inserted.", bundle: .module)
                .font(.caption)
                .foregroundStyle(.smallText)
                .fixedSize(horizontal: false, vertical: true)
        }

        Section {
            // The bubble itself can no longer be disabled — the display is an
            // either/or choice between the two modes.
            Picker(selection: model.binding(for: \.liveTranscriptionEnabled)) {
                Text("Waveform — focus on speaking", bundle: .module).tag(false)
                Text("Live text — read while dictating", bundle: .module).tag(true)
            } label: {
                Text("Recording display", bundle: .module)
            }
            .disabled([.parakeet, .cohere].contains(model.settings.transcriptionBackend))

            if model.settings.transcriptionBackend == .parakeet {
                Text("Live text is available with Whisper. Parakeet uses the recording waveform and performs the optimized final transcription after you stop speaking.", bundle: .module)
                    .font(.caption)
                    .foregroundStyle(.smallText)
                    .fixedSize(horizontal: false, vertical: true)
            }

            if model.settings.transcriptionBackend == .cohere {
                Text("Live text is available with Whisper. Cohere Transcribe 2 transcribes after you stop speaking.", bundle: .module)
                    .font(.caption)
                    .foregroundStyle(.smallText)
                    .fixedSize(horizontal: false, vertical: true)
            }

            if model.settings.liveTranscriptionEnabled,
               model.settings.transcriptionBackend == .whisper {
                // Say the trade-off plainly instead of letting the user discover
                // it mid-sentence: the preview cannot keep up, by construction.
                Text(
                    "Displays the recognized text in the recording window while you speak. Only the final result is inserted. The text lags a sentence or two behind and falls further behind the longer you speak — speech recognition only works on whole passages, not word by word.",
                    bundle: .module
                )
                .font(.caption)
                .foregroundStyle(.smallText)
            }

            // Style and color only affect the waveform mode.
            Picker(selection: model.binding(for: \.waveformStyle)) {
                ForEach(WaveformStyle.allCases) { style in
                    Text(style.label(locale: locale)).tag(style)
                }
            } label: {
                Text("Style", bundle: .module)
            }
            .disabled(model.settings.liveTranscriptionEnabled && model.settings.transcriptionBackend == .whisper)

            Picker(selection: model.binding(for: \.waveformColor)) {
                ForEach(WaveformColor.allCases) { color in
                    Text(color.label(locale: locale))
                        .foregroundStyle(color.swiftUIColor)
                        .tag(color)
                }
            } label: {
                Text("Color", bundle: .module)
            }
            .disabled(model.settings.liveTranscriptionEnabled && model.settings.transcriptionBackend == .whisper)

            // Size step of the indicator and the toasts (#117). Replaces the
            // former "large view" toggle; the selected segment carries the
            // app tint (Torro red) from `LocalizedRoot`.
            Picker(selection: model.binding(for: \.recordingIndicatorSize)) {
                ForEach(RecordingIndicatorSize.allCases) { size in
                    Text(size.label(locale: locale)).tag(size)
                }
            } label: {
                Text("Indicator size", bundle: .module)
            }
            .pickerStyle(.segmented)
            .tint(.torroAccent)

            Text(
                "Normal 1.0× · Large 1.5× · Extra large 2.0×. Text and dimensions of the indicator grow together; smallest text 11 pt.",
                bundle: .module
            )
            .font(.system(size: 11))
            // Small help text (docs/DESIGN.md §2, SmallTextStyle).
            .foregroundStyle(.smallText)
            .fixedSize(horizontal: false, vertical: true)

            Toggle(isOn: model.binding(for: \.highContrastRecordingIndicator)) {
                Text("High contrast", bundle: .module)
            }
        } header: {
            Text("Recording indicator", bundle: .module)
        }
    }

    private var recordingOutputVolumeBinding: Binding<Double> {
        Binding(
            get: { Double(model.settings.recordingOutputVolumePercent) },
            set: { newValue in
                model.settings.recordingOutputVolumePercent = min(UInt32(newValue.rounded()), 100)
                model.requestAutoSave()
            }
        )
    }

    private var recordingOutputVolumeLabel: String {
        switch model.settings.recordingOutputVolumePercent {
        case 0:
            return L("Muted", locale: locale)
        case 100:
            return L("Unchanged", locale: locale)
        case let percent:
            return "\(percent) %"
        }
    }

    @ViewBuilder
    private var modesContent: some View {
        Section {
            PostProcessingOffTile(
                isActive: !model.settings.postProcessingEnabled,
                onActivate: { model.disablePostProcessing() }
            )
            .listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0))
        }
        Section {
            ForEach(model.availableModes) { mode in
                ModeListTile(
                    mode: mode,
                    summary: modeSummary(mode),
                    isActive: model.settings.postProcessingEnabled && model.settings.activeModeId == mode.id,
                    onActivate: { model.activateMode(mode.id) },
                    onEdit: { editingMode = mode },
                    onDelete: { modePendingDeletion = mode }
                )
                .listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0))
            }

        } header: {
            Text("Your post-processing profiles", bundle: .module)
        }
    }

    private func modeSummary(_ mode: ProcessingMode) -> String {
        let choice = mode.postProcessingChoice ?? model.postProcessingChoiceBinding.wrappedValue
        let modelName = model.postProcessingChoiceLabel(choice)
        let selection = mode.postProcessingChoice == nil
            ? String(format: L("Global: %@", locale: locale), modelName) : modelName
        return selection + " · " + L(mode.effectiveDictionaryEnabled ? "Dictionary on" : "Dictionary off", locale: locale)
    }

    @ViewBuilder
    private var dictionaryContent: some View {
        Section {
            if model.settings.dictionary.isEmpty {
                Text("No entries yet. Add a word that Whisper transcribes incorrectly and the replacement that should be used instead.", bundle: .module)
                    .font(.callout)
                    .foregroundStyle(.smallText)
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                ForEach(model.settings.dictionary) { entry in
                    DictionaryEntryRow(
                        patternBinding: model.dictionaryBinding(entryID: entry.id, for: \.pattern),
                        replacementBinding: model.dictionaryBinding(entryID: entry.id, for: \.replacement),
                        caseSensitiveBinding: model.dictionaryBinding(entryID: entry.id, for: \.caseSensitive),
                        wholeWordBinding: model.dictionaryBinding(entryID: entry.id, for: \.wholeWord),
                        onDelete: { model.deleteDictionaryEntry(id: entry.id) }
                    )
                    .listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0))
                }
            }

            HStack(spacing: 10) {
                Button {
                    model.addDictionaryEntry()
                } label: {
                    Text("Add entry", bundle: .module)
                }
                Spacer()
            }
        } header: {
            Text("Word replacements", bundle: .module)
        } footer: {
            Text("Replacements run on the raw transcript before any post-processing. Each replacement can be applied case-sensitively or only to whole words.", bundle: .module)
                .font(.caption)
                .foregroundStyle(.smallText)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    @ViewBuilder
    private var historyContent: some View {
        Section {
            Toggle(isOn: model.binding(for: \.historyEnabled)) {
                Text("Record history", bundle: .module)
            }
            Stepper(
                value: model.binding(for: \.historyMaxEntries),
                in: historyMaxEntriesMin...historyMaxEntriesLimit,
                step: 10
            ) {
                HStack {
                    Text("Maximum history entries", bundle: .module)
                    Spacer()
                    Text("\(model.settings.historyMaxEntries)")
                        .foregroundStyle(.smallText)
                        .monospacedDigit()
                }
            }
        } header: {
            Text("Settings", bundle: .module)
        } footer: {
            Text("History records the final transcript of each dictation, including ones cancelled with Escape. When the cap is reached, the oldest entry is dropped.", bundle: .module)
                .font(.caption)
                .foregroundStyle(.smallText)
                .fixedSize(horizontal: false, vertical: true)
        }

        Section {
            Toggle(isOn: model.binding(for: \.saveAudioRecordings)) {
                Text("Save audio recording as MP3", bundle: .module)
            }
            Toggle(isOn: model.binding(for: \.saveTranscripts)) {
                Text("Save transcript as text file", bundle: .module)
            }
            LabeledContent {
                Text(model.settings.saveDirectory.isEmpty
                     ? L("No folder selected", locale: locale)
                     : model.settings.saveDirectory)
                    .foregroundStyle(.smallText)
                    .lineLimit(1)
                    .truncationMode(.middle)
            } label: {
                Text("Folder", bundle: .module)
            }
            HStack {
                Button {
                    model.chooseSaveDirectory()
                } label: {
                    Text("Choose folder…", bundle: .module)
                }
                Button {
                    model.revealSaveDirectoryInFinder()
                } label: {
                    Text("Show in Finder", bundle: .module)
                }
                .disabled(model.settings.saveDirectory.isEmpty)
            }
        } header: {
            Text("Save to disk", bundle: .module)
        } footer: {
            Text("Saves each completed dictation into the chosen folder: the recording as MP3 and/or the transcript as a .txt, with matching timestamped names. A folder must be selected; cancelled dictations are not saved.", bundle: .module)
                .font(.caption)
                .foregroundStyle(.smallText)
                .fixedSize(horizontal: false, vertical: true)
        }

        Section {
            if model.history.isEmpty {
                Text("No history yet.", bundle: .module)
                    .font(.callout)
                    .foregroundStyle(.smallText)
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                ForEach(model.history) { entry in
                    HistoryEntryRow(
                        entry: entry,
                        onDelete: { model.deleteHistoryEntry(id: entry.id) },
                        onCopy: { model.copyHistoryEntry(id: entry.id) }
                    )
                    .listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0))
                }
            }

            HStack {
                Spacer()
                Button(role: .destructive) {
                    isConfirmingHistoryClear = true
                } label: {
                    Text("Clear all", bundle: .module)
                }
                .disabled(model.history.isEmpty)
            }
        } header: {
            Text("Recent dictations", bundle: .module)
        }
    }

    private var transcriptionFooter: LocalizedStringKey {
        switch model.settings.transcriptionBackend {
        case .parakeet:
            return "Parakeet detects the spoken language automatically among its 25 supported languages. The selected default is also used by post-processing and Whisper alternatives."
        case .cohere:
            return "Cohere Transcribe 2 supports 14 languages. A set language is more reliable for short dictations than automatic detection."
        case .whisper, .cloud:
            return "The default language applies app-wide and is used for transcription."
        }
    }

    /// Says that dictation is blocked, right below the language picker.
    @ViewBuilder
    private var unsupportedLanguageHint: some View {
        if let language = model.languageUnsupportedByCohere {
            Label {
                Text(String(format: L("Cohere Transcribe 2 does not support %@. Choose another language or model to dictate.", locale: locale), language))
                    .foregroundStyle(.smallText)
                    .fixedSize(horizontal: false, vertical: true)
            } icon: {
                Image(systemName: "exclamationmark.triangle.fill")
                    .foregroundStyle(.orange)
                    .accessibilityHidden(true)
            }
            .font(.callout)
        }
    }

    /// Download, loading and errors of the selected Cohere Transcribe 2.
    @ViewBuilder
    private var cohereStatusRows: some View {
        let status = model.cohereStatus
        if status.isPreparing {
            VStack(alignment: .leading, spacing: 4) {
                CohereProgressView(status: status)
                Text(L(status.summary, locale: locale))
                    .font(.callout)
                    .foregroundStyle(.smallText)
                    .fixedSize(horizontal: false, vertical: true)
                if status.isReady {
                    Text("You can keep dictating with the current model in the meantime.", bundle: .module)
                        .font(.caption)
                        .foregroundStyle(.smallText)
                }
            }
        } else if let error = status.error {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(L(status.summary, locale: locale))
                    Text(error)
                        .font(.caption)
                        .foregroundStyle(.smallText)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: 8)
                Button {
                    model.prepareCohere()
                } label: {
                    Text("Try again", bundle: .module)
                }
            }
        }
    }

    @ViewBuilder
    private var languageModelsContent: some View {
        Section {
            // Grouped by tier (#67): a header per tier, the models indented
            // below it. Menus render section headers but no indentation of
            // their own, hence the em-space prefix.
            Picker(selection: model.transcriptionModelBinding()) {
                ForEach(model.transcriptionModelGroups, id: \.tier) { group in
                    Section(group.tier.title(locale: locale)) {
                        ForEach(group.options) { option in
                            Text("\u{2003}\(option.label)")
                                .tag(option.tag)
                                .disabled(!option.isEnabled)
                        }
                    }
                }
            } label: {
                Text("Transcription model", bundle: .module)
            }

            if model.settings.transcriptionBackend == .cloud {
                Text("Audio is sent to the cloud provider for transcription. Nothing falls back to local transcription when a request fails.", bundle: .module)
                    .font(.caption)
                    .foregroundStyle(.smallText)
            }

            if let preparing = model.parakeetStatus.preparingModel,
               model.parakeetStatus.isReady,
               let info = model.parakeetInfo(preparing) {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text(
                        String(
                            format: L("Preparing %@ … you can keep dictating in the meantime.", locale: locale),
                            info.displayLabel
                        )
                    )
                    .font(.callout)
                    .foregroundStyle(.smallText)
                }
            }

            if model.settings.transcriptionBackend == .cohere {
                cohereStatusRows
            }

            if let size = model.legacyParakeetV3SizeText {
                LabeledContent {
                    Button {
                        model.deleteLegacyParakeetV3()
                    } label: {
                        Text("Delete", bundle: .module)
                    }
                } label: {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Parakeet TDT v3 was removed", bundle: .module)
                        Text(String(format: L("Parakeet Ultra replaces it. The old model still takes up about %@ on your Mac.", locale: locale), size))
                            .font(.caption)
                            .foregroundStyle(.smallText)
                    }
                }
            }

            // The default language sits with the transcription model, not in a
            // section of its own: it is the language you dictate in, so it is
            // looked for right here. The same picker appears under Recording —
            // both hang on `languageBinding()`, so they cannot drift apart.
            Picker(selection: model.languageBinding()) {
                ForEach(model.availableLanguageOptions) { option in
                    Text(option.label(locale: locale)).tag(option.code)
                }
            } label: {
                Text("Default language", bundle: .module)
            }
            unsupportedLanguageHint

            Button {
                managerTab = .transcription
                isManagingLanguageModels = true
            } label: {
                Text("Manage language models…", bundle: .module)
            }
        } header: {
            Text("Transcription", bundle: .module)
        } footer: {
            Text(transcriptionFooter, bundle: .module)
            .font(.caption)
            .foregroundStyle(.smallText)
            .fixedSize(horizontal: false, vertical: true)
        }

        Section {
            Picker(selection: model.binding(for: \.activePostProcessingModel)) {
                if model.settings.activePostProcessingModel == nil {
                    Text("Configured local model", bundle: .module)
                        .tag(Optional<LlmModelRefDTO>.none)
                }
                ForEach(model.availableRegistryPostProcessingModels) { entry in
                    Text(entry.displayName).tag(Optional(entry.modelRef))
                }
            } label: {
                Text("Language model", bundle: .module)
            }

            Button {
                managerTab = .postProcessing
                isManagingLanguageModels = true
            } label: {
                Text("Manage language models…", bundle: .module)
            }
        } header: {
            Text("Post-processing", bundle: .module)
        }

        Section {
            Button {
                isManagingCloudModels = true
            } label: {
                Text("Cloud models & API keys…", bundle: .module)
            }
        } header: {
            Text("API keys", bundle: .module)
        } footer: {
            Text("Cloud models need an API key, stored in your macOS Keychain.", bundle: .module)
                .font(.caption)
                .foregroundStyle(.smallText)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    @ViewBuilder
    private var startupContent: some View {
        Section {
            Toggle(isOn: model.launchAtLoginBinding) {
                Text("Launch at login", bundle: .module)
            }
        } header: {
            Text("System startup", bundle: .module)
        }

        Section {
            Picker(selection: model.binding(for: \.uiLanguage)) {
                ForEach(UiLanguage.allCases) { option in
                    Text(option.displayLabel).tag(option)
                }
            } label: {
                Text("App language", bundle: .module)
            }
        } header: {
            Text("Language", bundle: .module)
        } footer: {
            VStack(alignment: .leading, spacing: 4) {
                Text("“System” follows your macOS language setting.", bundle: .module)
                Text("Changes take effect after restarting TorroWhisper.", bundle: .module)
            }
            .font(.caption)
            .foregroundStyle(.smallText)
        }

        Section {
            Toggle(isOn: model.binding(for: \.vadEnabled)) {
                Text("Voice Activity Detection", bundle: .module)
            }

            LabeledContent {
                HStack(spacing: 10) {
                    Slider(
                        value: Binding(
                            get: { Double(model.settings.vadSilenceMs) },
                            set: {
                                model.settings.vadSilenceMs = UInt32($0.rounded())
                                model.requestAutoSave()
                            }
                        ),
                        in: 300...2_500,
                        step: 50
                    )
                    .frame(width: 200)
                    .accessibilityLabel(Text("Silence stop", bundle: .module))
                    .accessibilityValue(
                        String(format: L("%d milliseconds", locale: locale), Int(model.settings.vadSilenceMs))
                    )
                    Text("\(model.settings.vadSilenceMs) ms")
                        .foregroundStyle(.smallText)
                        .monospacedDigit()
                        .frame(width: 70, alignment: .trailing)
                }
            } label: {
                Text("Silence stop", bundle: .module)
            }
        } header: {
            Text("Dictation stop", bundle: .module)
        }
    }

    @ViewBuilder
    private var diagnosticsContent: some View {
        Section {
            Text(L(model.diagnostics.summary, locale: locale))
                .font(.subheadline)
                .foregroundStyle(.smallText)

            HStack(spacing: 10) {
                Button {
                    model.refreshDiagnostics()
                } label: {
                    Text("Refresh", bundle: .module)
                }
                Button {
                    model.openSystemSettings()
                } label: {
                    Text("Open System Settings", bundle: .module)
                }
            }
        } header: {
            Text("Overview", bundle: .module)
        }

        Section {
            ForEach(model.diagnostics.items) { item in
                DiagnosticStatusRow(item: item, onFix: applyDiagnosticFix)
                    .listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0))
            }
        } header: {
            Text("Details", bundle: .module)
        }

        logFileSection
        lastTimingSection
        benchmarkSection
        whisperExpertSection
    }

    /// Log file access and the diagnostics snapshot — support material, so it
    /// lives next to the diagnostics status cards instead of in Help.
    @ViewBuilder
    private var logFileSection: some View {
        Section {
            Text("TorroWhisper writes events and errors to a log file. Attach it when reporting problems.", bundle: .module)
                .font(.callout)
                .foregroundStyle(.smallText)

            Button {
                revealLogFileInFinder()
            } label: {
                Text("Show log file in Finder", bundle: .module)
            }
            Button {
                copyRecentLogToClipboard()
            } label: {
                Text("Copy recent log to clipboard", bundle: .module)
            }
            HStack(spacing: 10) {
                Button {
                    writeDiagnosticsToLog()
                } label: {
                    Text("Write diagnostics to log", bundle: .module)
                }
                if let confirmation = diagnosticsLogConfirmation {
                    Text(confirmation)
                        .font(.caption)
                        .foregroundStyle(.smallText)
                }
            }
        } header: {
            Text("Log file", bundle: .module)
        }
    }

    /// Per-stage latency of the most recent dictation (#43).
    @ViewBuilder
    private var lastTimingSection: some View {
        Section {
            if model.lastTiming.revision == 0 {
                Text("No dictation measured yet.", bundle: .module)
                    .font(.callout)
                    .foregroundStyle(.smallText)
            } else {
                let timing = model.lastTiming
                timingRow("Audio length", timing.audioSecs)
                if timing.whisperLoadSecs > 0 {
                    timingRow("Model load", timing.whisperLoadSecs)
                }
                timingRow("Resampling", timing.resampleSecs)
                timingRow("Whisper state creation", timing.stateSecs)
                timingRow("Whisper inference", timing.inferenceSecs)
                if timing.postProcessingSecs > 0 {
                    timingRow("Post-processing (LLM)", timing.postProcessingSecs)
                }
                timingRow("Text insertion", timing.insertionSecs)
                timingRow("Total after stop", timing.totalAfterStopSecs)
                LabeledContent {
                    Text(verbatim: String(format: "%.2f×", timing.realTimeFactor))
                } label: {
                    Text("Real-time factor", bundle: .module)
                }
            }
        } header: {
            Text("Last dictation timing", bundle: .module)
        } footer: {
            Text("Whisper and LLM post-processing are timed separately, so you can tell which one dominates.", bundle: .module)
        }
    }

    private func timingRow(_ label: LocalizedStringKey, _ seconds: Float) -> some View {
        LabeledContent {
            Text(verbatim: String(format: "%.2f s", seconds))
        } label: {
            Text(label, bundle: .module)
        }
    }

    /// Model & thread benchmark trigger and results (#43).
    @ViewBuilder
    private var benchmarkSection: some View {
        Section {
            Button {
                model.runBenchmark()
            } label: {
                Text("Run benchmark", bundle: .module)
            }
            .disabled(
                model.isBenchmarkRunning
                    || model.runtime.isRecording
                    || model.runtime.isTranscribing
            )

            if model.isBenchmarkRunning {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.small)
                    Text("Benchmarking… this can take a while.", bundle: .module)
                        .font(.caption)
                        .foregroundStyle(.smallText)
                }
            }
            if let error = model.benchmarkError {
                Text(error)
                    .font(.caption)
                    .foregroundStyle(.red)
            }
            if let report = model.benchmarkReport {
                Text(verbatim: String(format: "Reference audio: %.1f s", report.audioSecs))
                    .font(.caption)
                    .foregroundStyle(.smallText)
                ForEach(report.rows) { row in
                    benchmarkRow(row)
                        .listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0))
                }
            }
        } header: {
            Text("Model & thread benchmark", bundle: .module)
        } footer: {
            Text("Transcribes a fixed reference clip with each installed model and across thread counts (1/2/4/6/8), so the fastest option can be chosen from real measurements instead of assumptions.", bundle: .module)
        }
    }

    @ViewBuilder
    private func benchmarkRow(_ row: BenchmarkRowDTO) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack {
                Text(verbatim: row.modelLabel)
                    .font(.callout.weight(.medium))
                Spacer()
                if row.kind == "threads" {
                    Text(verbatim: "\(row.threadCount) threads")
                        .font(.caption)
                        .foregroundStyle(.smallText)
                }
            }
            if !row.modelAvailable || row.inferenceSecs == 0 {
                Text(verbatim: row.note)
                    .font(.caption)
                    .foregroundStyle(.smallText)
            } else {
                Text(verbatim: String(
                    format: "load %.2fs · inference %.2fs · RTF %.2f× · %.0f MB · quality %.0f%%",
                    row.loadSecs,
                    row.inferenceSecs,
                    row.realTimeFactor,
                    row.loadRssMb,
                    row.qualityScore * 100
                ))
                .font(.caption)
                .foregroundStyle(.smallText)
            }
        }
        .padding(.vertical, 2)
    }

    /// Expert Whisper decoding controls (#43): thread count + single-segment.
    @ViewBuilder
    private var whisperExpertSection: some View {
        Section {
            Stepper(value: model.binding(for: \.whisperThreadCount), in: 0...16) {
                LabeledContent {
                    Text(
                        model.settings.whisperThreadCount == 0
                            ? L("Auto", locale: locale)
                            : "\(model.settings.whisperThreadCount)"
                    )
                } label: {
                    Text("Whisper threads", bundle: .module)
                }
            }
            Toggle(isOn: model.binding(for: \.whisperSingleSegment)) {
                Text("Force single segment", bundle: .module)
            }
        } header: {
            Text("Whisper (expert)", bundle: .module)
        } footer: {
            Text("Threads 0 = automatic. Single segment can be faster on very short dictations but may hurt punctuation on longer ones. Choose values based on the benchmark above.", bundle: .module)
        }
    }

    @ViewBuilder
    private var helpContent: some View {
        Section {
            HStack(spacing: 12) {
                TorroLogoTile(size: 40)

                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: "TorroWhisper")
                        .font(.title3.weight(.semibold))
                    Text("Local dictation for macOS", bundle: .module)
                        .font(.caption)
                        .foregroundStyle(.smallText)
                }

                Spacer(minLength: 0)
            }
            .padding(.vertical, 2)

            LabeledContent {
                Text(appVersionString)
            } label: {
                Text("Version", bundle: .module)
            }
            LabeledContent {
                Text(bundleIdentifierString)
            } label: {
                Text("Bundle", bundle: .module)
            }

            Button {
                openReleaseNotes()
            } label: {
                Text("Open release notes on GitHub", bundle: .module)
            }
            .disabled(!canOpenReleaseNotes)
        } header: {
            Text("About TorroWhisper", bundle: .module)
        }

        Section {
            LabeledContent {
                if model.microphoneAuthorizationStatus == .authorized {
                    permissionGrantedIndicator(summary: model.microphonePermissionSummary)
                } else {
                    Button {
                        model.checkAndRequestMicrophoneAccess()
                    } label: {
                        Text("Check", bundle: .module)
                    }
                    .help(model.microphonePermissionSummary)
                }
            } label: {
                Text("Microphone", bundle: .module)
            }

            LabeledContent {
                HStack(spacing: 8) {
                    if model.accessibilityTrusted {
                        permissionGrantedIndicator(summary: model.accessibilityPermissionSummary)
                    } else {
                        Button {
                            model.checkAndRequestAccessibilityAccess()
                        } label: {
                            Text("Check", bundle: .module)
                        }
                        .help(model.accessibilityPermissionSummary)
                    }

                    Button(role: .destructive) {
                        isConfirmingAccessibilityReset = true
                    } label: {
                        Text("Reset", bundle: .module)
                    }
                }
            } label: {
                Text("Accessibility", bundle: .module)
            }
        } header: {
            Text("Permissions", bundle: .module)
        } footer: {
            Text("If text insertion stops working even though TorroWhisper is listed under Accessibility, reset the permission and add the app again.", bundle: .module)
        }

        Section {
            Text("You can restart the setup assistant anytime to reconfigure microphone, hotkey, and language models.", bundle: .module)
                .font(.callout)
                .foregroundStyle(.smallText)

            Button {
                onReopenOnboarding()
            } label: {
                Text("Restart onboarding", bundle: .module)
            }
        } header: {
            Text("Setup", bundle: .module)
        }

    }

    private func permissionGrantedIndicator(summary: String) -> some View {
        Image(systemName: "checkmark.circle.fill")
            .foregroundStyle(.green)
            .help(summary)
            .accessibilityLabel(summary)
    }

    /// Runs the remedy a diagnostic item offers, so permissions can be granted
    /// right where the problem is reported instead of only in the onboarding
    /// wizard. The status is re-read afterwards because macOS may grant the
    /// permission immediately (native prompt) rather than via System Settings.
    private func applyDiagnosticFix(_ fix: DiagnosticFix) {
        switch fix {
        case .microphonePermission:
            model.checkAndRequestMicrophoneAccess()
        case .accessibilityPermission:
            model.checkAndRequestAccessibilityAccess()
        }
        model.refreshDiagnostics()
    }

    /// Asks the bridge to append a diagnostics snapshot (settings, hotkey,
    /// model inventories) to the log so a single file answers support cases.
    private func writeDiagnosticsToLog() {
        diagnosticsLogConfirmation = (try? BridgeClient().writeDiagnosticsLog())
            ?? L("Diagnostics could not be written.", locale: locale)
    }

    private func revealLogFileInFinder() {
        guard let path = try? BridgeClient().getLogPath() else { return }
        let url = URL(fileURLWithPath: path)
        if FileManager.default.fileExists(atPath: path) {
            NSWorkspace.shared.activateFileViewerSelecting([url])
        } else {
            NSWorkspace.shared.activateFileViewerSelecting([url.deletingLastPathComponent()])
        }
    }

    /// Copies the last 500 log lines so they can be pasted into a bug report.
    private func copyRecentLogToClipboard() {
        guard let path = try? BridgeClient().getLogPath(),
              let content = try? String(contentsOfFile: path, encoding: .utf8)
        else { return }
        let tail = content
            .split(separator: "\n", omittingEmptySubsequences: false)
            .suffix(500)
            .joined(separator: "\n")
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(tail, forType: .string)
    }

    private var appVersionString: String {
        Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "—"
    }

    private var bundleIdentifierString: String {
        Bundle.main.bundleIdentifier ?? "—"
    }

    private var canOpenReleaseNotes: Bool {
        appVersionString != "—" && appVersionString != "0.0.0"
    }

    private func openReleaseNotes() {
        guard canOpenReleaseNotes,
              let url = URL(string: "https://github.com/mahype/TorroWhisper/releases/tag/v\(appVersionString)")
        else { return }
        NSWorkspace.shared.open(url)
    }

    private var deviceNames: [String] {
        var names = model.devices.map(\.name)
        if names.isEmpty {
            return [model.settings.inputDeviceName]
        }
        let saved = model.settings.inputDeviceName
        if !saved.isEmpty && !names.contains(saved) {
            names.insert(saved, at: 0)
        }
        return names
    }
}
