import CoreGraphics

/// Geometry of the recording indicator and the toasts (#117, part of #10).
/// Pure functions without AppKit, so size steps and the "toast never
/// overlaps the indicator" rule (docs/DESIGN.md §4) are unit-testable.
enum IndicatorLayout {
    // MARK: Fonts

    /// Smallest font at size step Normal (docs/DESIGN.md §2).
    static let minimumFontSize: CGFloat = 11

    /// Point size for a base size at the given factor. Never below
    /// `minimumFontSize` at 1.0x; every size grows with the factor.
    static func fontSize(_ base: CGFloat, factor: CGFloat) -> CGFloat {
        max(base, minimumFontSize) * factor
    }

    // MARK: Live-text bubble

    /// Bubble hosting the live transcript (#41) at 1.0x, sized for
    /// comfortable reading (~5 lines at 13 pt).
    static let liveBaseSize = CGSize(width: 420, height: 180)

    // MARK: Compact indicator

    /// Compact indicator metrics at 1.0x: a red Torro signet circle next to a
    /// slim black bar, on a transparent panel at the bottom of the screen.
    /// Circle and bar share one height; the panel adds a small inset so the
    /// drop shadows are not clipped.
    static let minimalHeight: CGFloat = 36
    static let minimalBarWidth: CGFloat = 170
    static let minimalGap: CGFloat = 8
    static let minimalInset: CGFloat = 4
    /// Panel height at 1.0x. Taller than the bar (36 + 2 × 4) so a message
    /// can wrap to three lines: the bar grows upward, its bottom stays put.
    static let minimalPanelHeight: CGFloat = 68

    static var minimalBaseSize: CGSize {
        CGSize(
            width: minimalHeight + minimalGap + minimalBarWidth + 2 * minimalInset,
            height: minimalPanelHeight
        )
    }

    /// Single source of truth for the indicator panel size. AppDelegate
    /// derives the window frame only from this, never from content or phase,
    /// so the panel changes size only when the user changes a setting.
    static func windowSize(factor: CGFloat, live: Bool) -> CGSize {
        let base = live ? liveBaseSize : minimalBaseSize
        return CGSize(width: base.width * factor, height: base.height * factor)
    }

    // MARK: Placement

    /// Distance of indicator and toasts from the edge of the visible screen.
    static let screenMargin: CGFloat = 16
    /// Gap between the recording indicator and a toast.
    static let toastGap: CGFloat = 12
    /// Base width of a toast at 1.0x (docs/DESIGN.md §4).
    static let toastBaseWidth: CGFloat = 460
    /// A toast is never wider than this share of the visible screen width.
    static let toastMaxWidthFraction: CGFloat = 0.7

    /// Width a toast may use: grows with the size step, capped at 70 % of the
    /// visible screen width (text wraps beyond that).
    static func toastMaxWidth(factor: CGFloat, visibleWidth: CGFloat) -> CGFloat {
        min(toastBaseWidth * factor, visibleWidth * toastMaxWidthFraction)
    }

    /// The compact indicator sits at the bottom of the screen, the live-text
    /// bubble at the top.
    static func indicatorOrigin(size: CGSize, visibleFrame: CGRect, atBottom: Bool) -> CGPoint {
        CGPoint(
            x: visibleFrame.midX - size.width / 2,
            y: atBottom
                ? visibleFrame.minY + screenMargin
                : visibleFrame.maxY - size.height - screenMargin
        )
    }

    /// Toasts sit at the top of the screen. If that would touch the recording
    /// indicator (the live-text bubble at the top, or the compact indicator
    /// on a very short screen), the toast moves next to it instead, `toastGap`
    /// away: below an indicator in the upper half, above one in the lower
    /// half. The distance follows the indicator's real frame, never a fixed
    /// offset, so the two never overlap in any size step.
    static func toastOrigin(toastSize: CGSize, visibleFrame: CGRect, indicatorFrame: CGRect?) -> CGPoint {
        let x = visibleFrame.midX - toastSize.width / 2
        let top = visibleFrame.maxY - toastSize.height - screenMargin
        guard let indicator = indicatorFrame else { return CGPoint(x: x, y: top) }
        let toast = CGRect(origin: CGPoint(x: x, y: top), size: toastSize)
        guard toast.intersects(indicator.insetBy(dx: -toastGap, dy: -toastGap)) else {
            return CGPoint(x: x, y: top)
        }
        if indicator.midY >= visibleFrame.midY {
            return CGPoint(x: x, y: indicator.minY - toastGap - toastSize.height)
        }
        return CGPoint(x: x, y: indicator.maxY + toastGap)
    }
}
