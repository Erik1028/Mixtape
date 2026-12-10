import Foundation
import Accelerate
import AVFoundation
import Combine

/// Turns the audio the player is sending out into band levels: a 2048-point FFT (Hann window, vDSP) folded into
/// `bandCount` log-spaced bands from 40 Hz to 16 kHz, each 0...1 over a 66 dB range. Runs on the audio tap's own
/// thread; it is touched by nothing else.
final class SpectrumAnalyzer: @unchecked Sendable {
    static let bandCount = 32
    private let n = 2048
    private let log2n: vDSP_Length = 11
    private let setup: FFTSetup
    private var window: [Float]
    private var mono: [Float]
    private var real: [Float]
    private var imag: [Float]
    private var mags: [Float]
    private var edges: [Int] = []
    private var rate: Double = 0
    /// Off while nothing on screen shows the spectrum, so the tap costs next to nothing.
    var enabled = false

    init() {
        setup = vDSP_create_fftsetup(11, FFTRadix(kFFTRadix2))!
        var w = [Float](repeating: 0, count: 2048)
        vDSP_hann_window(&w, vDSP_Length(2048), Int32(vDSP_HANN_NORM))
        window = w
        mono = [Float](repeating: 0, count: 2048)
        real = [Float](repeating: 0, count: 1024)
        imag = [Float](repeating: 0, count: 1024)
        mags = [Float](repeating: 0, count: 1024)
    }

    deinit { vDSP_destroy_fftsetup(setup) }

    private func makeEdges(_ sampleRate: Double) {
        rate = sampleRate
        let half = n / 2
        let lo = 40.0
        let hi = min(16_000.0, sampleRate / 2 * 0.95)
        var e: [Int] = []
        var last = 1
        for b in 0...Self.bandCount {
            let f = lo * pow(hi / lo, Double(b) / Double(Self.bandCount))
            var bin = Int((f * Double(n) / sampleRate).rounded())
            bin = max(bin, last + (b == 0 ? 0 : 1))
            bin = min(bin, half - 1)
            e.append(bin)
            last = bin
        }
        edges = e
    }

    /// The band levels for this buffer, or nil when the spectrum is off or the buffer is empty.
    func process(_ buffer: AVAudioPCMBuffer) -> [Float]? {
        guard enabled, let data = buffer.floatChannelData else { return nil }
        let frames = Int(buffer.frameLength)
        guard frames > 0 else { return nil }
        let sr = buffer.format.sampleRate
        if sr != rate || edges.isEmpty { makeEdges(sr) }
        let count = min(frames, n)
        let offset = frames - count               // the newest samples
        let channels = max(1, Int(buffer.format.channelCount))
        let half = n / 2

        // mono mix of the newest `count` frames, zero-padded, windowed
        mono.withUnsafeMutableBufferPointer { m in
            guard let mp = m.baseAddress else { return }
            vDSP_vclr(mp, 1, vDSP_Length(n))
            vDSP_vadd(data[0] + offset, 1, mp, 1, mp, 1, vDSP_Length(count))
            if channels > 1 {
                vDSP_vadd(data[1] + offset, 1, mp, 1, mp, 1, vDSP_Length(count))
                var halfGain: Float = 0.5
                vDSP_vsmul(mp, 1, &halfGain, mp, 1, vDSP_Length(count))
            }
            window.withUnsafeBufferPointer { wp in
                guard let w = wp.baseAddress else { return }
                vDSP_vmul(mp, 1, w, 1, mp, 1, vDSP_Length(n))
            }
        }

        real.withUnsafeMutableBufferPointer { rp in
            imag.withUnsafeMutableBufferPointer { ip in
                guard let r = rp.baseAddress, let i = ip.baseAddress else { return }
                var split = DSPSplitComplex(realp: r, imagp: i)
                mono.withUnsafeBufferPointer { mp in
                    guard let base = mp.baseAddress else { return }
                    base.withMemoryRebound(to: DSPComplex.self, capacity: half) { cp in
                        vDSP_ctoz(cp, 2, &split, 1, vDSP_Length(half))
                    }
                }
                vDSP_fft_zrip(setup, &split, 1, log2n, FFTDirection(FFT_FORWARD))
                mags.withUnsafeMutableBufferPointer { gp in
                    guard let g = gp.baseAddress else { return }
                    vDSP_zvmags(&split, 1, g, 1, vDSP_Length(half))
                }
            }
        }

        var out = [Float](repeating: 0, count: Self.bandCount)
        let norm = Float(n) * Float(n) / 4          // the packed FFT's scale (x2) and the window's mean gain (0.5)
        for b in 0..<Self.bandCount {
            let lo = edges[b]
            let hi = max(lo + 1, edges[b + 1])
            var peak: Float = 0
            for k in lo..<min(hi, half) where mags[k] > peak { peak = mags[k] }
            let amp = sqrt(peak / norm)
            var db = 20 * log10(amp + 1e-7)
            db += Float(b) * 0.28                   // music falls off toward the top: tilt it back up a little
            out[b] = max(0, min(1, (db + 66) / 66))
        }
        return out
    }
}

