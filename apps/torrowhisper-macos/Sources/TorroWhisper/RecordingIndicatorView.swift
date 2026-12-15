import SwiftUI

enum IndicatorPhase: Equatable {
    case recording
    case transcribing
    case postProcessing
    case modelNotReady(label: String, progress: Double?, isDownloading: Bool)
    /// Shown for a few seconds after a dictation failure (transcription
    /// error, worker crash, insertion failure) so the bubble doesn't just
    /// vanish without explanation.
    case error(message: String)
    /// Shown for a few seconds when the transcript went only to the clipboard
    /// (no text field had focus), so the user knows to paste it by hand.
    case copiedToClipboard(message: String)
    /// Shown briefly (~1s) after a successful dictation so a fast completion
    /// reads as "finished" instead of the bubble silently disappearing.
    case done
}

/// Polls the live transcript (#41) on its own cadence, decoupled from the
/// 0.35 s status poll (which must stay change-detected and idle-cheap) and
/// from the 30 Hz waveform feed. Publishes only when the Rust-side revision
/// advances, so SwiftUI re-renders track actual new text (~1.3×/s), not
/// poll ticks.
@MainActor
final class StreamingTranscriptFeed: ObservableObject {
    static let pollingInterval: TimeInterval = 0.2

    struct Snapshot: Equatable {
        var revision: UInt64 = 0
        var committed: String = ""
        var pending: String = ""
        var isFinal: Bool = false

        var isEmpty: Bool { committed.isEmpty && pending.isEmpty }
    }

    @Published private(set) var snapshot = Snapshot()

    private let bridge = BridgeClient()
    private var timer: Timer?

    /// Idempotent — runs on every state-change pass while the bubble shows an
    /// active phase. Must not restart the timer or touch the snapshot.
    func start() {
        guard timer == nil else { return }
        let newTimer = Timer(timeInterval: Self.pollingInterval, repeats: true) { [weak self] _ in
            Task { @MainActor in
                self?.tick()
            }
        }
        RunLoop.main.add(newTimer, forMode: .common)
        timer = newTimer
    }

    /// Stops polling but keeps the snapshot, so the done/error phases retain
    /// the last text.
    func stop() {
        timer?.invalidate()
        timer = nil
    }

    /// Session boundary: stop polling and clear the text.
    func reset() {
        stop()
        snapshot = Snapshot()
    }

    private func tick() {
        guard let dto = try? bridge.getStreamingTranscript() else { return }
        // Revision guard: ignore stale or out-of-order reads. The Rust side
        // never resets the counter, so this also holds across sessions.
        guard dto.revision > snapshot.revision else { return }
        snapshot = Snapshot(
            revision: dto.revision,
            committed: dto.committed,
            pending: dto.pending,
            isFinal: dto.isFinal
        )
    }
}

struct RecordingIndicatorView: View {
    let phase: IndicatorPhase
    var style: WaveformStyle = .centeredBars
    var color: WaveformColor = .accent
    var modelName: String = ""
    var modeName: String? = nil
    /// Readable shortcut hint shown under the model label while recording, e.g.
    /// "Stop: ⌃⇧Space", so the user knows how to end the dictation without
    /// guessing (and without hitting Escape, which discards it).
    var stopHotkeyHint: String = ""
    /// Invoked by the small stop button in the bubble. Ends the dictation
    /// cleanly (keeps the transcript) — not a cancel.
    var onStop: (() -> Void)? = nil
    /// True while a cancelled dictation is still finishing transcription. Shows
    /// a "being cancelled" hint so the user knows work is still happening (and
    /// will be archived, not inserted).
    var isCancelling: Bool = false
    /// Size step (#117): Normal 1.0x, Large 1.5x, Extra large 2.0x. Scales
    /// every dimension and font; the window frame in AppDelegate scales to
    /// match (`IndicatorLayout.windowSize`).
    var size: RecordingIndicatorSize = .normal
    /// Higher-contrast styling: bolder text, stronger text/background colors and
    /// a heavier border. Independent of `size`.
    var highContrast: Bool = false
    /// Live transcription (#41): the dark box hosts a slim waveform strip plus
    /// the committed/pending transcript instead of the full-height waveform.
    /// When false the bubble renders exactly the pre-#41 layout.
    var showsLiveTranscript: Bool = false
    @ObservedObject var feed: RecordingLevelFeed
    @ObservedObject var transcriptFeed: StreamingTranscriptFeed
    @Environment(\.locale) private var locale
    /// "Reduce Motion" (#117): the recording dot stands still, the waveform
    /// gives way to a stepped level meter, the working dots to a static "…".
    /// Follows the system setting live, also during a recording.
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// Single source of truth for the bubble/panel size; see
    /// `IndicatorLayout.windowSize`. The live transcript keeps the larger
    /// bubble at the top — it needs room to read.
    static func windowSize(size: RecordingIndicatorSize, live: Bool) -> CGSize {
        IndicatorLayout.windowSize(factor: size.factor, live: live)
    }

