import SwiftUI

// The modern look's Library tab: Songs, Albums and Artists under one segmented picker, the search, the import
// menu, an album's screen and an artist's screen.

/// Songs, Albums or Artists.
private enum LibraryMode: String, CaseIterable, Identifiable {
    case songs = "Songs", albums = "Albums", artists = "Artists"

    var id: String { rawValue }

    /// The harness's screen picks the first one shown.
    static var initial: LibraryMode {
        switch Harness.screen {
        case "albums", "album": return .albums
        case "artists", "artist": return .artists
        default: return .songs
        }
    }
}

/// Two album columns.
private enum LibraryGrid {
    static var columns: [GridItem] { [GridItem(.flexible(), spacing: 16), GridItem(.flexible(), spacing: 16)] }
}

// MARK: - The tab

/// The Library tab's root (inside its NavStack). The harness can open the first album or artist directly.
struct GlassLibraryTab: View {
    var body: some View {
        switch Harness.screen {
        case "album":
            LibraryHarnessAlbum()
        case "artist":
            LibraryHarnessArtist()
        default:
            LibraryHome()
        }
    }
}

private struct LibraryHarnessAlbum: View {
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        if let album = library.albums.first {
            AlbumScreen(album: album)
        } else {
            LibraryLoading()
        }
    }
}

private struct LibraryHarnessArtist: View {
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        if let artist = library.artists.first {
            ArtistScreen(artist: artist)
        } else {
            LibraryLoading()
        }
    }
}

private struct LibraryHome: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @State private var mode: LibraryMode = .initial
    @State private var query: String = Harness.screen == "search" ? "night" : ""

    var body: some View {
        content
            .navigationTitle("Library")
            .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always),
                        prompt: "Songs, artists, albums")
            .toolbar {
                ToolbarItem(placement: .primaryAction) {
                    AddMusicMenu()
                }
            }
    }

    private var searchText: String { query.trimmingCharacters(in: .whitespaces) }

    @ViewBuilder private var content: some View {
        if library.tracks.isEmpty && library.importProgress == nil {
            LibraryEmptyState()
        } else if !searchText.isEmpty {
            LibrarySearchResults(query: searchText)
        } else {
            switch mode {
            case .songs:
                LibrarySongsList(mode: $mode)
            case .albums:
                LibraryAlbumsGrid(mode: $mode)
            case .artists:
                LibraryArtistsList(mode: $mode)
            }
        }
    }
}

/// The "+" in the Library and Home bars: import files or a folder, or copy songs from the PC.
struct AddMusicMenu: View {
    @EnvironmentObject var app: AppModel

    var body: some View {
        Menu {
            Button { app.importFiles() } label: { Label("Import Files\u{2026}", systemImage: "doc.badge.plus") }
            Button { app.importFolder() } label: { Label("Import Folder\u{2026}", systemImage: "folder.badge.plus") }
            Divider()
            Button { app.showPC = true } label: { Label("From Your PC\u{2026}", systemImage: "desktopcomputer") }
        } label: {
            Image(systemName: "plus")
        }
        .accessibilityLabel("Add Music")
    }
}

private struct LibraryModePicker: View {
    @Binding var mode: LibraryMode

    var body: some View {
        Picker("Show", selection: $mode) {
            ForEach(LibraryMode.allCases) { m in
                Text(m.rawValue).tag(m)
            }
        }
        .pickerStyle(.segmented)
    }
}

// MARK: - Songs, albums, artists, search

private struct LibrarySongsList: View {
    @EnvironmentObject var library: LibraryStore
    @Binding var mode: LibraryMode

    var body: some View {
        List {
            LibraryModePicker(mode: $mode)
                .libraryPlainRow(top: 6, bottom: 12)
            LibraryPlayShuffle(ids: library.tracks.map(\.id))
                .libraryPlainRow(top: 0, bottom: 12)
            SongListRows(tracks: library.tracks)
        }
        .libraryList()
    }
}

private struct LibraryAlbumsGrid: View {
    @EnvironmentObject var library: LibraryStore
    @Binding var mode: LibraryMode
    @Namespace private var zoom

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                LibraryModePicker(mode: $mode)
                    .padding(.bottom, 18)
                LazyVGrid(columns: LibraryGrid.columns, spacing: 22) {
                    ForEach(library.albums) { album in
                        LibraryAlbumLink(album: album, ns: zoom)
                    }
                }
            }
            .padding(.horizontal, 16)
            .padding(.top, 6)
            .padding(.bottom, 28)
        }
        .background(GlassBackdrop())
    }
}

