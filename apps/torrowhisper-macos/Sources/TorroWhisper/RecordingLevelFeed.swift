import Combine
import Foundation

/// Fixed-size timing aggregates only: never retain levels or transcript data
/// in diagnostics. Clock/read/log injection keeps cadence tests deterministic.
struct FeedTimingAggregate {
    private(set) var sampleCount = 0
    private(set) var total: TimeInterval = 0
    private(set) var maximum: TimeInterval = 0

    var isEmpty: Bool { sampleCount == 0 }

    mutating func record(_ seconds: TimeInterval) {
        let value = max(0, seconds)
        sampleCount += 1
        total += value
        maximum = max(maximum, value)
    }

    var summary: String {
        "n=\(sampleCount),mean_ms=\(total * 1000 / Double(max(1, sampleCount))),max_ms=\(maximum * 1000)"
    }
}

@MainActor
final class RecordingLevelFeed: ObservableObject {
    static let barCount = 28
    static let pollingInterval: TimeInterval = 1.0 / 30.0
    static let levelGain: Float = 2.8
    static let noiseFloor: Float = 0.002
    /// "Reduce Motion" level meter (#117): it shows the peak of the last
    /// 250 ms and changes at most this often (4 Hz), without any transition.
    static let stepInterval: TimeInterval = 0.25

    @Published private(set) var bars: [Float] = Array(repeating: 0, count: RecordingLevelFeed.barCount)
    /// Normalized peak level (0…1) of the last `stepInterval`, published at
    /// most every `stepInterval`. Drives the stepped level meter that replaces
    /// the waveform while "Reduce Motion" is on.
    @Published private(set) var stepLevel: Double = 0
    private var stepPeak: Double = 0
    private var lastStep: TimeInterval?
    private(set) var generation: UInt64 = 0
    private var timer: Timer?
    private let readLevels: () throws -> RecordingLevelsDTO
    private let now: () -> TimeInterval
    private let log: (String) -> Void
    private var recordingId: UInt64?
    private var lastTick: TimeInterval?
    private var lastReport: TimeInterval = 0
    private var cadence = FeedTimingAggregate()
    private var lateness = FeedTimingAggregate()
    private var bridgeTiming = FeedTimingAggregate()
    private var errors = 0

    init(
        readLevels: (() throws -> RecordingLevelsDTO)? = nil,
        now: @escaping () -> TimeInterval = { ProcessInfo.processInfo.systemUptime },
        log: ((String) -> Void)? = nil
    ) {
        let bridge = BridgeClient()
        self.readLevels = readLevels ?? { try bridge.getRecordingLevels() }
        self.now = now
        self.log = log ?? { bridge.logMessage(level: "info", message: $0) }
    }

    func start() {
        guard timer == nil else { return }
        generation &+= 1
        let token = generation
        lastTick = nil
        lastReport = now()
        let newTimer = Timer(timeInterval: Self.pollingInterval, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.tick(generation: token) }
        }
        RunLoop.main.add(newTimer, forMode: .common)
        timer = newTimer
    }

    func stop() {
        guard timer != nil else { return }
        timer?.invalidate()
        timer = nil
        generation &+= 1  // Tasks already queued by the old timer are invalid.
        report()
        resetTiming()
        recordingId = nil
        lastTick = nil
        bars = Array(repeating: 0, count: Self.barCount)
        stepPeak = 0
        lastStep = nil
        stepLevel = 0
    }

    // Internal so tests can deliver queued ticks without sleeping/run-loop races.
    func tick(generation token: UInt64) {
        guard timer != nil, token == generation else { return }
        let started = now()
        let previous = lastTick
        lastTick = started
        let result = Result { try readLevels() }
        let finished = now()
        if case .success(let dto) = result, dto.recordingId != recordingId {
            report()
            resetTiming()
            recordingId = dto.recordingId
            lastReport = started
        } else if let previous {
            let gap = max(0, started - previous)
            cadence.record(gap)
            lateness.record(max(0, gap - Self.pollingInterval))
        }
        // Includes synchronous FFI + JSON decode, not logging/publication.
        // Keep on MainActor: the Rust BridgeRuntime is thread-local.
        bridgeTiming.record(finished - started)
        switch result {
        case .success(let dto):
            let slice = Array(dto.levels.suffix(Self.barCount))
            bars = Array(repeating: 0, count: Self.barCount - slice.count) + slice
            if let latest = slice.last {
                stepPeak = max(stepPeak, Self.normalized(latest))
            }
        case .failure:
            errors += 1  // Keep the latest valid bars; never log error payloads.
        }
        publishStepIfDue(at: started)
        if finished - lastReport >= 5 {
            report()
            lastReport = finished
        }
    }

    /// Publishes the collected peak once per `stepInterval` and starts a new
    /// window. Publishes only on change, so SwiftUI redraws the meter at most
    /// four times a second.
    private func publishStepIfDue(at time: TimeInterval) {
        guard let last = lastStep else {
            lastStep = time
            return
        }
        guard time - last >= Self.stepInterval else { return }
        lastStep = time
        if stepPeak != stepLevel {
            stepLevel = stepPeak
        }
        stepPeak = 0
    }

    /// Maps a raw RMS level to 0…1 with the same curve the waveform uses.
    static func normalized(_ level: Float) -> Double {
        guard level.isFinite else { return 0 }
        let cleaned = max(0.0, level - noiseFloor)
        let curved = sqrt(cleaned) * levelGain
        return Double(min(1.0, max(0.0, curved)))
    }

    /// Number of lit segments (0…`count`) for a normalized level. Any audible
    /// level lights at least one segment so speech is never shown as silence.
    static func litSteps(for level: Double, count: Int) -> Int {
        guard count > 0, level.isFinite, level > 0 else { return 0 }
        return min(count, max(1, Int((level * Double(count)).rounded())))
    }

    private func report() {
        guard !bridgeTiming.isEmpty else { return }
        log(
            "latency recording=\(recordingId ?? 0) waveform cumulative main_cadence=[\(cadence.summary)] main_lateness=[\(lateness.summary)] ffi_decode=[\(bridgeTiming.summary)] errors=\(errors)"
        )
    }

    private func resetTiming() {
        cadence = FeedTimingAggregate()
        lateness = FeedTimingAggregate()
        bridgeTiming = FeedTimingAggregate()
        errors = 0
    }
}
