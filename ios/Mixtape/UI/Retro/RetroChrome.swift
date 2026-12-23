import SwiftUI
import UIKit

// The retro look's building blocks, in the vocabulary of Mixtape's own Windows 95 skin: two-line bevels, square
// push buttons that sink when pressed, a navy caption, a menu bar, a status bar with a size grip, and small
// pixel pictures. One point is the skin's "pixel": every line is a point wide and sits on whole points, so the
// edges stay sharp. Square corners everywhere, black on grey, and nothing moves.

// MARK: - Edges and tones

/// Which way a 1995 edge faces.
enum RetroEdge {
    /// A button or a window: white and light grey on the top and left, black and grey on the bottom and right.
    case raised
    /// A field, a list box, a pushed-in button: the reverse.
    case sunken
    /// A one-line raised edge.
    case raisedThin
    /// A one-line sunken edge (a status bar cell, a small picture frame).
    case sunkenThin
}

/// The LCD's extra greens (Retro has the lit one, the unlit one and the amber).
enum RetroLCDTone {
    static let paused = Color(red: 0.05, green: 0.64, blue: 0.20)
    static let label = Color(red: 0.06, green: 0.55, blue: 0.18)
    static let frame = Color(red: 0.0, green: 0.36, blue: 0.10)
    static let unlit = Color(red: 0.0, green: 0.20, blue: 0.06)
    static let grid = Color(red: 0.0, green: 0.30, blue: 0.09)
    static let peak = Color(red: 0.86, green: 0.94, blue: 0.86)
}

/// Sizes the retro layout measures once (with UIKit's text measuring, so on the main actor).
@MainActor
enum RetroMetrics {
    /// The height of a property-sheet tab.
    static let tabH: CGFloat = 22
    /// The width of one character of the LCD's big time (monospaced, 30 pt).
    static let lcdTimeChar: CGFloat = monoWidth(30)
    /// The width of one character of the LCD's scroller (monospaced, 13 pt).
    static let lcdTextChar: CGFloat = monoWidth(13)
    /// The lower pane's tabs laid out with roomy, closer and closest spacing (seven tabs on a 375-point phone need
    /// the closer one).
    private static let tabPads: [CGFloat] = [18, 13, 9]
    private static let tabLayouts: [[CGRect]] = tabPads.map { layoutTabs(pad: $0) }

    /// Where each tab of the lower pane sits (unselected), left to right: the roomiest spacing that fits `width`.
    static func tabRects(fitting width: CGFloat) -> [CGRect] {
        for rects in tabLayouts {
            if let last = rects.last, last.maxX <= width - 2 { return rects }
        }
        return tabLayouts[tabLayouts.count - 1]
    }

    static func monoWidth(_ size: CGFloat) -> CGFloat {
        let font = UIFont.monospacedSystemFont(ofSize: size, weight: .semibold)
        let w = ("0000000000" as NSString).size(withAttributes: [.font: font]).width / 10
        return w > 0 ? w : size * 0.6
    }

    static func textWidth(_ text: String, size: CGFloat = 13, bold: Bool = false) -> CGFloat {
        let font = UIFont.systemFont(ofSize: size, weight: bold ? .bold : .regular)
        return ceil((text as NSString).size(withAttributes: [.font: font]).width)
    }

    private static func layoutTabs(pad: CGFloat) -> [CGRect] {
        var x: CGFloat = 2
        var out: [CGRect] = []
        for tab in RetroTab.allCases {
            let w = textWidth(tab.title) + pad
            out.append(CGRect(x: x, y: 2, width: w, height: tabH - 2))
            x += w
        }
        return out
    }
}

// MARK: - Pixel drawing

/// Every retro picture is drawn here, in whole points. Pure functions of their arguments, so a Canvas can call
/// them from wherever it renders.
enum RetroDraw {
    static func rect(_ g: GraphicsContext, _ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ c: Color) {
        guard w > 0, h > 0 else { return }
        g.fill(Path(CGRect(x: x, y: y, width: w, height: h)), with: .color(c))
    }

    /// One ring of a bevel: `tl` along the top and left, `br` along the bottom and right (it owns the corners).
    static func ring(_ g: GraphicsContext, _ r: CGRect, _ tl: Color, _ br: Color) {
        guard r.width >= 2, r.height >= 2 else { return }
        rect(g, r.minX, r.minY, r.width - 1, 1, tl)
        rect(g, r.minX, r.minY + 1, 1, r.height - 2, tl)
        rect(g, r.minX, r.maxY - 1, r.width, 1, br)
        rect(g, r.maxX - 1, r.minY, 1, r.height - 1, br)
    }

    static func bevel(_ g: GraphicsContext, _ r: CGRect, _ edge: RetroEdge) {
        switch edge {
        case .raised:
            ring(g, r, Retro.hi, Retro.dark)
            ring(g, r.insetBy(dx: 1, dy: 1), Retro.faceLight, Retro.shadow)
        case .sunken:
            ring(g, r, Retro.shadow, Retro.hi)
            ring(g, r.insetBy(dx: 1, dy: 1), Retro.dark, Retro.faceLight)
        case .raisedThin:
            ring(g, r, Retro.hi, Retro.shadow)
        case .sunkenThin:
            ring(g, r, Retro.shadow, Retro.hi)
        }
    }