private struct LibraryArtistsList: View {
    @EnvironmentObject var library: LibraryStore
    @Binding var mode: LibraryMode

    var body: some View {
        List {
            LibraryModePicker(mode: $mode)
                .libraryPlainRow(top: 6, bottom: 12)
            ForEach(library.artists) { artist in
                NavigationLink(destination: ArtistScreen(artist: artist)) {
                    LibraryArtistRow(artist: artist)
                }
                .libraryRow()
            }
        }
        .libraryList()
    }
}

private struct LibraryArtistRow: View {
    let artist: Artist

    private var face: Album? {
        artist.albums.first(where: { $0.artworkTrackID != nil }) ?? artist.albums.first
    }

    var body: some View {
        HStack(spacing: 14) {
            CoverView(trackID: face?.artworkTrackID, seed: face?.title ?? artist.name, side: 48, corner: 24)
                .clipShape(Circle())
            VStack(alignment: .leading, spacing: 2) {
                Text(artist.name)
                    .font(.system(size: 17, weight: .semibold))
                    .foregroundColor(Theme.text)
                    .lineLimit(1)
                Text(Fmt.count(artist.albums.count, "album") + " \u{00B7} " + Fmt.count(artist.trackCount, "song"))
                    .font(.system(size: 13))
                    .foregroundColor(Theme.dim)
                    .lineLimit(1)
            }
        }
        .padding(.vertical, 2)
    }
}

private struct LibrarySearchResults: View {
    @EnvironmentObject var library: LibraryStore
    let query: String

    var body: some View {
        let found = library.search(query)
        List {
            if found.isEmpty {
                LibraryNote(symbol: "magnifyingglass", title: "No Results",
                            text: "Nothing in your library matches \u{201C}\(query)\u{201D}.")
                    .libraryPlainRow()
            } else {
                Text(Fmt.count(found.count, "song"))
                    .font(.footnote.weight(.semibold))
                    .foregroundColor(Theme.dim)
                    .libraryPlainRow(top: 8, bottom: 2)
                SongListRows(tracks: found)
            }
        }
        .libraryList()
    }
}

/// Nothing imported yet: say how songs get in, and offer both ways (the Library and Home tabs).
struct LibraryEmptyState: View {
    @EnvironmentObject var app: AppModel

    var body: some View {
        VStack(spacing: 0) {
            Spacer(minLength: 0)
            Image("Logo")
                .resizable()
                .interpolation(.high)
                .frame(width: 96, height: 96)
                .shadow(color: Color.black.opacity(0.4), radius: 14, x: 0, y: 8)
                .padding(.bottom, 22)
            Text("Your library is empty")
                .font(.title2.bold())
                .foregroundColor(Theme.text)
                .multilineTextAlignment(.center)
            Text("Import songs from Files, copy them from Mixtape on your PC over Wi-Fi, or drop them into Mixtape's folder in the Files app.")
                .font(.subheadline)
                .foregroundColor(Theme.dim)
                .multilineTextAlignment(.center)
                .padding(.top, 8)
            VStack(spacing: 12) {
                GlassPillButton(title: "Import Files", systemName: "doc.badge.plus", prominent: true) {
                    app.importFiles()
                }
                GlassPillButton(title: "Import Folder", systemName: "folder.badge.plus") {
                    app.importFolder()
                }
                GlassPillButton(title: "From Your PC", systemName: "desktopcomputer") {
                    app.showPC = true
                }
            }
            .frame(maxWidth: 300)
            .padding(.top, 28)
            Spacer(minLength: 0)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 32)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(GlassBackdrop())
    }
}

// MARK: - Album tiles

/// An album tile that opens the album (zooming out of its cover on iOS 18), with the album's actions on a press.
struct LibraryAlbumLink: View {
    @EnvironmentObject var app: AppModel
    let album: Album
    let ns: Namespace.ID

    var body: some View {
        NavigationLink(destination: AlbumScreen(album: album).zoomTransition(album.id, in: ns)) {
            LibraryAlbumTile(album: album, ns: ns)
        }
        .buttonStyle(PressStyle())
        .contextMenu { menu }
    }

