import Foundation
import AVFoundation
import Accelerate
import Combine

/// What a measurement found: the integrated loudness in LUFS and the sample peak (linear, 1.0 = full scale).
struct LoudnessResult: Sendable {
    let loudness: Double
    let peak: Double
}

/// Measures a file's integrated loudness the way ITU-R BS.1770 / EBU R128 define it: K-weighting (a high shelf
/// and a high pass), the mean square of every 400 ms block (blocks start every 100 ms), the blocks below -70 LUFS
/// left out, then the blocks more than 10 LU under what is left left out too. Decodes in chunks with AVAudioFile
/// and filters with vDSP, so memory stays small and a song takes a fraction of its length. Synchronous: run it
/// off the main thread. Gives up (nil) when its task is cancelled or the file cannot be read at all.
enum LoudnessMeter {
    static func measure(_ url: URL) -> LoudnessResult? {
        guard let file = try? AVAudioFile(forReading: url) else { return nil }
        let format = file.processingFormat
        let rate = format.sampleRate
        let channels = Int(format.channelCount)
        guard rate > 0, channels > 0, file.length > 0 else { return nil }
        let capacity = 65_536
        guard let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(capacity)),
              let setup = kWeighting(rate) else { return nil }
        defer { vDSP_biquad_DestroySetup(setup) }

        let weights = channelWeights(channels)
        let step = max(1, Int((rate * 0.1).rounded()))        // 100 ms: a quarter of a block
        // each channel's filter memory (2 sections: 2 * 2 + 2 values), kept from one chunk to the next
        var delays = [[Float]](repeating: [Float](repeating: 0, count: 6), count: channels)
        var filtered = [Float](repeating: 0, count: channels * capacity)
        var partial = [Double](repeating: 0, count: channels)  // the running step's sum of squares, per channel
        var filled = 0                                         // frames in the running step
        var steps: [Double] = []                               // each whole step's weighted mean square
        steps.reserveCapacity(Int(Double(file.length) / Double(step)) + 2)
        var peak: Float = 0
        var decoded = 0

        while file.framePosition < file.length {
            if Task.isCancelled { return nil }
            do {
                try file.read(into: buffer)
            } catch {
                break                                          // a damaged tail: measure what was read
            }
            let frames = Int(buffer.frameLength)
            guard frames > 0, let data = buffer.floatChannelData else { break }
            decoded += frames

            filtered.withUnsafeMutableBufferPointer { out in
                guard let base = out.baseAddress else { return }
                for ch in 0..<channels {
                    // the sample peak comes from the audio itself, before the weighting
                    var m: Float = 0
                    vDSP_maxmgv(data[ch], 1, &m, vDSP_Length(frames))
                    if m > peak { peak = m }
                    delays[ch].withUnsafeMutableBufferPointer { d in
                        guard let delay = d.baseAddress else { return }
                        vDSP_biquad(setup, delay, data[ch], 1, base + ch * capacity, 1, vDSP_Length(frames))
                    }
                }

                // cut the chunk into the 100 ms steps (a step can straddle two chunks)
                var at = 0
                while at < frames {
                    let take = min(step - filled, frames - at)
                    for ch in 0..<channels where weights[ch] > 0 {
                        var sum: Float = 0
                        vDSP_svesq(base + ch * capacity + at, 1, &sum, vDSP_Length(take))
                        partial[ch] += Double(sum)
                    }
                    filled += take
                    at += take
                    if filled == step {
                        var z = 0.0
                        for ch in 0..<channels {
                            z += weights[ch] * partial[ch] / Double(step)
                            partial[ch] = 0
                        }
                        steps.append(z)
                        filled = 0
                    }
                }
            }
        }
        guard decoded > 0 else { return nil }

        // 400 ms blocks with 75 % overlap: four steps each, one block starting at every step
        var blocks: [Double] = []
        if steps.count >= 4 {
            blocks.reserveCapacity(steps.count - 3)
            for i in 0...(steps.count - 4) {
                blocks.append((steps[i] + steps[i + 1] + steps[i + 2] + steps[i + 3]) / 4)
            }
        } else if !steps.isEmpty {
            // shorter than one block: the whole of it is the one block
            blocks.append(steps.reduce(0, +) / Double(steps.count))
        }

