import SwiftUI

// The retro look: a 1990s desktop music player in Mixtape's own Windows 95 skin. One window on the teal
// desktop: the navy caption, a menu bar, the deck (LCD, seek and volume, transport), a property sheet with the
// library's lists, the PC, the lyrics and the equalizer, and a status bar. Statistics and Options open as windows
// of their own over it. Nothing animates.

// MARK: - Navigation

/// The tabs of the property sheet in the lower half of the window.
enum RetroTab: Int, CaseIterable, Identifiable {
    case songs, albums, artists, lists, pc, lyrics, eq

    var id: Int { rawValue }

    /// The tab's caption.
    var title: String {
        switch self {
        case .songs: return "Songs"
        case .albums: return "Albums"
        case .artists: return "Artists"
        case .lists: return "Lists"
        case .pc: return "PC"
        case .lyrics: return "Lyrics"
        case .eq: return "EQ"
        }
    }

    /// The View menu's name for it.
    var menuTitle: String {
        switch self {
        case .songs: return "Songs"
        case .albums: return "Albums"
        case .artists: return "Artists"
        case .lists: return "Playlists"
        case .pc: return "Your PC"
        case .lyrics: return "Lyrics"
        case .eq: return "Equalizer"
        }
    }

    /// The library's tabs open albums, artists and playlists inside them; the PC, Lyrics and EQ pages do not.
    var opensPages: Bool {
        switch self {
        case .songs, .albums, .artists, .lists: return true
        case .pc, .lyrics, .eq: return false
        }
    }
}

/// The three lists the library keeps by itself.
enum RetroSmartList: String, CaseIterable, Identifiable {
    case recentlyAdded, mostPlayed, recentlyPlayed

    var id: String { rawValue }

    var title: String {
        switch self {
        case .recentlyAdded: return "Recently Added"
        case .mostPlayed: return "Most Played"
        case .recentlyPlayed: return "Recently Played"
        }
    }

    var emptyText: String {
        switch self {
        case .recentlyAdded: return "No songs yet."
        case .mostPlayed, .recentlyPlayed: return "Nothing played yet."
        }
    }

    @MainActor
    func tracks(in library: LibraryStore) -> [Track] {
        switch self {
        case .recentlyAdded: return library.recentlyAdded
        case .mostPlayed: return library.mostPlayed
        case .recentlyPlayed: return library.recentlyPlayed
        }
    }
}

/// A page opened inside a tab (an album's songs, an artist's albums, a playlist).
enum RetroPage: Hashable {
    case album(String)
    case artist(String)
    case playlist(String)
    case smart(RetroSmartList)

    var albumID: String? {
        switch self {
        case .album(let id): return id
        default: return nil
        }
    }

    var artistName: String? {
        switch self {
        case .artist(let name): return name
        default: return nil
        }
    }

    var playlistID: String? {
        switch self {
        case .playlist(let id): return id
        default: return nil
        }
    }

    var smartList: RetroSmartList? {
        switch self {
        case .smart(let list): return list
        default: return nil
        }
    }
}

/// The message boxes the retro window raises.
enum RetroAlert: Identifiable {
    case deleteSong(Track)
    case deletePlaylist(Playlist)
    case about

    var id: String {
        switch self {
        case .deleteSong(let t): return "song-" + t.id
        case .deletePlaylist(let p): return "list-" + p.id
        case .about: return "about"
        }
    }

    var song: Track? {
        switch self {
        case .deleteSong(let t): return t
        default: return nil
        }
    }

    var playlist: Playlist? {
        switch self {
        case .deletePlaylist(let p): return p
        default: return nil
        }
    }

    var title: String {
        switch self {
        case .deleteSong(let t): return "Delete \u{201C}\(t.displayTitle)\u{201D}?"
        case .deletePlaylist(let p): return "Delete the playlist \u{201C}\(p.name)\u{201D}?"
        case .about: return "About Mixtape"
        }
    }

