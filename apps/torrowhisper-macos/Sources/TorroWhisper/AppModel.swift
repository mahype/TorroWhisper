import AppKit
import ApplicationServices
import AVFoundation
import Foundation
import SwiftUI

@MainActor
final class AppModel: ObservableObject {
    @Published var settings: AppSettings = .default
    @Published var devices: [DeviceDTO] = []
    @Published var modelStatus: ModelStatusDTO = .empty
    @Published var modelStatusList: [ModelStatusDTO] = []
    @Published var parakeetStatus: ParakeetModelStatusDTO = .empty
    @Published var cohereStatus: CohereModelStatusDTO = .empty
    @Published var llmStatusList: [LlmModelStatusDTO] = []
    @Published var customLlmStatusList: [CustomLlmStatusDTO] = []
    @Published var ollamaModels: [RemoteModelDTO] = []
    @Published var lmStudioModels: [RemoteModelDTO] = []
    @Published var ollamaModelsError: String?
    @Published var lmStudioModelsError: String?
    /// Unified model registry (local presets, custom GGUF, cloud, enabled remote),
    /// each entry carrying its app-wide `enabled` flag. Source for the cloud rows
    /// and enable state in the language-models manager.
    @Published var llmRegistry: [LlmRegistryEntryDTO] = []
    @Published var cloudTranscriptionModels: [CloudTranscriptionModelDTO] = []
    @Published var diagnostics: DiagnosticsDTO = .empty
    @Published var runtime: RuntimeStatusDTO = .empty
    /// Latency breakdown of the most recent dictation (#43). `revision == 0`
    /// until the first dictation completes.
    @Published var lastTiming: StageTimingDTO = .empty
    /// Result of the last whisper benchmark run (#43), or nil if never run.
    @Published var benchmarkReport: BenchmarkReportDTO?
    /// True while a benchmark is running so the UI can show progress and disable
    /// the trigger.
    @Published var isBenchmarkRunning = false
    /// Error from the last benchmark attempt, if any.
    @Published var benchmarkError: String?
    @Published var bridgeError: String?
    @Published var onboardingStep: Int = 0
    @Published var editingModeID: String = "cleanup"
    @Published var isCapturingHotkey = false
    @Published var hotkeyCapturePreview = ""
    @Published var hotkeyCaptureError: String?
    @Published var history: [HistoryEntry] = []
    private var lastSeenHistoryRevision: UInt64 = 0

    var onStateChanged: (() -> Void)?
    var onMicSwitched: ((MicSwitchNotification) -> Void)?
    /// Fired with a localized hint when muting the voice chat was skipped
    /// (device missing, or it is the dictation microphone) (#106).
    var onVoiceChatMuteNotice: ((String) -> Void)?
    /// Fired when the microphone delivers no audio — muted at the CoreAudio
    /// level at recording start, or after a recording came back as pure
    /// silence, with the cause narrowed down as far as possible (#76).
    var onMicProblem: ((MicProblemNotification) -> Void)?

    private let bridge = BridgeClient()
    private var timer: Timer?
    private var hotkeyBeforeCapture = AppSettings.default.hotkey
    private var persistedSettingsSnapshot: AppSettings = .default
    private var pendingAutoSaveTask: Task<Void, Never>?
    private static let autoSaveDebounceNanoseconds: UInt64 = 500_000_000
    private var lastSeenMicSwitchEventCount: UInt64 = 0
    private var lastSeenVoiceChatMuteNoticeCount: UInt64 = 0
    private var lastSeenDictationErrorCount: UInt64 = 0
    private var lastSeenSilentRecordingCount: UInt64 = 0
    private var wasRecording = false
    /// Cause found for the last silent recording, keyed by its error count;
    /// while it is the latest error, the bubble names that cause instead of
    /// the generic "no audio signal" text from the bridge (#76).
    private var silentRecordingProblem: (errorCount: UInt64, cause: MicProblemCause)?
    private var dictationErrorOccurredAt: Date?
    /// How long the red error bubble stays visible after a dictation failure.
    private static let dictationErrorDisplaySeconds: TimeInterval = 6
    private var lastSeenDictationSuccessCount: UInt64 = 0
    /// Success count at which `lastTiming` was last refreshed, so the timing
    /// report is fetched once per completed dictation instead of every poll (#43).
    private var lastTimingSuccessCount: UInt64 = 0
    private var dictationSuccessOccurredAt: Date?
    private var lastSeenClipboardNoticeCount: UInt64 = 0
    private var clipboardNoticeOccurredAt: Date?
    /// How long the orange "copied to clipboard" bubble stays visible. Longer
    /// than "done": the user has to notice it and paste by hand.
    private static let clipboardNoticeDisplaySeconds: TimeInterval = 4
    /// Whether the last poll tick saw a time-limited bubble (done/error) on
    /// screen; lets the poll fire one final refresh after it expires.
    private var lastTransientBubbleVisible = false
    /// How long the brief green "done" bubble stays visible after a successful
    /// dictation. Short on purpose — just enough that a fast completion reads as
    /// "finished" instead of the bubble silently vanishing.
    private static let dictationDoneDisplaySeconds: TimeInterval = 1.2

    /// Message of a recent dictation failure while it should still be shown
    /// in the recording bubble; nil once the display window has elapsed.
    var currentDictationErrorMessage: String? {
        guard let dictationErrorOccurredAt,
              Date().timeIntervalSince(dictationErrorOccurredAt) < Self.dictationErrorDisplaySeconds,
              !runtime.lastDictationError.isEmpty
        else {
            return nil
        }
        if let problem = silentRecordingProblem, problem.errorCount == runtime.dictationErrorCount {
            return Self.micProblemTitle(
                problem.cause, device: runtime.silentRecordingDevice, locale: settings.effectiveLocale
            )
        }
        return runtime.lastDictationError
    }

    static func micProblemTitle(_ cause: MicProblemCause, device: String, locale: Locale) -> String {
        switch cause {
        case .muted:
            return String(format: L("Microphone '%@' is muted.", locale: locale), device)
        case .permissionDenied:
            return L("TorroWhisper has no microphone access.", locale: locale)
        case .noSignal:
            return String(format: L("Microphone '%@' delivers no signal.", locale: locale), device)
        }
    }

    /// True for a short window right after a dictation completed successfully,
    /// so the recording bubble can flash a green "done" state instead of just
    /// disappearing (which on fast machines looked like a crash).
    var isShowingDictationDone: Bool {
        guard let dictationSuccessOccurredAt else { return false }
        return Date().timeIntervalSince(dictationSuccessOccurredAt) < Self.dictationDoneDisplaySeconds
    }

    /// Message of a recent "text only in the clipboard" result while the
    /// bubble should still show it; nil once the display window has elapsed.
    var currentClipboardNotice: String? {
        guard let clipboardNoticeOccurredAt,
              Date().timeIntervalSince(clipboardNoticeOccurredAt) < Self.clipboardNoticeDisplaySeconds,
              !runtime.lastClipboardNotice.isEmpty
        else {
            return nil
        }
        return runtime.lastClipboardNotice
    }

    init() {
        reloadAll()
        startPolling()
    }

    var modelDownloadProgress: Double? {
        guard let basisPoints = modelStatus.progressBasisPoints else {
            return nil
        }
        return Double(basisPoints) / 10_000.0
    }

    var hotkeyDisplayText: String {
        runtime.hotkeyRegistered ? runtime.hotkeyText : settings.hotkey
    }

    var hotkeyFieldTitle: String {
        let locale = settings.effectiveLocale
        return isCapturingHotkey
            ? L("Press your keyboard shortcut now", locale: locale)
            : L("Global hotkey", locale: locale)
    }

    var selectedLanguageCode: String {
        TranscriptionLanguageOption.option(
            for: settings.transcriptionLanguage,
            additional: cohereLanguageOptions
        )?.code ?? "auto"
    }

    /// Languages of Cohere Transcribe 2; some are not in the common list.
    private var cohereLanguageOptions: [TranscriptionLanguageOption] {
        cohereStatus.supportedLanguages.map { TranscriptionLanguageOption(code: $0) }
    }

    /// Name of the selected language if Cohere Transcribe 2 is selected and
    /// does not know it. Dictation is blocked then instead of producing text
    /// in another language.
    var languageUnsupportedByCohere: String? {
        guard settings.transcriptionBackend == .cohere,
              selectedLanguageCode != TranscriptionLanguageOption.automatic.code,
              !cohereStatus.supportedLanguages.isEmpty,
              !cohereStatus.supportedLanguages.contains(selectedLanguageCode)
        else { return nil }
        return TranscriptionLanguageOption(code: selectedLanguageCode).label(locale: settings.effectiveLocale)
    }

    var availableLanguageOptions: [TranscriptionLanguageOption] {
        let automatic = TranscriptionLanguageOption.automatic
        let offered = settings.transcriptionBackend == .cohere && !cohereLanguageOptions.isEmpty
            ? cohereLanguageOptions
            : TranscriptionLanguageOption.common
        let localized = offered
            .filter { $0 != automatic }
            .sorted {
                $0.label(locale: settings.effectiveLocale)
                    .localizedStandardCompare($1.label(locale: settings.effectiveLocale)) == .orderedAscending
            }
        guard let current = TranscriptionLanguageOption.option(
                  for: settings.transcriptionLanguage,
                  additional: cohereLanguageOptions
              ),
              current != automatic,
              !localized.contains(current)
        else {
            return [automatic] + localized
        }
        return [automatic, current] + localized
    }