        let samplePeak = Double(peak)
        // silence (or a sliver of a file) is stored as the floor, so it is not measured again and again
        let audible = blocks.filter { lufs($0) > -70 }
        guard !audible.isEmpty else { return LoudnessResult(loudness: -70, peak: samplePeak) }
        let relativeGate = lufs(audible.reduce(0, +) / Double(audible.count)) - 10
        let gated = audible.filter { lufs($0) > relativeGate }
        let kept = gated.isEmpty ? audible : gated
        let integrated = lufs(kept.reduce(0, +) / Double(kept.count))
        return LoudnessResult(loudness: min(10, max(-70, integrated)), peak: samplePeak)
    }

    /// A block's mean square as loudness (BS.1770's -0.691 dB offset makes a 997 Hz full-scale sine -3.01 LUFS).
    private static func lufs(_ meanSquare: Double) -> Double {
        meanSquare > 0 ? -0.691 + 10 * log10(meanSquare) : -Double.infinity
    }

    /// BS.1770's channel weights: 1 for the front channels, 1.41 (+1.5 dB) for the surrounds, nothing for the LFE.
    /// Mono and stereo files are all front; more channels are taken to be in the usual 5.1 order (L R C LFE Ls Rs).
    private static func channelWeights(_ n: Int) -> [Double] {
        guard n > 2 else { return [Double](repeating: 1, count: n) }
        return (0..<n).map { i in i == 3 ? 0 : (i >= 4 ? 1.41 : 1) }
    }

    /// The K-weighting filter for this sample rate as two biquad sections (the high shelf, then the high pass).
    /// The coefficients are worked out from the filters' analogue design, as libebur128 does, so they hold at
    /// 44.1 kHz and every other rate, not only at the 48 kHz the standard tabulates.
    private static func kWeighting(_ rate: Double) -> vDSP_biquad_Setup? {
        // stage 1: a +4 dB high shelf around 1.7 kHz (the head's acoustic effect)
        var f0 = 1681.974450955533
        var q = 0.7071752369554196
        let shelfGain = 3.999843853973347
        var k = tan(Double.pi * f0 / rate)
        let vh = pow(10, shelfGain / 20)
        let vb = pow(vh, 0.4996667741545416)
        var a0 = 1 + k / q + k * k
        let shelf: [Double] = [
            (vh + vb * k / q + k * k) / a0,
            2 * (k * k - vh) / a0,
            (vh - vb * k / q + k * k) / a0,
            2 * (k * k - 1) / a0,
            (1 - k / q + k * k) / a0,
        ]
        // stage 2: the RLB high pass at 38 Hz
        f0 = 38.13547087602444
        q = 0.5003270373238773
        k = tan(Double.pi * f0 / rate)
        a0 = 1 + k / q + k * k
        let highPass: [Double] = [1, -2, 1, 2 * (k * k - 1) / a0, (1 - k / q + k * k) / a0]
        // vDSP's order per section: b0, b1, b2, a1, a2
        let coefficients = shelf + highPass
        return vDSP_biquad_CreateSetup(coefficients, 2)
    }
}

/// How loud to play a song for Settings ▸ Volume Levelling. ReplayGain's own target (-18 LUFS) is the level every
/// song is brought to; a file's tag wins over Mixtape's own measurement, and the gain never pushes the song's peak
/// past full scale.
enum LevelGain {
    /// ReplayGain 2.0's reference loudness.
    static let reference = -18.0

    /// dB to add to this song on its own (its tag, else what was measured); nil while neither is known.
    static func track(_ t: Track) -> Double? {
        t.trackGain ?? t.loudness.map { reference - $0 }
    }

    /// dB to add to this song in album mode: the album tag, else the album's songs taken together (their
    /// loudness averaged as power, weighted by length), else the song's own gain.
    @MainActor
    static func album(_ t: Track, library: LibraryStore) -> Double? {
        if let g = t.albumGain { return g }
        guard let album = library.album(t.albumKey) else { return track(t) }
        var power = 0.0
        var seconds = 0.0
        for song in library.tracks(album.trackIDs) {
            guard let g = track(song) else { continue }
            let length = max(1, song.duration)
            power += length * pow(10, (reference - g) / 10)
            seconds += length
        }
        guard seconds > 0, power > 0 else { return track(t) }
        return reference - 10 * log10(power / seconds)
    }

    /// The gain to play this song at in this mode, dB (what Deck.setLevel takes): 0 when levelling is off or
    /// nothing is known yet. Kept between -24 dB and +12 dB, and lowered so the song's peak (when known) stays
    /// under full scale.
    @MainActor
    static func decibels(_ t: Track, mode: Levelling, library: LibraryStore) -> Double {
        let db: Double?
        switch mode {
        case .off: db = nil
        case .track: db = track(t)
        case .album: db = album(t, library: library)
        }
        guard var gain = db, gain.isFinite else { return 0 }
        if let p = t.peak, p > 0 { gain = min(gain, -20 * log10(p)) }
        return min(12, max(-24, gain))
    }

    /// The same as a linear volume factor (1 = unchanged).
    @MainActor
    static func factor(_ t: Track, mode: Levelling, library: LibraryStore) -> Float {
        Float(pow(10, decibels(t, mode: mode, library: library) / 20))
    }
}