    var message: String {
        switch self {
        case .deleteSong: return "The song and its file are removed from this iPhone. This cannot be undone."
        case .deletePlaylist: return "The songs stay in the library."
        case .about: return RetroAlert.aboutText
        }
    }

    static var aboutText: String {
        let info = Bundle.main.infoDictionary
        let version = info?["CFBundleShortVersionString"] as? String ?? "1.0"
        let build = info?["CFBundleVersion"] as? String ?? "1"
        return "Mixtape for iPhone\nVersion \(version) (build \(build))\n\nYour music, on this phone."
    }
}

/// The small dialogs that ask for a name.
enum RetroPrompt: Identifiable {
    case newPlaylist
    case rename(Playlist)

    var id: String {
        switch self {
        case .newPlaylist: return "new"
        case .rename(let p): return "rename-" + p.id
        }
    }

    var title: String {
        switch self {
        case .newPlaylist: return "New Playlist"
        case .rename: return "Rename Playlist"
        }
    }

    var initialName: String {
        switch self {
        case .newPlaylist: return ""
        case .rename(let p): return p.name
        }
    }
}

/// Where the retro window is: the tab, the pages opened in each tab, the search text, and the window's dialogs.
final class RetroNav: ObservableObject {
    @Published var tab: RetroTab = .songs
    @Published var stacks: [RetroTab: [RetroPage]] = [:]
    @Published var search = ""
    /// The Stop key was pressed: the player is paused at the top of the song, and the LCD says "stopped".
    @Published var stopped = false
    @Published var alert: RetroAlert?
    @Published var prompt: RetroPrompt?
    /// The Statistics window is open (View ▸ Statistics…).
    @Published var showStats = false
    /// The Options dialog is open (View ▸ Options…).
    @Published var showOptions = false
    /// The Playback Log window is open (Help ▸ Playback Log…).
    @Published var showLog = false
    /// A playlist written as an .m3u8, waiting in the share sheet (File ▸ Export Playlist).
    @Published var exported: ExportedFile?
    /// The tab the deck's EQ key goes back to.
    private(set) var eqReturn: RetroTab = .songs

    /// The page open in the current tab (nil: the tab's own list).
    var page: RetroPage? { stacks[tab]?.last }

    func show(_ t: RetroTab) {
        guard t != tab else { return }
        if tab != .eq { eqReturn = tab }
        tab = t
    }

    /// The deck's EQ key: the equalizer, or back to where the listener was.
    func toggleEQ() {
        show(tab == .eq ? eqReturn : .eq)
    }

    func open(_ p: RetroPage) {
        stacks[tab, default: []].append(p)
    }

    func back() {
        guard var s = stacks[tab], !s.isEmpty else { return }
        s.removeLast()
        stacks[tab] = s
    }

    func popToRoot() {
        stacks[tab] = []
    }

    /// A page whose thing is gone (a deleted playlist) leaves every tab.
    func forget(_ p: RetroPage) {
        var next = stacks
        for (k, v) in stacks { next[k] = v.filter { $0 != p } }
        stacks = next
    }
}

// MARK: - Root

