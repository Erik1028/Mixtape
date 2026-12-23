import AVFoundation

/// One of the player's two decks: a player node that plays one song file, a fader and a levelling stage, into the
/// deck's own input of the decks' sub-mixer.
///
///     node (the file's own format) -> fader (a mixer: converts to the mix format) -> trim (EQ) -> sub-mixer
///
/// The node cannot convert, so it is connected with each file's processing format; the fader is a mixer, so it
/// converts to the mix format, which lets songs of different sample rates follow and overlap each other. The
/// fader's output volume is the crossfade ramp. Volume levelling cuts go through the node's volume on the fader's
/// input; boosts through the trim EQ's global gain, because a mixer volume cannot go above 1.
///
/// A song plays as one scheduled segment of its file from a frame. Pausing and seeking stop the node and schedule
/// again, so the position is always "segment start + what the node has played since it started".
@MainActor
final class Deck {
    let node = AVAudioPlayerNode()
    let fader = AVAudioMixerNode()
    let trim = AVAudioUnitEQ(numberOfBands: 1)
    /// The sub-mixer input this deck plays into.
    let bus: AVAudioNodeBus
    /// The scheduled segment played out to its end (called on the main actor). A segment the deck stopped or
    /// replaced since never gets here: every stop and every schedule moves `generation` on, and the completion of
    /// an older one is dropped.
    var onFinish: ((Deck) -> Void)?

    private(set) var file: AVAudioFile?
    private(set) var track: Track?
    /// The volume levelling gain this deck applies, dB.
    private(set) var levelDB: Double = 0
    /// Where the song stands while the node is not playing (paused, or loaded and waiting), in file frames.
    var pausedFrame: AVAudioFramePosition = 0

    private var segmentStart: AVAudioFramePosition = 0
    /// The last position the node reported, for the moments it reports none (the engine stopped under it).
    private var lastFrame: AVAudioFramePosition = 0
    private var generation = 0
    /// The node was told to play (now or at a booked time) and not stopped since. The node's own isPlaying goes off
    /// when the system stops the engine under it; the song then stands where it was last seen, not where it started.
    private(set) var started = false
    private var nodeFormat: AVAudioFormat?

    init(bus: AVAudioNodeBus) {
        self.bus = bus
        // the trim is only a gain stage: its one band stays out of the way
        for band in trim.bands { band.bypass = true }
        trim.globalGain = 0
    }

    // MARK: - The file

    var isLoaded: Bool { file != nil }
    var length: AVAudioFramePosition { file?.length ?? 0 }
    var sampleRate: Double {
        let r = file?.processingFormat.sampleRate ?? 0
        return r > 0 ? r : 44_100
    }
    /// The song's length, seconds.
    var duration: Double { Double(length) / sampleRate }
    /// Where the song is, seconds.
    var position: Double { seconds(frameNow()) }

    func seconds(_ frame: AVAudioFramePosition) -> Double { Double(frame) / sampleRate }

    func frame(for time: Double) -> AVAudioFramePosition {
        guard time.isFinite, time > 0, length > 0 else { return 0 }
        let f = (min(time, duration) * sampleRate).rounded()
        return min(length, AVAudioFramePosition(f))
    }

    // MARK: - The graph

    func attach(to engine: AVAudioEngine) {
        engine.attach(node)
        engine.attach(fader)
        engine.attach(trim)
    }

    /// Fader -> trim -> the sub-mixer, in the mix format. The node is connected per file (`load`); until the first
    /// file it is connected in the mix format, so the graph is whole from the start.
    func connectOutput(in engine: AVAudioEngine, to mix: AVAudioMixerNode, format: AVAudioFormat) {
        if nodeFormat == nil {
            engine.connect(node, to: fader, format: format)
            nodeFormat = format
        }
        engine.connect(fader, to: trim, format: format)
        engine.connect(trim, to: mix, fromBus: 0, toBus: bus, format: format)
    }

    /// Opens a song on this deck, stopped, at `time` seconds. The node is connected again only when the file's
    /// rate or channel count differs from the last one's; that is allowed while the engine runs because the
    /// connection ends in a mixer (the fader), and the other deck plays on undisturbed.
    func load(_ f: AVAudioFile, track t: Track, in engine: AVAudioEngine, at time: Double = 0) {
        stop()
        let fmt = f.processingFormat
        if nodeFormat?.sampleRate != fmt.sampleRate || nodeFormat?.channelCount != fmt.channelCount {
            engine.connect(node, to: fader, format: fmt)
            nodeFormat = fmt
        }
        file = f
        track = t
        let start = frame(for: time)
        pausedFrame = start
        segmentStart = start
        lastFrame = start
        fader.outputVolume = 1
    }