/// What the visualisers draw. The tap delivers levels about ten to twenty times a second; views read them every
/// frame (TimelineView) through `levels(at:)`, which glides between deliveries and lets bars fall when the music
/// stops, so the bars move smoothly without the whole UI redrawing.
@MainActor
final class SpectrumModel: ObservableObject {
    static let bandCount = SpectrumAnalyzer.bandCount

    let analyzer = SpectrumAnalyzer()
    private var from = [Float](repeating: 0, count: SpectrumAnalyzer.bandCount)
    private var to = [Float](repeating: 0, count: SpectrumAnalyzer.bandCount)
    private var stamp: TimeInterval = 0
    private var peak = [Float](repeating: 0, count: SpectrumAnalyzer.bandCount)
    private var peakStamp = [TimeInterval](repeating: 0, count: SpectrumAnalyzer.bandCount)
    private var viewers = 0
    /// Harness only (`-mixSpectrumDemo`): a moving made-up spectrum, for screenshots on a machine with no sound out.
    var demo = Harness.spectrumDemo

    private let glide: TimeInterval = 0.09

    /// A visualiser came on screen / went away: the analyzer runs only while somebody looks.
    func attachViewer() { viewers += 1; analyzer.enabled = true }
    func detachViewer() {
        viewers = max(0, viewers - 1)
        analyzer.enabled = viewers > 0
    }

    func push(_ bands: [Float]) {
        let now = Date().timeIntervalSinceReferenceDate
        from = levels(at: now)
        to = bands
        stamp = now
        for i in 0..<min(bands.count, peak.count) {
            if bands[i] >= peakLevel(i, now) {
                peak[i] = bands[i]
                peakStamp[i] = now
            }
        }
    }

    func reset() {
        from = [Float](repeating: 0, count: Self.bandCount)
        to = from
        peak = from
        stamp = 0
    }

    /// The level of every band at time `t` (seconds since the reference date, as `Date` gives).
    func levels(at t: TimeInterval) -> [Float] {
        if demo { return demoLevels(t) }
        let k = Float(max(0, min(1, (t - stamp) / glide)))
        var out = [Float](repeating: 0, count: Self.bandCount)
        // no fresh levels for a while (paused, stopped): fall away
        let stale = t - stamp - 0.25
        let fall: Float = stale > 0 ? Float(max(0, 1 - stale * 2.2)) : 1
        for i in 0..<Self.bandCount {
            out[i] = (from[i] + (to[i] - from[i]) * k) * fall
        }
        return out
    }

    /// The falling peak cap of every band at time `t`.
    func peaks(at t: TimeInterval) -> [Float] {
        if demo {
            let l = demoLevels(t)
            return l.map { min(1, $0 + 0.06) }
        }
        return (0..<Self.bandCount).map { peakLevel($0, t) }
    }

    private func peakLevel(_ i: Int, _ t: TimeInterval) -> Float {
        let age = t - peakStamp[i] - 0.35                 // hold, then fall with gravity
        guard age > 0 else { return peak[i] }
        return max(0, peak[i] - Float(age * age * 2.4))
    }

    private func demoLevels(_ t: TimeInterval) -> [Float] {
        (0..<Self.bandCount).map { i in
            let x = Double(i) / Double(Self.bandCount - 1)
            let base = 0.82 - 0.55 * x + 0.18 * sin(x * 9.0)
            let wobble = 0.10 * sin(t * 3.1 + Double(i) * 0.7) + 0.06 * sin(t * 7.3 + Double(i) * 1.9)
            return Float(max(0.04, min(1, base + wobble)))
        }
    }
}
