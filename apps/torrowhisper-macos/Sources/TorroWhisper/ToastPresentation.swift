import AppKit
import SwiftUI

/// AppKit side of the microphone toasts: panel, size, placement and fading
/// (#117, docs/DESIGN.md §3–4). Toasts grow with the indicator's size step,
/// are at most 70 % of the screen width wide, never overlap the recording
/// indicator and appear without fading while "Reduce Motion" is on.
@MainActor
enum ToastPresentation {
    /// Non-activating panel that never takes focus. `clickable` toasts take
    /// mouse clicks (action buttons); the others let them through.
    static func makePanel(clickable: Bool) -> NSPanel {
        let panel = NSPanel(
            contentRect: NSRect(origin: .zero, size: NSSize(width: IndicatorLayout.toastBaseWidth, height: 60)),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        panel.isFloatingPanel = true
        panel.becomesKeyOnlyIfNeeded = true
        panel.level = .statusBar
        panel.backgroundColor = .clear
        panel.isOpaque = false
        panel.hasShadow = false
        panel.ignoresMouseEvents = !clickable
        panel.hidesOnDeactivate = false
        panel.collectionBehavior = [.canJoinAllSpaces, .stationary, .fullScreenAuxiliary]
        panel.isReleasedWhenClosed = false
        return panel
    }

    /// Puts `view` into the panel, reusing its hosting controller, and sizes
    /// the panel to the content: at most `toastBaseWidth × factor`, capped at
    /// 70 % of the screen width; the text wraps. `fillWidth` keeps the full
    /// width (toasts with buttons), otherwise the panel hugs the content.
    static func show<Content: View>(
        _ view: Content, in window: NSWindow, factor: CGFloat, screen: NSScreen?, fillWidth: Bool
    ) {
        let hosting: NSHostingController<Content>
        if let existing = window.contentViewController as? NSHostingController<Content> {
            existing.rootView = view
            hosting = existing
        } else {
            hosting = NSHostingController(rootView: view)
            window.contentViewController = hosting
        }
        let visible = screen?.visibleFrame.size ?? NSSize(width: 1440, height: 900)
        let maxWidth = IndicatorLayout.toastMaxWidth(factor: factor, visibleWidth: visible.width)
        let maxHeight = max(100, visible.height - 2 * IndicatorLayout.screenMargin)
        let fitting = hosting.sizeThatFits(in: NSSize(width: maxWidth, height: maxHeight))
        window.setContentSize(
            NSSize(width: fillWidth ? maxWidth : ceil(min(fitting.width, maxWidth)), height: ceil(fitting.height))
        )
    }

    /// Screen for the toasts: the recording indicator's while it is visible
    /// (so the overlap check compares frames on the same screen), otherwise
    /// the main screen.
    static func screen(indicator: NSWindow?) -> NSScreen? {
        if let indicator, indicator.isVisible, let screen = indicator.screen {
            return screen
        }
        return NSScreen.main ?? NSScreen.screens.first
    }

    /// Places a toast at the top of the screen, clear of the recording
    /// indicator: the distance follows the indicator's real frame (size
    /// step, compact or live-text bubble), never a fixed offset.
    static func place(_ window: NSWindow, indicator: NSWindow?) {
        guard let visibleFrame = screen(indicator: indicator)?.visibleFrame else { return }
        let indicatorFrame = (indicator?.isVisible == true) ? indicator?.frame : nil
        window.setFrameOrigin(
            IndicatorLayout.toastOrigin(
                toastSize: window.frame.size,
                visibleFrame: visibleFrame,
                indicatorFrame: indicatorFrame
            )
        )
    }

    /// Fades a toast in or out; with "Reduce Motion" it appears and
    /// disappears at once (duration 0). Fading to 0 orders it out.
    static func fade(_ window: NSWindow, to alpha: CGFloat, duration: TimeInterval) {
        let hide: () -> Void = {
            Task { @MainActor in
                // A new toast may have faded the same window in meanwhile.
                if window.alphaValue == 0 { window.orderOut(nil) }
            }
        }
        if NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
            window.alphaValue = alpha
            if alpha == 0 { hide() }
            return
        }
        NSAnimationContext.runAnimationGroup { context in
            context.duration = duration
            window.animator().alphaValue = alpha
        } completionHandler: {
            if alpha == 0 { hide() }
        }
    }
}