    @ViewBuilder private var menu: some View {
        Button { app.play(album.trackIDs) } label: { Label("Play", systemImage: "play") }
        Button { app.shufflePlay(album.trackIDs) } label: { Label("Shuffle", systemImage: "shuffle") }
        Button { app.playNext(album.trackIDs) } label: { Label("Play Next", systemImage: "text.insert") }
        Button { app.addToQueue(album.trackIDs) } label: { Label("Add to Queue", systemImage: "text.append") }
        Button { app.askPlaylist(for: album.trackIDs) } label: { Label("Add to Playlist\u{2026}", systemImage: "text.badge.plus") }
    }
}

struct LibraryAlbumTile: View {
    let album: Album
    let ns: Namespace.ID

    var body: some View {
        VStack(alignment: .leading, spacing: 7) {
            Color.clear
                .aspectRatio(1, contentMode: .fit)
                .overlay(CoverImage(trackID: album.artworkTrackID, seed: album.title, pixels: 420))
                .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                .shadow(color: Color.black.opacity(0.35), radius: 10, x: 0, y: 5)
                .zoomSource(album.id, in: ns)
            VStack(alignment: .leading, spacing: 1) {
                Text(album.title)
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(Theme.text)
                    .lineLimit(1)
                Text(album.artist)
                    .font(.system(size: 13))
                    .foregroundColor(Theme.dim)
                    .lineLimit(1)
            }
        }
        .contentShape(Rectangle())
    }
}

// MARK: - Album

/// An album: the big cover, the title, the artist, "Genre · Year", Play / Shuffle, the numbered songs and
/// "N songs, M min".
struct AlbumScreen: View {
    @EnvironmentObject var library: LibraryStore
    let album: Album
    /// The cover's accent (Play, the artist, the playing song), teal until it is worked out.
    @State private var accent: Color

    init(album: Album) {
        self.album = album
        _accent = State(initialValue: CoverAccent.cached(trackID: album.artworkTrackID, seed: album.title) ?? Theme.accent)
    }

    var body: some View {
        let a = library.album(album.id) ?? album
        let songs = library.tracks(a.trackIDs)
        List {
            AlbumHeader(album: a, meta: AlbumScreen.meta(songs, a), accent: accent)
                .libraryPlainRow(top: 8, bottom: 16)
            AlbumTrackRows(album: a, songs: songs, accent: accent)
            Text(AlbumScreen.footer(songs))
                .font(.footnote)
                .foregroundColor(Theme.dim)
                .libraryPlainRow(top: 14, bottom: 30)
        }
        .listStyle(.plain)
        .clearListBackground()
        .background(CoverGlowBackdrop(trackID: a.artworkTrackID, seed: a.title))
        .navigationTitle("")
        .navigationBarTitleDisplayMode(.inline)
        .task(id: a.artworkTrackID ?? a.title) {
            let made = await CoverAccent.color(trackID: a.artworkTrackID, seed: a.title)
            withAnimation(.easeInOut(duration: 0.3)) { accent = made }
        }
    }

    /// "Rock · 1994" (the parts the tags gave).
    private static func meta(_ songs: [Track], _ a: Album) -> String {
        var parts: [String] = []
        if let genre = songs.first(where: { !$0.genre.isEmpty })?.genre { parts.append(genre) }
        if a.year > 0 { parts.append(String(a.year)) }
        return parts.joined(separator: " \u{00B7} ")
    }

    /// "12 songs, 48 min"
    private static func footer(_ songs: [Track]) -> String {
        let total = songs.reduce(0.0) { $0 + $1.duration }
        return Fmt.count(songs.count, "song") + ", " + Fmt.length(total)
    }
}

private struct AlbumHeader: View {
    let album: Album
    let meta: String
    let accent: Color

    var body: some View {
        VStack(spacing: 0) {
            CoverView(trackID: album.artworkTrackID, seed: album.title, side: 260, corner: 14)
                .shadow(color: Color.black.opacity(0.5), radius: 22, x: 0, y: 12)
                .padding(.bottom, 22)
            Text(album.title)
                .font(.title2.bold())
                .foregroundColor(Theme.text)
                .multilineTextAlignment(.center)
                .lineLimit(3)
            Text(album.artist)
                .font(.title3)
                .foregroundColor(accent)
                .multilineTextAlignment(.center)
                .lineLimit(2)
                .padding(.top, 3)
            if !meta.isEmpty {
                Text(meta)
                    .font(.footnote)
                    .foregroundColor(Theme.dim)
                    .padding(.top, 5)
            }
            LibraryPlayShuffle(ids: album.trackIDs, accent: accent)
                .padding(.top, 20)
        }
        .frame(maxWidth: .infinity)
    }
}