    var activeProviderLabel: String {
        runtime.providerSummary
    }

    var selectedModelDisplayName: String {
        switch settings.transcriptionBackend {
        case .parakeet: return parakeetStatus.displayLabel
        case .whisper: return settings.localModel.displayName
        case .cloud: return cloudTranscriptionLabel(settings.cloudTranscription)
        case .cohere: return cohereStatus.displayLabel
        }
    }

    /// "OpenAI · GPT-4o Transcribe" for the selected cloud model.
    func cloudTranscriptionLabel(_ ref: CloudTranscriptionModelRef?) -> String {
        guard let ref else { return TranscriptionBackend.cloud.displayName }
        let label = cloudTranscriptionModels.first { $0.ref == ref }?.label ?? ref.modelName
        return "\(ref.provider.displayName) · \(label)"
    }

    /// Settings picker tag for a cloud model. Parsed back by `cloudModelRef(fromTag:)`.
    static func cloudTranscriptionTag(_ ref: CloudTranscriptionModelRef) -> String {
        "cloud:\(ref.provider.rawValue)/\(ref.modelName)"
    }

    /// Resolves a picker tag to a catalog model whose key is stored. Models
    /// without a key are never selectable.
    private func cloudModelRef(fromTag tag: String) -> CloudTranscriptionModelRef? {
        let parts = tag.dropFirst("cloud:".count).split(separator: "/", maxSplits: 1).map(String.init)
        guard parts.count == 2, let provider = CloudTranscriptionProvider(rawValue: parts[0]) else {
            return nil
        }
        let ref = CloudTranscriptionModelRef(provider: provider, modelName: parts[1])
        guard cloudTranscriptionModels.contains(where: { $0.ref == ref && $0.hasKey }) else {
            return nil
        }
        return ref
    }

    /// Makes a cloud transcription model the active one. Callers only offer
    /// models whose key is stored.
    func selectCloudTranscription(_ ref: CloudTranscriptionModelRef) {
        settings.transcriptionBackend = .cloud
        settings.cloudTranscription = ref
        requestAutoSave()
    }

    /// Refresh key availability when opening the tray menu, including keys
    /// added or removed in the cloud-model manager since the last full reload.
    func refreshCloudTranscriptionModels() {
        do {
            cloudTranscriptionModels = try bridge.listCloudTranscriptionModels()
        } catch {
            publish(error)
        }
    }

    var selectedPostProcessingDisplayName: String {
        if let selected = settings.activePostProcessingModel,
           let entry = llmRegistry.first(where: { $0.modelRef == selected }) {
            return entry.displayName
        }
        return postProcessingChoiceLabel(postProcessingChoiceBinding.wrappedValue)
    }

    var availableRegistryPostProcessingModels: [LlmRegistryEntryDTO] {
        let current = settings.activePostProcessingModel
        return llmRegistry.filter { entry in
            entry.availability == .ready || entry.modelRef == current
        }
    }

    var selectedModelStatusText: String {
        let locale = settings.effectiveLocale
        if settings.transcriptionBackend == .parakeet {
            if parakeetStatus.isPreparing {
                return L("Downloading", locale: locale)
            }
            return parakeetStatus.isReady
                ? L("Ready", locale: locale)
                : L("Not yet loaded", locale: locale)
        }
        if settings.transcriptionBackend == .cohere {
            return L(cohereStatus.summary, locale: locale)
        }
        if modelStatus.isDownloading {
            return L("Downloading", locale: locale)
        }
        return modelStatus.isDownloaded
            ? L("Ready", locale: locale)
            : L("Not yet loaded", locale: locale)
    }

    var selectedTranscriptionSummaryText: String {
        if settings.transcriptionBackend == .parakeet {
            return "\(L(parakeetStatus.summary, locale: settings.effectiveLocale)) – ca. 630 MB"
        }
        if settings.transcriptionBackend == .cohere {
            return "\(L(cohereStatus.summary, locale: settings.effectiveLocale)) – \(cohereSizeText)"
        }
        let preset = settings.localModel
        let locale = settings.effectiveLocale
        return "\(preset.description(locale: locale)) \u{2013} \(preset.downloadSizeText) \u{2013} \(selectedModelStatusText)"
    }

    var postProcessingSummaryText: String {
        let locale = settings.effectiveLocale
        if let selected = settings.activePostProcessingModel,
           let entry = llmRegistry.first(where: { $0.modelRef == selected }) {
            return entry.detail
        }
        switch postProcessingChoiceBinding.wrappedValue {
        case .localPreset(let preset):
            return "\(preset.description(locale: locale)) \u{2013} \(preset.approxSizeLabel)"
        case .localCustom(let id):
            let name = settings.customLlmModels.first(where: { $0.id == id })?.name
                ?? L("unknown", locale: locale)
            return "\(L("Custom local model", locale: locale)): \(name)"
        case .ollamaModel(let name):
            let endpoint = settings.ollama.endpoint
            let model = name.isEmpty ? L("no model", locale: locale) : name
            return "Ollama \u{2013} \(endpoint) / \(model)"
        case .lmStudioModel(let name):
            let endpoint = settings.lmStudio.endpoint
            let model = name.isEmpty ? L("no model", locale: locale) : name
            return "LM Studio \u{2013} \(endpoint) / \(model)"
        }
    }

    var selectedModelSizeText: String {
        let locale = settings.effectiveLocale
        if settings.transcriptionBackend == .parakeet {
            return "\(L("approx.", locale: locale)) \(Self.formatByteCount(parakeetStatus.expectedSizeBytes))"
        }
        if settings.transcriptionBackend == .cohere {
            return "\(L("approx.", locale: locale)) \(cohereSizeText)"
        }
        if modelStatus.isDownloaded,
           let actual = actualModelFileSize() {
            return "\(Self.formatByteCount(actual)) (\(L("loaded", locale: locale)))"
        }
        let expected = modelStatus.expectedSizeBytes == 0
            ? settings.localModel.downloadSizeBytes
            : modelStatus.expectedSizeBytes
        return "\(L("approx.", locale: locale)) \(Self.formatByteCount(expected)) (\(L("download", locale: locale)))"
    }

    private func actualModelFileSize() -> UInt64? {
        let path = modelStatus.path.isEmpty ? settings.localModelPath : modelStatus.path
        guard !path.isEmpty,
              let attrs = try? FileManager.default.attributesOfItem(atPath: path),
              let size = attrs[.size] as? UInt64 else {
            return nil
        }
        return size
    }

    private static func formatByteCount(_ bytes: UInt64) -> String {
        let formatter = ByteCountFormatter()
        formatter.countStyle = .file
        formatter.allowedUnits = [.useMB, .useGB]
        formatter.includesUnit = true
        formatter.isAdaptive = true
        return formatter.string(fromByteCount: Int64(bytes))
    }

    var hotkeyRiskHint: String? {
        let source = isCapturingHotkey && !hotkeyCapturePreview.isEmpty ? hotkeyCapturePreview : settings.hotkey
        var hints: [String] = []
        if isSingleKeyHotkey(source) {
            hints.append(L("A single global key may collide with regular typing. Combinations stay safer.", locale: settings.effectiveLocale))
        }
        if hotkeyContainsFunctionKey(source) {
            hints.append(L("F-keys may need the fn modifier or a macOS keyboard setting.", locale: settings.effectiveLocale))
        }
        return hints.isEmpty ? nil : hints.joined(separator: "\n")
    }

    var hotkeyRiskHintDetails: String? {
        let source = isCapturingHotkey && !hotkeyCapturePreview.isEmpty ? hotkeyCapturePreview : settings.hotkey
        guard hotkeyContainsFunctionKey(source) else { return nil }
        return L(
            "If your keyboard maps the F-keys to brightness/volume by default, enable macOS Settings → Keyboard → 'Use F1, F2, etc. keys as standard function keys', or hold the fn key while pressing the shortcut.",
            locale: settings.effectiveLocale
        )
    }

    var availableModes: [ProcessingMode] {
        settings.modes
    }

    var activeMode: ProcessingMode {
        settings.modes.first(where: { $0.id == settings.activeModeId }) ?? settings.modes.first ?? .cleanup
    }

    var editingMode: ProcessingMode {
        settings.modes.first(where: { $0.id == editingModeID }) ?? activeMode
    }

    var activeModeName: String {
        runtime.activeModeName.isEmpty ? activeMode.name : runtime.activeModeName
    }

    var persistedModes: [ProcessingMode] {
        persistedSettingsSnapshot.modes
    }

    var persistedActiveModeID: String {
        persistedSettingsSnapshot.activeModeId
    }

    var persistedPostProcessingEnabled: Bool {
        persistedSettingsSnapshot.postProcessingEnabled
    }

    func binding<Value>(for keyPath: WritableKeyPath<AppSettings, Value>) -> Binding<Value> {
        Binding(
            get: { self.settings[keyPath: keyPath] },
            set: { newValue in
                self.settings[keyPath: keyPath] = newValue
                self.requestAutoSave()
            }
        )
    }

    /// Whether `stableId` is currently enabled app-wide (literal membership).
    func isModelEnabled(_ stableId: String) -> Bool {
        settings.enabledModelIds.contains(stableId)
    }

