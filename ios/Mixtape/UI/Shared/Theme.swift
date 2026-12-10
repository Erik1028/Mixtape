import SwiftUI

/// The modern look's colours: Mixtape's dark Graphite ground and its teal accent (the PC app's defaults).
enum Theme {
    static let bg = Color(red: 0.067, green: 0.071, blue: 0.082)          // a touch under Graphite's #1D1E22
    static let surface = Color.white.opacity(0.06)
    static let surface2 = Color.white.opacity(0.10)
    static let line = Color.white.opacity(0.10)
    static let text = Color(red: 0.95, green: 0.95, blue: 0.953)          // #F2F2F3
    static let dim = Color.white.opacity(0.62)
    static let faint = Color.white.opacity(0.40)
    static let accent = Color(red: 0.0, green: 0.784, blue: 0.667)         // #00C8AA, "Teal"
    static let accentDeep = Color(red: 0.031, green: 0.369, blue: 0.478)   // #085E7A, the icon tile's dark end
    static let onAccent = Color(red: 0.047, green: 0.063, blue: 0.071)
    static let star = Color(red: 1.0, green: 0.82, blue: 0.40)
    static let danger = Color(red: 1.0, green: 0.47, blue: 0.43)

    static let spring = Animation.spring(response: 0.38, dampingFraction: 0.86)
    static let snappy = Animation.spring(response: 0.28, dampingFraction: 0.9)
}

/// The retro look: Mixtape's Windows 95 skin, as a 1990s desktop music player would have worn it.
/// Grey 3D face, white and black bevels, navy selection, a black LCD with green segments. No motion.
enum Retro {
    static let face = Color(red: 192 / 255, green: 192 / 255, blue: 192 / 255)      // COLOR_3DFACE
    static let faceLight = Color(red: 223 / 255, green: 223 / 255, blue: 223 / 255) // COLOR_3DLIGHT
    static let hi = Color.white                                                    // COLOR_3DHIGHLIGHT
    static let shadow = Color(red: 128 / 255, green: 128 / 255, blue: 128 / 255)    // COLOR_3DSHADOW
    static let dark = Color.black                                                  // COLOR_3DDKSHADOW
    static let navy = Color(red: 0, green: 0, blue: 128 / 255)                      // selection + caption
    static let desk = Color(red: 0, green: 128 / 255, blue: 128 / 255)              // the teal desktop
    static let list = Color.white
    static let text = Color.black
    static let disabled = Color(red: 128 / 255, green: 128 / 255, blue: 128 / 255)
    static let info = Color(red: 1, green: 1, blue: 225 / 255)                      // tooltip yellow
    static let lcd = Color(red: 0.0, green: 0.03, blue: 0.0)
    static let lcdText = Color(red: 0.10, green: 1.0, blue: 0.30)
    static let lcdDim = Color(red: 0.0, green: 0.30, blue: 0.08)
    static let lcdAmber = Color(red: 1.0, green: 0.75, blue: 0.10)

    /// The UI font (MS Sans Serif's job): the system font, small and plain.
    static func font(_ size: CGFloat = 13, bold: Bool = false) -> Font {
        .system(size: size, weight: bold ? .bold : .regular)
    }

    /// The LCD's digits and scroller.
    static func lcdFont(_ size: CGFloat) -> Font {
        .system(size: size, weight: .semibold, design: .monospaced)
    }

    /// Spectrum bar colour by height (0 bottom ... 1 top): green, yellow, red.
    static func barColor(_ level: Double) -> Color {
        if level > 0.85 { return Color(red: 1.0, green: 0.18, blue: 0.10) }
        if level > 0.62 { return Color(red: 1.0, green: 0.86, blue: 0.10) }
        return Color(red: 0.12, green: 0.92, blue: 0.22)
    }
}