/// Measures, in the background, the songs whose files carry no ReplayGain / Sound Check tag, so levelling knows
/// how loud they are (a song imported before Mixtape read those tags has its file asked first). One song at a time
/// at utility priority, with a breath between songs; a song is measured once (the result is kept in the library).
/// `run` is safe to call again and again (a new import, the app coming back, the setting turned on): a running
/// pass picks the new songs up on its own. `pause` stops it at once (the app going to the background), and the
/// song it was on is measured again next time.
@MainActor
final class LoudnessScanner: ObservableObject {
    static let shared = LoudnessScanner()

    @Published private(set) var isRunning = false
    /// Songs measured in this pass.
    @Published private(set) var measured = 0
    /// This pass's songs: measured ones plus the ones still waiting.
    @Published private(set) var total = 0

    private var task: Task<Void, Never>?
    private var job: Task<FoundLevels?, Never>?
    private var generation = 0
    /// Files that could not be measured: not tried again this session.
    private var failed: Set<String> = []

    private init() {}

    /// For the Settings row while it works: "Measuring loudness: 3 of 40". Empty while idle.
    var status: String {
        guard isRunning, total > 0 else { return "" }
        return "Measuring loudness: \(min(measured + 1, total)) of \(total)"
    }

    /// Songs that have neither a levelling tag nor a measurement yet.
    func waiting(in library: LibraryStore) -> Int {
        library.tracks.reduce(0) { $0 + (needsMeasuring($1) ? 1 : 0) }
    }

    func run(_ library: LibraryStore) {
        guard Prefs.shared.measureLoudness, task == nil else { return }
        generation += 1
        let gen = generation
        measured = 0
        total = 0
        task = Task { await self.work(library, gen) }
    }

    func pause() {
        generation += 1
        task?.cancel()
        task = nil
        job?.cancel()
        job = nil
        isRunning = false
    }

    private func needsMeasuring(_ t: Track) -> Bool {
        t.trackGain == nil && t.loudness == nil
    }

    private func work(_ library: LibraryStore, _ gen: Int) async {
        isRunning = true
        // What was measured waits here and goes into the library ten songs (or five seconds) at a time, and when
        // the pass ends or is paused. One song at a time would rewrite the whole library file and redraw every
        // song list once a song, thousands of times on a first scan.
        var batch: [String: FoundLevels] = [:]
        var batchStarted = Date()
        func store() {
            guard !batch.isEmpty else { return }
            let results = batch
            batch = [:]
            library.modify(each: Array(results.keys)) { t in
                guard let found = results[t.id] else { return }
                if let g = found.trackGain { t.trackGain = g }
                if let l = found.loudness { t.loudness = l }
                if t.albumGain == nil { t.albumGain = found.albumGain }
                if t.peak == nil { t.peak = found.peak }
            }
        }
        defer {
            store()
            if gen == generation {
                isRunning = false
                task = nil
                job = nil
            }
        }
        while gen == generation, !Task.isCancelled, Prefs.shared.measureLoudness {
            // an import is reading tags: let it have the phone first
            if library.importProgress != nil {
                store()
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                continue
            }
            // songs measured but not yet stored still look unmeasured in the library: they are not done again
            let todo = library.tracks.filter { needsMeasuring($0) && !failed.contains($0.id) && batch[$0.id] == nil }
            total = measured + todo.count
            guard let next = todo.first else { break }
            let id = next.id
            let url = library.fileURL(next)
            let measuring = Task.detached(priority: .utility) { await LoudnessScanner.levels(of: url) }
            job = measuring
            let result = await measuring.value
            guard gen == generation, !Task.isCancelled else { break }
            if let found = result {
                if batch.isEmpty { batchStarted = Date() }
                batch[id] = found
                measured += 1
                if batch.count >= 10 || Date().timeIntervalSince(batchStarted) >= 5 { store() }
            } else {
                failed.insert(id)
            }
            // a breath between songs, so the measuring never crowds out the screen or the player
            try? await Task.sleep(nanoseconds: 200_000_000)
        }
    }

    /// The file's own levelling tags when it has them (songs imported before Mixtape read them), else its
    /// measured loudness. Nil when the file cannot be read (or the pass was paused). Off the main actor.
    nonisolated static func levels(of url: URL) async -> FoundLevels? {
        let tags = await TagReader.gainTags(url)
        if let gain = tags.track {
            return FoundLevels(trackGain: gain, albumGain: tags.album, peak: tags.peak, loudness: nil)
        }
        guard let measured = LoudnessMeter.measure(url) else { return nil }
        return FoundLevels(trackGain: nil, albumGain: tags.album, peak: tags.peak ?? measured.peak,
                           loudness: measured.loudness)
    }
}

/// What the scanner learnt about one song: a tag's gain, or a measurement (and the tags' album gain and peak).
struct FoundLevels: Sendable {
    let trackGain: Double?
    let albumGain: Double?
    let peak: Double?
    let loudness: Double?
}