    /// A one-point outline.
    static func outline(_ g: GraphicsContext, _ r: CGRect, _ c: Color) {
        rect(g, r.minX, r.minY, r.width, 1, c)
        rect(g, r.minX, r.maxY - 1, r.width, 1, c)
        rect(g, r.minX, r.minY, 1, r.height, c)
        rect(g, r.maxX - 1, r.minY, 1, r.height, c)
    }

    /// A group box's etched frame: a grey line with a white one a point inside-right of it.
    static func etched(_ g: GraphicsContext, _ size: CGSize) {
        let w = floor(size.width), h = floor(size.height)
        guard w > 4, h > 4 else { return }
        outline(g, CGRect(x: 1, y: 1, width: w - 1, height: h - 1), Retro.hi)
        outline(g, CGRect(x: 0, y: 0, width: w - 1, height: h - 1), Retro.shadow)
    }

    /// The white-and-grey checkerboard of a button that stays pushed in.
    static func dither(_ g: GraphicsContext, _ size: CGSize) {
        guard size.width.isFinite, size.height.isFinite else { return }
        rect(g, 0, 0, size.width, size.height, Retro.face)
        let cols = Int(ceil(size.width)), rows = Int(ceil(size.height))
        guard cols > 0, rows > 0 else { return }
        var p = Path()
        for y in 0..<rows {
            var x = y % 2
            while x < cols {
                p.addRect(CGRect(x: x, y: y, width: 1, height: 1))
                x += 2
            }
        }
        g.fill(p, with: .color(Retro.hi))
    }

    // MARK: Glyphs

    /// A black pixel glyph (transport keys, the LCD's status mark, small arrows), centred in `r`.
    static func glyph(_ kind: RetroGlyphKind, in r: CGRect) -> Path {
        var cells: [CGRect] = []
        func px(_ x: Int, _ y: Int, _ w: Int, _ h: Int) {
            cells.append(CGRect(x: x, y: y, width: w, height: h))
        }
        var size = CGSize(width: 0, height: 0)
        switch kind {
        case .play:
            size = CGSize(width: 7, height: 13)
            for i in 0..<7 { px(i, i, 1, 13 - 2 * i) }
        case .pause:
            size = CGSize(width: 11, height: 12)
            px(0, 0, 4, 12)
            px(7, 0, 4, 12)
        case .stop:
            size = CGSize(width: 11, height: 11)
            px(0, 0, 11, 11)
        case .previous:
            size = CGSize(width: 12, height: 9)
            px(0, 0, 2, 9)
            for c in 0..<5 {
                px(2 + c, 4 - c, 1, 2 * c + 1)
                px(7 + c, 4 - c, 1, 2 * c + 1)
            }
        case .next:
            size = CGSize(width: 12, height: 9)
            for c in 0..<5 {
                px(c, c, 1, 9 - 2 * c)
                px(5 + c, c, 1, 9 - 2 * c)
            }
            px(10, 0, 2, 9)
        case .lcdPlay:
            size = CGSize(width: 6, height: 11)
            for i in 0..<6 { px(i, i, 1, 11 - 2 * i) }
        case .lcdPause:
            size = CGSize(width: 8, height: 10)
            px(0, 0, 3, 10)
            px(5, 0, 3, 10)
        case .lcdStop:
            size = CGSize(width: 9, height: 9)
            px(0, 0, 9, 9)
        case .down:
            size = CGSize(width: 7, height: 4)
            for i in 0..<4 { px(i, i, 7 - 2 * i, 1) }
        case .cross:
            size = CGSize(width: 8, height: 7)
            for i in 0..<7 {
                px(i, i, 2, 1)
                px(6 - i, i, 2, 1)
            }
        }
        let ox = floor(r.midX - size.width / 2)
        let oy = floor(r.midY - size.height / 2)
        var path = Path()
        for c in cells { path.addRect(c.offsetBy(dx: ox, dy: oy)) }
        return path
    }

    /// A caption button: a small raised square with its picture in black.
    static func captionButton(_ g: GraphicsContext, _ size: CGSize, _ kind: RetroCaptionKind) {
        let w = floor(size.width), h = floor(size.height)
        rect(g, 0, 0, w, h, Retro.face)
        bevel(g, CGRect(x: 0, y: 0, width: w, height: h), .raised)
        let cx = floor(w / 2), cy = floor(h / 2)
        switch kind {
        case .minimize:
            rect(g, cx - 4, cy + 2, 6, 2, Retro.text)
        case .maximize:
            rect(g, cx - 5, cy - 5, 9, 2, Retro.text)
            rect(g, cx - 5, cy - 3, 1, 6, Retro.text)
            rect(g, cx + 3, cy - 3, 1, 6, Retro.text)
            rect(g, cx - 5, cy + 3, 9, 1, Retro.text)
        case .close:
            for i in 0..<6 {
                rect(g, cx - 4 + CGFloat(i), cy - 3 + CGFloat(i), 2, 1, Retro.text)
                rect(g, cx + 1 - CGFloat(i), cy - 3 + CGFloat(i), 2, 1, Retro.text)
            }
        }
    }