    /// Empties the deck: stopped, no song, the fader back up.
    func clear() {
        stop()
        file = nil
        track = nil
        pausedFrame = 0
        segmentStart = 0
        lastFrame = 0
        fader.outputVolume = 1
    }

    // MARK: - Playing

    /// Stops the node. The stop fires the old segment's completion, which the generation bump makes it ignore.
    func stop() {
        generation &+= 1
        started = false
        node.stop()
    }

    /// Schedules the song from `frame` to its end. The node is left as it is: a stopped node waits for play() or
    /// play(at:).
    func schedule(from frame: AVAudioFramePosition) {
        guard let file else { return }
        let start = max(0, min(frame, file.length))
        segmentStart = start
        pausedFrame = start
        lastFrame = start
        generation &+= 1
        let remaining = file.length - start
        guard remaining > 0 else { return }
        let gen = generation
        let count = AVAudioFrameCount(min(remaining, AVAudioFramePosition(UInt32.max)))
        node.scheduleSegment(file, startingFrame: start, frameCount: count, at: nil,
                             completionCallbackType: .dataPlayedBack) { @Sendable [weak self] _ in
            // an audio thread: hop to the main actor, where the generation says whether this is still news
            Task { @MainActor in self?.finished(gen) }
        }
    }

    /// Plays from `frame` now. Stopped first, so the node's own clock starts again from zero (a node that ran out
    /// of data keeps counting, and the position would run past the segment).
    func play(from frame: AVAudioFramePosition) {
        stop()
        schedule(from: frame)
        start()
    }

    /// Starts the scheduled segment, now or at a booked host time.
    func start(at time: AVAudioTime? = nil) {
        started = true
        if let time { node.play(at: time) } else { node.play() }
    }

    private func finished(_ gen: Int) {
        guard gen == generation else { return }
        onFinish?(self)
    }

    /// The file frame the node is playing now.
    func frameNow() -> AVAudioFramePosition {
        guard let file else { return 0 }
        guard node.isPlaying else { return started ? lastFrame : pausedFrame }
        guard let nt = node.lastRenderTime, nt.isSampleTimeValid,
              let pt = node.playerTime(forNodeTime: nt) else { return lastFrame }
        let f = min(file.length, segmentStart + max(0, pt.sampleTime))
        lastFrame = f
        return f
    }

    /// The node has begun playing its segment (a start booked with play(at:) has come).
    var hasStarted: Bool {
        guard file != nil, node.isPlaying, let nt = node.lastRenderTime, nt.isSampleTimeValid,
              let pt = node.playerTime(forNodeTime: nt) else { return false }
        return pt.sampleTime >= 0
    }

    /// The node has rendered the whole segment (what is left is in the output's buffers).
    var atEnd: Bool { file != nil && node.isPlaying && frameNow() >= length }

    /// The host time the sample after the segment's last one renders at: when the next song starts to follow this
    /// one gaplessly. From the node's last render (its host time and its player time) plus the frames still to go
    /// at the file's rate, so it holds whatever the other deck's rate is. `outputTime` (the output's last render)
    /// stands in for the same render cycle if the node's own time carries no host time. Nil when the node is not
    /// running yet or has nothing left.
    func endHostTime(outputTime: AVAudioTime?) -> UInt64? {
        guard file != nil, node.isPlaying, let nt = node.lastRenderTime, nt.isSampleTimeValid,
              let pt = node.playerTime(forNodeTime: nt), pt.sampleTime >= 0, pt.sampleRate > 0 else { return nil }
        let left = Double(length - segmentStart - pt.sampleTime)
        guard left > 0 else { return nil }
        let host: UInt64
        if nt.isHostTimeValid {
            host = nt.hostTime
        } else if let out = outputTime, out.isHostTimeValid {
            host = out.hostTime
        } else {
            return nil
        }
        return host + AVAudioTime.hostTime(forSeconds: left / pt.sampleRate)
    }

    // MARK: - Level

    /// Volume levelling: a cut lowers the node's volume on the fader's input, a boost raises the trim's gain.
    /// The listener's own volume is the main mixer's and stays apart from both.
    func setLevel(_ db: Double) {
        let g = db.isFinite ? db : 0
        levelDB = g
        node.volume = g < 0 ? Float(pow(10, g / 20)) : 1
        trim.globalGain = g > 0 ? Float(g) : 0
    }
}