    /// On/off binding for a model's app-wide enable state, keyed by its stable id.
    /// Toggling on appends the id; off removes it. Saved via the normal autosave
    /// flow, which reloads the registry so `enabled` flags refresh everywhere.
    func modelEnabledBinding(stableId: String) -> Binding<Bool> {
        Binding(
            get: { self.settings.enabledModelIds.contains(stableId) },
            set: { newValue in
                if newValue {
                    if !self.settings.enabledModelIds.contains(stableId) {
                        self.settings.enabledModelIds.append(stableId)
                    }
                } else {
                    self.settings.enabledModelIds.removeAll { $0 == stableId }
                }
                self.requestAutoSave()
            }
        )
    }

    /// A plain on/off binding for "launch at login", mapping the on state to
    /// `.launchAtLogin` and off to `.manualLaunch`. The `.askOnFirstLaunch`
    /// behavior is no longer offered in the UI — a yes/no choice is clearer.
    var launchAtLoginBinding: Binding<Bool> {
        let base = binding(for: \.startupBehavior)
        return Binding(
            get: { base.wrappedValue == .launchAtLogin },
            set: { base.wrappedValue = $0 ? .launchAtLogin : .manualLaunch }
        )
    }

    func modeBinding<Value>(for keyPath: WritableKeyPath<ProcessingMode, Value>) -> Binding<Value> {
        Binding(
            get: {
                self.settings.modes.first(where: { $0.id == self.editingModeID })?[keyPath: keyPath]
                    ?? self.activeMode[keyPath: keyPath]
            },
            set: { newValue in
                guard let index = self.settings.modes.firstIndex(where: { $0.id == self.editingModeID }) else {
                    return
                }
                self.settings.modes[index][keyPath: keyPath] = newValue
                self.requestAutoSave()
            }
        )
    }

    @discardableResult
    func addDictionaryEntry() -> String {
        let entry = DictionaryEntry()
        settings.dictionary.append(entry)
        requestAutoSave()
        return entry.id
    }

    func deleteDictionaryEntry(id: String) {
        settings.dictionary.removeAll { $0.id == id }
        requestAutoSave()
    }

    func refreshHistory() {
        do {
            history = try bridge.loadHistory()
            lastSeenHistoryRevision = runtime.historyRevision
        } catch {
            publish(error)
        }
    }

    func deleteHistoryEntry(id: String) {
        do {
            _ = try bridge.deleteHistoryEntry(id: id)
            history.removeAll { $0.id == id }
            lastSeenHistoryRevision = lastSeenHistoryRevision &+ 1
            onStateChanged?()
        } catch {
            publish(error)
        }
    }

    func clearHistory() {
        do {
            _ = try bridge.clearHistory()
            history.removeAll()
            lastSeenHistoryRevision = lastSeenHistoryRevision &+ 1
            onStateChanged?()
        } catch {
            publish(error)
        }
    }

    func copyHistoryEntry(id: String) {
        guard let entry = history.first(where: { $0.id == id }) else { return }
        let pasteboard = NSPasteboard.general
        pasteboard.clearContents()
        pasteboard.setString(entry.text, forType: .string)
    }

    func dictionaryBinding<Value>(entryID: String, for keyPath: WritableKeyPath<DictionaryEntry, Value>) -> Binding<Value> {
        Binding(
            get: {
                self.settings.dictionary.first(where: { $0.id == entryID })?[keyPath: keyPath]
                    ?? DictionaryEntry()[keyPath: keyPath]
            },
            set: { newValue in
                guard let index = self.settings.dictionary.firstIndex(where: { $0.id == entryID }) else {
                    return
                }
                self.settings.dictionary[index][keyPath: keyPath] = newValue
                self.requestAutoSave()
            }
        )
    }

    func modeChoiceBinding() -> Binding<PostProcessingChoice?> {
        Binding(
            get: {
                self.settings.modes.first(where: { $0.id == self.editingModeID })?.postProcessingChoice
            },
            set: { newValue in
                guard let index = self.settings.modes.firstIndex(where: { $0.id == self.editingModeID }) else {
                    return
                }
                self.settings.modes[index].postProcessingChoice = newValue
                self.requestAutoSave()
            }
        )
    }

    func languageBinding() -> Binding<String> {
        Binding(
            get: { self.selectedLanguageCode },
            set: { newValue in
                self.settings.transcriptionLanguage = newValue == "auto" ? "auto" : newValue
                self.requestAutoSave()
            }
        )
    }

    /// A fresh installation starts from the first supported macOS language.
    /// Unsupported system languages retain Parakeet's automatic detection.
    /// Reopening onboarding never overwrites an existing user choice.
    func applyOnboardingLanguageDefault() {
        guard !settings.onboardingCompleted,
              selectedLanguageCode == TranscriptionLanguageOption.automatic.code,
              let preferred = TranscriptionLanguageOption.preferredSystemOption()
        else {
            return
        }
        settings.transcriptionLanguage = preferred.code
        requestAutoSave()
    }

    /// Starts the zero-choice first-run transcription setup when its onboarding
    /// page becomes visible. Apple Silicon uses Parakeet; unsupported Macs keep
    /// the bridge-selected Whisper fallback. Completed installations retain
    /// whatever model the user later chose in Settings.
    func prepareDefaultTranscriptionModelForOnboarding() {
        if !settings.onboardingCompleted {
            var settingsChanged = false

            if parakeetStatus.isSupported,
               settings.transcriptionBackend != .parakeet {
                settings.transcriptionBackend = .parakeet
                settingsChanged = true
            }

            // Older incomplete onboarding sessions may still carry the former
            // post-processing default. Keep those models available on disk,
            // but leave post-processing as an explicit later Settings choice.
            if settings.activePostProcessingModel != nil {
                settings.activePostProcessingModel = nil
                settingsChanged = true
            }
            if settings.postProcessingEnabled {
                settings.postProcessingEnabled = false
                settingsChanged = true
            }

            if settingsChanged, !saveSettings() {
                return
            }
        }

        switch settings.transcriptionBackend {
        case .parakeet:
            if !parakeetStatus.isReady {
                prepareParakeet()
            }
        case .whisper:
            guard !settings.onboardingCompleted else { return }
            let selectedStatus = modelStatusList.first {
                $0.backendModelName == settings.localModel.whisperModel
            } ?? modelStatus
            if !selectedStatus.isDownloaded && !selectedStatus.isDownloading {
                startModelDownload()
            }
        case .cloud:
            // Nothing to download; the key is checked when recording starts.
            break
        case .cohere:
            if !cohereStatus.isReady {
                prepareCohere()
            }
        }
    }

    /// Presents the speech-to-text backend and (for Whisper) its preset as one
    /// user-facing model choice. The settings page should ask which model to
    /// use, not expose the backend/preset implementation split.
    func transcriptionModelBinding() -> Binding<String> {
        Binding(
            get: {
                switch self.settings.transcriptionBackend {
                case .parakeet:
                    return "parakeet:\(self.effectiveParakeetModel.rawValue)"
                case .whisper:
                    return "whisper:\(self.settings.localModel.rawValue)"
                case .cloud:
                    return self.settings.cloudTranscription.map(AppModel.cloudTranscriptionTag) ?? "cloud"
                case .cohere:
                    return AppModel.cohereTag
                }
            },
            set: { selection in
                if selection.hasPrefix("parakeet:"),
                   let parakeet = ParakeetModel(rawValue: String(selection.dropFirst("parakeet:".count))) {
                    // Menus do not always honour `.disabled`; never select a
                    // model this macOS cannot run.
                    if self.parakeetInfo(parakeet)?.isSupportedOnThisMac == false {
                        return
                    }
                    self.settings.transcriptionBackend = .parakeet
                    self.settings.parakeetModel = parakeet
                } else if selection == "parakeet" {
                    self.settings.transcriptionBackend = .parakeet
                } else if selection == AppModel.cohereTag {
                    self.settings.transcriptionBackend = .cohere
                } else if selection.hasPrefix("whisper:"),
                          let preset = ModelPreset(
                              rawValue: String(selection.dropFirst("whisper:".count))
                          ) {
                    self.settings.transcriptionBackend = .whisper
                    self.settings.localModel = preset
                } else if selection.hasPrefix("cloud:"),
                          let ref = self.cloudModelRef(fromTag: selection) {
                    self.selectCloudTranscription(ref)
                    return
                } else {
                    return
                }
                self.requestAutoSave()
            }
        )
    }

    func transcriptionModelPickerLabel(_ preset: ModelPreset) -> String {
        "\(TranscriptionBackend.whisper.displayName) – \(whisperPresetPickerLabel(preset))"
            + (isRecommendedTranscriptionPreset(preset) ? recommendedSuffix : "")
    }

    /// Parakeet Ultra is the recommended transcription model wherever it runs
    /// (Apple Silicon); elsewhere (Intel) Whisper Large v3 Turbo Q5_0 is — the
    /// best balance of accuracy, size and speed among the Whisper presets.
    func isRecommendedTranscriptionPreset(_ preset: ModelPreset) -> Bool {
        !parakeetStatus.isSupported && preset == .largeV3TurboQ5_0
    }

    /// Name of the loaded (or preparing) Parakeet model, marked by its tier.
    var parakeetPickerLabel: String {
        guard let info = parakeetInfo(parakeetStatus.preparingModel ?? parakeetStatus.activeModel ?? effectiveParakeetModel) else {
            return parakeetStatus.displayLabel
        }
        return parakeetLabel(info)
    }

    private var recommendedSuffix: String {
        " (\(L("recommended", locale: settings.effectiveLocale)))"
    }

    // MARK: Transcription models by tier (#67)

    /// One entry of the transcription model picker.
    struct TranscriptionModelOption: Identifiable {
        let tag: String
        let label: String
        let tier: ModelTier
        let isEnabled: Bool
        var id: String { tag }
    }

