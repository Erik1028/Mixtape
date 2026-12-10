import SwiftUI
import UIKit

/// The modern look's spectrum analyser: rounded bars rising from the bottom (or both ways from the middle when
/// `mirrored`), shaded from `color` to a lighter tint of it, with a small peak cap above each bar. Reads the
/// analyzer's 32 bands every frame through a TimelineView, resampled to `bars`. When the music pauses the bars fall
/// to a 2 pt baseline. The analyzer runs only while a SpectrumBars is on screen.
struct SpectrumBars: View {
    var bars: Int = 32
    var mirrored: Bool = false
    var color: Color = Theme.accent

    @EnvironmentObject var player: Player
    @EnvironmentObject var spectrum: SpectrumModel

    /// True for a moment after the music stops, so the bars fall away instead of freezing mid-air.
    @State private var settling = false

    private var live: Bool { player.isPlaying || spectrum.demo || settling }

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 60, paused: !live)) { ctx in
            SpectrumBarsFrame(time: ctx.date.timeIntervalSinceReferenceDate,
                              bars: max(1, bars),
                              mirrored: mirrored,
                              color: color,
                              live: live)
        }
        .spectrumViewer(spectrum)
        .task(id: player.isPlaying) { await settle() }
        .accessibilityHidden(true)
    }

    private func settle() async {
        if player.isPlaying {
            settling = false
            return
        }
        settling = true
        try? await Task.sleep(nanoseconds: 1_100_000_000)
        if !Task.isCancelled { settling = false }
    }
}

/// One frame of the bars: the levels are read here (on the main actor), the Canvas only draws plain numbers.
private struct SpectrumBarsFrame: View {
    let time: TimeInterval
    let bars: Int
    let mirrored: Bool
    let color: Color
    let live: Bool

    @EnvironmentObject var spectrum: SpectrumModel

    var body: some View {
        let levels = currentLevels
        let peaks = currentPeaks
        let base = color
        let top = SpectrumBarsPainter.lighter(color, by: 0.5)
        let mirror = mirrored
        Canvas { g, size in
            SpectrumBarsPainter.draw(&g, size: size, levels: levels, peaks: peaks,
                                     mirrored: mirror, base: base, top: top)
        }
    }

    private var currentLevels: [Float] {
        guard live else { return [Float](repeating: 0, count: bars) }
        return SpectrumBarsPainter.resample(spectrum.levels(at: time), to: bars)
    }

    private var currentPeaks: [Float] {
        guard live else { return [Float](repeating: 0, count: bars) }
        return SpectrumBarsPainter.resample(spectrum.peaks(at: time), to: bars)
    }
}

/// The drawing itself, kept free of any view or actor so the Canvas can call it from wherever it renders.
private enum SpectrumBarsPainter {
    static let baseline: CGFloat = 2
    static let capHeight: CGFloat = 2
    static let capGap: CGFloat = 2

    static func draw(_ g: inout GraphicsContext, size: CGSize, levels: [Float], peaks: [Float],
                     mirrored: Bool, base: Color, top: Color) {
        let n = levels.count
        guard n > 0, size.width > 0, size.height > 0 else { return }
        let height = size.height
        let step = size.width / CGFloat(n)
        let barWidth = max(1.5, step * 0.62)
        let reserve = capHeight + capGap
        let usable = max(1, mirrored ? height - reserve * 2 : height - reserve)

        var barPath = Path()
        var capPath = Path()
        for i in 0..<n {
            let x = CGFloat(i) * step + (step - barWidth) / 2
            let h = max(baseline, CGFloat(levels[i]) * usable)
            let y = mirrored ? (height - h) / 2 : height - h
            let rect = CGRect(x: x, y: y, width: barWidth, height: h)
            let r = min(barWidth / 2, h / 2)
            barPath.addRoundedRect(in: rect, cornerSize: CGSize(width: r, height: r), style: .continuous)

            let p = i < peaks.count ? CGFloat(peaks[i]) * usable : 0
            guard p > 1, p > h + 0.5 else { continue }
            let capR = min(barWidth / 2, capHeight / 2)
            let capSize = CGSize(width: capR, height: capR)
            if mirrored {
                let upper = CGRect(x: x, y: (height - p) / 2 - capGap - capHeight, width: barWidth, height: capHeight)
                let lower = CGRect(x: x, y: (height + p) / 2 + capGap, width: barWidth, height: capHeight)
                capPath.addRoundedRect(in: upper, cornerSize: capSize, style: .continuous)
                capPath.addRoundedRect(in: lower, cornerSize: capSize, style: .continuous)
            } else {
                let cap = CGRect(x: x, y: height - p - capGap - capHeight, width: barWidth, height: capHeight)
                capPath.addRoundedRect(in: cap, cornerSize: capSize, style: .continuous)
            }
        }

        let gradient: Gradient
        if mirrored {
            gradient = Gradient(colors: [top, base, top])
        } else {
            gradient = Gradient(colors: [base, top])
        }
        let start = mirrored ? CGPoint(x: 0, y: 0) : CGPoint(x: 0, y: height)
        let end = mirrored ? CGPoint(x: 0, y: height) : CGPoint(x: 0, y: 0)
        g.fill(barPath, with: .linearGradient(gradient, startPoint: start, endPoint: end))
        g.fill(capPath, with: .color(top.opacity(0.95)))
    }

    /// The 32 analyzer bands as `n` bars: the loudest band of each group when there are fewer bars, a straight
    /// line between neighbours when there are more.
    static func resample(_ src: [Float], to n: Int) -> [Float] {
        let m = src.count
        guard n > 0 else { return [] }
        guard m > 0 else { return [Float](repeating: 0, count: n) }
        if m == n { return src }
        var out = [Float](repeating: 0, count: n)
        if n < m {
            for j in 0..<n {
                let a = j * m / n
                let b = max(a + 1, (j + 1) * m / n)
                var v: Float = 0
                for k in a..<min(b, m) where src[k] > v { v = src[k] }
                out[j] = v
            }
        } else {
            for j in 0..<n {
                let pos = (Float(j) + 0.5) * Float(m) / Float(n) - 0.5
                let lo = max(0, min(m - 1, Int(pos.rounded(.down))))
                let hi = min(m - 1, lo + 1)
                let f = max(0, min(1, pos - Float(lo)))
                out[j] = src[lo] + (src[hi] - src[lo]) * f
            }
        }
        return out
    }

    /// `c` mixed toward white by `k` (0 = itself, 1 = white).
    static func lighter(_ c: Color, by k: CGFloat) -> Color {
        var r: CGFloat = 0
        var gr: CGFloat = 0
        var b: CGFloat = 0
        var a: CGFloat = 0
        guard UIColor(c).getRed(&r, green: &gr, blue: &b, alpha: &a) else { return c.opacity(0.75) }
        let red = Double(r + (1 - r) * k)
        let green = Double(gr + (1 - gr) * k)
        let blue = Double(b + (1 - b) * k)
        return Color(red: red, green: green, blue: blue, opacity: Double(a))
    }
}