    /// The app's mark in the caption: a 16 x 12 cassette.
    static func cassette(_ g: GraphicsContext, _ size: CGSize) {
        let ox = floor((size.width - 16) / 2), oy = floor((size.height - 12) / 2)
        func px(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ c: Color) {
            rect(g, ox + x, oy + y, w, h, c)
        }
        px(0, 0, 16, 12, Retro.dark)                                   // the shell's outline
        px(1, 1, 14, 10, Retro.face)                                   // the shell
        px(2, 2, 12, 5, Retro.hi)                                      // the label
        px(2, 2, 12, 1, Color(red: 0.85, green: 0.12, blue: 0.10))     // its stripe
        px(4, 4, 8, 2, Retro.shadow)                                   // the window
        px(4, 4, 2, 2, Retro.dark)                                     // the reels
        px(10, 4, 2, 2, Retro.dark)
        px(3, 8, 10, 3, Retro.shadow)                                  // the head opening
        px(5, 9, 1, 1, Retro.dark)
        px(10, 9, 1, 1, Retro.dark)
    }

    /// The 13 x 13 check box: white, sunken, with the era's three-point-thick tick.
    static func checkBox(_ g: GraphicsContext, on: Bool) {
        rect(g, 0, 0, 13, 13, Retro.list)
        bevel(g, CGRect(x: 0, y: 0, width: 13, height: 13), .sunken)
        guard on else { return }
        let tops: [CGFloat] = [2, 3, 4, 3, 2, 1, 0]
        for (i, t) in tops.enumerated() {
            rect(g, 3 + CGFloat(i), 3 + t, 1, 3, Retro.text)
        }
    }

    /// The status bar's size grip: three diagonal ridges in the corner.
    static func grip(_ g: GraphicsContext, _ size: CGSize) {
        let w = floor(size.width), h = floor(size.height)
        for s in 0..<3 {
            let d = 3 + 4 * s
            for i in 0..<d {
                let x = w - CGFloat(d) + CGFloat(i)
                let y = h - 1 - CGFloat(i)
                rect(g, x - 1, y, 1, 1, Retro.hi)
                rect(g, x, y, 2, 1, Retro.shadow)
            }
        }
    }

    /// A 16 x 16 pixel icon from a character map, at the largest whole multiple that fits, centred.
    static func icon(_ g: GraphicsContext, _ size: CGSize, _ rows: [String]) {
        let u = max(1, floor(min(size.width, size.height) / 16))
        let ox = floor((size.width - 16 * u) / 2), oy = floor((size.height - 16 * u) / 2)
        var paths: [Character: Path] = [:]
        for (y, row) in rows.enumerated() {
            for (x, ch) in row.enumerated() where ch != "." {
                paths[ch, default: Path()].addRect(CGRect(x: ox + CGFloat(x) * u, y: oy + CGFloat(y) * u, width: u, height: u))
            }
        }
        for (ch, p) in paths {
            if let c = RetroIcons.color(ch) { g.fill(p, with: .color(c)) }
        }
    }

    // MARK: Property sheet

    /// The tab row and the page's top edge under it (the page draws its own left, right and bottom edges).
    static func tabStrip(_ g: GraphicsContext, _ size: CGSize, rects: [CGRect], selected: Int, tabH: CGFloat) {
        let w = floor(size.width)
        rect(g, 0, tabH, w - 1, 1, Retro.hi)
        rect(g, 1, tabH + 1, w - 3, 1, Retro.faceLight)
        rect(g, w - 1, tabH, 1, 2, Retro.dark)
        rect(g, w - 2, tabH + 1, 1, 1, Retro.shadow)
        for (i, r) in rects.enumerated() where i != selected {
            tab(g, r)
        }
        if rects.indices.contains(selected) {
            let r = rects[selected]
            tab(g, CGRect(x: r.minX - 2, y: 0, width: r.width + 4, height: tabH + 2))
        }
    }

    /// One tab: white on the left and top (its top corners cut by a point), grey and black on the right, no
    /// bottom edge. The chosen one is drawn taller and wider, over the page's edge, so it joins the page.
    static func tab(_ g: GraphicsContext, _ r: CGRect) {
        rect(g, r.minX + 1, r.minY + 1, r.width - 2, r.height - 1, Retro.face)
        rect(g, r.minX, r.minY + 2, 1, r.height - 2, Retro.hi)
        rect(g, r.minX + 1, r.minY + 1, 1, 1, Retro.hi)
        rect(g, r.minX + 2, r.minY, r.width - 4, 1, Retro.hi)
        rect(g, r.maxX - 1, r.minY + 2, 1, r.height - 2, Retro.dark)
        rect(g, r.maxX - 2, r.minY + 1, 1, 1, Retro.dark)
        rect(g, r.maxX - 2, r.minY + 2, 1, r.height - 2, Retro.shadow)
    }

    /// The property sheet's page: a raised frame with no top (the tab strip draws that, broken by the chosen tab).
    static func pageFrame(_ g: GraphicsContext, _ size: CGSize) {
        let w = floor(size.width), h = floor(size.height)
        guard w > 4, h > 4 else { return }
        rect(g, 0, 0, 1, h - 1, Retro.hi)
        rect(g, 1, 0, 1, h - 2, Retro.faceLight)
        rect(g, 0, h - 1, w, 1, Retro.dark)
        rect(g, w - 1, 0, 1, h, Retro.dark)
        rect(g, 1, h - 2, w - 2, 1, Retro.shadow)
        rect(g, w - 2, 0, 1, h - 1, Retro.shadow)
    }

