import SwiftUI

/// Text color for small help, hint and status texts (under 18 pt), replacing
/// `.secondary` and `.tertiary` (docs/DESIGN.md §2, #118).
///
/// Why not the literal `Color.primary.opacity(0.6)` / `0.7` from the design
/// guide: on macOS `Color.primary` is `labelColor`, i.e. black (light) or
/// white (dark) at 0.847 opacity, not solid. `Color.primary.opacity(0.6)`
/// therefore ends up at an effective 0.51 — practically `.secondary` (0.498)
/// and only about 4.0 : 1 on a white window (WCAG 1.4.3 asks for 4.5 : 1).
/// The factors below are the guide's values raised until the calculated
/// contrast reaches at least 4.5 : 1 on the real backgrounds; the guide
/// allows raising the opacity, never lowering it. The calculation is in the
/// pull request for #118 and repeated in `SmallTextStyleTests`.
///
/// - `.opaque`: windows, sheets and forms (light `#FFFFFF`–`#ECECEC`, dark
///   `#1E1E1E`–`#3C3C3C`). Light 0.7 (effective black 0.59, 5.3–5.6 : 1),
///   dark 0.7 as in the guide (effective white 0.59, 5.1–6.6 : 1).
/// - `.material`: the live-text bubble, whose translucent material lets the
///   desktop show through. Light 0.85 (effective 0.72), dark 0.95 (effective
///   0.80), so a dark bubble in front of a white window still reaches 4.5 : 1.
///
/// With "Increase contrast" turned on in System Settings it is full
/// `Color.primary`.
struct SmallTextStyle: ShapeStyle {
    enum Surface: Sendable {
        case opaque
        case material
    }

    var surface: Surface = .opaque

    /// The factor applied to `Color.primary`.
    static func opacity(surface: Surface, colorScheme: ColorScheme, increasedContrast: Bool) -> Double {
        if increasedContrast { return 1.0 }
        let isDark = colorScheme == .dark
        switch surface {
        // Light raised from the guide's 0.6, dark as in the guide.
        case .opaque: return 0.7
        case .material: return isDark ? 0.95 : 0.85
        }
    }

    func resolve(in environment: EnvironmentValues) -> Color {
        Color.primary.opacity(
            Self.opacity(
                surface: surface,
                colorScheme: environment.colorScheme,
                increasedContrast: environment.colorSchemeContrast == .increased
            )
        )
    }
}

extension ShapeStyle where Self == SmallTextStyle {
    /// Small text on windows, sheets and forms (replaces `.secondary`).
    static var smallText: SmallTextStyle { SmallTextStyle() }
    /// Small text on translucent material (the live-text bubble).
    static var smallTextOnMaterial: SmallTextStyle { SmallTextStyle(surface: .material) }
}
