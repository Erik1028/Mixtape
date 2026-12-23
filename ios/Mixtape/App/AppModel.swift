import SwiftUI
import Combine
import UIKit

/// The simulator job's launch arguments (.github/workflows/ios.yml). A phone never starts the app with them.
///   -mixScreen <name>      opens one state for its screenshot (see each root's harness switch): home, songs, albums,
///                          album, artists, artist, playlists, playlist, search, nowplaying, queue, eq, lyrics,
///                          settings, settingsPlayback, settingsOnline, stats, pcConnect, pc, pcAlbum, pcTransfer,
///                          and in the retro look also retroLyrics, retroStats, retroOptions, retroPC, retroPCCopy
///   -mixLook glass|retro   the look, for this run only (not saved)
///   -mixPlay 1             starts the first album once the library is read
///   -mixSpectrumDemo 1     a made-up moving spectrum (the CI Mac has no sound out)
///   -mixSeedPlaylist 1     makes a playlist from the first songs when there is none
///   -mixSleep <minutes>    starts the sleep timer after -mixPlay
///   -mixSleepSong 1        "stop after this song" after -mixPlay
///   -mixCrossfade <s>      sets the crossfade (this one is saved, like the setting)
///   -mixCovers 1           lets the online cover finder run under the harness (off otherwise: no network)
///   -mixOptionsTab online  the retro Options dialog opens on its second page
///   -mixScreen playbackLog, retroPlaybackLog  the playback log, with made-up entries
///   -mixScreen playbackTest  Player.selfTest: stops, interruptions and output changes, into Documents/playback-test.txt
///   -mixScreen pickerHelp  the LiveContainer "Fix File Picker" help, as if Import Folder had been tapped there
/// Read where they are used: -mixPC <link> (PCLink.harness, a PC link for this run only), -mixCoverFlow 1 and
/// -mixCoverFlowFlip 1 (CoverFlowHarness), -mixDemoPlays 1, -mixStatsRange, -mixStatsTab (Stats, RetroStatsTab).
enum Harness {
    static let screen = UserDefaults.standard.string(forKey: "mixScreen") ?? ""
    static let look = UserDefaults.standard.string(forKey: "mixLook")
    static let play = UserDefaults.standard.bool(forKey: "mixPlay")
    static let spectrumDemo = UserDefaults.standard.bool(forKey: "mixSpectrumDemo")
    static let seedPlaylist = UserDefaults.standard.bool(forKey: "mixSeedPlaylist")
    static let sleep = UserDefaults.standard.integer(forKey: "mixSleep")
    static let sleepSong = UserDefaults.standard.bool(forKey: "mixSleepSong")
    static let covers = UserDefaults.standard.bool(forKey: "mixCovers")
    /// A launch argument arrives as text, so it is read with double(forKey:) (which converts) when it is there.
    static let crossfade: Double? = UserDefaults.standard.object(forKey: "mixCrossfade") == nil
        ? nil : UserDefaults.standard.double(forKey: "mixCrossfade")
    static var active: Bool { !screen.isEmpty }
}

/// The two looks: the modern one (Liquid Glass on iOS 26, frosted material before) and the retro one (a 1990s
/// desktop player in Mixtape's own Windows 95 style: grey bevels, an LCD, a white list with a navy selection).
enum Look: String, CaseIterable, Identifiable {
    case glass, retro
    var id: String { rawValue }
    var title: String { self == .glass ? "Modern" : "Retro" }
}

/// App-wide state that is not the library's or the player's: the look, toasts, the sheets any screen can raise,
/// and the song actions both looks share. It also owns the lyrics, the Wi-Fi link to the PC, and starts the two
/// background passes (loudness measuring, online covers) when there may be something new for them.
@MainActor
final class AppModel: ObservableObject {
    let library: LibraryStore
    let player: Player
    let eq: Equalizer
    let spectrum: SpectrumModel
    let lyrics: LyricsStore
    let pc: PCStore

    @Published var look: Look {
        didSet { if Harness.look == nil { UserDefaults.standard.set(look.rawValue, forKey: "mix.look") } }
    }
    @Published var toast: String?
    @Published var showNowPlaying = false
    @Published var showImporter = false
    /// true: the importer picks folders (every song in them); false: files.
    @Published var importFolders = false
    /// The LiveContainer "Fix File Picker" help (see LiveContainer.pickerNeedsFix).
    @Published var pickerHelp = false
    /// true: the importer picks an M3U playlist rather than songs.
    @Published var importPlaylist = false
    /// Songs waiting for the "Add to Playlist" sheet.
    @Published var addToPlaylist: AddRequest?
    /// Songs waiting for the "Get Info" sheet.
    @Published var infoFor: Track?
    /// The modern look's "Your PC" sheet (Library ▸ + ▸ From Your PC…).
    @Published var showPC = false
    /// Cover Flow opened from a menu (rather than by turning the phone): shown turned, as for a phone on its side.
    @Published var showCoverFlow = false