    // MARK: Trackbars

    /// Where along a horizontal trackbar of `width` a touch at `x` puts the value (the thumb's centre follows it).
    static func fraction(at x: CGFloat, width: CGFloat, thumb: CGFloat) -> Double {
        let travel = max(1, floor(width) - thumb)
        return Double(min(1, max(0, (x - thumb / 2) / travel)))
    }

    /// Where along a vertical trackbar of `height` a touch at `y` puts the value (0 at the bottom, 1 at the top).
    static func vFraction(at y: CGFloat, height: CGFloat, thumbH: CGFloat) -> Double {
        let top = floor(thumbH / 2)
        let bottom = floor(height) - ceil(thumbH / 2)
        guard bottom > top else { return 0.5 }
        return Double(min(1, max(0, (bottom - y) / (bottom - top))))
    }

    /// A horizontal trackbar: a sunken white groove filled navy up to the value, and a raised square thumb.
    static func hTrack(_ g: GraphicsContext, _ size: CGSize, frac: Double, thumb: CGSize, groove: CGFloat, enabled: Bool) {
        let w = floor(size.width), h = floor(size.height)
        guard w > thumb.width + 4, h >= groove else { return }
        let gy = floor((h - groove) / 2)
        rect(g, 0, gy, w, groove, enabled ? Retro.list : Retro.face)
        bevel(g, CGRect(x: 0, y: gy, width: w, height: groove), .sunken)
        let f = CGFloat(min(1, max(0, frac)))
        let tx = floor(f * (w - thumb.width))
        if enabled {
            rect(g, 2, gy + 2, tx + floor(thumb.width / 2) - 2, groove - 4, Retro.navy)
        }
        let ty = floor((h - thumb.height) / 2)
        rect(g, tx, ty, thumb.width, thumb.height, Retro.face)
        bevel(g, CGRect(x: tx, y: ty, width: thumb.width, height: thumb.height), .raised)
    }

    /// A vertical trackbar: tick marks down both sides, a four-point sunken channel, a raised thumb across it.
    static func vTrack(_ g: GraphicsContext, _ size: CGSize, frac: Double, thumb: CGSize) {
        let w = floor(size.width), h = floor(size.height)
        let tw = min(thumb.width, w - 10), th = thumb.height
        guard tw >= 6, h > th + 6 else { return }
        let cx = floor(w / 2)
        let top = floor(th / 2), bottom = h - ceil(th / 2)
        let half = floor(tw / 2)
        for k in 0...4 {
            let y = floor(top + CGFloat(k) / 4 * (bottom - top))
            let len: CGFloat = k == 2 ? 4 : 2
            rect(g, cx - half - 1 - len, y, len, 1, Retro.text)
            rect(g, cx - half + tw + 1, y, len, 1, Retro.text)
        }
        let channel = CGRect(x: cx - 2, y: top - 2, width: 4, height: bottom - top + 4)
        rect(g, channel.minX, channel.minY, channel.width, channel.height, Retro.face)
        bevel(g, channel, .sunken)
        let f = CGFloat(min(1, max(0, frac)))
        let yc = floor(bottom - f * (bottom - top))
        let thumbRect = CGRect(x: cx - half, y: yc - floor(th / 2), width: tw, height: th)
        rect(g, thumbRect.minX, thumbRect.minY, thumbRect.width, thumbRect.height, Retro.face)
        bevel(g, thumbRect, .raised)
        rect(g, thumbRect.minX + 3, yc, thumbRect.width - 6, 1, Retro.shadow)
    }

    // MARK: LCD

    /// `bars` levels from the analyzer's bands (the loudest band each bar covers).
    static func resample(_ src: [Float], into bars: Int) -> [Float] {
        guard bars > 0 else { return [] }
        var out = [Float](repeating: 0, count: bars)
        guard !src.isEmpty else { return out }
        for b in 0..<bars {
            let lo = b * src.count / bars
            let hi = max(lo + 1, (b + 1) * src.count / bars)
            var m: Float = 0
            for i in lo..<min(hi, src.count) where src[i] > m { m = src[i] }
            out[b] = m
        }
        return out
    }

    /// The analyzer: bars of two-point segments with a point between, green, yellow and red by height, the unlit
    /// segments faintly visible, and a pale peak segment above each bar.
    static func spectrum(_ g: GraphicsContext, _ size: CGSize, levels: [Float], peaks: [Float]) {
        let n = levels.count
        let h = floor(size.height)
        guard n > 0, size.width >= CGFloat(n * 3), h >= 5 else { return }
        let rows = max(2, Int((h + 1) / 3))
        let barW = max(1, floor((size.width + 2) / CGFloat(n)) - 2)
        let used = CGFloat(n) * (barW + 2) - 2
        let x0 = floor((size.width - used) / 2)
        var unlit = Path(), green = Path(), yellow = Path(), red = Path(), cap = Path()
        for b in 0..<n {
            let x = x0 + CGFloat(b) * (barW + 2)
            let lit = Int((Double(levels[b]) * Double(rows)).rounded())
            let top = b < peaks.count ? Int((Double(peaks[b]) * Double(rows)).rounded()) - 1 : -1
            for r in 0..<rows {
                let cell = CGRect(x: x, y: h - CGFloat(r * 3) - 2, width: barW, height: 2)
                if r < lit {
                    let f = Double(r + 1) / Double(rows)
                    if f > 0.85 {
                        red.addRect(cell)
                    } else if f > 0.62 {
                        yellow.addRect(cell)
                    } else {
                        green.addRect(cell)
                    }
                } else if r == top {
                    cap.addRect(cell)
                } else {
                    unlit.addRect(cell)
                }
            }
        }
        g.fill(unlit, with: .color(RetroLCDTone.unlit))
        g.fill(green, with: .color(Retro.barColor(0.3)))
        g.fill(yellow, with: .color(Retro.barColor(0.7)))
        g.fill(red, with: .color(Retro.barColor(0.95)))
        g.fill(cap, with: .color(RetroLCDTone.peak))
    }

