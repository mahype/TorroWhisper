import SwiftUI

struct MicSwitchToastView: View {
    let message: String
    /// Size step factor (#117): font, spacing and width grow with the
    /// recording indicator's size step. AppDelegate caps the width at 70 % of
    /// the screen; the text then wraps and is never cut off.
    var scale: CGFloat = 1

    var body: some View {
        HStack(spacing: 12 * scale) {
            Image(systemName: "mic.and.signal.meter")
                .font(.system(size: 18 * scale, weight: .semibold))
                .foregroundStyle(.white)
                // Decorative: the message says everything (#115).
                .accessibilityHidden(true)

            Text(message)
                .font(.system(size: 13 * scale, weight: .medium))
                .foregroundStyle(.white)
                .multilineTextAlignment(.leading)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.horizontal, 16 * scale)
        .padding(.vertical, 12 * scale)
        .background(
            RoundedRectangle(cornerRadius: 14 * scale, style: .continuous)
                .fill(Color.black.opacity(0.78))
        )
        .overlay(
            RoundedRectangle(cornerRadius: 14 * scale, style: .continuous)
                .strokeBorder(Color.white.opacity(0.08), lineWidth: 0.5)
        )
        .shadow(color: .black.opacity(0.35), radius: 16, x: 0, y: 6)
    }
}
