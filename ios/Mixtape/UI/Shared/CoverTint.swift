import SwiftUI
import UIKit
import CoreImage

// A cover's colours, for the screens that take them on (Mixtape's adaptive cover tint on the PC): Now Playing's
// blurred backdrop, an album's and an artist's glow and accent.

/// Blurred, saturated copies of covers: made once per song from a small decode, off the main thread, so a screen
/// draws a plain picture rather than blurring live every frame.
enum CoverBlur {
    static let cache = NSCache<NSString, UIImage>()
    static let context = CIContext(options: nil)

    static func image(for trackID: String) async -> UIImage? {
        let key = trackID as NSString
        if let hit = cache.object(forKey: key) { return hit }
        guard let source = await ArtworkStore.shared.image(trackID, pixels: 200) else { return nil }
        let made: UIImage? = await Task.detached(priority: .userInitiated) { () -> UIImage? in
            CoverBlur.blurred(source)
        }.value
        if let made { cache.setObject(made, forKey: key) }
        return made
    }

    static func blurred(_ image: UIImage) -> UIImage? {
        let input: CIImage
        if let cg = image.cgImage {
            input = CIImage(cgImage: cg)
        } else if let ci = CIImage(image: image) {
            input = ci
        } else {
            return nil
        }
        let extent = input.extent
        guard extent.width > 0, extent.height > 0 else { return nil }
        let sigma = Double(max(extent.width, extent.height)) * 0.075
        let soft = input.clampedToExtent().applyingGaussianBlur(sigma: sigma)
        let rich = soft.applyingFilter("CIColorControls", parameters: [
            kCIInputSaturationKey: 1.7,
            kCIInputContrastKey: 1.05,
            kCIInputBrightnessKey: -0.02,
        ])
        guard let out = context.createCGImage(rich, from: extent) else { return nil }
        return UIImage(cgImage: out)
    }
}

/// A cover's accent: its most vivid colour, brought up to a brightness that reads on the dark ground and carries
/// dark text (the prominent Play button). A grey cover keeps Mixtape's teal; a song with no cover takes the
/// generated cover's hue.
enum CoverAccent {
    private static var cache: [String: Color] = [:]

    @MainActor
    static func color(trackID: String?, seed: String) async -> Color {
        guard let id = trackID else { return fromHue(Fmt.hue(seed)) }
        if let hit = cache[id] { return hit }
        guard let image = await ArtworkStore.shared.image(id, pixels: 64) else { return fromHue(Fmt.hue(seed)) }
        let hsb = await Task.detached(priority: .userInitiated) { CoverAccent.vivid(image) }.value
        let made: Color
        if let hsb {
            made = Color(hue: hsb.h, saturation: min(max(hsb.s, 0.42), 0.78), brightness: max(hsb.b, 0.86))
        } else {
            made = Theme.accent
        }
        cache[id] = made
        return made
    }

    /// The generated cover's colour, as an accent.
    static func fromHue(_ h: Double) -> Color {
        Color(hue: h, saturation: 0.55, brightness: 0.92)
    }

    /// The most vivid of the cover's pixels at 16 x 16 (saturation times brightness, dark pixels left out), or nil
    /// when the cover has no colour to speak of.
    static func vivid(_ image: UIImage) -> (h: Double, s: Double, b: Double)? {
        guard let cg = image.cgImage else { return nil }
        let side = 16
        var pixels = [UInt8](repeating: 0, count: side * side * 4)
        let drawn: Bool = pixels.withUnsafeMutableBytes { buf -> Bool in
            guard let ctx = CGContext(data: buf.baseAddress, width: side, height: side, bitsPerComponent: 8,
                                      bytesPerRow: side * 4, space: CGColorSpaceCreateDeviceRGB(),
                                      bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
            ctx.interpolationQuality = .medium
            ctx.draw(cg, in: CGRect(x: 0, y: 0, width: side, height: side))
            return true
        }
        guard drawn else { return nil }
        var best: (h: Double, s: Double, b: Double)?
        var bestScore = 0.0
        for i in stride(from: 0, to: pixels.count, by: 4) {
            let color = UIColor(red: CGFloat(pixels[i]) / 255, green: CGFloat(pixels[i + 1]) / 255,
                                blue: CGFloat(pixels[i + 2]) / 255, alpha: 1)
            var h: CGFloat = 0, s: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
            guard color.getHue(&h, saturation: &s, brightness: &b, alpha: &a), b > 0.25 else { continue }
            let score = Double(s * b)
            if score > bestScore { bestScore = score; best = (Double(h), Double(s), Double(b)) }
        }
        return bestScore < 0.12 ? nil : best
    }
}

/// An album's or an artist's ground: Mixtape's dark ground with the cover's blurred colours glowing from the top
/// (the generated cover's hue when there is no cover), fading out by the middle of the screen.
struct CoverGlowBackdrop: View {
    let trackID: String?
    let seed: String

    @State private var image: UIImage?

    var body: some View {
        GeometryReader { geo in
            ZStack(alignment: .top) {
                Theme.bg
                glow
                    .frame(width: geo.size.width, height: geo.size.height * 0.62)
                    .clipped()
                    .mask(LinearGradient(colors: [Color.black, Color.black.opacity(0.75), Color.clear],
                                         startPoint: .top, endPoint: .bottom))
                LinearGradient(colors: [Color.black.opacity(0.18), Color.clear],
                               startPoint: .top, endPoint: .center)
            }
        }
        .ignoresSafeArea()
        .task(id: trackID) {
            guard let id = trackID else { image = nil; return }
            let made = await CoverBlur.image(for: id)
            if Task.isCancelled { return }
            withAnimation(.easeInOut(duration: 0.4)) { image = made }
        }
    }

    @ViewBuilder private var glow: some View {
        if let image {
            Image(uiImage: image)
                .resizable()
                .scaledToFill()
                .opacity(0.85)
        } else {
            let h = Fmt.hue(seed)
            LinearGradient(colors: [Color(hue: h, saturation: 0.62, brightness: 0.50),
                                    Color(hue: (h + 0.09).truncatingRemainder(dividingBy: 1), saturation: 0.70,
                                          brightness: 0.24)],
                           startPoint: .topLeading, endPoint: .bottomTrailing)
        }
    }
}