    /// The scroller's visible window: `fits` characters of the looped text, `step` characters along.
    static func marquee(_ text: String, fits: Int, step: Int) -> String {
        let chars = Array(text + "   ***   ")
        guard !chars.isEmpty, fits > 0 else { return "" }
        let start = ((step % chars.count) + chars.count) % chars.count
        var out: [Character] = []
        out.reserveCapacity(fits)
        for i in 0..<fits { out.append(chars[(start + i) % chars.count]) }
        return String(out)
    }

    /// The equalizer's response, LCD style: a dotted 0 dB line and band marks, the curve in green.
    static func eqResponse(_ g: GraphicsContext, _ size: CGSize, gains: [Float], preamp: Float, on: Bool, freqs: [Float]) {
        let w = floor(size.width), h = floor(size.height)
        guard w > 12, h > 12 else { return }
        let mid = floor(h / 2)
        let span = max(4, mid - 4)
        let lo = log2(25.0), hi = log2(20_000.0)
        var grid = Path()
        var gx: CGFloat = 0
        while gx < w {
            grid.addRect(CGRect(x: gx, y: mid, width: 1, height: 1))
            gx += 3
        }
        for f in freqs {
            let x = floor(CGFloat((log2(Double(f)) - lo) / (hi - lo)) * w)
            var gy: CGFloat = 2
            while gy < h - 2 {
                grid.addRect(CGRect(x: x, y: gy, width: 1, height: 1))
                gy += 3
            }
        }
        g.fill(grid, with: .color(RetroLCDTone.grid))

        func db(_ f: Double) -> Double {
            var s = Double(preamp)
            for (i, fc) in freqs.enumerated() where i < gains.count {
                let d = log2(f / Double(fc)) / 0.5
                s += Double(gains[i]) * exp(-0.5 * d * d)
            }
            return s
        }
        var curve = Path()
        var px: CGFloat = 0
        while px <= w {
            let f = pow(2.0, lo + (hi - lo) * Double(px / w))
            let v = on ? max(-12, min(12, db(f))) : 0
            let point = CGPoint(x: px, y: mid - CGFloat(v / 12) * span)
            if px == 0 { curve.move(to: point) } else { curve.addLine(to: point) }
            px += 2
        }
        g.stroke(curve, with: .color(on ? Retro.lcdText : RetroLCDTone.label), lineWidth: 1.5)
    }
}

// MARK: - Pixel icons

/// 16 x 16 icons in the VGA palette, drawn the way the PC skin's ClassicIcons are (one letter per pixel).
enum RetroIcons {
    static let playlist = [
        "..kkkkkkkkk.....",
        "..kwwwwwwwkk....",
        "..kwwwwwwwkwk...",
        "..kwkkkkwwkkkk..",
        "..kwwwwwwwwwwk..",
        "..kwkkkkkkkwwk..",
        "..kwwwwwwwwwwk..",
        "..kwkkkkkkwwwk..",
        "..kwwwwwwwwnwk..",
        "..kwkkkkwwwnnk..",
        "..kwwwwwwwwnwk..",
        "..kwkkkkwwwnwk..",
        "..kwwwwwwnnnwk..",
        "..kwwwwwwnnwwk..",
        "..kwwwwwwwwwwk..",
        "..kkkkkkkkkkkk..",
    ]

    static let smartPlaylist = [
        "..kkkkkkkkk.....",
        "..kwwwwwwwkk....",
        "..kwwwwwwwkwk...",
        "..kwkkkkwwkkkk..",
        "..kwwwwwwwwwwk..",
        "..kwkkkkkkkwwk..",
        "..kwwwwwwwwwwk..",
        "..kwkkkkkwwywk..",
        "..kwwwwwwwwywk..",
        "..kwkkkkwyyyyyk.",
        "..kwwwwwwwyyyk..",
        "..kwkkkkwwyyyk..",
        "..kwwwwwwywwywk.",
        "..kwwwwwwwwwwk..",
        "..kwwwwwwwwwwk..",
        "..kkkkkkkkkkkk..",
    ]

    static func color(_ c: Character) -> Color? {
        switch c {
        case "k": return Color(red: 0, green: 0, blue: 0)
        case "w": return Color(red: 1, green: 1, blue: 1)
        case "s": return Color(red: 192 / 255, green: 192 / 255, blue: 192 / 255)
        case "g": return Color(red: 128 / 255, green: 128 / 255, blue: 128 / 255)
        case "n": return Color(red: 0, green: 0, blue: 128 / 255)
        case "b": return Color(red: 0, green: 0, blue: 1)
        case "r": return Color(red: 1, green: 0, blue: 0)
        case "y": return Color(red: 1, green: 1, blue: 0)
        case "e": return Color(red: 0, green: 128 / 255, blue: 0)
        default: return nil
        }
    }
}