    /// The Parakeet model the settings resolve to, as the bridge decided it.
    var effectiveParakeetModel: ParakeetModel {
        settings.parakeetModel ?? parakeetStatus.selectedModel ?? .ultra
    }

    var parakeetModels: [ParakeetModelInfoDTO] {
        parakeetStatus.isSupported ? (parakeetStatus.models ?? []) : []
    }

    func parakeetInfo(_ model: ParakeetModel) -> ParakeetModelInfoDTO? {
        parakeetStatus.models?.first { $0.model == model }
    }

    /// "Parakeet Ultra (recommended)", "Parakeet TDT v2 – English only", ...
    func parakeetLabel(_ info: ParakeetModelInfoDTO) -> String {
        let locale = settings.effectiveLocale
        var label = info.displayLabel
        if info.model == .v2 {
            label += " – \(L("English only", locale: locale))"
        }
        switch info.tier {
        case .recommended: label += recommendedSuffix
        case .deprecated: label += " (\(L("deprecated", locale: locale)))"
        case .stable, .experimental: break
        }
        if !info.isSupportedOnThisMac {
            label += " – \(String(format: L("requires macOS %d", locale: locale), Int(info.minMacosMajor)))"
        }
        return label
    }

    // MARK: Cohere Transcribe 2 (#71)

    nonisolated static let cohereTag = "cohere"

    var cohereSizeText: String {
        ByteCountFormatter.string(fromByteCount: Int64(cohereStatus.expectedSizeBytes), countStyle: .file)
    }

    /// "Cohere Transcribe 2 – slower than Parakeet", plus the download size
    /// until the model is installed.
    var cohereLabel: String {
        let locale = settings.effectiveLocale
        let label = "\(cohereStatus.displayLabel) – \(L("slower than Parakeet", locale: locale))"
        return cohereStatus.isInstalled
            ? label
            : "\(label), \(String(format: L("%@ download", locale: locale), cohereSizeText))"
    }

    /// Makes Cohere Transcribe 2 the transcription model. The bridge downloads
    /// and prepares it while the current Core ML model keeps transcribing.
    func useCohere() {
        persistTranscriptionBackendImmediately(.cohere)
    }

    func prepareCohere() {
        do {
            _ = try bridge.prepareCohere()
            bridgeError = nil
            poll()
        } catch {
            publish(error)
        }
    }

    func deleteCohere() {
        do {
            _ = try bridge.deleteCohere()
            bridgeError = nil
            poll()
        } catch {
            publish(error)
        }
    }

    func whisperTier(_ preset: ModelPreset) -> ModelTier {
        modelStatusList.first { $0.backendModelName == preset.whisperModel }?.tier
            ?? (isRecommendedTranscriptionPreset(preset) ? .recommended : .stable)
    }

    var transcriptionModelOptions: [TranscriptionModelOption] {
        let parakeet = parakeetModels.map {
            TranscriptionModelOption(
                tag: "parakeet:\($0.model.rawValue)",
                label: parakeetLabel($0),
                tier: $0.tier,
                isEnabled: $0.isSupportedOnThisMac
            )
        }
        let cohere = cohereStatus.isSupported
            ? [
                TranscriptionModelOption(
                    tag: AppModel.cohereTag,
                    label: cohereLabel,
                    tier: cohereStatus.tier,
                    isEnabled: true
                )
            ]
            : []
        let whisper = availableModelPresets.map {
            TranscriptionModelOption(
                tag: "whisper:\($0.rawValue)",
                label: transcriptionModelPickerLabel($0),
                tier: whisperTier($0),
                isEnabled: true
            )
        }
        let cloud = cloudTranscriptionModels.map {
            TranscriptionModelOption(
                tag: AppModel.cloudTranscriptionTag($0.ref),
                label: "\($0.provider.displayName) · \($0.label)",
                tier: .stable,
                isEnabled: $0.hasKey
            )
        }
        return parakeet + cohere + whisper + cloud
    }

    /// Options grouped by tier in display order; empty tiers are left out.
    var transcriptionModelGroups: [(tier: ModelTier, options: [TranscriptionModelOption])] {
        let options = transcriptionModelOptions
        return ModelTier.allCases.compactMap { tier in
            let members = options.filter { $0.tier == tier }
            return members.isEmpty ? nil : (tier, members)
        }
    }

    /// Size of the removed Parakeet TDT v3 while its files are still on disk.
    var legacyParakeetV3SizeText: String? {
        parakeetStatus.legacyV3SizeBytes.map {
            ByteCountFormatter.string(fromByteCount: Int64($0), countStyle: .file)
        }
    }

    /// Tell once after the update that Parakeet TDT v3 was removed, while its
    /// files are still on disk, until answered.
    var shouldShowParakeetV3RemovalNotice: Bool {
        settings.onboardingCompleted
            && !settings.parakeetV3RemovalNoticeDismissed
            && parakeetStatus.legacyV3SizeBytes != nil
    }

    func dismissParakeetV3RemovalNotice() {
        settings.parakeetV3RemovalNoticeDismissed = true
        requestAutoSave()
    }

    /// Deletes the removed Parakeet TDT v3 from FluidAudio's cache. Only on
    /// the user's request, like deleting any other model.
    func deleteLegacyParakeetV3() {
        do {
            _ = try bridge.deleteLegacyParakeetV3()
            bridgeError = nil
            poll()
        } catch {
            publish(error)
        }
    }

    var postProcessingChoiceBinding: Binding<PostProcessingChoice> {
        Binding(
            get: {
                switch self.settings.activePostProcessingBackend {
                case .local:
                    if !self.settings.activeCustomLlmId.isEmpty,
                       let entry = self.settings.customLlmModels.first(where: { $0.id == self.settings.activeCustomLlmId }) {
                        return .localCustom(id: entry.id)
                    }
                    return .localPreset(self.settings.localLlm)
                case .ollama:
                    return .ollamaModel(self.settings.ollama.modelName)
                case .lmStudio:
                    return .lmStudioModel(self.settings.lmStudio.modelName)
                }
            },
            set: { newValue in
                switch newValue {
                case .localPreset(let preset):
                    self.settings.activePostProcessingBackend = .local
                    self.settings.activeCustomLlmId = ""
                    self.settings.localLlm = preset
                case .localCustom(let id):
                    self.settings.activePostProcessingBackend = .local
                    self.settings.activeCustomLlmId = id
                case .ollamaModel(let name):
                    self.settings.activePostProcessingBackend = .ollama
                    self.settings.activeCustomLlmId = ""
                    self.settings.ollama.modelName = name
                case .lmStudioModel(let name):
                    self.settings.activePostProcessingBackend = .lmStudio
                    self.settings.activeCustomLlmId = ""
                    self.settings.lmStudio.modelName = name
                }
                self.requestAutoSave()
            }
        )
    }

    func isWhisperPresetDownloaded(_ preset: ModelPreset) -> Bool {
        modelStatusList.first(where: { $0.backendModelName == preset.whisperModel })?.isDownloaded ?? false
    }

    func isLlmPresetDownloaded(_ preset: LlmPreset) -> Bool {
        llmStatusList.first(where: { $0.displayLabel == preset.displayName })?.isDownloaded ?? false
    }

    func isCustomLlmAvailable(_ entry: CustomLlmModel) -> Bool {
        switch entry.source {
        case .localPath:
            return true
        case .downloadUrl:
            return customLlmStatusList.first(where: { $0.id == entry.id })?.isDownloaded ?? false
        }
    }

    func isPostProcessingChoiceAvailable(_ choice: PostProcessingChoice) -> Bool {
        switch choice {
        case .localPreset(let preset):
            return isLlmPresetDownloaded(preset)
        case .localCustom(let id):
            guard let entry = settings.customLlmModels.first(where: { $0.id == id }) else {
                return false
            }
            return isCustomLlmAvailable(entry)
        case .ollamaModel(let name):
            return ollamaModels.contains(where: { $0.name == name })
        case .lmStudioModel(let name):
            return lmStudioModels.contains(where: { $0.name == name })
        }
    }

    var availableModelPresets: [ModelPreset] {
        var list = ModelPreset.allCases.filter { isWhisperPresetDownloaded($0) }
        if !list.contains(settings.localModel) {
            list.insert(settings.localModel, at: 0)
        }
        return list
    }

    func whisperPresetPickerLabel(_ preset: ModelPreset) -> String {
        isWhisperPresetDownloaded(preset)
            ? preset.displayName
            : "\(preset.displayName) (\(L("not loaded", locale: settings.effectiveLocale)))"
    }

    var availablePostProcessingChoices: [PostProcessingChoice] {
        var list: [PostProcessingChoice] = []
        list.append(contentsOf: LlmPreset.allCases
            .filter { isLlmPresetDownloaded($0) }
            .map { PostProcessingChoice.localPreset($0) })
        list.append(contentsOf: settings.customLlmModels
            .filter { isCustomLlmAvailable($0) }
            .map { PostProcessingChoice.localCustom(id: $0.id) })
        list.append(contentsOf: ollamaModels.map { PostProcessingChoice.ollamaModel($0.name) })
        list.append(contentsOf: lmStudioModels.map { PostProcessingChoice.lmStudioModel($0.name) })

        // Honor the app-wide enabled set curated in the language-models manager:
        // only offer models the user enabled. An empty curation means "show all"
        // (the same fallback the registry-based pickers use), so a fresh install
        // isn't empty.
        let enabledIds = settings.enabledModelIds
        if !enabledIds.isEmpty {
            list = list.filter { enabledIds.contains($0.stableId) }
        }

        // The currently selected model stays present even if it isn't enabled,
        // so the picker never renders blank with a model already in use.
        let current = postProcessingChoiceBinding.wrappedValue
        if !list.contains(where: { $0.id == current.id }) {
            list.insert(current, at: 0)
        }
        return list
    }

