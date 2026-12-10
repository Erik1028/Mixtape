import AVFoundation
import Combine
import MediaPlayer
import UIKit

/// Where the playing song is. Its own object, ticking a few times a second, so only the views that show the time
/// redraw with it.
@MainActor
final class PlaybackClock: ObservableObject {
    @Published var position: Double = 0
    @Published var duration: Double = 0
}

/// The player: AVAudioEngine with one AVAudioPlayerNode, through the 10-band EQ, into the main mixer (whose
/// volume is the app's volume). A song is played by scheduling a segment of its file from a frame; pausing,
/// seeking and resuming all stop the node and schedule again, so the position is always "segment start + what
/// the node has played". Plays on with the screen locked (AVAudioSession .playback; LiveContainer's host app
/// declares the audio background mode) and answers the lock screen, Control Center and headphone buttons.
@MainActor
final class Player: ObservableObject {
    @Published private(set) var current: Track?
    @Published private(set) var isPlaying = false
    @Published private(set) var queue: [String] = []       // song ids in play order
    @Published private(set) var index = 0                  // the playing song's place in `queue`
    @Published private(set) var shuffle = false
    @Published private(set) var repeatMode: RepeatMode = .off
    @Published var volume: Float = 1 {
        didSet {
            engine.mainMixerNode.outputVolume = volume
            scheduleStateSave()
        }
    }
    /// The last thing that went wrong (a file that would not open, no audio output). Views may show it.
    @Published var lastError: String?

    let clock = PlaybackClock()
    let eqUnit = AVAudioUnitEQ(numberOfBands: 10)

    private let library: LibraryStore
    private let spectrum: SpectrumModel
    private let engine = AVAudioEngine()
    private let node = AVAudioPlayerNode()
    private var file: AVAudioFile?
    private var format: AVAudioFormat?
    private var segmentStart: AVAudioFramePosition = 0
    private var pausedFrame: AVAudioFramePosition = 0
    private var generation = 0
    private var counted = false
    private var failures = 0
    private var baseQueue: [String] = []                   // the unshuffled order, to go back to
    private var ticker: AnyCancellable?
    private var bag = Set<AnyCancellable>()
    private var ticks = 0
    private var stateSave: DispatchWorkItem?
    private var resumeAfterInterruption = false
    private var tapInstalled = false