// MARK: - Pieces

/// A bevel drawn over whatever it overlays.
struct RetroBevel: View {
    let edge: RetroEdge

    init(_ edge: RetroEdge = .raised) {
        self.edge = edge
    }

    var body: some View {
        let e = edge
        Canvas { g, size in
            RetroDraw.bevel(g, CGRect(origin: .zero, size: size), e)
        }
        .allowsHitTesting(false)
    }
}

/// The checkerboard face of a button that stays pushed in.
struct RetroDither: View {
    var body: some View {
        Canvas { g, size in
            RetroDraw.dither(g, size)
        }
        .allowsHitTesting(false)
    }
}

/// A group box's etched frame.
struct RetroEtch: View {
    var body: some View {
        Canvas { g, size in
            RetroDraw.etched(g, size)
        }
        .allowsHitTesting(false)
    }
}

/// The pixel glyphs (black shapes, never SF Symbols, to keep the pixel look).
enum RetroGlyphKind {
    case play, pause, stop, previous, next, lcdPlay, lcdPause, lcdStop, down, cross
}

/// A glyph as a shape: it fills with the foreground colour, or with `.fill(...)`.
struct RetroGlyph: Shape {
    let kind: RetroGlyphKind

    func path(in rect: CGRect) -> Path {
        RetroDraw.glyph(kind, in: rect)
    }
}

enum RetroCaptionKind {
    case minimize, maximize, close
}

/// One of the three small buttons at the right of a caption.
struct RetroCaptionButton: View {
    let kind: RetroCaptionKind

    var body: some View {
        let k = kind
        Canvas { g, size in
            RetroDraw.captionButton(g, size, k)
        }
        .frame(width: 18, height: 16)
    }
}

/// The cassette at the left of the caption.
struct RetroCassetteIcon: View {
    var body: some View {
        Canvas { g, size in
            RetroDraw.cassette(g, size)
        }
        .frame(width: 16, height: 12)
    }
}

/// A playlist's page icon (the smart lists carry a yellow star).
struct RetroListIcon: View {
    let smart: Bool

    var body: some View {
        let rows = smart ? RetroIcons.smartPlaylist : RetroIcons.playlist
        Canvas { g, size in
            RetroDraw.icon(g, size, rows)
        }
    }
}

/// The status bar's size grip.
struct RetroSizeGrip: View {
    var body: some View {
        Canvas { g, size in
            RetroDraw.grip(g, size)
        }
        .allowsHitTesting(false)
    }
}

// MARK: - Buttons

/// The 1995 push button: raised, square; while pressed it sinks and its picture moves a point down and right.
/// `latched`: a mode that is on stays pushed in, over the white dither.
struct RetroButtonStyle: ButtonStyle {
    var latched = false

    func makeBody(configuration: Configuration) -> some View {
        RetroButtonFace(label: configuration.label, pressed: configuration.isPressed, latched: latched)
    }
}

struct RetroButtonFace: View {
    let label: ButtonStyleConfiguration.Label
    let pressed: Bool
    let latched: Bool
    @Environment(\.isEnabled) private var enabled

    var body: some View {
        let down = pressed || latched
        label
            .foregroundColor(enabled ? Retro.text : Retro.disabled)
            .shadow(color: enabled ? Color.clear : Retro.hi, radius: 0, x: 1, y: 1)
            .offset(x: down ? 1 : 0, y: down ? 1 : 0)
            .background(RetroButtonFill(dither: latched && !pressed))
            .overlay(RetroBevel(down ? .sunken : .raised))
            .contentShape(Rectangle())
    }
}

struct RetroButtonFill: View {
    let dither: Bool

    var body: some View {
        if dither {
            RetroDither()
        } else {
            Retro.face
        }
    }
}

/// A button style that draws nothing of its own (check boxes, the caption's close box).
struct RetroPlainStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
    }
}

/// A push button with a caption ("OK", "< Back", "Add Files…").
struct RetroTextButton: View {
    let title: String
    var minWidth: CGFloat = 0
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(title)
                .font(Retro.font(13))
                .lineLimit(1)
                .minimumScaleFactor(0.75)
                .padding(.horizontal, 8)
                .frame(minWidth: minWidth)
                .frame(height: 26)
        }
        .buttonStyle(RetroButtonStyle())
    }
}

/// What a drop-down button looks like (a Menu's label): a raised button with a small arrow.
struct RetroMenuButtonLabel: View {
    let title: String

    var body: some View {
        HStack(spacing: 6) {
            Text(title)
                .font(Retro.font(13))
                .foregroundColor(Retro.text)
                .lineLimit(1)
            RetroGlyph(kind: .down)
                .fill(Retro.text)
                .frame(width: 7, height: 4)
        }
        .padding(.horizontal, 8)
        .frame(height: 26)
        .background(Retro.face)
        .overlay(RetroBevel(.raised))
        .contentShape(Rectangle())
    }
}

