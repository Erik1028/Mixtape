import SwiftUI
import Combine

/// The simulator job's launch arguments (.github/workflows/ios.yml). A phone never starts the app with them.
///   -mixScreen <name>    opens one state for its screenshot (see `Screen`)
///   -mixLook glass|retro the look, for this run only (not saved)
///   -mixPlay 1           starts the first album once the library is read
///   -mixSpectrumDemo 1   a made-up moving spectrum (the CI Mac has no sound out)
///   -mixSeedPlaylist 1   makes a playlist from the first songs when there is none
enum Harness {
    static let screen = UserDefaults.standard.string(forKey: "mixScreen") ?? ""
    static let look = UserDefaults.standard.string(forKey: "mixLook")
    static let play = UserDefaults.standard.bool(forKey: "mixPlay")
    static let spectrumDemo = UserDefaults.standard.bool(forKey: "mixSpectrumDemo")
    static let seedPlaylist = UserDefaults.standard.bool(forKey: "mixSeedPlaylist")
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
/// and the song actions both looks share.
@MainActor
final class AppModel: ObservableObject {
    let library: LibraryStore
    let player: Player
    let eq: Equalizer
    let spectrum: SpectrumModel

    @Published var look: Look {
        didSet { if Harness.look == nil { UserDefaults.standard.set(look.rawValue, forKey: "mix.look") } }
    }
    @Published var toast: String?
    @Published var showNowPlaying = false
    @Published var showImporter = false
    /// true: the importer picks folders (every song in them); false: files.
    @Published var importFolders = false
    /// Songs waiting for the "Add to Playlist" sheet.
    @Published var addToPlaylist: AddRequest?
    /// Songs waiting for the "Get Info" sheet.
    @Published var infoFor: Track?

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
        player = Player(library: lib, spectrum: spec, equalizer: equalizer)
        let stored = UserDefaults.standard.string(forKey: "mix.look") ?? Look.glass.rawValue
        look = Look(rawValue: Harness.look ?? stored) ?? .glass

        player.$lastError
            .compactMap { $0 }
            .receive(on: DispatchQueue.main)
            .sink { [weak self] text in self?.say(text) }
            .store(in: &bag)

        Task { await startUp() }
    }

    /// Files dropped into Documents while the app was away, then the harness's set-up.
    private func startUp() async {
        let s = await library.rescanDocuments()
        if s.added > 0 { say(s.message) }
        if Harness.seedPlaylist, library.playlists.isEmpty, !library.tracks.isEmpty {
            library.createPlaylist("Road Trip", trackIDs: Array(library.tracks.prefix(8)).map(\.id))
            library.createPlaylist("Late Night", trackIDs: Array(library.tracks.suffix(5)).map(\.id))
        }
        if Harness.play, let album = library.albums.first {
            player.play(album.trackIDs)
            // a little way into the first song (the test songs are well under a minute: a fixed 47 s would run
            // past the end and skip to the next one)
            let length = player.clock.duration
            if length > 0 { player.seek(to: min(47, length * 0.4)) }
        }
    }

    /// Back in the foreground: pick up songs added through the Files app meanwhile.
    func refresh() async {
        let s = await library.rescanDocuments()
        if s.added > 0 { say(s.message) }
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

    /// Deletes songs from the phone (the files too). Views confirm first.
    func delete(_ ids: [String]) {
        player.forget(ids)
        library.remove(ids)
        say(ids.count == 1 ? "Song deleted" : Fmt.count(ids.count, "song") + " deleted")
    }

    func importFiles() { importFolders = false; showImporter = true }
    func importFolder() { importFolders = true; showImporter = true }

    /// What the file importer handed back.
    func imported(_ result: Result<[URL], Error>) {
        switch result {
        case .success(let urls):
            guard !urls.isEmpty else { return }
            Task {
                let s = await library.importItems(urls)
                say(s.message)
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
