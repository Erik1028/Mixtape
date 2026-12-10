import SwiftUI

// The EQ tab: an "On" check box, a Presets drop-down and Reset; the preamp and the ten bands as 1995 vertical
// trackbars (sunken channel, raised thumb, tick marks) with a dB scale on the left; and the response curve in a
// small LCD.

struct RetroEqualizerPane: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            RetroEQToolbar()
            RetroGroupBox(title: "Graphic equalizer") {
                RetroEQBands()
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            RetroGroupBox(title: "Response") {
                RetroEQGraph()
                    .frame(maxWidth: .infinity)
                    .frame(height: 52)
            }
        }
    }
}

struct RetroEQToolbar: View {
    @EnvironmentObject var eq: Equalizer

    var body: some View {
        HStack(spacing: 6) {
            RetroCheckBox(title: "On", on: eq.enabled) { eq.enabled.toggle() }
            Spacer(minLength: 4)
            Menu {
                presetItems
            } label: {
                RetroMenuButtonLabel(title: "Presets")
            }
            .accessibilityLabel("Presets")
            RetroTextButton(title: "Reset", minWidth: 64) { eq.reset() }
        }
    }

    @ViewBuilder
    private var presetItems: some View {
        ForEach(Equalizer.presets) { preset in
            RetroMenus.check(preset.name, preset.name == eq.presetName) { eq.select(preset) }
        }
    }
}

/// The scale, the preamp, an etched divider, and the ten bands.
struct RetroEQBands: View {
    @EnvironmentObject var eq: Equalizer

    var body: some View {
        HStack(alignment: .top, spacing: 0) {
            RetroEQScale()
                .frame(width: 40)
            RetroEQColumn(label: "Pre", spoken: "Preamp", value: eq.preamp) { v in eq.preamp = v }
            RetroEQDivider()
            ForEach(0..<Equalizer.labels.count, id: \.self) { band in
                RetroEQColumn(label: Equalizer.labels[band], spoken: Equalizer.labels[band] + " band",
                              value: gain(band)) { v in eq.setGain(v, band: band) }
            }
        }
    }

    private func gain(_ band: Int) -> Float {
        eq.gains.indices.contains(band) ? eq.gains[band] : 0
    }
}

/// One slider with its label under it.
struct RetroEQColumn: View {
    let label: String
    let spoken: String
    let value: Float
    let apply: (Float) -> Void

    static let labelHeight: CGFloat = 15

    var body: some View {
        VStack(spacing: 1) {
            RetroVSlider(value: value, apply: apply)
            Text(label)
                .font(Retro.font(10))
                .foregroundColor(Retro.text)
                .lineLimit(1)
                .minimumScaleFactor(0.6)
                .frame(height: RetroEQColumn.labelHeight)
        }
        .frame(maxWidth: .infinity)
        .accessibilityElement()
        .accessibilityLabel(spoken)
        .accessibilityValue(RetroEQColumn.decibels(value))
        .accessibilityAdjustableAction { direction in
            switch direction {
            case .increment: apply(min(Equalizer.range.upperBound, value + 1))
            case .decrement: apply(max(Equalizer.range.lowerBound, value - 1))
            @unknown default: break
            }
        }
    }

    static func decibels(_ v: Float) -> String {
        let r = (v * 2).rounded() / 2
        let text = r == r.rounded() ? String(Int(r)) : String(format: "%.1f", r)
        return (r > 0 ? "+" : "") + text + " decibels"
    }
}

/// A vertical trackbar from -12 dB (bottom) to +12 dB (top), in half-decibel steps.
struct RetroVSlider: View {
    let value: Float
    let apply: (Float) -> Void

    static let thumb = CGSize(width: 18, height: 10)

    var body: some View {
        GeometryReader { geo in
            RetroVTrack(frac: RetroVSlider.fraction(value), thumb: RetroVSlider.thumb)
                .contentShape(Rectangle())
                .gesture(DragGesture(minimumDistance: 0).onChanged { drag in
                    let v = RetroVSlider.value(at: drag.location.y, height: geo.size.height)
                    if v != value { apply(v) }
                })
        }
    }

    static func fraction(_ v: Float) -> Double {
        let r = Equalizer.range
        return Double((v - r.lowerBound) / (r.upperBound - r.lowerBound))
    }

    static func value(at y: CGFloat, height: CGFloat) -> Float {
        let f = RetroDraw.vFraction(at: y, height: height, thumbH: thumb.height)
        let r = Equalizer.range
        let v = r.lowerBound + Float(f) * (r.upperBound - r.lowerBound)
        return (v * 2).rounded() / 2
    }
}

struct RetroVTrack: View {
    let frac: Double
    let thumb: CGSize

    var body: some View {
        let f = frac
        let t = thumb
        Canvas { g, size in
            RetroDraw.vTrack(g, size, frac: f, thumb: t)
        }
    }
}

/// "+12 dB", "0", "-12 dB", level with the sliders' travel.
struct RetroEQScale: View {
    var body: some View {
        VStack(spacing: 1) {
            GeometryReader { geo in
                marks(width: geo.size.width, height: geo.size.height)
            }
            Color.clear
                .frame(height: RetroEQColumn.labelHeight)
        }
        .accessibilityHidden(true)
    }

    private func marks(width: CGFloat, height: CGFloat) -> some View {
        let top = floor(RetroVSlider.thumb.height / 2)
        let bottom = floor(height) - ceil(RetroVSlider.thumb.height / 2)
        return ZStack(alignment: .topLeading) {
            mark("+12 dB", y: top, width: width)
            mark("0", y: floor((top + bottom) / 2), width: width)
            mark("-12 dB", y: bottom, width: width)
        }
        .frame(width: width, height: height, alignment: .topLeading)
    }

    private func mark(_ text: String, y: CGFloat, width: CGFloat) -> some View {
        Text(text)
            .font(Retro.font(10))
            .foregroundColor(Retro.text)
            .lineLimit(1)
            .minimumScaleFactor(0.7)
            .frame(width: max(1, width - 4), height: 14, alignment: .trailing)
            .position(x: max(1, width - 4) / 2, y: y)
    }
}

/// An etched vertical line between the preamp and the bands.
struct RetroEQDivider: View {
    var body: some View {
        HStack(spacing: 0) {
            Retro.shadow.frame(width: 1)
            Retro.hi.frame(width: 1)
        }
        .padding(.horizontal, 3)
        .padding(.bottom, RetroEQColumn.labelHeight + 1)
    }
}

/// The response curve, green on black, with the preset's name.
struct RetroEQGraph: View {
    @EnvironmentObject var eq: Equalizer

    var body: some View {
        let gains = eq.gains
        let preamp = eq.preamp
        let on = eq.enabled
        let freqs = Equalizer.frequencies
        ZStack(alignment: .topLeading) {
            Canvas { g, size in
                RetroDraw.eqResponse(g, size, gains: gains, preamp: preamp, on: on, freqs: freqs)
            }
            Text(on ? eq.presetName.uppercased() : "EQ OFF")
                .font(Retro.lcdFont(10))
                .foregroundColor(on ? Retro.lcdText : RetroLCDTone.label)
                .padding(.horizontal, 4)
                .padding(.top, 2)
        }
        .padding(2)
        .background(Retro.lcd)
        .overlay(RetroBevel(.sunken))
        .accessibilityElement()
        .accessibilityLabel("Equalizer response")
        .accessibilityValue(on ? eq.presetName : "Off")
    }
}
