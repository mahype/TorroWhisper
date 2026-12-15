import SwiftUI

/// Toast for a microphone that delivers no audio (#76): muted at the CoreAudio
/// level, blocked by the microphone permission, or silent for another reason.
/// macOS hides most of this (System Settings only shows the input volume), so
/// the toast names the one cause it found and offers buttons that fix it or
/// open the exact place to look. Styled like `MicSwitchToastView`, but
/// clickable.
struct MicProblemToastView: View {
    struct Action {
        let label: String
        let isPrimary: Bool
        let perform: () -> Void
    }

    let symbol: String
    let title: String
    let detail: String
    let actions: [Action]
    /// Size step factor (#117): fonts, spacing, buttons and width grow with
    /// the recording indicator's size step. Texts wrap and are never cut off.
    var scale: CGFloat = 1

    var body: some View {
        HStack(alignment: .top, spacing: 12 * scale) {
            Image(systemName: symbol)
                .font(.system(size: 18 * scale, weight: .semibold))
                .foregroundStyle(.white)
                .padding(.top, 1 * scale)
                // Decorative: the title names the problem (#115).
                .accessibilityHidden(true)

            VStack(alignment: .leading, spacing: 8 * scale) {
                VStack(alignment: .leading, spacing: 2 * scale) {
                    Text(title)
                        .font(.system(size: 13 * scale, weight: .semibold))
                        .foregroundStyle(.white)
                    if !detail.isEmpty {
                        Text(detail)
                            .font(.system(size: 11 * scale))
                            .foregroundStyle(.white.opacity(0.75))
                    }
                }
                .multilineTextAlignment(.leading)
                .fixedSize(horizontal: false, vertical: true)

                if !actions.isEmpty {
                    HStack(spacing: 8 * scale) {
                        ForEach(Array(actions.enumerated()), id: \.offset) { _, action in
                            Button(action: action.perform) {
                                Text(action.label)
                                    .font(.system(size: 12 * scale, weight: .semibold))
                                    .foregroundStyle(action.isPrimary ? Color.black : Color.white)
                                    .padding(.horizontal, 10 * scale)
                                    .padding(.vertical, 5 * scale)
                                    .background(
                                        Capsule().fill(action.isPrimary ? Color.white : Color.white.opacity(0.16))
                                    )
                            }
                            .buttonStyle(.plain)
                            .fixedSize()
                        }
                    }
                }
            }

            Spacer(minLength: 0)
        }
        .padding(.horizontal, 16 * scale)
        .padding(.vertical, 12 * scale)
        .frame(maxWidth: .infinity, alignment: .leading)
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