    func postProcessingChoiceLabel(_ choice: PostProcessingChoice) -> String {
        let locale = settings.effectiveLocale
        switch choice {
        case .localCustom(let id):
            if let entry = settings.customLlmModels.first(where: { $0.id == id }) {
                return "\(entry.name) (\(L("custom, local", locale: locale)))"
            }
            return choice.fallbackLabel(locale: locale)
        default:
            return choice.fallbackLabel(locale: locale)
        }
    }

    func postProcessingChoicePickerLabel(_ choice: PostProcessingChoice) -> String {
        let label = postProcessingChoiceLabel(choice)
        return isPostProcessingChoiceAvailable(choice)
            ? label
            : "\(label) (\(L("not loaded", locale: settings.effectiveLocale)))"
    }

    var postProcessingChoices: [PostProcessingChoice] {
        var choices: [PostProcessingChoice] = LlmPreset.allCases.map { .localPreset($0) }

        choices.append(
            contentsOf: settings.customLlmModels.map { .localCustom(id: $0.id) }
        )

        var ollamaNames = ollamaModels.map(\.name)
        let currentOllama = settings.ollama.modelName
        if !currentOllama.isEmpty && !ollamaNames.contains(currentOllama) {
            ollamaNames.insert(currentOllama, at: 0)
        }
        choices.append(contentsOf: ollamaNames.map { .ollamaModel($0) })

        var lmNames = lmStudioModels.map(\.name)
        let currentLmStudio = settings.lmStudio.modelName
        if !currentLmStudio.isEmpty && !lmNames.contains(currentLmStudio) {
            lmNames.insert(currentLmStudio, at: 0)
        }
        choices.append(contentsOf: lmNames.map { .lmStudioModel($0) })

        return choices
    }

    func addCustomLocalLlm(name: String, path: String) {
        let id = UUID().uuidString.lowercased()
        let entry = CustomLlmModel(
            id: id,
            name: name.trimmingCharacters(in: .whitespacesAndNewlines),
            source: .localPath(path: path)
        )
        settings.customLlmModels.append(entry)
        requestAutoSave()
    }

    @discardableResult
    func addCustomUrlLlm(name: String, url: String) -> String {
        let id = UUID().uuidString.lowercased()
        let trimmedUrl = url.trimmingCharacters(in: .whitespacesAndNewlines)
        let filename = URL(string: trimmedUrl)?.lastPathComponent ?? "\(id).gguf"
        let entry = CustomLlmModel(
            id: id,
            name: name.trimmingCharacters(in: .whitespacesAndNewlines),
            source: .downloadUrl(url: trimmedUrl, filename: filename)
        )
        settings.customLlmModels.append(entry)
        flushAutoSave()
        return id
    }

    func startCustomLlmDownload(id: String) {
        do {
            _ = try bridge.startCustomLlmDownload(id: id)
            bridgeError = nil
            poll()
        } catch {
            publish(error)
        }
    }

    func deleteCustomLlmFile(id: String) {
        do {
            _ = try bridge.deleteCustomLlmModel(id: id)
            bridgeError = nil
            poll()
        } catch {
            publish(error)
        }
    }

    func removeCustomLlm(id: String) {
        if let entry = settings.customLlmModels.first(where: { $0.id == id }) {
            if case .downloadUrl = entry.source {
                _ = try? bridge.deleteCustomLlmModel(id: id)
            }
        }
        settings.customLlmModels.removeAll(where: { $0.id == id })
        if settings.activeCustomLlmId == id {
            settings.activeCustomLlmId = ""
            settings.activePostProcessingBackend = .local
        }
        requestAutoSave()
    }

    func reloadAll() {
        do {
            settings = try bridge.loadSettings()
            persistedSettingsSnapshot = settings
            devices = try bridge.listInputDevices()
            modelStatus = try bridge.getModelStatus()
            modelStatusList = (try? bridge.getModelStatusList()) ?? []
            parakeetStatus = (try? bridge.getParakeetStatus()) ?? .empty
            cohereStatus = (try? bridge.getCohereStatus()) ?? .empty
            llmStatusList = (try? bridge.getLlmStatusList()) ?? []
            customLlmStatusList = (try? bridge.getCustomLlmStatusList()) ?? []
            llmRegistry = (try? bridge.getLlmRegistry()) ?? []
            cloudTranscriptionModels = (try? bridge.listCloudTranscriptionModels()) ?? []
            diagnostics = try bridge.runPermissionDiagnostics()
            runtime = try bridge.getRuntimeStatus()
            lastSeenMicSwitchEventCount = runtime.micSwitchEventCount
            lastSeenVoiceChatMuteNoticeCount = runtime.voiceChatMuteNoticeCount
            lastSeenDictationErrorCount = runtime.dictationErrorCount
            lastSeenSilentRecordingCount = runtime.silentRecordingCount
            wasRecording = runtime.isRecording
            lastSeenDictationSuccessCount = runtime.dictationSuccessCount
            lastSeenClipboardNoticeCount = runtime.clipboardNoticeCount
            history = (try? bridge.loadHistory()) ?? []
            lastSeenHistoryRevision = runtime.historyRevision
            bridgeError = nil
            isCapturingHotkey = false
            hotkeyCapturePreview = ""
            hotkeyCaptureError = nil
            hotkeyBeforeCapture = settings.hotkey
            ensureSelectedMode()
            onStateChanged?()
        } catch {
            publish(error)
        }
    }

    func poll() {
        do {
            // Every @Published assignment fires objectWillChange and re-renders
            // all observing SwiftUI windows — at a 350 ms poll interval that
            // kept the app busy re-laying-out even when completely idle
            // (visible as a sustained-CPU resource report from macOS). Only
            // assign, and only notify the app delegate, when something
            // actually changed.
            var changed = false
            let newRuntime = try bridge.getRuntimeStatus()
            if newRuntime != runtime {
                runtime = newRuntime
                changed = true
            }
            let newModelStatus = try bridge.getModelStatus()
            if newModelStatus != modelStatus {
                modelStatus = newModelStatus
                changed = true
            }
            if let list = try? bridge.getModelStatusList(), list != modelStatusList {
                modelStatusList = list
                changed = true
            }
            if let status = try? bridge.getParakeetStatus(), status != parakeetStatus {
                parakeetStatus = status
                changed = true
            }
            if let status = try? bridge.getCohereStatus(), status != cohereStatus {
                cohereStatus = status
                changed = true
            }
            var languageModelStateChanged = false
            if let list = try? bridge.getLlmStatusList(), list != llmStatusList {
                llmStatusList = list
                changed = true
                languageModelStateChanged = true
            }
            if let list = try? bridge.getCustomLlmStatusList(), list != customLlmStatusList {
                customLlmStatusList = list
                changed = true
                languageModelStateChanged = true
            }
            // Registry construction checks local files and provider
            // availability. Only repeat it when the underlying model state
            // changed instead of performing that work every 350 ms.
            if languageModelStateChanged,
               let list = try? bridge.getLlmRegistry(), list != llmRegistry {
                    llmRegistry = list
                    changed = true
            }
            checkMicSwitchEvent()
            checkVoiceChatMuteNotice()
            checkRecordingStartMute()
            checkSilentRecordingEvent()
            checkDictationErrorEvent()
            checkDictationSuccessEvent()
            checkClipboardNoticeEvent()
            // Refresh the latency breakdown once per completed dictation (#43).
            if runtime.dictationSuccessCount != lastTimingSuccessCount {
                lastTimingSuccessCount = runtime.dictationSuccessCount
                if let timing = try? bridge.getLastTiming(), timing != lastTiming {
                    lastTiming = timing
                    changed = true
                }
            }
            if runtime.historyRevision != lastSeenHistoryRevision {
                history = (try? bridge.loadHistory()) ?? []
                lastSeenHistoryRevision = runtime.historyRevision
                changed = true
            }
            if bridgeError != nil {
                bridgeError = nil
                changed = true
            }
            // The green "done" and red error bubbles hide purely by time
            // (their display window elapsing), not through a state change —
            // keep refreshing while one is visible, plus one final tick right
            // after it expires so the bubble is actually taken down.
            let transientBubbleVisible = isShowingDictationDone
                || currentDictationErrorMessage != nil
                || currentClipboardNotice != nil
            if changed || transientBubbleVisible || lastTransientBubbleVisible {
                onStateChanged?()
            }
            lastTransientBubbleVisible = transientBubbleVisible
        } catch {
            publish(error)
        }
    }

    private func checkDictationErrorEvent() {
        guard runtime.dictationErrorCount != lastSeenDictationErrorCount else { return }
        lastSeenDictationErrorCount = runtime.dictationErrorCount
        dictationErrorOccurredAt = Date()
    }

    /// A muted device still "records" — warn right when recording starts so
    /// the user can unmute before speaking into the void (#76).
    private func checkRecordingStartMute() {
        let isRecording = runtime.isRecording
        defer { wasRecording = isRecording }
        guard isRecording, !wasRecording else { return }
        let device = runtime.activeInputDeviceName
        guard !device.isEmpty, AudioDeviceMonitor.isInputMuted(deviceName: device) == true else { return }
        onMicProblem?(MicProblemNotification(device: device, cause: .muted))
    }