    init(library: LibraryStore, spectrum: SpectrumModel, equalizer: Equalizer) {
        self.library = library
        self.spectrum = spectrum
        engine.attach(node)
        engine.attach(eqUnit)
        let start = AVAudioFormat(standardFormatWithSampleRate: 44_100, channels: 2)
        engine.connect(node, to: eqUnit, format: start)
        engine.connect(eqUnit, to: engine.mainMixerNode, format: start)
        format = start
        equalizer.attach(eqUnit)
        installTap()

        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .default, options: [])
        observeSystem()
        setUpRemoteCommands()
        restoreState()
    }

    // MARK: - What plays

    var currentID: String? { queue.indices.contains(index) ? queue[index] : nil }
    var upNext: [String] { queue.indices.contains(index) ? Array(queue[(index + 1)...]) : [] }
    var hasQueue: Bool { !queue.isEmpty }

    /// Plays these songs from `startAt`. `shuffled`: shuffle them (a random first song when `startAt` is nil).
    func play(_ ids: [String], startAt: Int? = nil, shuffled: Bool = false) {
        guard !ids.isEmpty else { return }
        let start = min(max(0, startAt ?? 0), ids.count - 1)
        baseQueue = ids
        if shuffled { shuffle = true }
        if shuffle {
            var rest = ids
            let first = (shuffled && startAt == nil) ? rest.remove(at: Int.random(in: rest.indices)) : rest.remove(at: start)
            rest.shuffle()
            queue = [first] + rest
            index = 0
        } else {
            queue = ids
            index = start
        }
        failures = 0
        load(index, autoplay: true)
        scheduleStateSave()
    }

    /// Puts songs right after the playing one.
    func playNext(_ ids: [String]) {
        guard !ids.isEmpty else { return }
        if queue.isEmpty { play(ids); return }
        queue.insert(contentsOf: ids, at: min(queue.count, index + 1))
        if shuffle { baseQueue += ids }
        scheduleStateSave()
    }

    /// Puts songs at the end of the queue.
    func addToQueue(_ ids: [String]) {
        guard !ids.isEmpty else { return }
        if queue.isEmpty { play(ids); return }
        queue += ids
        if shuffle { baseQueue += ids }
        scheduleStateSave()
    }

    /// Jumps to a place in the queue.
    func jump(to i: Int) {
        guard queue.indices.contains(i) else { return }
        failures = 0
        load(i, autoplay: true)
    }

    /// Takes songs out of Up Next (offsets count from the song after the playing one).
    func removeUpNext(at offsets: IndexSet) {
        let absolute = offsets.map { $0 + index + 1 }.filter { queue.indices.contains($0) }.sorted(by: >)
        for i in absolute {
            let id = queue.remove(at: i)
            if shuffle, let b = baseQueue.lastIndex(of: id) { baseQueue.remove(at: b) }
        }
        scheduleStateSave()
    }

    /// Reorders Up Next (offsets count from the song after the playing one).
    func moveUpNext(from source: IndexSet, to destination: Int) {
        guard queue.indices.contains(index) else { return }
        var next = upNext
        let moving = source.sorted().compactMap { next.indices.contains($0) ? next[$0] : nil }
        let before = source.filter { $0 < destination }.count
        for o in source.sorted(by: >) where next.indices.contains(o) { next.remove(at: o) }
        next.insert(contentsOf: moving, at: max(0, min(next.count, destination - before)))
        queue = Array(queue[...index]) + next
        scheduleStateSave()
    }

    /// Empties Up Next (the playing song stays).
    func clearUpNext() {
        guard queue.indices.contains(index) else { return }
        queue = [queue[index]]
        baseQueue = queue
        scheduleStateSave()
    }

    /// Songs left the library: they leave the queue too.
    func forget(_ ids: [String]) {
        let gone = Set(ids)
        guard queue.contains(where: { gone.contains($0) }) else { return }
        let playingGone = currentID.map { gone.contains($0) } ?? false
        let wasPlaying = isPlaying
        let before = queue[..<min(index, queue.count)].filter { !gone.contains($0) }.count
        queue.removeAll { gone.contains($0) }
        baseQueue.removeAll { gone.contains($0) }
        if queue.isEmpty { stop(); return }
        if playingGone {
            index = min(before, queue.count - 1)
            load(index, autoplay: wasPlaying)
        } else {
            index = before
        }
        scheduleStateSave()
    }

    // MARK: - Transport

    func togglePlayPause() { isPlaying ? pause() : resume() }

    func resume() {
        guard current != nil else {
            if !queue.isEmpty { load(index, autoplay: true) }
            return
        }
        if !isPlaying { startPlayback() }
    }

    func pause() {
        guard isPlaying else { return }
        pausedFrame = currentFrame()
        stopNode()
        isPlaying = false
        clock.position = seconds(pausedFrame)
        stopTicker()
        engine.pause()
        updateNowPlaying()
        saveState()
    }

    /// Stops and forgets the queue.
    func stop() {
        stopNode()
        isPlaying = false
        stopTicker()
        engine.pause()
        queue = []
        baseQueue = []
        index = 0
        current = nil
        file = nil
        pausedFrame = 0
        clock.position = 0
        clock.duration = 0
        spectrum.reset()
        MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
        saveState()
    }

    func next() { advance(auto: false) }

    /// Back to the start of the song, or (in its first three seconds) to the song before.
    func previous() {
        if seconds(currentFrame()) > 3 || index == 0 {
            if index == 0, repeatMode == .all, seconds(currentFrame()) <= 3, queue.count > 1 {
                load(queue.count - 1, autoplay: isPlaying)
            } else {
                seek(to: 0)
            }
            return
        }
        load(index - 1, autoplay: isPlaying)
    }

    func seek(to time: Double) {
        guard let file else { return }
        let f = frame(for: time, in: file)
        if isPlaying {
            stopNode()
            if f >= file.length { advance(auto: true); return }
            schedule(from: f)
            node.play()
        } else {
            pausedFrame = f
        }
        clock.position = seconds(f)
        updateNowPlaying()
        scheduleStateSave()
    }

    func setShuffle(_ on: Bool) {
        guard on != shuffle else { return }
        shuffle = on
        guard !queue.isEmpty, let cur = currentID else { return }
        if on {
            baseQueue = queue
            var rest = queue
            rest.remove(at: index)
            rest.shuffle()
            queue = [cur] + rest
            index = 0
        } else {
            queue = baseQueue.isEmpty ? queue : baseQueue
            index = queue.firstIndex(of: cur) ?? 0
        }
        updateNowPlaying()
        scheduleStateSave()
    }

    func cycleRepeat() {
        switch repeatMode {
        case .off: repeatMode = .all
        case .all: repeatMode = .one
        case .one: repeatMode = .off
        }
        scheduleStateSave()
    }

    func setRepeat(_ mode: RepeatMode) {
        repeatMode = mode
        scheduleStateSave()
    }

    // MARK: - Loading and scheduling

    private func load(_ i: Int, autoplay: Bool, at time: Double = 0) {
        guard queue.indices.contains(i) else { return }
        stopNode()
        index = i
        guard let t = library.track(queue[i]) else {
            skipBroken("That song is no longer in the library", autoplay: autoplay)
            return
        }
        do {
            let f = try AVAudioFile(forReading: library.fileURL(t))
            reconnect(for: f.processingFormat)
            file = f
            current = t
            counted = false
            clock.duration = Double(f.length) / f.processingFormat.sampleRate
            pausedFrame = frame(for: time, in: f)
            clock.position = seconds(pausedFrame)
            lastError = nil
            failures = 0
            if autoplay {
                startPlayback()
            } else {
                isPlaying = false
                updateNowPlaying()
            }
        } catch {
            current = t
            skipBroken("\u{201C}\(t.displayTitle)\u{201D} could not be opened", autoplay: autoplay)
        }
    }

    /// A song that cannot play: say so and go on to the next, unless every song in the queue failed.
    private func skipBroken(_ message: String, autoplay: Bool) {
        lastError = message
        failures += 1
        file = nil
        isPlaying = false
        stopTicker()
        if autoplay, failures < queue.count, index + 1 < queue.count || repeatMode == .all {
            let nextIndex = index + 1 < queue.count ? index + 1 : 0
            load(nextIndex, autoplay: true)
        } else {
            updateNowPlaying()
        }
    }

    private func startPlayback() {
        guard let file else { return }
        do {
            try AVAudioSession.sharedInstance().setActive(true)
        } catch {
            // another app holds the audio (a call): try anyway, the engine says no if it cannot
        }
        if !engine.isRunning {
            do {
                engine.prepare()
                try engine.start()
            } catch {
                lastError = "No audio output is available"
                isPlaying = false
                updateNowPlaying()
                return
            }
        }
        if pausedFrame >= file.length { pausedFrame = 0 }
        schedule(from: pausedFrame)
        node.play()
        isPlaying = true
        startTicker()
        updateNowPlaying()
    }

    /// The node plays the file's own format (it cannot convert); the mixer after the EQ converts to the output.
    private func reconnect(for fmt: AVAudioFormat) {
        if let format, format.sampleRate == fmt.sampleRate, format.channelCount == fmt.channelCount { return }
        let wasRunning = engine.isRunning
        if wasRunning { engine.stop() }
        removeTap()
        engine.disconnectNodeOutput(node)
        engine.disconnectNodeOutput(eqUnit)
        engine.connect(node, to: eqUnit, format: fmt)
        engine.connect(eqUnit, to: engine.mainMixerNode, format: fmt)
        format = fmt
        installTap()
        engine.mainMixerNode.outputVolume = volume
        if wasRunning {
            engine.prepare()
            try? engine.start()
        }
    }

    private func schedule(from frame: AVAudioFramePosition) {
        guard let file else { return }
        let start = max(0, min(frame, file.length))
        segmentStart = start
        let remaining = file.length - start
        guard remaining > 0 else { return }
        generation &+= 1
        let gen = generation
        node.scheduleSegment(file, startingFrame: start, frameCount: AVAudioFrameCount(remaining), at: nil,
                             completionCallbackType: .dataPlayedBack) { @Sendable [weak self] _ in
            Task { @MainActor in self?.segmentFinished(gen) }
        }
    }

    /// Stops the node; the stop fires the old segment's completion, which the generation bump makes it ignore.
    private func stopNode() {
        generation &+= 1
        node.stop()
    }

    private func segmentFinished(_ gen: Int) {
        guard gen == generation, isPlaying else { return }
        if !counted, let id = currentID { counted = true; library.notePlayed(id) }
        if repeatMode == .one {
            pausedFrame = 0
            schedule(from: 0)
            node.play()
            updateNowPlaying()
            return
        }
        advance(auto: true)
    }

    /// The next song. `auto`: the last one ended by itself (at the end of the queue the player stops).
    private func advance(auto: Bool) {
        guard !queue.isEmpty else { return }
        let keepPlaying = auto || isPlaying
        if index + 1 < queue.count {
            failures = 0
            load(index + 1, autoplay: keepPlaying)
        } else if repeatMode == .all || (!auto && queue.count > 1) {
            if shuffle, auto {
                let cur = queue[index]
                var rest = queue
                rest.shuffle()
                if rest.first == cur, rest.count > 1 { rest.swapAt(0, rest.count - 1) }
                queue = rest
            }
            failures = 0
            load(0, autoplay: keepPlaying && (repeatMode == .all || !auto))
        } else {
            // the end of the queue: stop at the top of the last song
            stopNode()
            isPlaying = false
            pausedFrame = 0
            clock.position = 0
            stopTicker()
            engine.pause()
            updateNowPlaying()
            saveState()
        }
    }

    // MARK: - Time

    private func frame(for time: Double, in f: AVAudioFile) -> AVAudioFramePosition {
        let fr = AVAudioFramePosition((max(0, time) * f.processingFormat.sampleRate).rounded())
        return min(fr, f.length)
    }

    private func seconds(_ frame: AVAudioFramePosition) -> Double {
        guard let file else { return 0 }
        return Double(frame) / file.processingFormat.sampleRate
    }

    private func currentFrame() -> AVAudioFramePosition {
        guard let file else { return 0 }
        guard isPlaying, let nodeTime = node.lastRenderTime, nodeTime.isSampleTimeValid,
              let playerTime = node.playerTime(forNodeTime: nodeTime) else { return pausedFrame }
        return min(file.length, segmentStart + max(0, playerTime.sampleTime))
    }

    var position: Double { seconds(currentFrame()) }

    private func startTicker() {
        guard ticker == nil else { return }
        ticker = Timer.publish(every: 0.25, on: .main, in: .common).autoconnect().sink { [weak self] _ in
            self?.tick()
        }
    }

    private func stopTicker() {
        ticker?.cancel()
        ticker = nil
    }

    private func tick() {
        guard isPlaying else { return }
        let pos = seconds(currentFrame())
        clock.position = pos
        // counted as played at half the song or four minutes in, as the PC app counts
        if !counted, clock.duration > 0, pos >= min(clock.duration * 0.5, 240), let id = currentID {
            counted = true
            library.notePlayed(id)
        }
        ticks += 1
        if ticks % 40 == 0 { saveState() }
    }

    // MARK: - Spectrum tap

    private func installTap() {
        guard !tapInstalled else { return }
        let analyzer = spectrum.analyzer
        let model = spectrum
        eqUnit.installTap(onBus: 0, bufferSize: 2048, format: nil, block: Player.makeTap(analyzer, model))
        tapInstalled = true
    }

    private func removeTap() {
        guard tapInstalled else { return }
        eqUnit.removeTap(onBus: 0)
        tapInstalled = false
    }

    /// Built outside the main actor: the block runs on the audio thread.
    nonisolated private static func makeTap(_ analyzer: SpectrumAnalyzer, _ model: SpectrumModel) -> AVAudioNodeTapBlock {
        return { @Sendable buffer, _ in
            guard let bands = analyzer.process(buffer) else { return }
            Task { @MainActor in model.push(bands) }
        }
    }

    // MARK: - The system: interruptions, headphones, the lock screen

    private func observeSystem() {
        let nc = NotificationCenter.default
        nc.publisher(for: AVAudioSession.interruptionNotification)
            .receive(on: DispatchQueue.main)
            .sink { [weak self] note in self?.interrupted(note) }
            .store(in: &bag)
        nc.publisher(for: AVAudioSession.routeChangeNotification)
            .receive(on: DispatchQueue.main)
            .sink { [weak self] note in self?.routeChanged(note) }
            .store(in: &bag)
        nc.publisher(for: .AVAudioEngineConfigurationChange, object: engine)
            .receive(on: DispatchQueue.main)
            .sink { [weak self] _ in self?.engineChanged() }
            .store(in: &bag)
        nc.publisher(for: AVAudioSession.mediaServicesWereResetNotification)
            .receive(on: DispatchQueue.main)
            .sink { [weak self] _ in self?.engineChanged() }
            .store(in: &bag)
    }

    private func interrupted(_ note: Notification) {
        guard let raw = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
              let type = AVAudioSession.InterruptionType(rawValue: raw) else { return }
        switch type {
        case .began:
            resumeAfterInterruption = isPlaying
            if isPlaying { pause() }
        case .ended:
            let optRaw = note.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0
            if resumeAfterInterruption, AVAudioSession.InterruptionOptions(rawValue: optRaw).contains(.shouldResume) {
                resume()
            }
            resumeAfterInterruption = false
        @unknown default:
            break
        }
    }

    private func routeChanged(_ note: Notification) {
        guard let raw = note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt,
              let reason = AVAudioSession.RouteChangeReason(rawValue: raw) else { return }
        // headphones pulled out: pause, as every player does
        if reason == .oldDeviceUnavailable, isPlaying { pause() }
    }

    /// The output changed under the engine (a new route, another sample rate): start it again where we were.
    private func engineChanged() {
        let wasPlaying = isPlaying
        let at = currentFrame()
        stopNode()
        isPlaying = false
        stopTicker()
        pausedFrame = at
        if wasPlaying { startPlayback() }
    }

    private func setUpRemoteCommands() {
        let rc = MPRemoteCommandCenter.shared()
        rc.playCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.resume() }
            return .success
        }
        rc.pauseCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.pause() }
            return .success
        }
        rc.togglePlayPauseCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.togglePlayPause() }
            return .success
        }
        rc.nextTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.next() }
            return .success
        }
        rc.previousTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor in self?.previous() }
            return .success
        }
        rc.changePlaybackPositionCommand.addTarget { [weak self] event in
            guard let e = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
            let t = e.positionTime
            Task { @MainActor in self?.seek(to: t) }
            return .success
        }
        rc.skipForwardCommand.isEnabled = false
        rc.skipBackwardCommand.isEnabled = false
    }

    private var artworkFor: String?
    private var nowPlayingArt: MPMediaItemArtwork?

    private func updateNowPlaying() {
        guard let t = current else {
            MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
            return
        }
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: t.displayTitle,
            MPMediaItemPropertyArtist: t.displayArtist,
            MPMediaItemPropertyAlbumTitle: t.displayAlbum,
            MPMediaItemPropertyPlaybackDuration: clock.duration,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: seconds(currentFrame()),
            MPNowPlayingInfoPropertyPlaybackRate: isPlaying ? 1.0 : 0.0,
            MPNowPlayingInfoPropertyDefaultPlaybackRate: 1.0,
            MPNowPlayingInfoPropertyPlaybackQueueIndex: index,
            MPNowPlayingInfoPropertyPlaybackQueueCount: queue.count,
            MPNowPlayingInfoPropertyMediaType: MPNowPlayingInfoMediaType.audio.rawValue,
        ]
        if artworkFor == t.id, let art = nowPlayingArt {
            info[MPMediaItemPropertyArtwork] = art
        }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
        if artworkFor != t.id {
            artworkFor = t.id
            nowPlayingArt = nil
            if t.hasArtwork {
                let id = t.id
                Task { @MainActor [weak self] in
                    guard let img = await ArtworkStore.shared.image(id, pixels: 600) else { return }
                    guard let self, self.current?.id == id else { return }
                    self.nowPlayingArt = Player.artwork(img)
                    self.updateNowPlaying()
                }
            }
        }
    }

    /// Built outside the main actor: the system asks for the picture on its own queue.
    nonisolated private static func artwork(_ image: UIImage) -> MPMediaItemArtwork {
        MPMediaItemArtwork(boundsSize: image.size) { _ in image }
    }

    // MARK: - Remembering where we were

    private struct SavedState: Codable {
        var queue: [String]
        var baseQueue: [String]
        var index: Int
        var position: Double
        var shuffle: Bool
        var repeatMode: RepeatMode
        var volume: Float
    }

    private let stateKey = "mix.player"

    private func scheduleStateSave() {
        stateSave?.cancel()
        let w = DispatchWorkItem { [weak self] in
            Task { @MainActor in self?.saveState() }
        }
        stateSave = w
        DispatchQueue.main.asyncAfter(deadline: .now() + 1.0, execute: w)
    }

    /// The queue, the song and the place in it, so the next launch picks up where this one left off (paused).
    func saveState() {
        let s = SavedState(queue: queue, baseQueue: baseQueue, index: index, position: seconds(currentFrame()),
                           shuffle: shuffle, repeatMode: repeatMode, volume: volume)
        if let d = try? JSONEncoder().encode(s) { UserDefaults.standard.set(d, forKey: stateKey) }
    }

    private func restoreState() {
        guard let d = UserDefaults.standard.data(forKey: stateKey),
              let s = try? JSONDecoder().decode(SavedState.self, from: d) else { return }
        volume = s.volume
        engine.mainMixerNode.outputVolume = s.volume
        shuffle = s.shuffle
        repeatMode = s.repeatMode
        let known = s.queue.filter { library.track($0) != nil }
        guard !known.isEmpty else { return }
        queue = known
        baseQueue = s.baseQueue.filter { library.track($0) != nil }
        let i = min(max(0, s.index), known.count - 1)
        load(i, autoplay: false, at: s.position)
    }
}