    /// "Listening…" on the black live-text box (#118). The pending live text
    /// keeps its white 0.5 (about 4.9–5.3 : 1).
    static let listeningPlaceholderOpacity: Double = 0.7

    private var scale: CGFloat { size.factor }
    private var leadingControlSize: CGFloat { 24 * scale }

    /// Every font of the indicator goes through here: grows with the size
    /// step and is never below 11 pt at 1.0x (docs/DESIGN.md §2).
    private func scaledFont(_ points: CGFloat, weight: Font.Weight = .regular) -> Font {
        .system(
            size: IndicatorLayout.fontSize(points, factor: scale),
            weight: highContrast ? boostedWeight(weight) : weight
        )
    }

    private func boostedWeight(_ weight: Font.Weight) -> Font.Weight {
        switch weight {
        case .medium: return .semibold
        case .semibold, .bold: return .bold
        default: return .semibold
        }
    }

    /// Mode-name style: full primary in high-contrast mode, otherwise the
    /// small-text style for translucent material (docs/DESIGN.md §2, #118).
    private var primaryTextStyle: AnyShapeStyle {
        highContrast ? AnyShapeStyle(.primary) : AnyShapeStyle(.smallTextOnMaterial)
    }
    /// Hint-line style. No `.tertiary` any more (1.8–2.3 : 1): the same
    /// small-text style for everyone, full primary in high-contrast mode.
    private var subtleTextStyle: AnyShapeStyle {
        highContrast ? AnyShapeStyle(.primary) : AnyShapeStyle(.smallTextOnMaterial)
    }

    var body: some View {
        if showsLiveTranscript {
            bubbleBody
        } else {
            minimalBody
        }
    }

    private var bubbleBody: some View {
        let windowSize = Self.windowSize(size: size, live: showsLiveTranscript)
        return content
            .padding(10 * scale)
            .frame(width: windowSize.width, height: windowSize.height)
            .background(
                highContrast ? AnyShapeStyle(.ultraThickMaterial) : AnyShapeStyle(.regularMaterial),
                in: RoundedRectangle(cornerRadius: 14 * scale, style: .continuous)
            )
            .overlay(
                RoundedRectangle(cornerRadius: 14 * scale, style: .continuous)
                    .strokeBorder(
                        highContrast ? Color.primary.opacity(0.35) : Color.primary.opacity(0.08),
                        lineWidth: (highContrast ? 1.5 : 1) * scale
                    )
            )
    }