    /// The bridge reports a recording that was digital silence. Narrow down
    /// why, so the user gets one concrete fix instead of a list of guesses (#76).
    private func checkSilentRecordingEvent() {
        let current = runtime.silentRecordingCount
        guard current != lastSeenSilentRecordingCount else { return }
        lastSeenSilentRecordingCount = current
        let device = runtime.silentRecordingDevice
        let cause = diagnoseSilentMicrophone(device: device)
        silentRecordingProblem = (runtime.dictationErrorCount, cause)
        onMicProblem?(MicProblemNotification(device: device, cause: cause))
    }

    /// Mute is checked first: it is the only cause we can fix in place, and a
    /// muted device delivers zeros regardless of the permission. A missing
    /// permission also yields zeros (macOS does not fail the stream). Anything
    /// else points at the device itself.
    private func diagnoseSilentMicrophone(device: String) -> MicProblemCause {
        if !device.isEmpty, AudioDeviceMonitor.isInputMuted(deviceName: device) == true {
            return .muted
        }
        if microphoneAuthorizationStatus != .authorized {
            return .permissionDenied
        }
        return .noSignal
    }

    /// Clears the CoreAudio mute flag of `device`. Only called from the
    /// "Unmute" button — never automatically, since another app may have muted
    /// the device on purpose (#76).
    @discardableResult
    func unmuteMicrophone(device: String) -> Bool {
        let success = AudioDeviceMonitor.setInputMuted(false, deviceName: device)
        if success {
            silentRecordingProblem = nil
            onStateChanged?()
        }
        return success
    }

