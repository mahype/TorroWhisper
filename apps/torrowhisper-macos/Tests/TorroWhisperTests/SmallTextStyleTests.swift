import SwiftUI
import XCTest

@testable import TorroWhisper

/// Calculated text contrast (WCAG 2.1 formula, alpha composited in sRGB) for
/// #118 and docs/DESIGN.md §2. These are calculations against modeled
/// backgrounds, not Accessibility Inspector measurements.
///
/// Backgrounds: windows/sheets light #FFFFFF, #F6F6F6, #ECECEC and dark
/// #1E1E1E, #282828, #323232, #3C3C3C (macOS window and grouped-form grays).
/// Translucent material is modeled as its tint (light #F6F6F6, dark #1E1E1E)
/// covering 70 % of a uniform desktop behind it (white, mid gray, black). A
/// uniform desktop is the worst case for a blurred one; 70 % is deliberately
/// below the ~80 % that matches the designer's mockup values.
final class SmallTextStyleTests: XCTestCase {
    private struct RGB {
        var r: Double, g: Double, b: Double
        init(gray: Double) {
            self.init(gray / 255, gray / 255, gray / 255)
        }

        init(_ c: Color.Resolved) {
            self.init(Double(c.red), Double(c.green), Double(c.blue))
        }

        init(_ r: Double, _ g: Double, _ b: Double) {
            self.r = r
            self.g = g
            self.b = b
        }

        /// `self` at `alpha` over `background`.
        func over(_ background: RGB, alpha: Double) -> RGB {
            RGB(
                alpha * r + (1 - alpha) * background.r,
                alpha * g + (1 - alpha) * background.g,
                alpha * b + (1 - alpha) * background.b
            )
        }

        var luminance: Double {
            func lin(_ c: Double) -> Double { c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4) }
            return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
        }
    }

    private static let white = RGB(gray: 255)
    private static let black = RGB(gray: 0)
    private static let lightWindows = [255.0, 246, 236].map { RGB(gray: $0) }
    private static let darkWindows = [30.0, 40, 50, 60].map { RGB(gray: $0) }
    private static let desktops = [white, RGB(gray: 128), black]
    private static let materialCoverage = 0.7

    private func contrast(_ a: RGB, _ b: RGB) -> Double {
        let (hi, lo) = (max(a.luminance, b.luminance), min(a.luminance, b.luminance))
        return (hi + 0.05) / (lo + 0.05)
    }

    private func environment(_ scheme: ColorScheme) -> EnvironmentValues {
        var env = EnvironmentValues()
        env.colorScheme = scheme
        return env
    }

    /// Text color of `style` resolved like SwiftUI does, composited onto `background`.
    private func contrast(of style: SmallTextStyle, _ scheme: ColorScheme, on background: RGB) -> Double {
        let env = environment(scheme)
        let resolved = style.resolve(in: env).resolve(in: env)
        let text = RGB(resolved).over(background, alpha: Double(resolved.opacity))
        return contrast(text, background)
    }

    private func material(_ scheme: ColorScheme, over desktop: RGB) -> RGB {
        RGB(gray: scheme == .dark ? 30 : 246).over(desktop, alpha: Self.materialCoverage)
    }

    func testOpacityFactors() {
        XCTAssertEqual(SmallTextStyle.opacity(surface: .opaque, colorScheme: .light, increasedContrast: false), 0.7)
        XCTAssertEqual(SmallTextStyle.opacity(surface: .opaque, colorScheme: .dark, increasedContrast: false), 0.7)
        XCTAssertEqual(SmallTextStyle.opacity(surface: .material, colorScheme: .light, increasedContrast: false), 0.85)
        XCTAssertEqual(SmallTextStyle.opacity(surface: .material, colorScheme: .dark, increasedContrast: false), 0.95)
        XCTAssertEqual(SmallTextStyle.opacity(surface: .material, colorScheme: .dark, increasedContrast: true), 1.0)
    }

    /// The reason for raising light from 0.6: `Color.primary` is not solid on macOS.
    func testPrimaryIsNotSolidOnMacOS() {
        let primary = Color.primary.resolve(in: environment(.light))
        XCTAssertLessThan(primary.opacity, 0.9)
        let literal = RGB(primary).over(Self.white, alpha: Double(primary.opacity) * 0.6)
        XCTAssertLessThan(contrast(literal, Self.white), 4.5)
    }

    func testSmallTextOnWindowsReachesAA() {
        for background in Self.lightWindows {
            XCTAssertGreaterThanOrEqual(contrast(of: .smallText, .light, on: background), 4.5)
        }
        for background in Self.darkWindows {
            XCTAssertGreaterThanOrEqual(contrast(of: .smallText, .dark, on: background), 4.5)
        }
    }

    func testSmallTextOnMaterialReachesAAWithAnyDesktop() {
        for scheme in [ColorScheme.light, .dark] {
            for desktop in Self.desktops {
                let background = material(scheme, over: desktop)
                XCTAssertGreaterThanOrEqual(
                    contrast(of: .smallTextOnMaterial, scheme, on: background), 4.5,
                    "\(scheme) material over desktop \(desktop.r)"
                )
            }
        }
    }

    func testChipTextReachesAA() {
        let tints: [(ColorScheme, [RGB])] = [
            (.light, Self.lightWindows), (.dark, Self.darkWindows),
        ]
        for (scheme, backgrounds) in tints {
            let env = environment(scheme)
            let primary = Color.primary.resolve(in: env)
            for color in [Color.green, .orange, .red, .secondary] {
                let tint = color.resolve(in: env)
                for background in backgrounds {
                    let fill = RGB(tint).over(background, alpha: 0.16 * Double(tint.opacity))
                    let text = RGB(primary).over(fill, alpha: Double(primary.opacity))
                    XCTAssertGreaterThanOrEqual(contrast(text, fill), 4.5)
                }
            }
        }
    }

    func testListeningPlaceholderOnLiveBoxReachesAA() {
        XCTAssertEqual(RecordingIndicatorView.listeningPlaceholderOpacity, 0.7)
        for scheme in [ColorScheme.light, .dark] {
            for desktop in Self.desktops {
                let box = Self.black.over(material(scheme, over: desktop), alpha: 0.85)
                let text = Self.white.over(box, alpha: RecordingIndicatorView.listeningPlaceholderOpacity)
                XCTAssertGreaterThanOrEqual(contrast(text, box), 4.5)
            }
        }
    }
}