    @ViewBuilder
    private var content: some View {
        switch phase {
        case .recording, .transcribing, .postProcessing, .error, .copiedToClipboard, .done:
            // Identical layout across every active phase (including the failure
            // and done states) so the box never jumps: the dark waveform area stays up top
            // (flat while not recording) and the status line stays put — only the
            // leading dot color and the title/hint text swap out.
            VStack(spacing: 8 * scale) {
                liveTranscriptBox
                infoRow
            }
        case let .modelNotReady(label, progress, isDownloading):
            modelNotReadyRow(label: label, progress: progress, isDownloading: isDownloading)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    // MARK: Compact layout

    /// The bar keeps the circle's height, except for messages: they wrap to
    /// up to three lines and the bar grows upward (bottom-aligned in the
    /// taller panel), so nothing is cut off with "…".
    private var minimalBody: some View {
        let height = IndicatorLayout.minimalHeight * scale
        let panel = Self.windowSize(size: size, live: false)
        // Same as a capsule at the base height; stays round-cornered (instead
        // of turning into a pill) when a message makes the bar taller.
        let barShape = RoundedRectangle(cornerRadius: height / 2, style: .continuous)
        return HStack(alignment: .bottom, spacing: IndicatorLayout.minimalGap * scale) {
            signetCircle(diameter: height)
            minimalBar
                .frame(
                    width: IndicatorLayout.minimalBarWidth * scale,
                    height: minimalBarShowsMessage ? nil : height
                )
                .frame(minHeight: height)
                .background(Color.black.opacity(highContrast ? 1.0 : 0.88), in: barShape)
                .overlay(
                    barShape.strokeBorder(
                        Color.white.opacity(highContrast ? 0.45 : 0.1),
                        lineWidth: (highContrast ? 1.5 : 1) * scale
                    )
                )
                .shadow(color: .black.opacity(0.3), radius: 3 * scale, y: 1 * scale)
        }
        .padding(IndicatorLayout.minimalInset * scale)
        .frame(width: panel.width, height: panel.height, alignment: .bottom)
    }

    private var minimalBarShowsMessage: Bool {
        switch phase {
        case .error, .copiedToClipboard, .modelNotReady: return true
        case .recording, .transcribing, .postProcessing, .done: return false
        }
    }

    /// Red circle with the white horns. While recording it doubles as the
    /// stop button — the minimal layout has no room for a separate one.
    @ViewBuilder
    private func signetCircle(diameter: CGFloat) -> some View {
        let circle = Circle()
            .fill(
                LinearGradient(
                    colors: [.torroRed, .torroRedDeep],
                    startPoint: .top,
                    endPoint: .bottom
                )
            )
            .overlay {
                TorroHorns()
                    .fill(.white)
                    .frame(width: diameter * 0.62, height: diameter * 0.62 / TorroHorns.aspectRatio)
            }
            .frame(width: diameter, height: diameter)
            .shadow(color: .black.opacity(0.3), radius: 3 * scale, y: 1 * scale)
        if phase == .recording, let onStop {
            Button(action: onStop) { circle }
                .buttonStyle(.plain)
                .help(L("Stop dictation", locale: locale))
                .accessibilityLabel(L("Stop dictation", locale: locale))
        } else {
            circle.accessibilityHidden(true)
        }
    }

    /// The black bar's content per phase: the red dot with "Recording" and
    /// the live waveform (or, with Reduce Motion, the stepped level meter)
    /// while recording, pulsing dots while work is still running, a check
    /// when done, and a message for errors or a missing model.
    @ViewBuilder
    private var minimalBar: some View {
        switch phase {
        case .recording:
            HStack(spacing: 8 * scale) {
                recordingLabel(compact: true)
                if reduceMotion {
                    levelMeter(compact: true)
                } else {
                    minimalWaveform
                        // One element for the whole waveform instead of dozens
                        // of unnamed bars or paths (#115).
                        .accessibilityElement(children: .ignore)
                        .accessibilityLabel(L("Audio level visualization", locale: locale))
                }
            }
            .padding(.horizontal, 12 * scale)
            .padding(.vertical, 8 * scale)
        case .transcribing, .postProcessing:
            Group {
                if reduceMotion {
                    // Static instead of the pulsing dots (#117).
                    Text(verbatim: "…")
                        .font(.system(size: 20 * scale, weight: .bold))
                        .foregroundStyle(isCancelling ? Color.orange : Color.white)
                } else {
                    workingDots(color: isCancelling ? .orange : .white)
                }
            }
            .help(statusDotLabel)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(statusDotLabel)
        case .done:
            Image(systemName: "checkmark")
                .font(.system(size: 14 * scale, weight: .bold))
                .foregroundStyle(.green)
                .help(statusDotLabel)
                .accessibilityLabel(statusDotLabel)
        case .error(let message):
            minimalMessage(symbol: "exclamationmark.triangle.fill", color: .red, text: message)
        case .copiedToClipboard(let message):
            minimalMessage(symbol: "doc.on.clipboard.fill", color: .orange, text: message)
        case .modelNotReady(let label, let progress, let isDownloading):
            let text: String = {
                if isDownloading, let progress {
                    let percent = Int((progress * 100.0).rounded())
                    return String(format: L("Model loading: %@ (%d%%)", locale: locale), label, percent)
                }
                if isDownloading {
                    return String(format: L("Model loading: %@", locale: locale), label)
                }
                return L("Recording not possible", locale: locale)
            }()
            minimalMessage(symbol: "arrow.down.circle.fill", color: .orange, text: text)
        }
    }

    private func minimalMessage(symbol: String, color: Color, text: String) -> some View {
        HStack(spacing: 6 * scale) {
            Image(systemName: symbol)
                .font(.system(size: 11 * scale, weight: .semibold))
                .foregroundStyle(color)
            // Wraps to up to three lines instead of being cut off; the bar
            // grows upward to fit (panel height 68 pt × factor).
            Text(text)
                .font(scaledFont(11, weight: .medium))
                .foregroundStyle(Color.white.opacity(0.9))
                .lineLimit(3)
                .multilineTextAlignment(.leading)
                .fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 12 * scale)
        .padding(.vertical, 8 * scale)
        .help(text)
    }

    /// The user's waveform style, sized for the compact bar.
    @ViewBuilder
    private var minimalWaveform: some View {
        switch style {
        case .centeredBars:
            minimalBars
        case .line:
            lineWave
        case .envelope:
            envelopeWave
        }
    }

    /// Slimmer bars than the bubble's, so all levels fit the compact bar.
    private var minimalBars: some View {
        GeometryReader { geo in
            let count = CGFloat(feed.bars.count)
            let spacing = 2 * scale
            let barWidth = max(1.5 * scale, (geo.size.width - spacing * (count - 1)) / count)
            HStack(spacing: spacing) {
                ForEach(Array(feed.bars.enumerated()), id: \.offset) { _, level in
                    Capsule()
                        .fill(tint)
                        .frame(width: barWidth, height: barHeight(for: level, available: geo.size.height))
                        .animation(.linear(duration: RecordingLevelFeed.pollingInterval), value: level)
                }
            }
            .frame(width: geo.size.width, height: geo.size.height)
        }
    }

    /// The red dot (system red, never brand red) with the word "Recording"
    /// next to it (docs/DESIGN.md §1): the dot never explains itself, and the
    /// word stays visible in every size step. The dot breathes at 1 Hz and
    /// stands still with Reduce Motion.
    private func recordingLabel(compact: Bool) -> some View {
        HStack(spacing: 5 * scale) {
            PulsingDot(color: .red, diameter: 8 * scale, pulses: !reduceMotion)
                .accessibilityHidden(true)
            Text(L("Recording", locale: locale))
                .font(scaledFont(compact ? 11 : 12, weight: .semibold))
                .foregroundStyle(compact ? AnyShapeStyle(Color.white.opacity(0.92)) : AnyShapeStyle(.primary))
                .lineLimit(1)
                .fixedSize()
        }
    }

    /// Stepped level meter that replaces the waveform while Reduce Motion is
    /// on (#117): the peak of the last 250 ms in 10 steps (compact: 8),
    /// updated at most four times a second and without any transition.
    /// Hidden from VoiceOver — the word "Recording" and the "Recording
    /// started." announcement carry the information.
    private func levelMeter(compact: Bool) -> some View {
        let steps = compact ? 8 : 10
        let lit = RecordingLevelFeed.litSteps(for: feed.stepLevel, count: steps)
        let track = compact ? Color.white.opacity(0.22) : Color.primary.opacity(0.16)
        let fill = compact ? Color.white.opacity(0.9) : Color.primary.opacity(0.8)
        return GeometryReader { geo in
            ZStack(alignment: .leading) {
                Capsule().fill(track)
                Capsule()
                    .fill(fill)
                    .frame(width: geo.size.width * CGFloat(lit) / CGFloat(steps))
            }
        }
        .frame(width: compact ? nil : 88 * scale, height: 8 * scale)
        .frame(maxWidth: compact ? .infinity : nil)
        .animation(nil, value: lit)
        .transaction { transaction in
            transaction.animation = nil
            transaction.disablesAnimations = true
        }
        .accessibilityHidden(true)
    }

    /// Three dots pulsing in sequence — "still working" without any text.
    private func workingDots(color: Color) -> some View {
        TimelineView(.animation(minimumInterval: 1.0 / 20.0)) { context in
            let t = context.date.timeIntervalSinceReferenceDate
            HStack(spacing: 6 * scale) {
                ForEach(0..<3, id: \.self) { index in
                    let wave = sin((t * 2 * .pi / 1.2) - Double(index) * 0.9)
                    Circle()
                        .fill(color)
                        .frame(width: 6 * scale, height: 6 * scale)
                        .opacity(0.35 + 0.65 * max(0, wave))
                }
            }
        }
    }

    // MARK: Live transcript (#41)

    /// Live layout: the dark box is a pure reading surface — no waveform (the
    /// user chose text over waves; the red dot with "Recording" in the status
    /// row is the "recording" signal). Hidden from accessibility: the floating panel
    /// is outside the a11y tree anyway, and a text region changing every
    /// ~750 ms must never become a VoiceOver live region — the phase
    /// announcements in AppDelegate stay the only spoken output.
    private var liveTranscriptBox: some View {
        transcriptWindow
            .padding(.horizontal, 10 * scale)
            .padding(.vertical, 8 * scale)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(
                Color.black.opacity(highContrast ? 1.0 : 0.85),
                in: RoundedRectangle(cornerRadius: 8 * scale, style: .continuous)
            )
            .accessibilityHidden(true)
    }

    /// Bottom-anchored clipped window: the transcript takes its full ideal
    /// height and overflows the flexible frame upward, so the newest words
    /// are always visible — no scroll state, no per-update animation (which
    /// also satisfies Reduce Motion). The top fade signals "continues above".
    ///
    /// The height comes from `GeometryReader`, like the waveform styles do, and
    /// for the same reason: `.frame(maxHeight: .infinity)` never shrinks below
    /// its child, so a growing transcript used to push the dark box — and with
    /// it the whole bubble, including the stop button — out of the panel.
    private var transcriptWindow: some View {
        GeometryReader { geo in
            transcriptContent
                .frame(
                    width: geo.size.width,
                    height: geo.size.height,
                    alignment: .bottomLeading
                )
                .clipped()
        }
        .mask(topFadeMask)
    }

    @ViewBuilder
    private var transcriptContent: some View {
        let snapshot = transcriptFeed.snapshot
        if snapshot.isEmpty {
            Text("Listening…", bundle: .module)
                .font(scaledFont(13).italic())
                // White 0.7 on the black box: 8.2–9.9 : 1 instead of about
                // 3.1 : 1 with 0.35 (docs/DESIGN.md §2, #118).
                .foregroundStyle(Color.white.opacity(Self.listeningPlaceholderOpacity))
                // Keep the placeholder's layout identity stable; it simply
                // fades out in the post-stop phases when no text ever arrived.
                .opacity(phase == .recording && !isCancelling ? 1 : 0)
        } else {
            transcriptText(snapshot)
                .font(.system(size: 13 * scale, weight: highContrast ? .medium : .regular))
                .lineSpacing(2.5 * scale)
                // Load-bearing: report the full ideal height so the text
                // overflows the bottom-aligned window at the TOP. Without
                // this, Text truncates at the end and the window would show
                // the oldest words instead of the newest.
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    /// One flowing paragraph: committed bright, pending dimmed. A pending →
    /// committed promotion only changes the color attribute, never glyph
    /// positions — the shared prefix cannot flicker.
    private func transcriptText(_ snapshot: StreamingTranscriptFeed.Snapshot) -> Text {
        let committed = displayCommitted(snapshot.committed)
        let needsJoin = !committed.isEmpty
            && !snapshot.pending.isEmpty
            && !(committed.last?.isWhitespace ?? false)
        let committedColor = Color.white.opacity(highContrast ? 1.0 : 0.92)
        let pendingColor = Color.white.opacity(highContrast ? 0.7 : 0.5)
        return Text(committed + (needsJoin ? " " : ""))
            .foregroundStyle(committedColor)
            + Text(snapshot.pending)
            .foregroundStyle(pendingColor)
    }

    /// Caps the rendered text at a tail a little beyond what the window can
    /// show (~165 visible chars over three lines), so layout cost stays O(1)
    /// however long the dictation gets — the surplus is what the top fade eats.
    /// Walks at most `maxChars` from the end (never the whole string) and snaps
    /// to a word boundary so the faded top line never starts mid-word.
    private func displayCommitted(_ committed: String) -> String {
        let maxChars = 260
        guard
            let cut = committed.index(
                committed.endIndex, offsetBy: -maxChars, limitedBy: committed.startIndex
            ),
            cut > committed.startIndex
        else {
            return committed
        }
        var tail = committed[cut...]
        if let firstSpace = tail.firstIndex(where: { $0.isWhitespace }) {
            tail = tail[tail.index(after: firstSpace)...]
        }
        return String(tail)
    }

    /// Clear→opaque vertical gradient over the window's top edge, so the
    /// clipped line above reads as intentional continuation instead of a cut.
    private var topFadeMask: some View {
        VStack(spacing: 0) {
            LinearGradient(
                gradient: Gradient(colors: [.clear, .black]),
                startPoint: .top,
                endPoint: .bottom
            )
            .frame(height: 12 * scale)
            Rectangle().fill(Color.black)
        }
    }

    /// The failure message when in the error phase, otherwise nil.
    private var errorMessage: String? {
        if case let .error(message) = phase { return message }
        return nil
    }

    private var isDonePhase: Bool { phase == .done }

    /// The notice text when the transcript went only to the clipboard.
    private var clipboardNotice: String? {
        if case let .copiedToClipboard(message) = phase { return message }
        return nil
    }

    /// Title line in the status row: "Dictation failed" in the error phase,
    /// "Done" in the done phase, otherwise the active mode. The model name is
    /// only a fallback when post-processing is off. Keeping this to one title
    /// plus one detail line leaves the compact bubble's height to the waveform.
    private var primaryLineText: String {
        if errorMessage != nil { return L("Dictation failed", locale: locale) }
        if clipboardNotice != nil { return L("Copied to clipboard", locale: locale) }
        if isDonePhase { return L("Done", locale: locale) }
        if let modeName, !modeName.isEmpty { return modeName }
        return modelName
    }

    /// Detail line: the error message in the error phase, otherwise the phase hint.
    private var secondaryLineText: String {
        errorMessage ?? clipboardNotice ?? phaseHint
    }

    /// Centered status line: a leading control — the stop button while
    /// recording (replacing the red dot), otherwise the blinking phase dot —
    /// next to the active mode and a small phase hint underneath ("Stop:
    /// ⌃⇧Space" / "Transcription in progress…"), so every phase looks alike.
    ///
    /// Texts wrap instead of being cut off with "…" (#117): a long error
    /// message makes the row taller and the dark box above it shrinks, the
    /// transcript stays anchored at its bottom.
    private var infoRow: some View {
        HStack(spacing: 9 * scale) {
            leadingControl
            VStack(alignment: .leading, spacing: 1 * scale) {
                primaryLine
                if !secondaryLineText.isEmpty {
                    Text(secondaryLineText)
                        .font(scaledFont(11))
                        .foregroundStyle(subtleTextStyle)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 0)
            if phase == .recording, reduceMotion {
                levelMeter(compact: false)
            }
        }
    }

    /// Line 1 of the status row: while recording the red dot, "Recording"
    /// and the mode; otherwise the title (mode, "Done", "Dictation failed").
    @ViewBuilder
    private var primaryLine: some View {
        if phase == .recording {
            HStack(spacing: 6 * scale) {
                recordingLabel(compact: false)
                if !primaryLineText.isEmpty {
                    Text(primaryLineText)
                        .font(scaledFont(12, weight: .medium))
                        .foregroundStyle(primaryTextStyle)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        } else if !primaryLineText.isEmpty {
            Text(primaryLineText)
                .font(scaledFont(12, weight: .medium))
                .foregroundStyle(primaryTextStyle)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    @ViewBuilder
    private var leadingControl: some View {
        if phase == .recording, let onStop {
            Button(action: onStop) {
                Image(systemName: "stop.fill")
                    .font(.system(size: 11 * scale, weight: .bold))
                    .foregroundStyle(.red)
                    .frame(width: leadingControlSize, height: leadingControlSize)
                    .background(Color.red.opacity(highContrast ? 0.24 : 0.14), in: Circle())
            }
            .buttonStyle(.plain)
            .help(L("Stop dictation", locale: locale))
            .accessibilityLabel(L("Stop dictation", locale: locale))
        } else {
            statusDot
                .frame(width: leadingControlSize, height: leadingControlSize)
                .background(statusDotColor.opacity(highContrast ? 0.25 : 0.15), in: Circle())
        }
    }

    private var phaseHint: String {
        switch phase {
        case .recording:
            return stopHotkeyHint
        case .transcribing:
            return isCancelling
                ? L("Cancelling — saving to history…", locale: locale)
                : L("Transcription in progress", locale: locale)
        case .postProcessing:
            return isCancelling
                ? L("Cancelling — saving to history…", locale: locale)
                : L("Post-processing in progress", locale: locale)
        case .modelNotReady, .error, .copiedToClipboard, .done:
            return ""
        }
    }

    /// Breathes at 1 Hz while work is running and stands still with Reduce
    /// Motion (#117); no frame-driven `TimelineView` any more.
    private var statusDot: some View {
        PulsingDot(
            color: statusDotColor,
            diameter: TorroMetrics.statusDot * scale,
            pulses: isBlinkPhase && !reduceMotion
        )
        // A dot never explains itself (design guide §Statuspunkt): it always
        // carries a tooltip and an accessibility label.
        .help(statusDotLabel)
        .accessibilityLabel(Text("Status", bundle: .module))
        .accessibilityValue(statusDotLabel)
    }

    /// What the dot's color means, in words.
    private var statusDotLabel: String {
        if isCancelling {
            return L("Cancelling — saving to history…", locale: locale)
        }
        switch phase {
        case .recording: return L("Recording", locale: locale)
        case .transcribing: return L("Transcribing…", locale: locale)
        case .postProcessing: return L("Post-processing in progress", locale: locale)
        case .modelNotReady: return L("Loading speech model…", locale: locale)
        case .error: return L("Error", locale: locale)
        case .copiedToClipboard: return L("Copied to clipboard", locale: locale)
        case .done: return L("Done", locale: locale)
        }
    }

    /// Status colors of the recording indicator (docs/DESIGN.md §1, which
    /// overrides the family guide's §Statusfarben here): red says "recording"
    /// — system red, never brand red, and always next to the word
    /// "Recording". Green covers transcribing, post-processing and done; the
    /// pulse, not a second color, says "still working". Orange waits on the
    /// user (missing model, clipboard, cancelling). Errors are red too and
    /// are always spelled out. Yellow is not in the palette.
    private var statusDotColor: Color {
        if isCancelling {
            return .orange
        }
        switch phase {
        case .recording, .error: return .red
        case .transcribing, .postProcessing, .done: return .green
        case .modelNotReady, .copiedToClipboard: return .orange
        }
    }

    private var isBlinkPhase: Bool {
        switch phase {
        case .transcribing, .postProcessing: return true
        case .recording, .modelNotReady, .error, .copiedToClipboard, .done: return false
        }
    }

    @ViewBuilder
    private func modelNotReadyRow(label: String, progress: Double?, isDownloading: Bool) -> some View {
        HStack(alignment: .top, spacing: 10 * scale) {
            statusDot
                .padding(.top, 4 * scale)
            VStack(alignment: .leading, spacing: 4 * scale) {
                Text("Recording not possible", bundle: .module)
                    .font(scaledFont(13, weight: .medium))
                    .foregroundStyle(.primary)
                if let progress, isDownloading {
                    let percent = Int((progress * 100.0).rounded())
                    Text(String(format: L("Model loading: %@ (%d%%)", locale: locale), label, percent))
                        .font(scaledFont(11))
                        .foregroundStyle(subtleTextStyle)
                        .fixedSize(horizontal: false, vertical: true)
                    ProgressView(value: progress)
                        .accessibilityLabel(String(format: L("Model loading: %@", locale: locale), label))
                        .accessibilityValue("\(percent)%")
                } else if isDownloading {
                    Text(String(format: L("Model loading: %@", locale: locale), label))
                        .font(scaledFont(11))
                        .foregroundStyle(subtleTextStyle)
                        .fixedSize(horizontal: false, vertical: true)
                    ProgressView()
                        .progressViewStyle(.linear)
                } else {
                    Text(String(format: L("Model %@ is missing. Please download it in Settings.", locale: locale), label))
                        .font(scaledFont(11))
                        .foregroundStyle(subtleTextStyle)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var tint: Color { color.swiftUIColor }

    private var lineWave: some View {
        GeometryReader { geo in
            ZStack(alignment: .center) {
                Rectangle()
                    .fill(tint.opacity(0.18))
                    .frame(height: 1)

                envelopePath(in: geo.size, direction: .up)
                    .stroke(tint,
                            style: StrokeStyle(lineWidth: 1.5, lineCap: .round, lineJoin: .round))
                envelopePath(in: geo.size, direction: .down)
                    .stroke(tint.opacity(0.85),
                            style: StrokeStyle(lineWidth: 1.5, lineCap: .round, lineJoin: .round))
            }
            .frame(width: geo.size.width, height: geo.size.height)
            .animation(.linear(duration: RecordingLevelFeed.pollingInterval), value: feed.bars)
            .drawingGroup()
        }
    }

    private var envelopeWave: some View {
        GeometryReader { geo in
            filledEnvelopePath(in: geo.size)
                .fill(tint)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .animation(.linear(duration: RecordingLevelFeed.pollingInterval), value: feed.bars)
                .drawingGroup()
        }
    }

    private enum EnvelopeDirection { case up, down }

    private func envelopePath(in size: CGSize, direction: EnvelopeDirection) -> Path {
        let width = size.width
        let height = size.height
        let mid = height / 2
        let bars = feed.bars
        let count = bars.count
        guard count > 0 else { return Path() }
        let step = count > 1 ? width / CGFloat(count - 1) : 0

        return Path { path in
            path.move(to: CGPoint(x: 0, y: mid))
            for (i, level) in bars.enumerated() {
                let amp = normalizedLevel(level) * mid
                let x = CGFloat(i) * step
                let y: CGFloat = direction == .up ? (mid - amp) : (mid + amp)
                path.addLine(to: CGPoint(x: x, y: y))
            }
            path.addLine(to: CGPoint(x: width, y: mid))
        }
    }

    private func filledEnvelopePath(in size: CGSize) -> Path {
        let width = size.width
        let height = size.height
        let mid = height / 2
        let bars = feed.bars
        let count = bars.count
        guard count > 0 else { return Path() }
        let step = count > 1 ? width / CGFloat(count - 1) : 0

        return Path { path in
            path.move(to: CGPoint(x: 0, y: mid))
            for (i, level) in bars.enumerated() {
                let amp = normalizedLevel(level) * mid
                path.addLine(to: CGPoint(x: CGFloat(i) * step, y: mid - amp))
            }
            path.addLine(to: CGPoint(x: width, y: mid))
            for (i, level) in bars.enumerated().reversed() {
                let amp = normalizedLevel(level) * mid
                path.addLine(to: CGPoint(x: CGFloat(i) * step, y: mid + amp))
            }
            path.closeSubpath()
        }
    }

    private func barHeight(for level: Float, available: CGFloat) -> CGFloat {
        max(2.0 * scale, min(normalizedLevel(level) * available, available))
    }

    private func normalizedLevel(_ level: Float) -> CGFloat {
        CGFloat(RecordingLevelFeed.normalized(level))
    }
}

/// Status dot that breathes softly at 1 Hz instead of flickering (#117,
/// docs/DESIGN.md §1): opacity eases from 1.0 down to 0.35 in 0.5 s and back,
/// one full cycle per second. With `pulses == false` (Reduce Motion, or a
/// phase that is not working) it stands still at full opacity.
struct PulsingDot: View {
    static let minimumOpacity: Double = 0.35
    /// Half a period: down in 0.5 s, up in 0.5 s → 1 Hz.
    static let halfPeriod: Double = 0.5

    let color: Color
    let diameter: CGFloat
    let pulses: Bool

    var body: some View {
        // A new identity when `pulses` flips, so a running repeatForever
        // animation never survives into the still state.
        PulsingDotBody(color: color, diameter: diameter, pulses: pulses)
            .id(pulses)
    }
}

private struct PulsingDotBody: View {
    let color: Color
    let diameter: CGFloat
    let pulses: Bool
    @State private var dimmed = false

    var body: some View {
        Circle()
            .fill(color)
            .frame(width: diameter, height: diameter)
            .opacity(pulses && dimmed ? PulsingDot.minimumOpacity : 1.0)
            .animation(
                pulses
                    ? .easeInOut(duration: PulsingDot.halfPeriod).repeatForever(autoreverses: true)
                    : nil,
                value: dimmed
            )
            .onAppear {
                guard pulses else { return }
                // Next run-loop turn, so the first frame renders at full
                // opacity and the change to `dimmed` is what gets animated.
                DispatchQueue.main.async { dimmed = true }
            }
    }
}

extension WaveformColor {
    var swiftUIColor: Color {
        switch self {
        case .accent: return .torroAccent
        case .blue: return .blue
        case .green: return .green
        case .teal: return .teal
        case .orange: return .orange
        case .red: return .red
        case .pink: return .pink
        case .purple: return .purple
        }
    }
}