    struct AddRequest: Identifiable {
        let id = UUID()
        let trackIDs: [String]
    }

    private var toastTask: Task<Void, Never>?
    private var bag = Set<AnyCancellable>()

    init() {
        let lib = LibraryStore()
        let spec = SpectrumModel()
        let equalizer = Equalizer()
        library = lib
        spectrum = spec
        eq = equalizer
        // the player is made as a local first: the lyrics follow it, and self.player cannot be read until every
        // stored property is set
        let deck = Player(library: lib, spectrum: spec, equalizer: equalizer)
        player = deck
        lyrics = LyricsStore(library: lib, player: deck)
        pc = PCStore(library: lib)
        let stored = UserDefaults.standard.string(forKey: "mix.look") ?? Look.glass.rawValue
        look = Look(rawValue: Harness.look ?? stored) ?? .glass

        player.$lastError
            .compactMap { $0 }
            .receive(on: DispatchQueue.main)
            .sink { [weak self] text in self?.say(text) }
            .store(in: &bag)

        // A copy from the PC ended: say what it did, and let the new songs be measured and their albums looked up
        // (after the PC's own covers, which are better than anything found online).
        pc.onMessage = { [weak self] text in
            self?.say(text)
            self?.startBackgroundWork()
        }

        // The two settings that switch a background pass on or off. @Published sends before the value changes,
        // so the reaction waits for the next turn of the main queue, when Prefs holds the new value.
        let prefs = Prefs.shared
        prefs.$measureLoudness
            .dropFirst()
            .removeDuplicates()
            .receive(on: DispatchQueue.main)
            .sink { [weak self] on in
                guard let self else { return }
                if on { LoudnessScanner.shared.run(self.library) } else { LoudnessScanner.shared.pause() }
            }
            .store(in: &bag)
        prefs.$coversOnline
            .dropFirst()
            .removeDuplicates()
            .receive(on: DispatchQueue.main)
            .sink { [weak self] on in
                guard let self else { return }
                if on { self.startCoverFinder() } else { CoverFetcher.shared.pause() }
            }
            .store(in: &bag)

        Task { await startUp() }
    }

    /// Files dropped into Documents while the app was away, then the harness's set-up, then the background passes.
    private func startUp() async {
        let s = await library.rescanDocuments()
        // songs whose file was deleted while the app was away leave the restored queue too
        if !s.removedIDs.isEmpty { player.forget(s.removedIDs) }
        if s.added > 0 { say(s.message) }
        if Harness.seedPlaylist, library.playlists.isEmpty, !library.tracks.isEmpty {
            library.createPlaylist("Road Trip", trackIDs: Array(library.tracks.prefix(8)).map(\.id))
            library.createPlaylist("Late Night", trackIDs: Array(library.tracks.suffix(5)).map(\.id))
        }
        if let x = Harness.crossfade {
            Prefs.shared.crossfade = min(12, max(0, x.rounded()))
        }
        if Harness.play, let album = library.albums.first {
            player.play(album.trackIDs)
            // a little way into the first song (the test songs are well under a minute: a fixed 47 s would run
            // past the end and skip to the next one); the lyrics shots start early, so the words are mid-song
            let length = player.clock.duration
            let lyricsShot = Harness.screen == "lyrics" || Harness.screen == "retroLyrics"
            if length > 0 { player.seek(to: lyricsShot ? min(8, length * 0.25) : min(47, length * 0.4)) }
            if Harness.sleep > 0 { player.setSleepTimer(minutes: Harness.sleep) }
            if Harness.sleepSong { player.sleepAfterCurrentSong() }
        }
        #if DEBUG
        if Harness.screen == "playbackTest" { await player.selfTest() }
        #endif
        startBackgroundWork()
    }

    /// Back in the foreground: pick up songs added through the Files app meanwhile, then carry on measuring and
    /// looking up covers (both were paused when the app went to the background).
    func refresh() async {
        let s = await library.rescanDocuments()
        // songs deleted in the Files app leave the queue as well (a deleted playing song moves on to the next)
        if !s.removedIDs.isEmpty { player.forget(s.removedIDs) }
        if s.added > 0 { say(s.message) }
        startBackgroundWork()
    }

    /// The app is going to the background: the passes stop at once (the song each was on is done again next time).
    func pauseBackgroundWork() {
        LoudnessScanner.shared.pause()
        CoverFetcher.shared.pause()
        // a small app is the last one iOS closes to make room: the music plays on
        ArtworkStore.shared.trim()
        PCCovers.shared.trim()
    }