/// A 1995 check box with its caption.
struct RetroCheckBox: View {
    let title: String
    let on: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                RetroCheckMark(on: on)
                    .frame(width: 13, height: 13)
                Text(title)
                    .font(Retro.font(13))
                    .foregroundColor(Retro.text)
            }
            .padding(.vertical, 5)
            .contentShape(Rectangle())
        }
        .buttonStyle(RetroPlainStyle())
        .accessibilityValue(on ? "On" : "Off")
    }
}

struct RetroCheckMark: View {
    let on: Bool

    var body: some View {
        let lit = on
        Canvas { g, _ in
            RetroDraw.checkBox(g, on: lit)
        }
    }
}

/// A 1995 group box: an etched frame with its caption sitting on the top line.
struct RetroGroupBox<Content: View>: View {
    let title: String
    @ViewBuilder var content: () -> Content

    var body: some View {
        content()
            .padding(.horizontal, 8)
            .padding(.top, 16)
            .padding(.bottom, 8)
            .background(RetroEtch().padding(.top, 7))
            .overlay(alignment: .topLeading) {
                Text(title)
                    .font(Retro.font(12))
                    .foregroundColor(Retro.text)
                    .lineLimit(1)
                    .padding(.horizontal, 3)
                    .background(Retro.face)
                    .padding(.leading, 7)
            }
    }
}

// MARK: - Window chrome

/// The navy caption: the cassette and "Mixtape" (a tap opens the main menu), and three caption buttons - the
/// first opens the main menu too, the other two are only the look.
struct RetroTitleBar: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var nav: RetroNav
    /// Watched so the File menu's playlist list is current.
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        HStack(spacing: 0) {
            Menu {
                RetroMenus.main(app, nav)
            } label: {
                title
            }
            .accessibilityLabel("Mixtape menu")
            Spacer(minLength: 6)
            Menu {
                RetroMenus.main(app, nav)
            } label: {
                RetroCaptionButton(kind: .minimize)
                    .contentShape(Rectangle())
            }
            .accessibilityLabel("Menu")
            RetroCaptionButton(kind: .maximize)
                .accessibilityHidden(true)
            RetroCaptionButton(kind: .close)
                .padding(.leading, 2)
                .accessibilityHidden(true)
        }
        .padding(.horizontal, 2)
        .frame(height: 20)
        .background(Retro.navy)
    }

    private var title: some View {
        HStack(spacing: 5) {
            RetroCassetteIcon()
            Text("Mixtape")
                .font(Retro.font(13, bold: true))
                .foregroundColor(.white)
                .lineLimit(1)
        }
        .padding(.horizontal, 2)
        .frame(height: 20)
        .contentShape(Rectangle())
    }
}

/// File · Play · View · Help, each with its letter underlined.
struct RetroMenuBar: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var nav: RetroNav
    @EnvironmentObject var player: Player
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        HStack(spacing: 0) {
            Menu {
                RetroMenus.file(app, nav)
            } label: {
                RetroMenuTitle(key: "F", rest: "ile")
            }
            Menu {
                RetroMenus.transport(app, player, library, nav)
            } label: {
                RetroMenuTitle(key: "P", rest: "lay")
            }
            Menu {
                RetroMenus.viewMenu(app, nav)
            } label: {
                RetroMenuTitle(key: "V", rest: "iew")
            }
            Menu {
                RetroMenus.about(nav)
            } label: {
                RetroMenuTitle(key: "H", rest: "elp")
            }
            Spacer(minLength: 0)
        }
        .frame(height: 22)
    }
}

struct RetroMenuTitle: View {
    let key: String
    let rest: String

    var body: some View {
        (Text(key).underline() + Text(rest))
            .font(Retro.font(13))
            .foregroundColor(Retro.text)
            .padding(.horizontal, 7)
            .frame(height: 22)
            .contentShape(Rectangle())
    }
}

/// The menus' items (system menus, so they read like any iPhone menu; the bars that open them are 1995).
@MainActor
enum RetroMenus {
    /// The caption's menu: everything a listener needs to find, including the way back to the modern look.
    @ViewBuilder
    static func main(_ app: AppModel, _ nav: RetroNav) -> some View {
        file(app, nav)
        Divider()
        Button { nav.showOptions = true } label: { Label("Options…", systemImage: "gearshape") }
        look(app)
        Divider()
        about(nav)
    }

    @ViewBuilder
    static func file(_ app: AppModel, _ nav: RetroNav) -> some View {
        Button { app.importFiles() } label: { Label("Add Files…", systemImage: "doc.badge.plus") }
        Button { app.importFolder() } label: { Label("Add Folder…", systemImage: "folder.badge.plus") }
        Button { nav.show(.pc) } label: { Label("Copy from PC…", systemImage: "desktopcomputer") }
        Button { Task { await app.refresh() } } label: { Label("Look for New Files", systemImage: "arrow.clockwise") }
        Divider()
        Button { app.importPlaylistFile() } label: { Label("Import Playlist…", systemImage: "square.and.arrow.down") }
        exportPlaylist(app, nav)
    }

    /// File ▸ Export Playlist: one item per playlist, each written as an .m3u8 for the share sheet.
    @ViewBuilder
    static func exportPlaylist(_ app: AppModel, _ nav: RetroNav) -> some View {
        let lists = app.library.playlists
        Menu {
            ForEach(lists) { p in
                Button(p.name) { nav.exported = app.exportPlaylist(p) }
            }
        } label: {
            Label("Export Playlist", systemImage: "square.and.arrow.up")
        }
        .disabled(lists.isEmpty)
    }