    /// Opens System Settings › Sound › Input, where the level meter shows
    /// whether the device picks up anything (#76).
    func openSoundInputSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.Sound-Settings.extension?input"),
           NSWorkspace.shared.open(url) {
            return
        }
        openSystemSettings()
    }

    /// Opens Audio MIDI Setup — the only place macOS shows a device's input
    /// mute flag (#76).
    func openAudioMIDISetup() {
        if let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.audio.AudioMIDISetup") {
            NSWorkspace.shared.openApplication(at: url, configuration: NSWorkspace.OpenConfiguration())
        }
    }

    private func checkDictationSuccessEvent() {
        guard runtime.dictationSuccessCount != lastSeenDictationSuccessCount else { return }
        lastSeenDictationSuccessCount = runtime.dictationSuccessCount
        dictationSuccessOccurredAt = Date()
    }

    private func checkClipboardNoticeEvent() {
        guard runtime.clipboardNoticeCount != lastSeenClipboardNoticeCount else { return }
        lastSeenClipboardNoticeCount = runtime.clipboardNoticeCount
        clipboardNoticeOccurredAt = Date()
    }

    private func checkVoiceChatMuteNotice() {
        let current = runtime.voiceChatMuteNoticeCount
        guard current != lastSeenVoiceChatMuteNoticeCount else { return }
        lastSeenVoiceChatMuteNoticeCount = current
        let message = runtime.lastVoiceChatMuteNotice
        guard !message.isEmpty else { return }
        onVoiceChatMuteNotice?(message)
    }

    // MARK: Voice chat mute (#106)

    func listVoiceChatDevices() -> [VoiceChatDeviceDTO] {
        (try? bridge.listVoiceChatDevices()) ?? []
    }

    func setVoiceChatTestMute(uid: String, muted: Bool) throws -> String {
        try bridge.setVoiceChatTestMute(uid: uid, muted: muted)
    }

    /// Turns the voice-chat mute on or off. Turning it on without a chosen
    /// device does nothing — the caller opens the setup instead.
    func setMuteVoiceChatWhileDictating(_ enabled: Bool) {
        guard !enabled || !VoiceChatMuteSetup.needsSetup(settings) else { return }
        settings.muteVoiceChatWhileDictating = enabled
        requestAutoSave()
    }

    /// Commits the device chosen in the setup and turns the mute on.
    func useVoiceChatDevice(_ device: VoiceChatDeviceDTO) {
        settings = VoiceChatMuteSetup.applying(device, to: settings)
        requestAutoSave()
    }

    private func checkMicSwitchEvent() {
        let current = runtime.micSwitchEventCount
        guard current != lastSeenMicSwitchEventCount else { return }
        let previous = lastSeenMicSwitchEventCount
        lastSeenMicSwitchEventCount = current
        if previous == 0 && runtime.lastMicSwitchMessage.isEmpty { return }
        guard settings.showMicSwitchNotifications else { return }
        let notification = MicSwitchNotification(
            message: runtime.lastMicSwitchMessage,
            activeDevice: runtime.activeInputDeviceName
        )
        devices = (try? bridge.listInputDevices()) ?? devices
        onMicSwitched?(notification)
    }

    func reregisterHotkey() {
        do {
            _ = try bridge.reregisterHotkey()
            runtime = try bridge.getRuntimeStatus()
            bridgeError = nil
            onStateChanged?()
        } catch {
            publish(error)
        }
    }

    func notifyDeviceListChanged() {
        do {
            _ = try bridge.notifyDeviceChange()
            let refreshedSettings = try bridge.loadSettings()
            settings = refreshedSettings
            persistedSettingsSnapshot = refreshedSettings
            devices = try bridge.listInputDevices()
            runtime = try bridge.getRuntimeStatus()
            checkMicSwitchEvent()
            bridgeError = nil
            onStateChanged?()
        } catch {
            publish(error)
        }
    }

    func refreshDevices() {
        do {
            devices = try bridge.listInputDevices()
            bridgeError = nil
        } catch {
            publish(error)
        }
    }

    func refreshDiagnostics() {
        // Persist pending (debounced) settings changes first, otherwise the
        // bridge diagnoses a stale model/device selection.
        flushAutoSave()
        do {
            var loaded = try bridge.runPermissionDiagnostics()
            loaded.items.append(contentsOf: permissionDiagnosticItems())
            diagnostics = loaded
            bridgeError = nil
        } catch {
            publish(error)
        }
    }

    /// Runs the whisper model & thread benchmark (#43) off the main thread so
    /// the UI stays responsive during the (multi-second) run. Uses a private
    /// BridgeClient instance to avoid sharing the polling decoder across threads;
    /// the benchmark FFI is stateless and bypasses the shared runtime.
    func runBenchmark() {
        guard !isBenchmarkRunning else { return }
        // Persist pending settings so the benchmark uses the current decoding
        // options (single_segment etc.).
        flushAutoSave()
        isBenchmarkRunning = true
        benchmarkError = nil
        benchmarkReport = nil
        Task.detached(priority: .userInitiated) {
            let client = BridgeClient()
            do {
                let report = try client.runWhisperBenchmark()
                await MainActor.run { [weak self] in
                    self?.benchmarkReport = report
                    self?.isBenchmarkRunning = false
                }
            } catch {
                let message = (error as? BridgeError)?.message ?? error.localizedDescription
                await MainActor.run { [weak self] in
                    self?.benchmarkError = message
                    self?.isBenchmarkRunning = false
                }
            }
        }
    }

    /// Swift-side permission checks appended to the bridge diagnostics. The Rust
    /// bridge can't read macOS TCC state, so the actual microphone/accessibility
    /// authorization is evaluated here and surfaced as OK/error entries.
    private func permissionDiagnosticItems() -> [DiagnosticItemDTO] {
        let locale = settings.effectiveLocale

        let microphone: DiagnosticItemDTO
        if microphoneAuthorizationStatus == .authorized {
            microphone = DiagnosticItemDTO(
                title: L("Microphone permission", locale: locale),
                status: .ok,
                problem: L("Microphone access granted.", locale: locale),
                recommendation: L("No action needed.", locale: locale)
            )
        } else {
            microphone = DiagnosticItemDTO(
                title: L("Microphone permission", locale: locale),
                status: .error,
                problem: L("Microphone access is not granted yet.", locale: locale),
                recommendation: L("Enable TorroWhisper under Microphone in System Settings → Privacy & Security.", locale: locale),
                fix: .microphonePermission
            )
        }

        let accessibility: DiagnosticItemDTO
        if accessibilityTrusted {
            accessibility = DiagnosticItemDTO(
                title: L("Accessibility permission", locale: locale),
                status: .ok,
                problem: L("Accessibility access granted.", locale: locale),
                recommendation: L("No action needed.", locale: locale)
            )
        } else {
            accessibility = DiagnosticItemDTO(
                title: L("Accessibility permission", locale: locale),
                status: .warning,
                problem: L("Accessibility access is not granted yet.", locale: locale),
                recommendation: L("Enable TorroWhisper under Accessibility in System Settings → Privacy & Security so it can type into other apps.", locale: locale),
                fix: .accessibilityPermission
            )
        }

        return [microphone, accessibility]
    }

    @discardableResult
    func saveSettings() -> Bool {
        pendingAutoSaveTask?.cancel()
        pendingAutoSaveTask = nil
        do {
            try persistSettings()
            reloadAll()
            return true
        } catch let error as InlineHotkeyValidationError {
            failHotkeyCapture(error.message)
            return false
        } catch {
            publish(error)
            return false
        }
    }

    func requestAutoSave() {
        pendingAutoSaveTask?.cancel()
        pendingAutoSaveTask = Task { [weak self] in
            try? await Task.sleep(nanoseconds: AppModel.autoSaveDebounceNanoseconds)
            guard !Task.isCancelled else { return }
            await MainActor.run {
                self?.flushAutoSave()
            }
        }
    }

    func flushAutoSave() {
        pendingAutoSaveTask?.cancel()
        pendingAutoSaveTask = nil
        guard settings != persistedSettingsSnapshot else { return }
        do {
            try persistSettings()
            runtime = try bridge.getRuntimeStatus()
            onStateChanged?()
        } catch let error as InlineHotkeyValidationError {
            failHotkeyCapture(error.message)
        } catch {
            publish(error)
        }
    }

    private func persistSettings() throws {
        let normalizedHotkey = try prepareHotkeyForAssignment(
            settings.hotkey,
            allowNoOpHotkeys: [persistedSettingsSnapshot.hotkey, runtime.hotkeyRegistered ? runtime.hotkeyText : nil]
        )
        settings.hotkey = normalizedHotkey
        hotkeyCaptureError = nil
        bridgeError = nil
        _ = try bridge.saveSettings(settings)
        persistedSettingsSnapshot = settings
    }

    var requiredOnboardingPermissionsGranted: Bool {
        microphoneAuthorizationStatus == .authorized && accessibilityTrusted
    }

    func completeOnboarding() -> Bool {
        guard requiredOnboardingPermissionsGranted else {
            settings.onboardingCompleted = false
            refreshDiagnostics()
            return false
        }
        settings.onboardingCompleted = true
        guard saveSettings() else {
            settings.onboardingCompleted = false
            return false
        }
        return true
    }

    func reopenOnboarding() {
        onboardingStep = 0
    }

    func choosePreset(_ preset: ModelPreset) {
        settings.localModel = preset
        clearPinnedDefaultModelPath(&settings.localModelPath)
        requestAutoSave()
    }

    /// localModelPath is only meant for user-chosen custom model files. Older
    /// versions pinned a preset's default path here, which went stale after a
    /// preset switch — the bridge resolves the per-preset default itself when
    /// the path is empty.
    private func clearPinnedDefaultModelPath(_ path: inout String) {
        guard !path.isEmpty else { return }
        let filename = URL(fileURLWithPath: path).lastPathComponent
        if Set(ModelPreset.allCases.map(\.defaultFilename)).contains(filename) {
            path = ""
        }
    }

    func beginEditingMode(_ modeID: String) {
        editingModeID = modeID
    }

    func setActiveMode(_ modeID: String) {
        settings.activeModeId = modeID
        flushAutoSave()
    }

    func activateMode(_ modeID: String) {
        settings.activeModeId = modeID
        settings.postProcessingEnabled = true
        flushAutoSave()
    }

    func disablePostProcessing() {
        settings.postProcessingEnabled = false
        flushAutoSave()
    }

    func persistActiveModeImmediately(_ modeID: String) {
        do {
            var freshSettings = try bridge.loadSettings()
            if !freshSettings.modes.contains(where: { $0.id == modeID }) {
                return
            }
            freshSettings.activeModeId = modeID
            freshSettings.postProcessingEnabled = true
            _ = try bridge.saveSettings(freshSettings)
            reloadAll()
        } catch {
            publish(error)
        }
    }

    func persistPostProcessingEnabledImmediately(_ enabled: Bool) {
        do {
            var freshSettings = try bridge.loadSettings()
            freshSettings.postProcessingEnabled = enabled
            _ = try bridge.saveSettings(freshSettings)
            reloadAll()
        } catch {
            publish(error)
        }
    }

    func persistInputDeviceImmediately(_ name: String) {
        do {
            var freshSettings = try bridge.loadSettings()
            guard freshSettings.inputDeviceName != name else { return }
            freshSettings.inputDeviceName = name
            _ = try bridge.saveSettings(freshSettings)
            reloadAll()
        } catch {
            publish(error)
        }
    }

    func persistWhisperPresetImmediately(_ preset: ModelPreset) {
        do {
            var freshSettings = try bridge.loadSettings()
            freshSettings.transcriptionBackend = .whisper
            freshSettings.localModel = preset
            clearPinnedDefaultModelPath(&freshSettings.localModelPath)
            _ = try bridge.saveSettings(freshSettings)
            reloadAll()
        } catch {
            publish(error)
        }
    }

    /// Saves a tray-menu cloud selection immediately, like the local model choices.
    func persistCloudTranscriptionImmediately(_ ref: CloudTranscriptionModelRef) {
        do {
            let catalog = try bridge.listCloudTranscriptionModels()
            guard catalog.contains(where: { $0.ref == ref && $0.hasKey }) else { return }
            var freshSettings = try bridge.loadSettings()
            freshSettings.transcriptionBackend = .cloud
            freshSettings.cloudTranscription = ref
            _ = try bridge.saveSettings(freshSettings)
            reloadAll()
        } catch {
            publish(error)
        }
    }

    /// Makes `parakeet` the transcription model. The bridge prepares it in the
    /// background while the current model keeps transcribing.
    func useParakeetModel(_ parakeet: ParakeetModel) {
        guard parakeetInfo(parakeet)?.isSupportedOnThisMac != false else { return }
        do {
            var freshSettings = try bridge.loadSettings()
            freshSettings.transcriptionBackend = .parakeet
            freshSettings.parakeetModel = parakeet
            _ = try bridge.saveSettings(freshSettings)
            reloadAll()
        } catch {
            publish(error)
        }
    }

    func persistTranscriptionBackendImmediately(_ backend: TranscriptionBackend) {
        do {
            var freshSettings = try bridge.loadSettings()
            freshSettings.transcriptionBackend = backend
            _ = try bridge.saveSettings(freshSettings)
            reloadAll()
        } catch {
            publish(error)
        }
    }

    /// Creates a new post-processing mode without adding it to the persisted
    /// settings. The editor owns this draft until the user explicitly saves it.
    func makeModeDraft() -> ProcessingMode {
        let existingNames = Set(settings.modes.map(\.name))
        let baseName = L("New post-processing", locale: settings.effectiveLocale)
        var suffix = 1
        var candidate = baseName
        while existingNames.contains(candidate) {
            suffix += 1
            candidate = "\(baseName) \(suffix)"
        }

        return ProcessingMode(
            id: UUID().uuidString.lowercased(),
            name: candidate,
            prompt: ""
        )
    }

    /// Persists a candidate before exposing it to the running app. A failure
    /// leaves the productive settings intact and the editor open for retry.
    func commitModeDraft(_ draft: ProcessingMode) throws {
        var base = settings
        base.hotkey = try prepareHotkeyForAssignment(
            base.hotkey,
            allowNoOpHotkeys: [persistedSettingsSnapshot.hotkey, runtime.hotkeyRegistered ? runtime.hotkeyText : nil]
        )
        let saved = try base.committingModeDraft(draft) { candidate in
            _ = try bridge.saveSettings(candidate)
        }
        pendingAutoSaveTask?.cancel()
        pendingAutoSaveTask = nil
        settings = saved
        persistedSettingsSnapshot = saved
        editingModeID = draft.id
        bridgeError = nil
        hotkeyCaptureError = nil
        onStateChanged?()
    }

    func deleteMode(_ modeID: String) {
        settings.deleteMode(modeID)
        ensureSelectedMode()
        flushAutoSave()
    }

    func startHotkeyCapture() {
        hotkeyBeforeCapture = settings.hotkey
        hotkeyCapturePreview = settings.hotkey
        hotkeyCaptureError = nil
        isCapturingHotkey = true
        suspendHotkeyForCapture()
    }

    /// While a recorder field captures a combo, the bridge's global shortcuts
    /// must be unregistered: the armed hotkey would otherwise be consumed
    /// system-wide and start dictation (with no model installed, the blocked-
    /// model bubble then pops over the settings window) instead of reaching
    /// the capture field. Every capture exit path must call
    /// `reregisterHotkey()` — a plain re-save can be skipped as a no-op when
    /// the combo did not change.
    func suspendHotkeyForCapture() {
        do {
            _ = try bridge.suspendHotkey()
            bridgeError = nil
        } catch {
            publish(error)
        }
    }

    func updateHotkeyCapturePreview(_ value: String) {
        hotkeyCapturePreview = value
        hotkeyCaptureError = nil
    }

    func commitCapturedHotkey(_ hotkey: String) {
        do {
            let normalized = try prepareHotkeyForAssignment(
                hotkey,
                allowNoOpHotkeys: [hotkeyBeforeCapture, runtime.hotkeyRegistered ? runtime.hotkeyText : nil]
            )
            settings.hotkey = normalized
            hotkeyCapturePreview = normalized
            hotkeyCaptureError = nil
            bridgeError = nil
            isCapturingHotkey = false
            flushAutoSave()
            reregisterHotkey()
        } catch {
            failHotkeyCapture(error.localizedDescription)
        }
    }

    func cancelHotkeyCapture() {
        settings.hotkey = hotkeyBeforeCapture
        hotkeyCapturePreview = ""
        hotkeyCaptureError = nil
        isCapturingHotkey = false
        reregisterHotkey()
    }

    func clearHotkeyCapture() {
        settings.hotkey = hotkeyBeforeCapture
        hotkeyCapturePreview = ""
        hotkeyCaptureError = L("TorroWhisper needs a global hotkey. Empty input is not allowed.", locale: settings.effectiveLocale)
        isCapturingHotkey = false
        reregisterHotkey()
    }

    func failHotkeyCapture(_ message: String) {
        hotkeyCaptureError = message
        bridgeError = nil
    }

    func startModelDownload() {
        startModelDownload(preset: settings.localModel)
    }

    func startModelDownload(preset: ModelPreset) {
        do {
            _ = try bridge.startModelDownload(preset: preset)
            bridgeError = nil
            poll()
        } catch {
            publish(error)
        }
    }

    func prepareParakeet() {
        do {
            _ = try bridge.prepareParakeet()
            bridgeError = nil
            poll()
        } catch {
            publish(error)
        }
    }

    func deleteModel() {
        deleteModel(preset: settings.localModel)
    }

    func deleteModel(preset: ModelPreset) {
        do {
            _ = try bridge.deleteModel(preset: preset)
            bridgeError = nil
            poll()
        } catch {
            publish(error)
        }
    }

    func startLlmDownload(preset: LlmPreset) {
        do {
            _ = try bridge.startLlmDownload(preset: preset)
            bridgeError = nil
            poll()
        } catch {
            publish(error)
        }
    }

    func deleteLlmModel(preset: LlmPreset) {
        do {
            _ = try bridge.deleteLlmModel(preset: preset)
            bridgeError = nil
            poll()
        } catch {
            publish(error)
        }
    }

    func refreshRemoteModels(backend: RemoteModelBackend) {
        do {
            let list = try bridge.listRemoteModels(backend: backend)
            switch backend {
            case .ollama:
                ollamaModels = list
                ollamaModelsError = nil
            case .lmStudio:
                lmStudioModels = list
                lmStudioModelsError = nil
            }
        } catch {
            let message = (error as? BridgeError)?.message ?? error.localizedDescription
            switch backend {
            case .ollama:
                ollamaModels = []
                ollamaModelsError = message
            case .lmStudio:
                lmStudioModels = []
                lmStudioModelsError = message
            }
        }
    }

    func toggleDictation() {
        do {
            if runtime.isRecording {
                _ = try bridge.stopDictation()
            } else {
                _ = try bridge.startDictation()
            }
            bridgeError = nil
            poll()
        } catch {
            publish(error)
        }
    }

    func cancelDictation() {
        do {
            _ = try bridge.cancelDictation()
            bridgeError = nil
            poll()
        } catch {
            publish(error)
        }
    }

    func openSystemSettings() {
        let candidates = [
            "/System/Applications/System Settings.app",
            "/System/Applications/System Preferences.app",
        ]

        for candidate in candidates where FileManager.default.fileExists(atPath: candidate) {
            NSWorkspace.shared.open(URL(fileURLWithPath: candidate))
            return
        }
    }

    /// Folder picker for the "save to disk" destination (recordings/transcripts).
    func chooseSaveDirectory() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canCreateDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        panel.prompt = L("Choose", locale: settings.effectiveLocale)
        if !settings.saveDirectory.isEmpty {
            panel.directoryURL = URL(fileURLWithPath: settings.saveDirectory)
        }
        guard panel.runModal() == .OK, let url = panel.url else { return }
        settings.saveDirectory = url.path
        requestAutoSave()
    }

    /// Opens the configured "save to disk" folder in Finder.
    func revealSaveDirectoryInFinder() {
        guard !settings.saveDirectory.isEmpty else { return }
        NSWorkspace.shared.open(URL(fileURLWithPath: settings.saveDirectory, isDirectory: true))
    }

    /// Current macOS authorization status for the microphone.
    var microphoneAuthorizationStatus: AVAuthorizationStatus {
        AVCaptureDevice.authorizationStatus(for: .audio)
    }

    /// Human-readable summary of the current microphone permission, localized.
    var microphonePermissionSummary: String {
        let locale = settings.effectiveLocale
        switch microphoneAuthorizationStatus {
        case .authorized:
            return L("Microphone access is granted.", locale: locale)
        case .denied:
            return L("Microphone access is denied. Enable it in System Settings.", locale: locale)
        case .restricted:
            return L("Microphone access is restricted by system policy.", locale: locale)
        case .notDetermined:
            return L("Microphone access has not been requested yet.", locale: locale)
        @unknown default:
            return L("Microphone access status is unknown.", locale: locale)
        }
    }

    /// Checks the microphone permission and routes the user to the right place to fix it.
    ///
    /// - `.notDetermined`: triggers the native permission prompt.
    /// - `.denied` / `.restricted`: opens the Microphone privacy pane directly.
    /// - `.authorized`: just refreshes the published status so the UI updates.
    func checkAndRequestMicrophoneAccess() {
        switch microphoneAuthorizationStatus {
        case .notDetermined:
            AVCaptureDevice.requestAccess(for: .audio) { [weak self] _ in
                Task { @MainActor in
                    self?.onStateChanged?()
                    self?.objectWillChange.send()
                }
            }
        case .denied, .restricted:
            openMicrophonePrivacySettings()
        case .authorized:
            objectWillChange.send()
        @unknown default:
            openMicrophonePrivacySettings()
        }
    }

    /// Opens the Microphone pane in System Settings (deep link), falling back to the app.
    func openMicrophonePrivacySettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"),
           NSWorkspace.shared.open(url) {
            return
        }
        openSystemSettings()
    }

    /// Whether the app is currently trusted for Accessibility (needed to insert text
    /// into other apps via simulated keystrokes).
    var accessibilityTrusted: Bool {
        AXIsProcessTrusted()
    }

    /// Human-readable summary of the current Accessibility permission, localized.
    var accessibilityPermissionSummary: String {
        let locale = settings.effectiveLocale
        return accessibilityTrusted
            ? L("Accessibility access is granted.", locale: locale)
            : L("Accessibility access is missing. Enable TorroWhisper in System Settings.", locale: locale)
    }

    /// Checks the Accessibility permission and routes the user to fix it if needed.
    ///
    /// When not trusted, triggers the native "add to Accessibility" prompt and also
    /// opens the Accessibility privacy pane directly.
    func checkAndRequestAccessibilityAccess() {
        if accessibilityTrusted {
            objectWillChange.send()
            return
        }
        // Key value of `kAXTrustedCheckOptionPrompt`; referenced as a literal because the
        // global is not concurrency-safe under strict concurrency checking.
        let promptKey = "AXTrustedCheckOptionPrompt"
        _ = AXIsProcessTrustedWithOptions([promptKey: true] as CFDictionary)
        openAccessibilityPrivacySettings()
    }

    /// Opens the Accessibility pane in System Settings (deep link), falling back to the app.
    func openAccessibilityPrivacySettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"),
           NSWorkspace.shared.open(url) {
            return
        }
        openSystemSettings()
    }

    /// Removes the app's stale Accessibility TCC entry via `tccutil reset`, then opens
    /// the Accessibility pane so the user can re-add the app cleanly.
    ///
    /// A stale entry (left over from an older build/path) can list the app as enabled
    /// while macOS no longer honors it; removing it forces a fresh, working grant.
    func resetAccessibilityPermission() {
        guard let bundleID = Bundle.main.bundleIdentifier else {
            openAccessibilityPrivacySettings()
            return
        }
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/tccutil")
        process.arguments = ["reset", "Accessibility", bundleID]
        do {
            try process.run()
            process.waitUntilExit()
        } catch {
            publish(error)
        }
        objectWillChange.send()
        openAccessibilityPrivacySettings()
    }

    private func startPolling() {
        timer?.invalidate()
        timer = Timer.scheduledTimer(withTimeInterval: 0.35, repeats: true) { [weak self] _ in
            Task { @MainActor in
                self?.poll()
            }
        }
    }

    private func publish(_ error: Error) {
        isCapturingHotkey = false
        bridgeError = error.localizedDescription
        onStateChanged?()
    }

    private func prepareHotkeyForAssignment(
        _ hotkey: String,
        allowNoOpHotkeys: [String?]
    ) throws -> String {
        let normalized: String
        do {
            normalized = try bridge.validateHotkey(hotkey)
        } catch {
            throw InlineHotkeyValidationError(message: error.localizedDescription)
        }

        do {
            try HotkeyAssignmentAdvisor.assertCanAssign(
                normalized,
                allowNoOpHotkeys: allowNoOpHotkeys.compactMap { $0 }
            )
        } catch {
            throw InlineHotkeyValidationError(message: error.localizedDescription)
        }

        return normalized
    }

    private func ensureSelectedMode() {
        if settings.modes.isEmpty {
            settings.modes = [.cleanup]
        }

        if !settings.modes.contains(where: { $0.id == settings.activeModeId }) {
            settings.activeModeId = settings.modes.first?.id ?? ProcessingMode.cleanup.id
        }

        if !settings.modes.contains(where: { $0.id == editingModeID }) {
            editingModeID = settings.activeModeId
        }
    }
}

private func isSingleKeyHotkey(_ hotkey: String) -> Bool {
    let normalized = hotkey.trimmingCharacters(in: .whitespacesAndNewlines)
    return !normalized.isEmpty && !normalized.contains("+")
}

private func hotkeyContainsFunctionKey(_ hotkey: String) -> Bool {
    let tokens = hotkey
        .split(separator: "+")
        .map { $0.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() }
    for token in tokens {
        guard token.hasPrefix("f"),
              let number = Int(token.dropFirst()),
              (1...20).contains(number) else {
            continue
        }
        return true
    }
    return false
}

private struct InlineHotkeyValidationError: LocalizedError {
    let message: String

    var errorDescription: String? { message }
}

struct MicSwitchNotification {
    let message: String
    let activeDevice: String
}

enum MicProblemCause {
    /// Muted at the CoreAudio level — invisible in System Settings.
    case muted
    /// Microphone permission denied or not yet granted.
    case permissionDenied
    /// Neither of the above: the device itself delivers nothing.
    case noSignal
}

struct MicProblemNotification {
    let device: String
    let cause: MicProblemCause
}