struct RetroRoot: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var player: Player
    @StateObject private var nav = RetroNav()
    @State private var harnessDone = false

    var body: some View {
        ZStack {
            Retro.desk.ignoresSafeArea()
            RetroWindow()
                .transaction { t in t.animation = nil }
                .padding(3)
            // windows of their own, over the main one (no animation, as on the desktop)
            if nav.showStats {
                RetroStatsPanel { nav.showStats = false }
            }
            if nav.showOptions {
                RetroOptionsPanel { nav.showOptions = false }
            }
            if nav.showLog {
                RetroPlaybackLogPanel { nav.showLog = false }
            }
        }
        .transaction { t in t.animation = nil }
        .environmentObject(nav)
        .sheet(item: $app.addToPlaylist) { request in
            PlaylistPickerSheet(request: request)
                .environmentObject(app)
                .environmentObject(library)
        }
        .sheet(item: $app.infoFor) { track in
            TrackInfoSheet(track: track)
                .environmentObject(library)
        }
        .sheet(item: $nav.prompt) { prompt in
            RetroNameSheet(prompt: prompt)
                .environmentObject(app)
                .environmentObject(library)
                .halfSheet()
        }
        .sheet(item: $nav.exported) { file in
            ShareSheet(items: [file.url])
                .ignoresSafeArea()
        }
        .alert(nav.alert?.title ?? "", isPresented: alertShown, presenting: nav.alert) { alert in
            alertButtons(alert)
        } message: { alert in
            Text(alert.message)
        }
        .onChange(of: player.isPlaying) { playing in
            if playing { nav.stopped = false }
        }
        .task {
            await openHarnessScreen()
        }
    }

    private var alertShown: Binding<Bool> {
        let state = nav
        return Binding(get: { state.alert != nil }, set: { shown in
            if !shown { state.alert = nil }
        })
    }

    @ViewBuilder
    private func alertButtons(_ alert: RetroAlert) -> some View {
        if let track = alert.song {
            Button("Delete", role: .destructive) { app.delete([track.id]) }
            Button("Cancel", role: .cancel) {}
        } else if let list = alert.playlist {
            Button("Delete", role: .destructive) { deletePlaylist(list) }
            Button("Cancel", role: .cancel) {}
        } else {
            Button("OK", role: .cancel) {}
        }
    }

    private func deletePlaylist(_ p: Playlist) {
        nav.forget(.playlist(p.id))
        library.deletePlaylist(p.id)
        app.say("Deleted \u{201C}\(p.name)\u{201D}")
    }

    // MARK: Harness (CI screenshots)

    /// Opens the state the simulator job asked for (-mixScreen), once.
    private func openHarnessScreen() async {
        guard Harness.active, !harnessDone else { return }
        harnessDone = true
        switch Harness.screen {
        case "albums":
            nav.show(.albums)
        case "album":
            nav.show(.albums)
            if await libraryReady(), let album = library.albums.first {
                nav.open(.album(album.id))
            }
        case "artists":
            nav.show(.artists)
        case "artist":
            nav.show(.artists)
            if await libraryReady(), let artist = library.artists.first {
                nav.open(.artist(artist.name))
            }
        case "playlists":
            nav.show(.lists)
        case "playlist":
            nav.show(.lists)
            if await playlistsReady(), let list = library.playlists.first {
                nav.open(.playlist(list.id))
            }
        case "eq":
            nav.show(.eq)
        case "search":
            nav.search = "night"
        case "lyrics", "retroLyrics":
            nav.show(.lyrics)
        case "retroPC", "retroPCCopy":
            nav.show(.pc)
        case "stats", "retroStats":
            nav.showStats = true
        case "retroOptions":
            nav.showOptions = true
        case "retroPlaybackLog":
            nav.showLog = true
        default:
            break
        }
    }

    /// Waits (a while at most) until the first import is done and the library has settled.
    private func libraryReady() async -> Bool {
        var calm = 0
        for _ in 0..<150 {
            if !library.tracks.isEmpty && library.importProgress == nil {
                calm += 1
                if calm >= 3 { return true }
            } else {
                calm = 0
            }
            try? await Task.sleep(nanoseconds: 200_000_000)
        }
        return !library.tracks.isEmpty
    }

    private func playlistsReady() async -> Bool {
        for _ in 0..<150 {
            if !library.playlists.isEmpty { return true }
            try? await Task.sleep(nanoseconds: 200_000_000)
        }
        return !library.playlists.isEmpty
    }
}

/// The window on the desktop: raised frame, caption, menu bar, deck, property sheet, status bar.
struct RetroWindow: View {
    var body: some View {
        VStack(spacing: 0) {
            RetroTitleBar()
            RetroMenuBar()
            RetroDeck()
                .padding(.horizontal, 4)
                .padding(.top, 2)
            RetroPane()
                .padding(.horizontal, 4)
                .padding(.top, 8)
                .padding(.bottom, 4)
            RetroStatusBar()
        }
        .padding(3)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Retro.face)
        .overlay(RetroBevel(.raised))
    }
}
