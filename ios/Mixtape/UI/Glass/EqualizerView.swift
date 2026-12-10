import SwiftUI
import UIKit

/// The 10-band equalizer: on/off, the presets as chips, a live response curve over ten vertical sliders, the
/// preamp, and Reset. Works pushed in a navigation stack or in a sheet (the caller brings the NavStack and, in a
/// sheet, its Done button).
struct EqualizerView: View {
    @EnvironmentObject var eq: Equalizer

    var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                EQPanelPower()
                EQPanelChips()
                EQPanelBands()
                EQPanelPreamp()
                GlassPillButton(title: "Reset", systemName: "arrow.counterclockwise") {
                    UIImpactFeedbackGenerator(style: .light).impactOccurred()
                    withAnimation(Theme.spring) { eq.reset() }
                }
                .padding(.top, 4)
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
        }
        .background(EQPanelGround().ignoresSafeArea())
        .navigationTitle("Equalizer")
        .navigationBarTitleDisplayMode(.inline)
    }
}

// MARK: - On / off

private struct EQPanelPower: View {
    @EnvironmentObject var eq: Equalizer

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "slider.vertical.3")
                .font(.system(size: 17, weight: .semibold))
                .foregroundColor(eq.enabled ? Theme.onAccent : Theme.dim)
                .frame(width: 38, height: 38)
                .background(Circle().fill(eq.enabled ? Theme.accent : Theme.surface2))
            VStack(alignment: .leading, spacing: 2) {
                Text("Equalizer")
                    .font(.headline)
                    .foregroundColor(Theme.text)
                Text(eq.enabled ? eq.presetName : "Off")
                    .font(.subheadline)
                    .foregroundColor(Theme.dim)
                    .lineLimit(1)
            }
            Spacer(minLength: 8)
            Toggle("Equalizer On", isOn: $eq.enabled.animation(Theme.snappy))
                .labelsHidden()
                .tint(Theme.accent)
        }
        .padding(14)
        .glassSurface(RoundedRectangle(cornerRadius: 20, style: .continuous))
    }
}

// MARK: - Presets

private struct EQPanelChips: View {
    @EnvironmentObject var eq: Equalizer

    var body: some View {
        ScrollViewReader { proxy in
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    if isCustom {
                        chip(eq.presetName, selected: true, action: {})
                            .id(eq.presetName)
                    }
                    ForEach(Equalizer.presets) { p in
                        chip(p.name, selected: p.name == eq.presetName, action: { choose(p, proxy) })
                            .id(p.name)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 2)
            }
            .task {
                try? await Task.sleep(nanoseconds: 80_000_000)
                proxy.scrollTo(eq.presetName, anchor: .center)
            }
        }
        .padding(.horizontal, -16)
    }

    /// The gains came from the sliders, not from a preset.
    private var isCustom: Bool {
        !Equalizer.presets.contains { $0.name == eq.presetName }
    }

    private func choose(_ p: Equalizer.Preset, _ proxy: ScrollViewProxy) {
        UISelectionFeedbackGenerator().selectionChanged()
        withAnimation(Theme.spring) {
            eq.select(p)
            proxy.scrollTo(p.name, anchor: .center)
        }
    }

    private func chip(_ title: String, selected: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.subheadline.weight(.semibold))
                .foregroundColor(selected ? Theme.onAccent : Theme.text)
                .lineLimit(1)
                .padding(.horizontal, 14)
                .frame(height: 34)
                .contentShape(Capsule())
                .glassSurface(Capsule(), tint: selected ? Theme.accent : nil, interactive: true)
        }
        .buttonStyle(PressStyle())
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

// MARK: - The bands

private struct EQPanelBands: View {
    @EnvironmentObject var eq: Equalizer

    var body: some View {
        VStack(spacing: 10) {
            EQPanelCurve(gains: eq.gains, enabled: eq.enabled)
                .frame(height: 64)
            HStack(spacing: 0) {
                ForEach(0..<Equalizer.labels.count, id: \.self) { i in
                    EQPanelBand(index: i)
                        .frame(maxWidth: .infinity)
                }
            }
            .frame(height: 232)
        }
        .padding(12)
        .opacity(eq.enabled ? 1 : 0.45)
        .glassSurface(RoundedRectangle(cornerRadius: 22, style: .continuous))
    }
}

/// One band: its gain above, the slider, its frequency below.
private struct EQPanelBand: View {
    let index: Int
    @EnvironmentObject var eq: Equalizer

    private var gain: Float { eq.gains.indices.contains(index) ? eq.gains[index] : 0 }
    private var label: String { Equalizer.labels.indices.contains(index) ? Equalizer.labels[index] : "" }