    /// Measures the loudness of songs without levelling tags and looks up missing covers, when the settings allow.
    /// Safe to call again and again: a pass that is running picks the new songs up by itself.
    func startBackgroundWork() {
        // Never in the background: music keeps the app alive there, and an import or a PC copy that ends then (or a
        // rescan the listener left during) would start the passes again after the pause. Coming back to the front
        // starts them (refresh).
        guard UIApplication.shared.applicationState != .background else { return }
        LoudnessScanner.shared.run(library)
        startCoverFinder()
    }

    /// The simulator job's screenshots never wait on (or change with) an online service, unless asked (-mixCovers).
    private func startCoverFinder() {
        guard !Harness.active || Harness.covers else { return }
        CoverFetcher.shared.run(library)
    }

    // MARK: - Song actions (both looks)

    func play(_ ids: [String], startAt: Int = 0) { player.play(ids, startAt: startAt) }
    func shufflePlay(_ ids: [String]) { player.play(ids, startAt: nil, shuffled: true) }

    func playNext(_ ids: [String]) {
        player.playNext(ids)
        say(ids.count == 1 ? "Playing next" : Fmt.count(ids.count, "song") + " playing next")
    }

    func addToQueue(_ ids: [String]) {
        player.addToQueue(ids)
        say(ids.count == 1 ? "Added to Up Next" : Fmt.count(ids.count, "song") + " added to Up Next")
    }

    func askPlaylist(for ids: [String]) {
        guard !ids.isEmpty else { return }
        addToPlaylist = AddRequest(trackIDs: ids)
    }

    func add(_ ids: [String], to playlist: Playlist) {
        library.addToPlaylist(playlist.id, trackIDs: ids)
        say("Added to \u{201C}\(playlist.name)\u{201D}")
    }

    func newPlaylist(_ name: String, with ids: [String]) {
        let p = library.createPlaylist(name, trackIDs: ids)
        say(ids.isEmpty ? "Made \u{201C}\(p.name)\u{201D}" : "Added to new playlist \u{201C}\(p.name)\u{201D}")
    }

    /// Deletes songs from the phone (the files too; the library drops their cover and cached lyrics). Views
    /// confirm first.
    func delete(_ ids: [String]) {
        player.forget(ids)
        library.remove(ids)
        say(ids.count == 1 ? "Song deleted" : Fmt.count(ids.count, "song") + " deleted")
    }

    /// Writes the playlist as an .m3u8 for the share sheet. Nil (and a toast) when it could not be written.
    func exportPlaylist(_ p: Playlist) -> ExportedFile? {
        do {
            let url = try M3U.export(p, library: library)
            return ExportedFile(url: url)
        } catch {
            say("Could not export the playlist")
            return nil
        }
    }

    func importFiles() { openImporter(folders: false, playlist: false) }
    func importFolder() { openImporter(folders: true, playlist: false) }
    /// The importer, for an .m3u / .m3u8 playlist (its songs are found in the library).
    func importPlaylistFile() { openImporter(folders: false, playlist: true) }

    /// Inside LiveContainer with its picker fix off, the picker's Open button would only spin: say how to fix
    /// that first (the help's "Open Anyway" still opens it).
    private func openImporter(folders: Bool, playlist: Bool) {
        importFolders = folders
        importPlaylist = playlist
        if LiveContainer.pickerNeedsFix { pickerHelp = true } else { showImporter = true }
    }

    /// "Open Anyway" in that help: once the alert has gone (a picker asked for while it leaves would not show).
    func openImporterAnyway() {
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in self?.showImporter = true }
    }

    /// What the file importer handed back.
    func imported(_ result: Result<[URL], Error>) {
        let playlist = importPlaylist
        importPlaylist = false
        switch result {
        case .success(let urls):
            guard let first = urls.first else { return }
            if playlist {
                Task {
                    let message = await M3U.importPlaylist(first, library: library)
                    say(message)
                }
                return
            }
            Task {
                let s = await library.importItems(urls)
                say(s.message)
                if s.added > 0 { startBackgroundWork() }
            }
        case .failure(let error):
            say(error.localizedDescription)
        }
    }

    func say(_ text: String) {
        toastTask?.cancel()
        withAnimation(look == .retro ? nil : Theme.snappy) { toast = text }
        toastTask = Task { @MainActor in
            try? await Task.sleep(nanoseconds: 2_600_000_000)
            if Task.isCancelled { return }
            withAnimation(look == .retro ? nil : .easeOut(duration: 0.25)) { toast = nil }
        }
    }
}
