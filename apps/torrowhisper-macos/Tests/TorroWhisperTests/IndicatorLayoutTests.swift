import CoreGraphics
import Foundation
import XCTest

@testable import TorroWhisper

/// Size steps, minimum font size and toast placement of the recording
/// indicator (#117, docs/DESIGN.md §4).
final class IndicatorLayoutTests: XCTestCase {
    func testSizeStepFactors() {
        XCTAssertEqual(RecordingIndicatorSize.allCases.map(\.factor), [1.0, 1.5, 2.0])
    }

    func testLiveBubbleSizesPerStep() {
        XCTAssertEqual(IndicatorLayout.windowSize(factor: 1.0, live: true), CGSize(width: 420, height: 180))
        XCTAssertEqual(IndicatorLayout.windowSize(factor: 1.5, live: true), CGSize(width: 630, height: 270))
        XCTAssertEqual(IndicatorLayout.windowSize(factor: 2.0, live: true), CGSize(width: 840, height: 360))
    }

    func testCompactPanelLeavesRoomForThreeLineMessages() {
        // 36 + 8 + 170 + 2 × 4 wide; 68 pt high instead of 44 so a message
        // can wrap to three lines and the bar grows upward.
        XCTAssertEqual(IndicatorLayout.windowSize(factor: 1.0, live: false), CGSize(width: 222, height: 68))
        XCTAssertEqual(IndicatorLayout.windowSize(factor: 2.0, live: false), CGSize(width: 444, height: 136))
    }

    func testNoFontBelowElevenPointsAtNormal() {
        XCTAssertEqual(IndicatorLayout.fontSize(9, factor: 1.0), 11)
        XCTAssertEqual(IndicatorLayout.fontSize(10, factor: 1.0), 11)
        XCTAssertEqual(IndicatorLayout.fontSize(12, factor: 1.0), 12)
        XCTAssertEqual(IndicatorLayout.fontSize(11, factor: 1.5), 16.5)
        XCTAssertEqual(IndicatorLayout.fontSize(13, factor: 2.0), 26)
    }

    func testToastWidthGrowsAndIsCappedAtSeventyPercent() {
        XCTAssertEqual(IndicatorLayout.toastMaxWidth(factor: 1.0, visibleWidth: 1728), 460)
        XCTAssertEqual(IndicatorLayout.toastMaxWidth(factor: 1.5, visibleWidth: 1728), 690)
        XCTAssertEqual(IndicatorLayout.toastMaxWidth(factor: 2.0, visibleWidth: 1728), 920)
        XCTAssertEqual(IndicatorLayout.toastMaxWidth(factor: 2.0, visibleWidth: 1024), 1024 * 0.7, accuracy: 0.001)
    }

    func testToastSitsAtTheTopWithoutIndicator() {
        let screen = CGRect(x: 0, y: 0, width: 1440, height: 875)
        let origin = IndicatorLayout.toastOrigin(
            toastSize: CGSize(width: 460, height: 60), visibleFrame: screen, indicatorFrame: nil)
        XCTAssertEqual(origin, CGPoint(x: 490, y: 875 - 60 - 16))
    }

    /// The old fixed 120 pt offset overlapped the 180 pt live bubble by about
    /// 60 pt. Now the gap follows the real indicator frame.
    func testToastNeverOverlapsTheIndicatorInAnyStep() {
        let screens = [
            CGRect(x: 0, y: 0, width: 1440, height: 875),
            CGRect(x: 0, y: 25, width: 1280, height: 775),
            CGRect(x: 1728, y: -200, width: 2560, height: 1415),
        ]
        let toastHeights: [CGFloat] = [48, 96, 220]
        for screen in screens {
            for size in RecordingIndicatorSize.allCases {
                for live in [true, false] {
                    let indicatorSize = IndicatorLayout.windowSize(factor: size.factor, live: live)
                    let indicator = CGRect(
                        origin: IndicatorLayout.indicatorOrigin(
                            size: indicatorSize, visibleFrame: screen, atBottom: !live),
                        size: indicatorSize
                    )
                    for height in toastHeights {
                        let toastSize = CGSize(
                            width: IndicatorLayout.toastMaxWidth(factor: size.factor, visibleWidth: screen.width),
                            height: height * size.factor
                        )
                        let toast = CGRect(
                            origin: IndicatorLayout.toastOrigin(
                                toastSize: toastSize, visibleFrame: screen, indicatorFrame: indicator),
                            size: toastSize
                        )
                        XCTAssertFalse(
                            toast.intersects(indicator),
                            "overlap: screen \(screen), \(size), live \(live), toast height \(height)"
                        )
                        if live {
                            // Directly below the bubble: bubble height + 16 pt + gap.
                            XCTAssertEqual(toast.maxY, indicator.minY - IndicatorLayout.toastGap, accuracy: 0.001)
                        } else {
                            // The compact indicator is at the bottom: the toast
                            // keeps its place at the top.
                            XCTAssertEqual(toast.maxY, screen.maxY - IndicatorLayout.screenMargin, accuracy: 0.001)
                        }
                    }
                }
            }
        }
    }

    func testToastMovesAboveACompactIndicatorOnAVeryShortScreen() {
        let screen = CGRect(x: 0, y: 0, width: 800, height: 200)
        let indicatorSize = IndicatorLayout.windowSize(factor: 2.0, live: false)
        let indicator = CGRect(
            origin: IndicatorLayout.indicatorOrigin(size: indicatorSize, visibleFrame: screen, atBottom: true),
            size: indicatorSize
        )
        let toastSize = CGSize(width: 560, height: 40)
        let toast = CGRect(
            origin: IndicatorLayout.toastOrigin(toastSize: toastSize, visibleFrame: screen, indicatorFrame: indicator),
            size: toastSize
        )
        XCTAssertFalse(toast.intersects(indicator))
        XCTAssertEqual(toast.minY, indicator.maxY + IndicatorLayout.toastGap, accuracy: 0.001)
    }

    @MainActor
    func testPulseIsAtMostOneHertz() {
        // Down and up again: one full cycle per 2 × half period.
        XCTAssertGreaterThanOrEqual(2 * PulsingDot.halfPeriod, 1.0)
        XCTAssertEqual(PulsingDot.minimumOpacity, 0.35)
    }
}
