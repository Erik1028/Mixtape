import AVFoundation
import Combine

/// The 10-band graphic equalizer (32 Hz ... 16 kHz, ±12 dB) with a preamp, on an AVAudioUnitEQ in the
/// player's chain. Boosts take headroom off the preamp by themselves, so a preset never clips.
@MainActor
final class Equalizer: ObservableObject {
    static let frequencies: [Float] = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000]
    static let labels = ["32", "64", "125", "250", "500", "1K", "2K", "4K", "8K", "16K"]
    static let range: ClosedRange<Float> = -12...12

    struct Preset: Identifiable, Hashable {
        let name: String
        let gains: [Float]
        var id: String { name }
    }

    static let presets: [Preset] = [
        Preset(name: "Flat", gains: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        Preset(name: "Bass Boost", gains: [6, 5, 4, 2, 0.5, 0, 0, 0, 0, 0]),
        Preset(name: "Treble Boost", gains: [0, 0, 0, 0, 0, 1, 2.5, 4, 5, 6]),
        Preset(name: "Rock", gains: [5, 4, 2, -1, -2, -1, 1.5, 3, 4, 4.5]),
        Preset(name: "Pop", gains: [-1, 0, 2, 3.5, 4.5, 3.5, 2, 0, -1, -1.5]),
        Preset(name: "Dance", gains: [6, 5, 2, 0, 0, -2, -2, -1, 2, 3]),
        Preset(name: "Hip-Hop", gains: [6, 5, 2, 3, -1, -1, 1, 0, 2, 3]),
        Preset(name: "Jazz", gains: [3, 2, 1, 2, -1.5, -1.5, 0, 1, 2, 3]),
        Preset(name: "Classical", gains: [4, 3, 2, 1, -1, -1, 0, 2, 3, 4]),
        Preset(name: "Acoustic", gains: [3.5, 3, 2.5, 1, 1.5, 1, 2, 2.5, 2, 1.5]),
        Preset(name: "Vocal", gains: [-2, -2, -1, 1, 3.5, 4, 3, 1, 0, -1]),
        Preset(name: "Loudness", gains: [5, 3.5, 1, 0, -1, 0, -0.5, 1, 4, 3]),
        Preset(name: "Late Night", gains: [2, 2, 1, 0.5, 0, 0, -1, -2, -3, -3.5]),
        Preset(name: "Small Speakers", gains: [-6, -4, 0, 2.5, 3, 2.5, 2, 1, 0, -1]),
    ]

    @Published var enabled: Bool { didSet { apply(); persist() } }
    @Published private(set) var gains: [Float]
    @Published var preamp: Float { didSet { apply(); persist() } }
    /// The preset the gains came from, or "Custom" once a slider moved.
    @Published private(set) var presetName: String

    private weak var unit: AVAudioUnitEQ?
    private let store = "mix.eq"

    private struct Saved: Codable {
        var enabled: Bool
        var gains: [Float]
        var preamp: Float
        var preset: String
    }

    init() {
        var s = Saved(enabled: false, gains: Array(repeating: 0, count: 10), preamp: 0, preset: "Flat")
        if let d = UserDefaults.standard.data(forKey: store), let saved = try? JSONDecoder().decode(Saved.self, from: d),
           saved.gains.count == 10 {
            s = saved
        }
        enabled = s.enabled
        gains = s.gains
        preamp = s.preamp
        presetName = s.preset
    }

    /// Sets up the player's EQ unit: one peaking band per slider, an octave wide.
    func attach(_ eq: AVAudioUnitEQ) {
        unit = eq
        for (i, band) in eq.bands.enumerated() where i < Self.frequencies.count {
            band.filterType = .parametric
            band.frequency = Self.frequencies[i]
            band.bandwidth = 1.0
            band.bypass = false
        }
        apply()
    }

    func setGain(_ value: Float, band: Int) {
        guard gains.indices.contains(band) else { return }
        gains[band] = min(Self.range.upperBound, max(Self.range.lowerBound, value))
        presetName = matchingPreset() ?? "Custom"
        if !enabled { enabled = true } else { apply(); persist() }
    }

    func select(_ p: Preset) {
        gains = p.gains
        presetName = p.name
        if !enabled && p.name != "Flat" { enabled = true } else { apply(); persist() }
    }

    func reset() {
        gains = Array(repeating: 0, count: 10)
        preamp = 0
        presetName = "Flat"
        apply()
        persist()
    }

    /// The gain the unit actually runs at: the preamp, less the headroom the loudest boost needs.
    var effectivePreamp: Float {
        let boost = max(0, gains.max() ?? 0)
        return preamp - boost * 0.6
    }

    private func matchingPreset() -> String? {
        Self.presets.first { $0.gains == gains }?.name
    }

    private func apply() {
        guard let unit else { return }
        unit.bypass = !enabled
        for (i, band) in unit.bands.enumerated() where i < gains.count {
            band.gain = gains[i]
        }
        unit.globalGain = enabled ? effectivePreamp : 0
    }

    private func persist() {
        let s = Saved(enabled: enabled, gains: gains, preamp: preamp, preset: presetName)
        if let d = try? JSONEncoder().encode(s) { UserDefaults.standard.set(d, forKey: store) }
    }
}