    var body: some View {
        VStack(spacing: 6) {
            Text(EQPanelFormat.db(gain))
                .font(.system(size: 10, weight: .semibold, design: .rounded).monospacedDigit())
                .foregroundColor(gain == 0 ? Theme.faint : Theme.text)
                .lineLimit(1)
                .minimumScaleFactor(0.7)
            EQPanelSlider(value: gain) { eq.setGain($0, band: index) }
            Text(label)
                .font(.system(size: 10, weight: .semibold))
                .foregroundColor(Theme.dim)
                .lineLimit(1)
                .minimumScaleFactor(0.7)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label + " hertz")
        .accessibilityValue(EQPanelFormat.db(gain) + " decibels")
        .accessibilityAdjustableAction { direction in
            switch direction {
            case .increment: eq.setGain(gain + 1, band: index)
            case .decrement: eq.setGain(gain - 1, band: index)
            @unknown default: break
            }
        }
    }
}

/// A vertical slider: a rounded track with a 0 dB mark in the middle, the accent from 0 dB to the knob, and a
/// round glass knob. Drag (or touch) anywhere on it; it moves in half-dB steps, with a tick at 0 dB.
private struct EQPanelSlider: View {
    let value: Float
    let onSet: (Float) -> Void

    private var knob: CGFloat { 24 }

    private var normalized: CGFloat {
        let lo = Equalizer.range.lowerBound
        let hi = Equalizer.range.upperBound
        return CGFloat(max(0, min(1, (value - lo) / (hi - lo))))
    }

    var body: some View {
        GeometryReader { g in
            slider(g.size)
        }
    }

    private func slider(_ size: CGSize) -> some View {
        let travel = max(1, size.height - knob)
        let cx = size.width / 2
        let zeroY = knob / 2 + travel / 2
        let y = knob / 2 + travel * (1 - normalized)
        return ZStack {
            Capsule()
                .fill(Color.white.opacity(0.12))
                .frame(width: 4, height: travel + 4)
                .position(x: cx, y: size.height / 2)
            Rectangle()
                .fill(Color.white.opacity(0.35))
                .frame(width: 14, height: 1)
                .position(x: cx, y: zeroY)
            Capsule()
                .fill(Theme.accent)
                .frame(width: 4, height: abs(y - zeroY))
                .position(x: cx, y: (y + zeroY) / 2)
            knobView
                .position(x: cx, y: y)
        }
        .frame(width: size.width, height: size.height)
        .contentShape(Rectangle())
        .gesture(drag(travel))
    }

    private var knobView: some View {
        Circle()
            .fill(Color.white)
            .frame(width: 8, height: 8)
            .frame(width: knob, height: knob)
            .glassSurface(Circle(), interactive: true)
            .shadow(color: Color.black.opacity(0.3), radius: 3, x: 0, y: 1)
    }

    private func drag(_ travel: CGFloat) -> some Gesture {
        DragGesture(minimumDistance: 0)
            .onChanged { v in
                let lo = Equalizer.range.lowerBound
                let hi = Equalizer.range.upperBound
                let norm = Float(1 - (v.location.y - knob / 2) / travel)
                var db = lo + max(0, min(1, norm)) * (hi - lo)
                db = (db * 2).rounded() / 2
                guard db != value else { return }
                if db == 0 { UISelectionFeedbackGenerator().selectionChanged() }
                onSet(db)
            }
    }
}

// MARK: - The response curve

/// The gains as a smooth curve (Catmull-Rom through the ten bands, lined up with the sliders), filled toward the
/// 0 dB line. It morphs when a preset is picked.
private struct EQPanelCurve: View {
    let gains: [Float]
    let enabled: Bool

    var body: some View {
        let vector = EQPanelGains(values: gains.map { Double($0) })
        ZStack {
            EQPanelGrid(fractions: [0.25, 0.75])
                .stroke(Color.white.opacity(0.08), style: StrokeStyle(lineWidth: 1, dash: [2, 4]))
            EQPanelGrid(fractions: [0.5])
                .stroke(Color.white.opacity(0.18), lineWidth: 1)
            EQPanelCurveShape(gains: vector, closed: true)
                .fill(fill)
            EQPanelCurveShape(gains: vector, closed: false)
                .stroke(enabled ? Theme.accent : Theme.faint,
                        style: StrokeStyle(lineWidth: 2, lineCap: .round, lineJoin: .round))
        }
        .accessibilityHidden(true)
    }

    private var fill: LinearGradient {
        let tint = enabled ? Theme.accent : Theme.faint
        let stops = [
            Gradient.Stop(color: tint.opacity(0.34), location: 0),
            Gradient.Stop(color: tint.opacity(0.03), location: 0.5),
            Gradient.Stop(color: tint.opacity(0.34), location: 1),
        ]
        return LinearGradient(gradient: Gradient(stops: stops), startPoint: .top, endPoint: .bottom)
    }
}

private struct EQPanelGrid: Shape {
    var fractions: [CGFloat]

    func path(in rect: CGRect) -> Path {
        var p = Path()
        for f in fractions {
            let y = rect.minY + rect.height * f
            p.move(to: CGPoint(x: rect.minX, y: y))
            p.addLine(to: CGPoint(x: rect.maxX, y: y))
        }
        return p
    }
}

private struct EQPanelCurveShape: Shape {
    var gains: EQPanelGains
    var closed: Bool

    var animatableData: EQPanelGains {
        get { gains }
        set { gains = newValue }
    }