private struct AlbumTrackRows: View {
    @EnvironmentObject var app: AppModel
    let album: Album
    let songs: [Track]
    let accent: Color

    var body: some View {
        let ids = songs.map(\.id)
        ForEach(Array(songs.enumerated()), id: \.element.id) { i, t in
            Button {
                app.play(ids, startAt: i)
            } label: {
                AlbumTrackRow(track: t, number: t.trackNumber > 0 ? t.trackNumber : i + 1, albumArtist: album.artist,
                              accent: accent)
            }
            .buttonStyle(LibraryRowButtonStyle())
            .songActions(track: t, list: ids, position: i)
            .libraryRow()
        }
    }
}

/// A song on its album: the track number (a speaker while it plays), the title, the artist when it is not the
/// album's (a compilation), the length.
private struct AlbumTrackRow: View {
    @EnvironmentObject var player: Player
    let track: Track
    let number: Int
    let albumArtist: String
    let accent: Color

    private var current: Bool { player.currentID == track.id }
    private var guest: String? {
        let a = track.displayArtist
        return a.caseInsensitiveCompare(albumArtist) == .orderedSame ? nil : a
    }

    var body: some View {
        HStack(spacing: 14) {
            marker
                .frame(width: 26)
            VStack(alignment: .leading, spacing: 2) {
                Text(track.displayTitle)
                    .font(.system(size: 16, weight: current ? .semibold : .regular))
                    .foregroundColor(current ? accent : Theme.text)
                    .lineLimit(1)
                if let guest {
                    Text(guest)
                        .font(.system(size: 13))
                        .foregroundColor(Theme.dim)
                        .lineLimit(1)
                }
            }
            Spacer(minLength: 8)
            Text(Fmt.time(track.duration))
                .font(.system(size: 13).monospacedDigit())
                .foregroundColor(Theme.faint)
        }
        .padding(.vertical, 6)
        .contentShape(Rectangle())
    }

    @ViewBuilder private var marker: some View {
        if current {
            Image(systemName: "speaker.wave.2.fill")
                .font(.system(size: 13, weight: .semibold))
                .foregroundColor(accent)
        } else {
            Text(String(number))
                .font(.system(size: 15).monospacedDigit())
                .foregroundColor(Theme.faint)
        }
    }
}

// MARK: - Artist

/// An artist: "N albums · M songs", Play / Shuffle over all their songs, and their albums as a grid.
struct ArtistScreen: View {
    @EnvironmentObject var library: LibraryStore
    let artist: Artist
    @Namespace private var zoom
    @State private var accent: Color

    init(artist: Artist) {
        self.artist = artist
        let face = artist.albums.first(where: { $0.artworkTrackID != nil }) ?? artist.albums.first
        _accent = State(initialValue: CoverAccent.cached(trackID: face?.artworkTrackID, seed: face?.title ?? artist.name)
            ?? Theme.accent)
    }

    var body: some View {
        let a = library.artist(named: artist.name) ?? artist
        let face = a.albums.first(where: { $0.artworkTrackID != nil }) ?? a.albums.first
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                ArtistSummary(artist: a, accent: accent)
                    .padding(.bottom, 24)
                LazyVGrid(columns: LibraryGrid.columns, spacing: 22) {
                    ForEach(a.albums) { album in
                        LibraryAlbumLink(album: album, ns: zoom)
                    }
                }
            }
            .padding(.horizontal, 16)
            .padding(.top, 4)
            .padding(.bottom, 28)
        }
        .background(CoverGlowBackdrop(trackID: face?.artworkTrackID, seed: face?.title ?? a.name))
        .navigationTitle(a.name)
        .navigationBarTitleDisplayMode(.large)
        .task(id: face?.artworkTrackID ?? a.name) {
            let made = await CoverAccent.color(trackID: face?.artworkTrackID, seed: face?.title ?? a.name)
            withAnimation(.easeInOut(duration: 0.3)) { accent = made }
        }
    }
}

private struct ArtistSummary: View {
    let artist: Artist
    let accent: Color

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(Fmt.count(artist.albums.count, "album") + " \u{00B7} " + Fmt.count(artist.trackCount, "song"))
                .font(.subheadline)
                .foregroundColor(Theme.dim)
            LibraryPlayShuffle(ids: artist.albums.flatMap { $0.trackIDs }, accent: accent)
        }
    }
}
