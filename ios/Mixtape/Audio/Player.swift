import AVFoundation
import Combine
import MediaPlayer
import UIKit

/// Where the playing song is. Its own object, ticking a few times a second, so only the views that show the time
/// redraw with it. Across a change of song (gapless or crossfaded) it switches to the new song the moment that song
/// starts.
@MainActor
final class PlaybackClock: ObservableObject {
    @Published var position: Double = 0
    @Published var duration: Double = 0
}

/// The player: AVAudioEngine with two decks (Deck.swift) into a sub-mixer, then the 10-band EQ, then the main mixer
/// (whose volume is the app's volume); the spectrum taps the EQ's output.
///
/// One deck plays the song. A few seconds before its end the other deck opens the next song, and either books its
/// start on the very sample after the playing song's last one (gapless), or starts it a few seconds early under an
/// equal-power crossfade. Each deck converts its own file's format, so songs of different sample rates follow each
/// other. The sub-mixer's volume is the sleep timer's fade, so the fade carries on across a change of deck.
///
/// Plays on with the screen locked (AVAudioSession .playback; LiveContainer's host app declares the audio
/// background mode) and answers the lock screen, Control Center and headphone buttons.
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
    /// The volume levelling gain the playing song gets, dB (0 with levelling off, or nothing known about the song).
    @Published private(set) var levelGainDB: Double = 0
    /// The sleep timer: when the music stops, nil when no timer runs.
    @Published private(set) var sleepEndsAt: Date?
    /// The sleep timer stops the music at the end of the playing song.
    @Published private(set) var sleepAfterSong = false

    let clock = PlaybackClock()
    let eqUnit = AVAudioUnitEQ(numberOfBands: 10)

    /// The sleep timer's fade-out at the end, seconds.
    static let sleepFade: Double = 10
    /// How long before a song's end the next one is opened on the other deck (plus the crossfade, when there is one).
    private static let preloadLead: Double = 6
    /// How long before the end the next song's exact start is booked. Late enough that the host clock and the
    /// audio clock cannot drift apart over it, early enough that a busy main thread still makes it.
    private static let armLead: Double = 1.0
    /// A song picked by hand while another plays, with crossfading on: the old one gets out of the way this fast.
    private static let quickFade: Double = 0.3

    /// What the deck that is not playing the song is doing.
    private enum Spare {
        case idle
        case loaded      // the next song is open and scheduled, waiting to be started
        case armed       // its start is booked for the sample after the playing song's last one
        case fading      // the song before plays out its end, or fades out under the playing one
    }

    /// A crossfade under way: the playing deck fades in over `length` seconds of its own position from `from`, the
    /// other one (if it still plays) fades out from `outFrom`.
    private struct Fade {
        var from: Double
        var length: Double
        var outFrom: Float
    }

    private let library: LibraryStore
    private let spectrum: SpectrumModel
    private let prefs: Prefs
    private let engine = AVAudioEngine()
    /// The decks' sub-mixer. Its output volume is the sleep timer's fade.
    private let mix = AVAudioMixerNode()
    private let decks: [Deck]
    private var active = 0
    private var spare: Spare = .idle
    private var spareIndex = -1          // the queue place of the song on the spare deck (loaded / armed)
    private var spareID: String?
    private var spareFade: Double = 0    // its crossfade, seconds (0 = gapless)
    private var spareStartHost: UInt64 = 0
    /// Booked starts (play(at:)) keep their time. Set off for the session if one is ever seen starting early; the
    /// end-of-song callback then starts each next song (a few milliseconds of gap, never an overlap).
    private var exactStarts = true
    private var fade: Fade?
    /// Nothing to get ready for this song (no next song, it would not open, transitions off): wait for its end.
    private var preloadBlocked = false
    private var counted = false
    private var heard: Double = 0        // seconds of the playing song actually heard, for the play log
    private var lastHeardPos: Double = 0
    private var endTicks = 0
    private var failures = 0
    private var baseQueue: [String] = []                   // the unshuffled order, to go back to
    private var ticker: AnyCancellable?
    private var ramp: AnyCancellable?
    private var sleepClock: AnyCancellable?
    private var bag = Set<AnyCancellable>()
    private var ticks = 0
    private var stateSave: DispatchWorkItem?
    private var resumeAfterInterruption = false
    private var tapInstalled = false

    /// The deck playing `current`.
    private var deck: Deck { decks[active] }
    /// The other deck (see `spare`).
    private var other: Deck { decks[1 - active] }

    init(library: LibraryStore, spectrum: SpectrumModel, equalizer: Equalizer) {
        self.library = library
        self.spectrum = spectrum
        prefs = Prefs.shared
        decks = [Deck(bus: 0), Deck(bus: 1)]
        engine.attach(mix)
        engine.attach(eqUnit)
        for d in decks { d.attach(to: engine) }
        connectMix()
        equalizer.attach(eqUnit)
        for d in decks {
            d.onFinish = { [weak self] finished in self?.deckFinished(finished) }
        }

        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .default, options: [])
        observeSystem()
        observePrefs()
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
        load(index, autoplay: true, quick: true)
        scheduleStateSave()
    }

    /// Puts songs right after the playing one.
    func playNext(_ ids: [String]) {
        guard !ids.isEmpty else { return }
        if queue.isEmpty { play(ids); return }
        queue.insert(contentsOf: ids, at: min(queue.count, index + 1))
        if shuffle { baseQueue += ids }
        checkSpare()
        scheduleStateSave()
    }

    /// Puts songs at the end of the queue.
    func addToQueue(_ ids: [String]) {
        guard !ids.isEmpty else { return }
        if queue.isEmpty { play(ids); return }
        queue += ids
        if shuffle { baseQueue += ids }
        checkSpare()
        scheduleStateSave()
    }

    /// Jumps to a place in the queue.
    func jump(to i: Int) {
        guard queue.indices.contains(i) else { return }
        failures = 0
        load(i, autoplay: true, quick: true)
    }

    /// Takes songs out of Up Next (offsets count from the song after the playing one).
    func removeUpNext(at offsets: IndexSet) {
        let absolute = offsets.map { $0 + index + 1 }.filter { queue.indices.contains($0) }.sorted(by: >)
        for i in absolute {
            let id = queue.remove(at: i)
            if shuffle, let b = baseQueue.lastIndex(of: id) { baseQueue.remove(at: b) }
        }
        checkSpare()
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
        checkSpare()
        scheduleStateSave()
    }

    /// Empties Up Next (the playing song stays).
    func clearUpNext() {
        guard queue.indices.contains(index) else { return }
        queue = [queue[index]]
        // the playing song is the queue's only one now, so its place is the first; the old place would point past
        // the end, and the next song or one added after it would be read from the wrong place
        index = 0
        baseQueue = queue
        checkSpare()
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
            checkSpare()
        }
        scheduleStateSave()
    }

    // MARK: - Transport

    func togglePlayPause() { isPlaying ? pause() : resume() }

    func resume() {
        // a sleep timer that ran out while the music was paused is over
        if let end = sleepEndsAt, end <= Date() { setSleepTimer(minutes: nil) }
        // nothing on the deck (no song yet, or the song would not open and its deck was emptied): open it again,
        // which goes on to the next song that opens if it still cannot play, so Play never does nothing
        guard current != nil, deck.isLoaded else {
            if !queue.isEmpty {
                failures = 0
                load(index, autoplay: true)
            }
            return
        }
        guard !isPlaying else { return }
        if deck.isLoaded, deck.pausedFrame >= deck.length {
            // paused on the very end of the song: go on to what comes after it, not back to its top
            isPlaying = true
            activeEnded()
        } else {
            startPlayback()
        }
    }

    func pause() {
        catchUp()
        guard isPlaying else { return }
        settle()
        let f = deck.frameNow()
        noteHeard(deck.seconds(f))
        deck.stop()
        deck.pausedFrame = f
        isPlaying = false
        clock.position = deck.seconds(f)
        stopTicker()
        stopRamp()
        engine.pause()
        updateNowPlaying()
        saveState()
    }

    /// Stops and forgets the queue (and the sleep timer).
    func stop() {
        settle()
        deck.clear()
        isPlaying = false
        stopTicker()
        stopRamp()
        engine.pause()
        cancelSleep()
        queue = []
        baseQueue = []
        index = 0
        current = nil
        levelGainDB = 0
        clock.position = 0
        clock.duration = 0
        lastHeardPos = 0
        spectrum.reset()
        MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
        saveState()
    }

    // Next, Previous, a seek and queue edits act on the song the listener sees. In the moment between a booked
    // gapless start and the ticker seeing it (under a quarter second) that is still the song before, so they do not
    // catch up first: the next song made ready is called off and starts again from its top if it is still next.
    func next() { advance(auto: false) }

    /// Back to the start of the song, or (in its first three seconds) to the song before.
    func previous() {
        let pos = position
        if pos > 3 || index == 0 {
            if index == 0, repeatMode == .all, pos <= 3, queue.count > 1 {
                load(queue.count - 1, autoplay: isPlaying, quick: true)
            } else {
                // back to its top: listening to it again counts again, even if it was counted already
                newSong()
                seek(to: 0)
            }
            return
        }
        load(index - 1, autoplay: isPlaying, quick: true)
    }

    func seek(to time: Double) {
        guard deck.isLoaded else { return }
        // a crossfade or a prepared next song was planned around the old place: call them off
        settle()
        let f = deck.frame(for: time)
        if isPlaying {
            deck.stop()
            if f >= deck.length { advance(auto: true); return }
            deck.pausedFrame = f
            // through startPlayback: the system may have stopped the engine a moment before telling us, and a node
            // must not be started on a stopped engine
            startPlayback()
        } else {
            deck.pausedFrame = f
        }
        preloadBlocked = false
        endTicks = 0
        lastHeardPos = deck.seconds(f)
        clock.position = deck.seconds(f)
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
        checkSpare()
        updateNowPlaying()
        scheduleStateSave()
    }

    func cycleRepeat() {
        switch repeatMode {
        case .off: repeatMode = .all
        case .all: repeatMode = .one
        case .one: repeatMode = .off
        }
        checkSpare()
        scheduleStateSave()
    }

    func setRepeat(_ mode: RepeatMode) {
        repeatMode = mode
        checkSpare()
        scheduleStateSave()
    }

    var position: Double { deck.position }

    // MARK: - Sleep timer

    /// Stops the music in `minutes` (the last ten seconds fade out). Nil (or 0) cancels the timer, and "stop after
    /// this song" with it.
    func setSleepTimer(minutes: Int?) {
        sleepAfterSong = false
        if let m = minutes, m > 0 {
            sleepEndsAt = Date().addingTimeInterval(Double(m) * 60)
            startSleepClock()
        } else {
            sleepEndsAt = nil
            sleepClock?.cancel()
            sleepClock = nil
        }
        mix.outputVolume = sleepLevel().volume
        // "after this song" held the next song back: it may get ready again
        checkSpare()
    }

    /// Stops the music at the end of the playing song (its last ten seconds fade out); the next song waits, paused.
    func sleepAfterCurrentSong() {
        guard current != nil else { return }
        sleepEndsAt = nil
        sleepAfterSong = true
        // the next song must not start: a booked gapless start or a waiting crossfade is called off
        dropSpare()
        startSleepClock()
        mix.outputVolume = sleepLevel().volume
        if isPlaying, sleepLevel().fading { startRamp() }
    }

    // MARK: - Loading and starting

    /// Opens song `i` of the queue on the playing deck and (`autoplay`) plays it from `time`. `quick`: a change
    /// the listener asked for; with crossfading on and a song playing, the old song fades out over a moment on the
    /// other deck instead of stopping dead.
    private func load(_ i: Int, autoplay: Bool, at time: Double = 0, quick: Bool = false) {
        if let problem = openSong(i, autoplay: autoplay, at: time, quick: quick) {
            skipBroken(problem, autoplay: autoplay)
        }
    }

    /// The work of `load`. Nil when the song opened (or `i` is not in the queue), else what is wrong with it. It
    /// never calls skipBroken itself, so skipBroken can walk a long run of bad songs in a loop.
    private func openSong(_ i: Int, autoplay: Bool, at time: Double = 0, quick: Bool = false) -> String? {
        guard queue.indices.contains(i) else { return nil }
        let fadeOut = quick && autoplay && isPlaying && prefs.crossfade > 0 && deck.node.isPlaying
        let outLevel = deck.fader.outputVolume
        settle(resetFader: !fadeOut)
        if fadeOut {
            // the playing song stays where it is, on what becomes the other deck
            active = 1 - active
            spare = .fading
        }
        deck.clear()
        index = i
        guard let t = library.track(queue[i]) else {
            settle()
            return "That song is no longer in the library"
        }
        let f: AVAudioFile
        do {
            f = try AVAudioFile(forReading: library.fileURL(t))
        } catch {
            current = t
            settle()
            return "\u{201C}\(t.displayTitle)\u{201D} could not be opened"
        }
        deck.load(f, track: t, in: engine, at: time)
        current = t
        newSong()
        clock.duration = deck.duration
        clock.position = deck.seconds(deck.pausedFrame)
        lastHeardPos = clock.position
        deck.setLevel(gainDB(t, mode: prefs.levelling))
        levelGainDB = deck.levelDB
        lastError = nil
        failures = 0
        if autoplay {
            if fadeOut { deck.fader.outputVolume = 0 }
            startPlayback()
            if fadeOut, isPlaying {
                fade = Fade(from: clock.position, length: Player.quickFade, outFrom: outLevel)
                startRamp()
            } else if fadeOut {
                settle()
            }
        } else {
            isPlaying = false
            stopTicker()
            stopRamp()
            if engine.isRunning { engine.pause() }
            updateNowPlaying()
        }
        return nil
    }

    /// A song that cannot play: say so and go on to the next, unless every song in the queue failed. A loop, not
    /// a call back into load per bad song: a long run of missing songs (a folder deleted in the Files app) would
    /// otherwise nest one call per song on the main thread and could overflow its stack.
    private func skipBroken(_ message: String, autoplay: Bool) {
        var message = message
        while true {
            lastError = message
            failures += 1
            deck.clear()
            isPlaying = false
            stopTicker()
            guard autoplay, failures < queue.count, index + 1 < queue.count || repeatMode == .all else { break }
            let nextIndex = index + 1 < queue.count ? index + 1 : 0
            guard let problem = openSong(nextIndex, autoplay: true) else { return }
            message = problem
        }
        // nothing left to try: the engine stops too, or it would go on rendering silence with the session active and
        // keep the app awake in the background
        stopRamp()
        if engine.isRunning { engine.pause() }
        updateNowPlaying()
    }

    /// Plays the playing deck's song from where it stands.
    private func startPlayback() {
        guard deck.isLoaded else { return }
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
        if deck.pausedFrame >= deck.length { deck.pausedFrame = 0 }
        deck.play(from: deck.pausedFrame)
        isPlaying = true
        lastHeardPos = deck.seconds(deck.pausedFrame)
        endTicks = 0
        startTicker()
        let s = sleepLevel()
        mix.outputVolume = s.volume
        if s.fading { startRamp() }
        updateNowPlaying()
    }

    /// The next song. `auto`: the last one ended by itself (at the end of the queue the player stops).
    private func advance(auto: Bool) {
        guard !queue.isEmpty else { return }
        let keepPlaying = auto || isPlaying
        if index + 1 < queue.count {
            failures = 0
            load(index + 1, autoplay: keepPlaying, quick: !auto)
        } else if repeatMode == .all || (!auto && queue.count > 1) {
            if shuffle, auto {
                // currentID, not queue[index]: a place past the end must not trap here
                let cur = currentID
                var rest = queue
                rest.shuffle()
                if rest.first == cur, rest.count > 1 { rest.swapAt(0, rest.count - 1) }
                queue = rest
            }
            failures = 0
            load(0, autoplay: keepPlaying && (repeatMode == .all || !auto), quick: !auto)
        } else {
            // the end of the queue: stop at the top of the last song
            settle()
            deck.stop()
            deck.pausedFrame = 0
            // playing it again from its top is a new listen, which counts again
            newSong()
            isPlaying = false
            clock.position = 0
            lastHeardPos = 0
            stopTicker()
            stopRamp()
            engine.pause()
            // "stop after this song" has nothing left to do
            if sleepAfterSong { cancelSleep() }
            updateNowPlaying()
            saveState()
        }
    }

    /// A new song on the playing deck: nothing counted or heard of it yet, and a next song may be got ready.
    private func newSong() {
        counted = false
        heard = 0
        preloadBlocked = false
        endTicks = 0
    }

    // MARK: - The next song: gapless and crossfade

    /// The queue place that plays after the playing song when it ends by itself, if it is known now. A shuffled
    /// queue is shuffled again at its wrap, so its first song is not known until then.
    private func upcomingIndex() -> Int? {
        guard queue.indices.contains(index) else { return nil }
        if repeatMode == .one { return index }
        if index + 1 < queue.count { return index + 1 }
        if repeatMode == .all, !shuffle { return 0 }
        return nil
    }

    /// Near the end of the playing song: opens the next one on the other deck, books its exact start, or starts the
    /// crossfade. Called by the ticker.
    private func lookAhead() {
        // a stopped engine (the output changing; its notice is on the way) cannot start a node
        guard isPlaying, !sleepAfterSong, deck.isLoaded, engine.isRunning else { return }
        let remaining = deck.duration - deck.position
        if spare == .fading {
            // the song before has played out under this one: its deck is free again
            if fade == nil, other.atEnd || !other.node.isPlaying {
                other.clear()
                spare = .idle
            } else {
                return
            }
        }
        if spare == .idle {
            guard !preloadBlocked, remaining <= Player.preloadLead + prefs.crossfade else { return }
            preload()
        }
        if spare == .loaded {
            if spareFade > 0 {
                // too close to the end for a fade to mean anything: the end of the song starts the next one
                if remaining <= spareFade, remaining >= 0.2 { beginCrossfade(remaining) }
            } else if remaining <= Player.armLead {
                arm()
            }
        }
    }

    /// Opens the next song on the other deck, scheduled from its top and waiting.
    private func preload() {
        guard let i = upcomingIndex(), let t = library.track(queue[i]) else { preloadBlocked = true; return }
        let f: AVAudioFile
        do {
            f = try AVAudioFile(forReading: library.fileURL(t))
        } catch {
            // the end of the song takes the old road, which says what is wrong with this one
            preloadBlocked = true
            return
        }
        let overlap = crossfade(into: t, at: i, file: f)
        // gapless off and no crossfade: the next song starts after this one's end, as it always did
        guard prefs.gapless || overlap > 0 else { preloadBlocked = true; return }
        let d = other
        d.load(f, track: t, in: engine)
        d.setLevel(gainDB(t, mode: prefs.levelling))
        d.fader.outputVolume = overlap > 0 ? 0 : 1
        d.schedule(from: 0)
        // read the start into memory now, so the first buffer is there on the exact sample
        d.node.prepare(withFrameCount: 8192)
        spare = .loaded
        spareIndex = i
        spareID = t.id
        spareFade = overlap
    }

    /// How long the playing song and the next one overlap, seconds (0: they meet gaplessly). Never between
    /// consecutive songs of one album played in its order (albums that run on stay seamless), never for a song
    /// into itself, and at most half of either song.
    private func crossfade(into incoming: Track, at i: Int, file f: AVAudioFile) -> Double {
        let want = prefs.crossfade
        guard want > 0, i != index, let cur = deck.track, cur.id != incoming.id else { return 0 }
        if inAlbumOrder(cur, incoming) { return 0 }
        let nextLength = Double(f.length) / f.processingFormat.sampleRate
        let x = min(want, deck.duration / 2, nextLength / 2)
        return x >= 0.5 ? x : 0
    }

    /// `b` is the song right after `a` on their album.
    private func inAlbumOrder(_ a: Track, _ b: Track) -> Bool {
        guard a.albumKey == b.albumKey, let album = library.album(a.albumKey),
              let ia = album.trackIDs.firstIndex(of: a.id),
              let ib = album.trackIDs.firstIndex(of: b.id) else { return false }
        return ib == ia + 1
    }

    /// Books the next song's start for the sample after the playing song's last one, in host time (the one clock
    /// both decks share whatever their sample rates).
    private func arm() {
        guard exactStarts, spare == .loaded, engine.isRunning,
              let at = deck.endHostTime(outputTime: engine.outputNode.lastRenderTime) else { return }
        let now = mach_absolute_time()
        // too close to make it in time (or a time that makes no sense): the end-of-song callback starts it instead
        guard at > now + AVAudioTime.hostTime(forSeconds: 0.05),
              at < now + AVAudioTime.hostTime(forSeconds: Player.armLead + 1) else { return }
        other.node.play(at: AVAudioTime(hostTime: at))
        spare = .armed
        spareStartHost = at
    }

    /// The crossfade begins: the next song starts now under the playing one, which fades out over `length`.
    private func beginCrossfade(_ length: Double) {
        guard spare == .loaded, engine.isRunning else { return }
        other.node.play()
        promote(oldDone: false, fade: length)
    }

    /// A booked gapless start that has come: that deck's song is the playing one now.
    private func catchUp() {
        guard spare == .armed, other.hasStarted else { return }
        let now = mach_absolute_time()
        // rendering runs ahead of the clock by up to an output buffer (larger in the background), so only a start
        // far ahead of its time counts as one that was not kept
        if now + AVAudioTime.hostTime(forSeconds: 0.4) < spareStartHost {
            // it started well before its time, over the playing song: call it off, and book no more
            exactStarts = false
            dropSpare()
            preloadBlocked = false
            return
        }
        guard now >= spareStartHost else { return }
        promote(oldDone: false, fade: 0)
    }

    /// The other deck's song becomes the playing one. `oldDone`: the song before has played out and its deck is
    /// emptied now; otherwise it plays out its end, or fades out under the new one over `length` seconds.
    private func promote(oldDone: Bool, fade length: Double) {
        // the song that ends (or fades out now) counts as played if it has not yet
        countPlay(atEnd: true)
        let old = deck
        active = 1 - active
        if oldDone {
            old.clear()
            spare = .idle
        } else {
            spare = .fading
        }
        if let id = spareID {
            if queue.indices.contains(spareIndex), queue[spareIndex] == id {
                index = spareIndex
            } else if let i = queue.firstIndex(of: id) {
                index = i
            }
        }
        spareIndex = -1
        spareID = nil
        spareFade = 0
        current = deck.track
        newSong()
        clock.duration = deck.duration
        clock.position = deck.position
        lastHeardPos = clock.position
        levelGainDB = deck.levelDB
        failures = 0
        if length > 0 {
            fade = Fade(from: 0, length: length, outFrom: 1)
            startRamp()
        } else {
            fade = nil
            deck.fader.outputVolume = 1
        }
        updateNowPlaying()
        scheduleStateSave()
    }

    /// The playing song's deck played its song to the end.
    private func activeEnded() {
        guard isPlaying else { return }
        endTicks = 0
        if sleepAfterSong {
            countPlay(atEnd: true)
            sleepAtSongEnd()
            return
        }
        if spare == .armed {
            promote(oldDone: true, fade: 0)
            return
        }
        if spare == .loaded, engine.isRunning {
            // the exact start was missed (a busy moment, or too short a song): the next one starts now
            other.node.play()
            promote(oldDone: true, fade: 0)
            return
        }
        // nothing ready to take over (or no running engine to start it on): the ordinary way
        dropSpare()
        countPlay(atEnd: true)
        if repeatMode == .one {
            newSong()
            deck.pausedFrame = 0
            clock.position = 0
            startPlayback()
            return
        }
        advance(auto: true)
    }

    /// A deck's segment completion (already on the main actor and checked against the deck's generation).
    private func deckFinished(_ d: Deck) {
        if d === deck {
            activeEnded()
            return
        }
        switch spare {
        case .fading:
            // the song before has played out under the new one
            d.clear()
            spare = .idle
        case .armed:
            // a song so short it played out before the ticker saw it start: it was the playing one, and it ended
            promote(oldDone: false, fade: 0)
            activeEnded()
        case .idle, .loaded:
            break
        }
    }

    /// Calls off whatever the other deck does (a song fading out, the next song made ready) and ends a crossfade:
    /// before a pause, a seek, another song. `resetFader`: the playing deck's fader back to full.
    private func settle(resetFader: Bool = true) {
        if spare != .idle {
            other.clear()
            spare = .idle
        }
        spareIndex = -1
        spareID = nil
        spareFade = 0
        fade = nil
        if resetFader { deck.fader.outputVolume = 1 }
    }

    /// Puts away a next song that was made ready (a song still fading out plays on).
    private func dropSpare() {
        guard spare == .loaded || spare == .armed else { return }
        other.clear()
        spare = .idle
        spareIndex = -1
        spareID = nil
        spareFade = 0
    }

    /// The queue or a setting changed: a next song made ready that is no longer next is put away, and the next
    /// one may be got ready again.
    private func checkSpare() {
        preloadBlocked = false
        guard spare == .loaded || spare == .armed else { return }
        if let u = upcomingIndex(), queue[u] == spareID {
            spareIndex = u
        } else {
            dropSpare()
        }
    }

    // MARK: - Crossfade ramp and sleep fade

    private func startRamp() {
        guard ramp == nil else { return }
        ramp = Timer.publish(every: 1.0 / 30, on: .main, in: .common).autoconnect().sink { [weak self] _ in
            self?.rampTick()
        }
    }

    private func stopRamp() {
        ramp?.cancel()
        ramp = nil
    }

    /// About thirty times a second while a crossfade runs or the sleep timer fades: equal-power gains (sine in,
    /// cosine out) from the new song's own position, so the ramp follows the audio, not the wall clock.
    private func rampTick() {
        var busy = false
        if let f = fade, isPlaying {
            let p = f.length > 0 ? max(0, min(1, (deck.position - f.from) / f.length)) : 1
            deck.fader.outputVolume = Float(sin(p * Double.pi / 2))
            if spare == .fading { other.fader.outputVolume = f.outFrom * Float(cos(p * Double.pi / 2)) }
            if p >= 1 { endFade() } else { busy = true }
        }
        if let end = sleepEndsAt, end <= Date() { sleepNow(); return }
        let s = sleepLevel()
        mix.outputVolume = s.volume
        if s.fading, isPlaying { busy = true }
        if !busy { stopRamp() }
    }

    /// The crossfade is over: the new song at full, the old one's deck emptied.
    private func endFade() {
        fade = nil
        deck.fader.outputVolume = 1
        if spare == .fading {
            other.clear()
            spare = .idle
        }
    }

    /// Seconds until the sleep timer stops the music, nil when it is not set.
    private func sleepLeft() -> Double? {
        if let end = sleepEndsAt { return end.timeIntervalSinceNow }
        if sleepAfterSong, deck.isLoaded { return deck.duration - deck.position }
        return nil
    }

    /// The sub-mixer's volume for the sleep timer: full until its last ten seconds, then down to silence.
    private func sleepLevel() -> (volume: Float, fading: Bool) {
        guard let left = sleepLeft(), left < Player.sleepFade else { return (1, false) }
        let x = max(0, left) / Player.sleepFade
        return (Float(x * x), true)
    }

    private func startSleepClock() {
        guard sleepClock == nil else { return }
        sleepClock = Timer.publish(every: 1, on: .main, in: .common).autoconnect().sink { [weak self] _ in
            self?.sleepTick()
        }
    }

    private func sleepTick() {
        if let end = sleepEndsAt, end <= Date() { sleepNow(); return }
        guard let left = sleepLeft() else {
            if !sleepAfterSong {
                sleepClock?.cancel()
                sleepClock = nil
            }
            return
        }
        // the fade's ramp starts a little ahead of its window
        if isPlaying, left < Player.sleepFade + 1.5 { startRamp() }
    }

    /// The sleep timer ran out: pause, then put the volume back for the next time.
    private func sleepNow() {
        sleepEndsAt = nil
        sleepAfterSong = false
        sleepClock?.cancel()
        sleepClock = nil
        if isPlaying { pause() }
        stopRamp()
        mix.outputVolume = 1
    }

    /// "Stop after this song": it has ended. The next song waits, paused, at its top.
    private func sleepAtSongEnd() {
        settle()
        deck.stop()
        isPlaying = false
        stopTicker()
        stopRamp()
        engine.pause()
        cancelSleep()
        var n: Int?
        if repeatMode == .one {
            n = index
        } else if index + 1 < queue.count {
            n = index + 1
        } else if repeatMode == .all {
            n = 0
        }
        if let n {
            load(n, autoplay: false)
        } else {
            deck.pausedFrame = 0
            // playing it again from its top is a new listen, which counts again
            newSong()
            clock.position = 0
            lastHeardPos = 0
            updateNowPlaying()
        }
        saveState()
    }

    private func cancelSleep() {
        sleepEndsAt = nil
        sleepAfterSong = false
        sleepClock?.cancel()
        sleepClock = nil
        mix.outputVolume = 1
    }

    // MARK: - Volume levelling

    /// The volume levelling gain for a song, dB: the file's own ReplayGain / Sound Check (the album's in album
    /// mode, else the song's), else what Mixtape measured (to -18 LUFS), else nothing. Kept within -15...+10 dB and,
    /// when the peak is known, low enough that the loudest sample does not clip.
    nonisolated static func levelGain(for t: Track, mode: Levelling) -> Double {
        guard mode != .off else { return 0 }
        var db: Double
        let tagged = mode == .album ? (t.albumGain ?? t.trackGain) : (t.trackGain ?? t.albumGain)
        if let g = tagged, g.isFinite {
            db = g
        } else if let l = t.loudness, l.isFinite {
            db = -18 - l
        } else {
            return 0
        }
        db = max(-15, min(10, db))
        if let p = t.peak, p.isFinite, p > 0 { db = min(db, -20 * log10(p)) }
        return db
    }

    /// The gain for a song in this levelling mode, from the library's latest word on it (a measurement may have
    /// come in since the song was opened). Every deck asks here.
    private func gainDB(_ t: Track, mode: Levelling) -> Double {
        Player.levelGain(for: library.track(t.id) ?? t, mode: mode)
    }

    /// The levelling setting changed: every deck's song gets its new gain at once.
    private func relevel(_ mode: Levelling) {
        for d in decks {
            guard let t = d.track else { continue }
            d.setLevel(gainDB(t, mode: mode))
        }
        levelGainDB = deck.isLoaded ? deck.levelDB : 0
    }

    private func observePrefs() {
        // @Published sends before the value is stored: the levelling mode comes in the value itself
        prefs.$levelling.dropFirst()
            .sink { [weak self] mode in self?.relevel(mode) }
            .store(in: &bag)
        // a next song made ready was planned with the old settings: the ticker plans again within a quarter second
        prefs.$gapless.dropFirst()
            .sink { [weak self] _ in self?.transitionsChanged() }
            .store(in: &bag)
        prefs.$crossfade.dropFirst()
            .sink { [weak self] _ in self?.transitionsChanged() }
            .store(in: &bag)
    }

    private func transitionsChanged() {
        dropSpare()
        preloadBlocked = false
    }

    // MARK: - Time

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
        catchUp()
        clock.position = deck.position
        countPlay(atEnd: false)
        lookAhead()
        if deck.atEnd {
            // the end-of-song callback comes after the output's latency; long after that, go on without it
            endTicks += 1
            if endTicks >= 8 { activeEnded() }
        } else {
            endTicks = 0
        }
        ticks += 1
        if ticks % 40 == 0 { saveState() }
    }

    /// Adds what was heard since the last look (forward steps of plain playing; a seek is a jump, not listening).
    private func noteHeard(_ pos: Double) {
        let step = pos - lastHeardPos
        if step > 0, step < 1.5 { heard += step }
        lastHeardPos = pos
    }

    /// Counted as played at half the song or four minutes in, as the PC app counts, or at its end.
    private func countPlay(atEnd: Bool) {
        guard deck.isLoaded else { return }
        let pos = deck.position
        noteHeard(pos)
        guard !counted, let id = currentID else { return }
        if atEnd || (clock.duration > 0 && pos >= min(clock.duration * 0.5, 240)) {
            counted = true
            library.notePlayed(id, seconds: heard)
        }
    }

    // MARK: - The graph and the spectrum tap

    /// The decks' faders -> trims -> the sub-mixer -> the EQ -> the main mixer, all in one format at the output's
    /// own sample rate (the decks convert to it). Built at launch, and again when the output changes under the
    /// engine (with the engine stopped).
    private func connectMix() {
        let hw = engine.outputNode.outputFormat(forBus: 0).sampleRate
        guard let fmt = AVAudioFormat(standardFormatWithSampleRate: hw > 0 ? hw : 44_100, channels: 2) else { return }
        removeTap()
        for d in decks { d.connectOutput(in: engine, to: mix, format: fmt) }
        engine.connect(mix, to: eqUnit, format: fmt)
        engine.connect(eqUnit, to: engine.mainMixerNode, format: fmt)
        engine.mainMixerNode.outputVolume = volume
        installTap()
    }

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
            .sink { [weak self] _ in self?.mediaReset() }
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

    /// The output changed under the engine (a new route, another sample rate): the engine has stopped. The mix is
    /// connected again at the new rate and the song starts again where it was; a crossfade or a booked next song
    /// is called off (the ticker gets the next song ready again).
    private func engineChanged() {
        catchUp()
        let wasPlaying = isPlaying
        let at = deck.frameNow()
        settle()
        deck.stop()
        deck.pausedFrame = at
        isPlaying = false
        stopTicker()
        stopRamp()
        if engine.isRunning { engine.stop() }
        connectMix()
        clock.position = deck.seconds(at)
        guard wasPlaying, deck.isLoaded else {
            updateNowPlaying()
            return
        }
        if at >= deck.length {
            // it ended as the output changed: on to what comes next
            isPlaying = true
            activeEnded()
        } else {
            preloadBlocked = false
            startPlayback()
        }
    }

    /// The media services restarted: the session's category is set again before the engine starts again.
    private func mediaReset() {
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .default, options: [])
        engineChanged()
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
            MPNowPlayingInfoPropertyElapsedPlaybackTime: position,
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
        let s = SavedState(queue: queue, baseQueue: baseQueue, index: index, position: position,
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
        // the saved place counts songs that may be gone now: the song's place among the ones left is the number
        // of songs left before it. Its time only means something if that song itself is still there (otherwise the
        // next one starts from its top).
        let cut = min(max(0, s.index), s.queue.count)
        let before = s.queue[..<cut].filter { library.track($0) != nil }.count
        let sameSong = cut < s.queue.count && library.track(s.queue[cut]) != nil
        load(min(before, known.count - 1), autoplay: false, at: sameSong ? s.position : 0)
    }
}