    func path(in rect: CGRect) -> Path {
        let values = gains.values
        let n = values.count
        guard n > 1, rect.width > 0, rect.height > 0 else { return Path() }
        let mid = rect.midY
        let half = max(1, rect.height / 2 - 2)

        var points: [CGPoint] = [CGPoint(x: rect.minX, y: EQPanelFormat.y(values[0], mid, half))]
        for i in 0..<n {
            let x = rect.minX + rect.width * (CGFloat(i) + 0.5) / CGFloat(n)
            points.append(CGPoint(x: x, y: EQPanelFormat.y(values[i], mid, half)))
        }
        points.append(CGPoint(x: rect.maxX, y: EQPanelFormat.y(values[n - 1], mid, half)))

        var p = Path()
        p.move(to: points[0])
        for i in 0..<(points.count - 1) {
            let p0 = points[max(0, i - 1)]
            let p1 = points[i]
            let p2 = points[i + 1]
            let p3 = points[min(points.count - 1, i + 2)]
            let c1 = CGPoint(x: p1.x + (p2.x - p0.x) / 6, y: p1.y + (p2.y - p0.y) / 6)
            let c2 = CGPoint(x: p2.x - (p3.x - p1.x) / 6, y: p2.y - (p3.y - p1.y) / 6)
            p.addCurve(to: p2, control1: c1, control2: c2)
        }
        if closed {
            p.addLine(to: CGPoint(x: rect.maxX, y: mid))
            p.addLine(to: CGPoint(x: rect.minX, y: mid))
            p.closeSubpath()
        }
        return p
    }
}

/// The ten gains as one animatable value, so the curve glides from one preset to the next.
private struct EQPanelGains: VectorArithmetic {
    var values: [Double]

    static var zero: EQPanelGains { EQPanelGains(values: []) }

    static func + (lhs: EQPanelGains, rhs: EQPanelGains) -> EQPanelGains {
        combine(lhs, rhs) { $0 + $1 }
    }

    static func - (lhs: EQPanelGains, rhs: EQPanelGains) -> EQPanelGains {
        combine(lhs, rhs) { $0 - $1 }
    }

    static func += (lhs: inout EQPanelGains, rhs: EQPanelGains) {
        lhs = lhs + rhs
    }

    static func -= (lhs: inout EQPanelGains, rhs: EQPanelGains) {
        lhs = lhs - rhs
    }

    mutating func scale(by rhs: Double) {
        values = values.map { $0 * rhs }
    }

    var magnitudeSquared: Double {
        values.reduce(0) { $0 + $1 * $1 }
    }

    private static func combine(_ a: EQPanelGains, _ b: EQPanelGains,
                                _ op: (Double, Double) -> Double) -> EQPanelGains {
        let n = max(a.values.count, b.values.count)
        var out = [Double](repeating: 0, count: n)
        for i in 0..<n {
            let x = i < a.values.count ? a.values[i] : 0
            let y = i < b.values.count ? b.values[i] : 0
            out[i] = op(x, y)
        }
        return EQPanelGains(values: out)
    }
}

// MARK: - Preamp

private struct EQPanelPreamp: View {
    @EnvironmentObject var eq: Equalizer

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("Preamp")
                    .font(.subheadline.weight(.semibold))
                    .foregroundColor(Theme.text)
                Spacer()
                Text(EQPanelFormat.db(eq.preamp) + " dB")
                    .font(.subheadline.monospacedDigit())
                    .foregroundColor(Theme.dim)
            }
            HStack(spacing: 10) {
                Text("-12")
                    .font(.caption2.monospacedDigit())
                    .foregroundColor(Theme.faint)
                Slider(value: $eq.preamp, in: Equalizer.range, step: 0.5)
                    .tint(Theme.accent)
                    .accessibilityLabel("Preamp")
                Text("+12")
                    .font(.caption2.monospacedDigit())
                    .foregroundColor(Theme.faint)
            }
        }
        .opacity(eq.enabled ? 1 : 0.45)
        .padding(14)
        .glassSurface(RoundedRectangle(cornerRadius: 20, style: .continuous))
    }
}

// MARK: - Helpers

private enum EQPanelFormat {
    /// "0", "+3", "-4.5"
    static func db(_ v: Float) -> String {
        let r = Double((v * 2).rounded() / 2)
        if abs(r) < 0.05 { return "0" }
        if r == r.rounded() { return String(format: "%+.0f", r) }
        return String(format: "%+.1f", r)
    }

    /// Where a gain sits on the curve: ±12 dB across the height, 0 dB in the middle.
    static func y(_ gain: Double, _ mid: CGFloat, _ half: CGFloat) -> CGFloat {
        let clamped = max(-12, min(12, gain))
        return mid - CGFloat(clamped / 12) * half
    }
}

private struct EQPanelGround: View {
    var body: some View {
        ZStack {
            Theme.bg
            RadialGradient(colors: [Theme.accent.opacity(0.16), Color.clear],
                           center: .top, startRadius: 10, endRadius: 460)
        }
    }
}