    @ViewBuilder
    static func look(_ app: AppModel) -> some View {
        Menu {
            Button { app.look = .glass } label: { Text("Modern") }
            Button { app.look = .retro } label: { Label("Retro", systemImage: "checkmark") }
        } label: {
            Label("Look", systemImage: "paintpalette")
        }
    }

    @ViewBuilder
    static func about(_ nav: RetroNav) -> some View {
        Button { nav.showLog = true } label: { Label("Playback Log…", systemImage: "list.bullet.rectangle") }
        Button { nav.alert = .about } label: { Label("About Mixtape", systemImage: "info.circle") }
    }

    @ViewBuilder
    static func transport(_ app: AppModel, _ player: Player, _ library: LibraryStore, _ nav: RetroNav) -> some View {
        if player.isPlaying {
            Button { RetroCommands.pause(player: player, nav: nav) } label: { Label("Pause", systemImage: "pause") }
        } else {
            Button { RetroCommands.play(app: app, player: player, library: library, nav: nav) } label: {
                Label("Play", systemImage: "play")
            }
        }
        Button { RetroCommands.stop(player: player, nav: nav) } label: { Label("Stop", systemImage: "stop") }
        Button { player.previous() } label: { Label("Previous", systemImage: "backward.end") }
        Button { player.next() } label: { Label("Next", systemImage: "forward.end") }
        Divider()
        check("Shuffle", player.shuffle) { player.setShuffle(!player.shuffle) }
        Menu {
            check("Off", player.repeatMode == .off) { player.setRepeat(.off) }
            check("All", player.repeatMode == .all) { player.setRepeat(.all) }
            check("One", player.repeatMode == .one) { player.setRepeat(.one) }
        } label: {
            Label("Repeat", systemImage: "repeat")
        }
        Divider()
        sleepTimer(player)
    }

    /// Play ▸ Sleep Timer: the music fades out and stops after a while, or at the end of the song. Its own title
    /// says when (a clock time, which stays right however long ago the menu was built).
    @ViewBuilder
    static func sleepTimer(_ player: Player) -> some View {
        let off = player.sleepEndsAt == nil && !player.sleepAfterSong
        Menu {
            ForEach(SleepTimerChoices.minutes, id: \.self) { m in
                Button(SleepTimerChoices.title(m)) { player.setSleepTimer(minutes: m) }
            }
            check("End of Song", player.sleepAfterSong) { player.sleepAfterCurrentSong() }
            Divider()
            check("Off", off) { player.setSleepTimer(minutes: nil) }
        } label: {
            Label(SleepTimerChoices.menuTitle(player), systemImage: "moon.zzz")
        }
    }

    @ViewBuilder
    static func viewMenu(_ app: AppModel, _ nav: RetroNav) -> some View {
        ForEach(RetroTab.allCases) { tab in
            check(tab.menuTitle, nav.tab == tab) { nav.show(tab) }
        }
        Divider()
        Button { nav.showStats = true } label: { Label("Statistics…", systemImage: "chart.bar") }
        Button { app.showCoverFlow = true } label: { Label("Cover Flow", systemImage: "square.stack") }
        Divider()
        Button { nav.showOptions = true } label: { Label("Options…", systemImage: "gearshape") }
        look(app)
    }

    /// Songs as a group (an album, an artist): play them, queue them, put them in a playlist.
    @ViewBuilder
    static func songs(_ ids: [String], _ app: AppModel) -> some View {
        Button { app.play(ids) } label: { Label("Play", systemImage: "play") }
        Button { app.shufflePlay(ids) } label: { Label("Shuffle", systemImage: "shuffle") }
        Button { app.playNext(ids) } label: { Label("Play Next", systemImage: "text.insert") }
        Button { app.addToQueue(ids) } label: { Label("Add to Queue", systemImage: "text.append") }
        Button { app.askPlaylist(for: ids) } label: { Label("Add to Playlist…", systemImage: "music.note.list") }
    }

    /// A menu item with a check mark when it is the current choice.
    @ViewBuilder
    static func check(_ title: String, _ on: Bool, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            if on {
                Label(title, systemImage: "checkmark")
            } else {
                Text(title)
            }
        }
    }
}

/// The bottom of the window: sunken cells (songs, total length, size) and the size grip.
struct RetroStatusBar: View {
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        HStack(spacing: 2) {
            RetroStatusCell(text: Fmt.count(library.tracks.count, "song"), flexible: true)
            RetroStatusCell(text: Fmt.length(library.totalDuration), flexible: false)
            RetroStatusCell(text: Fmt.bytes(library.totalSize), flexible: false)
            RetroSizeGrip()
                .frame(width: 12, height: 12)
                .frame(maxHeight: .infinity, alignment: .bottom)
        }
        .frame(height: 20)
        .padding(.top, 2)
    }
}

struct RetroStatusCell: View {
    let text: String
    let flexible: Bool

    var body: some View {
        Text(text)
            .font(Retro.font(12))
            .foregroundColor(Retro.text)
            .lineLimit(1)
            .padding(.horizontal, 5)
            .frame(maxWidth: flexible ? CGFloat.infinity : nil, alignment: .leading)
            .frame(height: 20)
            .overlay(RetroBevel(.sunkenThin))
    }
}
