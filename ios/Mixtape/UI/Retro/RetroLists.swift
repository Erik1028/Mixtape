import SwiftUI
import UIKit

// The lower pane: a 1995 property sheet (Songs, Albums, Artists, Lists, PC, Lyrics, EQ) whose library pages hold
// white sunken list boxes with a navy selection. A tap selects a song; a tap on the selected one (so a double tap
// too) plays the list from it. Albums, artists and playlists open inside the same page, with a "< Back" button.

// MARK: - The sheet

struct RetroPane: View {
    @EnvironmentObject var nav: RetroNav

    var body: some View {
        VStack(spacing: 0) {
            RetroTabStrip(selected: nav.tab) { tab in
                if tab == nav.tab {
                    nav.popToRoot()
                } else {
                    nav.show(tab)
                }
            }
            RetroPageBody()
                .padding(.horizontal, 8)
                .padding(.top, 6)
                .padding(.bottom, 8)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(Retro.face)
                .overlay(RetroPageFrame())
        }
    }
}

/// The tab row: the chosen tab stands taller and joins the page under it. Seven tabs are close to a small phone's
/// width, so the tabs move closer together when the roomy spacing does not fit.
struct RetroTabStrip: View {
    let selected: RetroTab
    let select: (RetroTab) -> Void

    var body: some View {
        GeometryReader { geo in
            strip(RetroMetrics.tabRects(fitting: geo.size.width))
        }
        .frame(maxWidth: .infinity)
        .frame(height: RetroMetrics.tabH + 2)
    }

    private func strip(_ rects: [CGRect]) -> some View {
        let index = selected.rawValue
        let tabH = RetroMetrics.tabH
        return ZStack(alignment: .topLeading) {
            Canvas { g, size in
                RetroDraw.tabStrip(g, size, rects: rects, selected: index, tabH: tabH)
            }
            ForEach(RetroTab.allCases) { tab in
                RetroTabLabel(title: tab.title, rect: rects[tab.rawValue], on: tab == selected) {
                    select(tab)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }
}

struct RetroTabLabel: View {
    let title: String
    let rect: CGRect
    let on: Bool
    let action: () -> Void

    var body: some View {
        Text(title)
            .font(Retro.font(13))
            .foregroundColor(Retro.text)
            .lineLimit(1)
            .frame(width: rect.width, height: rect.height)
            .contentShape(Rectangle())
            .onTapGesture(perform: action)
            .offset(x: rect.minX, y: on ? rect.minY - 1 : rect.minY)
            .accessibilityElement()
            .accessibilityLabel(title)
            .accessibilityAddTraits(traits)
    }

    private var traits: AccessibilityTraits {
        if on { return [.isButton, .isSelected] }
        return .isButton
    }
}

/// The page's raised frame (its top edge is the tab strip's).
struct RetroPageFrame: View {
    var body: some View {
        Canvas { g, size in
            RetroDraw.pageFrame(g, size)
        }
        .allowsHitTesting(false)
    }
}

/// What the page shows: the tab's list, or the page opened in it.
struct RetroPageBody: View {
    @EnvironmentObject var nav: RetroNav

    var body: some View {
        if let page = nav.page, nav.tab.opensPages {
            RetroDetailPage(page: page)
                .id(page)
        } else {
            RetroTabRoot(tab: nav.tab)
        }
    }
}

struct RetroTabRoot: View {
    let tab: RetroTab
    @EnvironmentObject var app: AppModel

    var body: some View {
        switch tab {
        case .songs: RetroSongsPage()
        case .albums: RetroAlbumsPage()
        case .artists: RetroArtistsPage()
        case .lists: RetroListsPage()
        case .pc: RetroPCPanel(store: app.pc)
        case .lyrics: RetroLyricsPanel(lyrics: app.lyrics)
        case .eq: RetroEqualizerPane()
        }
    }
}

// MARK: - List boxes

/// A white sunken list box.
struct RetroListBox<Content: View>: View {
    @ViewBuilder var content: () -> Content

    var body: some View {
        content()
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .padding(2)
            .background(Retro.list)
            .overlay(RetroBevel(.sunken))
    }
}

/// Grey words in a list box ("No songs match …").
struct RetroListNote: View {
    let text: String
    var fill = true

    var body: some View {
        Text(text)
            .font(Retro.font(13))
            .foregroundColor(Retro.disabled)
            .fixedSize(horizontal: false, vertical: true)
            .padding(8)
            .frame(maxWidth: .infinity, maxHeight: fill ? CGFloat.infinity : nil, alignment: .topLeading)
    }
}

/// The empty library: two buttons to bring songs in.
struct RetroEmptyLibrary: View {
    @EnvironmentObject var app: AppModel

    var body: some View {
        VStack(spacing: 12) {
            Text("No songs yet.")
                .font(Retro.font(14, bold: true))
                .foregroundColor(Retro.text)
            Text("Add songs from the Files app.")
                .font(Retro.font(13))
                .foregroundColor(Retro.text)
                .multilineTextAlignment(.center)
            HStack(spacing: 8) {
                RetroTextButton(title: "Add Files…", minWidth: 104) { app.importFiles() }
                RetroTextButton(title: "Add Folder…", minWidth: 104) { app.importFolder() }
            }
        }
        .padding(12)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// The sunken white search field.
struct RetroSearchField: View {
    @Binding var text: String

    var body: some View {
        HStack(spacing: 6) {
            Text("Find:")
                .font(Retro.font(13))
                .foregroundColor(Retro.text)
            HStack(spacing: 4) {
                TextField("Search…", text: $text)
                    .font(Retro.font(13))
                    .foregroundColor(Retro.text)
                    .textFieldStyle(.plain)
                    .disableAutocorrection(true)
                    .textInputAutocapitalization(.never)
                    .submitLabel(.search)
                if !text.isEmpty {
                    Button { text = "" } label: {
                        RetroGlyph(kind: .cross)
                            .fill(Retro.text)
                            .frame(width: 18, height: 18)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(RetroPlainStyle())
                    .accessibilityLabel("Clear")
                }
            }
            .padding(.horizontal, 5)
            .frame(height: 26)
            .background(Retro.list)
            .overlay(RetroBevel(.sunken))
        }
    }
}

// MARK: - Songs

struct RetroSongsPage: View {
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var nav: RetroNav

    var body: some View {
        VStack(spacing: 6) {
            RetroSearchField(text: $nav.search)
            RetroListBox {
                if library.tracks.isEmpty {
                    RetroEmptyLibrary()
                } else {
                    RetroSongResults(tracks: library.search(nav.search), query: nav.search)
                }
            }
        }
    }
}

struct RetroSongResults: View {
    let tracks: [Track]
    let query: String

    var body: some View {
        if tracks.isEmpty {
            RetroListNote(text: "No songs match \u{201C}\(query)\u{201D}.")
        } else {
            RetroTrackList(tracks: tracks)
        }
    }
}

/// Songs in a list box. `numbered`: "01. Title" (an album); otherwise "Artist - Title". `playlistID`: the rows
/// are a playlist's (they can be taken out of it; `offsets` are their places in the playlist).
struct RetroTrackList: View {
    let tracks: [Track]
    var numbered = false
    var playlistID: String? = nil
    var offsets: [Int] = []
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var player: Player
    @EnvironmentObject var nav: RetroNav
    @State private var selected: String?

    var body: some View {
        let current = player.currentID
        ScrollView {
            LazyVStack(spacing: 0) {
                ForEach(tracks.indices, id: \.self) { i in
                    row(i, current: current)
                }
            }
        }
    }

    private func row(_ i: Int, current: String?) -> some View {
        let t = tracks[i]
        let key = "\(i)|\(t.id)"
        return RetroTrackRow(text: label(t, i), time: Fmt.time(t.duration), selected: selected == key,
                             playing: t.id == current)
            .contentShape(Rectangle())
            .onTapGesture { tap(i, key) }
            .contextMenu { menu(t, i) }
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isButton)
            .accessibilityHint("Tap again to play")
    }

    private func label(_ t: Track, _ i: Int) -> String {
        guard numbered else { return "\(t.displayArtist) - \(t.displayTitle)" }
        let n = t.trackNumber > 0 ? t.trackNumber : i + 1
        let number = n < 10 ? "0\(n)" : "\(n)"
        return "\(number). \(t.displayTitle)"
    }

    private func tap(_ i: Int, _ key: String) {
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
        if selected == key {
            app.play(tracks.map { $0.id }, startAt: i)
        } else {
            selected = key
        }
    }

    @ViewBuilder
    private func menu(_ t: Track, _ i: Int) -> some View {
        Button { app.play(tracks.map { $0.id }, startAt: i) } label: { Label("Play", systemImage: "play") }
        Button { app.playNext([t.id]) } label: { Label("Play Next", systemImage: "text.insert") }
        Button { app.addToQueue([t.id]) } label: { Label("Add to Queue", systemImage: "text.append") }
        Button { app.askPlaylist(for: [t.id]) } label: { Label("Add to Playlist…", systemImage: "music.note.list") }
        Button { app.infoFor = t } label: { Label("Get Info", systemImage: "info.circle") }
        if let pid = playlistID {
            Button { removeFromPlaylist(pid, i) } label: { Label("Remove from Playlist", systemImage: "minus.circle") }
        }
        Button(role: .destructive) { nav.alert = .deleteSong(t) } label: { Label("Delete…", systemImage: "trash") }
    }

    private func removeFromPlaylist(_ pid: String, _ i: Int) {
        let at = offsets.indices.contains(i) ? offsets[i] : i
        library.removeFromPlaylist(pid, at: IndexSet(integer: at))
        selected = nil
    }
}

/// One song line: the text on the left, the length on the right; navy and white when selected, bold when it
/// is the song the player has.
struct RetroTrackRow: View {
    let text: String
    let time: String
    let selected: Bool
    let playing: Bool

    var body: some View {
        HStack(spacing: 6) {
            Text(text)
                .font(Retro.font(13, bold: playing))
                .lineLimit(1)
            Spacer(minLength: 4)
            Text(time)
                .font(Retro.font(13, bold: playing).monospacedDigit())
                .lineLimit(1)
        }
        .foregroundColor(selected ? Color.white : Retro.text)
        .padding(.horizontal, 5)
        .frame(height: 24)
        .frame(maxWidth: .infinity)
        .background(selected ? Retro.navy : Retro.list)
    }
}

// MARK: - Albums and artists

struct RetroAlbumsPage: View {
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        RetroListBox {
            if library.albums.isEmpty {
                RetroEmptyLibrary()
            } else {
                RetroAlbumList(albums: library.albums)
            }
        }
    }
}

/// Albums in a list box: "Album - Artist (year)" with a small square cover. A tap opens the album.
struct RetroAlbumList: View {
    let albums: [Album]
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var nav: RetroNav

    var body: some View {
        ScrollView {
            LazyVStack(spacing: 0) {
                ForEach(albums) { album in
                    RetroCoverRow(coverID: album.artworkTrackID, seed: album.title, text: RetroAlbumList.label(album),
                                  detail: Fmt.count(album.trackIDs.count, "song"))
                        .contentShape(Rectangle())
                        .onTapGesture { nav.open(.album(album.id)) }
                        .contextMenu { RetroMenus.songs(album.trackIDs, app) }
                        .accessibilityElement(children: .combine)
                        .accessibilityAddTraits(.isButton)
                }
            }
        }
    }

    static func label(_ a: Album) -> String {
        let base = "\(a.title) - \(a.artist)"
        return a.year > 0 ? "\(base) (\(a.year))" : base
    }
}

struct RetroArtistsPage: View {
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        RetroListBox {
            if library.artists.isEmpty {
                RetroEmptyLibrary()
            } else {
                RetroArtistList(artists: library.artists)
            }
        }
    }
}

/// Artists in a list box, each with the cover of one of their albums. A tap opens the artist's albums.
struct RetroArtistList: View {
    let artists: [Artist]
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var nav: RetroNav

    var body: some View {
        ScrollView {
            LazyVStack(spacing: 0) {
                ForEach(artists) { artist in
                    RetroCoverRow(coverID: RetroArtistList.cover(artist), seed: RetroArtistList.seed(artist),
                                  text: artist.name, detail: Fmt.count(artist.trackCount, "song"))
                        .contentShape(Rectangle())
                        .onTapGesture { nav.open(.artist(artist.name)) }
                        .contextMenu { RetroMenus.songs(RetroArtistList.trackIDs(artist), app) }
                        .accessibilityElement(children: .combine)
                        .accessibilityAddTraits(.isButton)
                }
            }
        }
    }

    static func cover(_ a: Artist) -> String? {
        a.albums.first(where: { $0.artworkTrackID != nil })?.artworkTrackID
    }

    static func seed(_ a: Artist) -> String {
        a.albums.first?.title ?? a.name
    }

    static func trackIDs(_ a: Artist) -> [String] {
        a.albums.flatMap { $0.trackIDs }
    }
}

/// A list line with a 32 pt cover in a thin sunken frame.
struct RetroCoverRow: View {
    let coverID: String?
    let seed: String
    let text: String
    let detail: String

    var body: some View {
        HStack(spacing: 7) {
            CoverView(trackID: coverID, seed: seed, side: 32, corner: 0)
                .padding(1)
                .overlay(RetroBevel(.sunkenThin))
            Text(text)
                .font(Retro.font(13))
                .foregroundColor(Retro.text)
                .lineLimit(1)
            Spacer(minLength: 4)
            Text(detail)
                .font(Retro.font(12))
                .foregroundColor(Retro.disabled)
                .lineLimit(1)
        }
        .padding(.horizontal, 4)
        .padding(.vertical, 2)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Retro.list)
    }
}

// MARK: - Lists (playlists)

struct RetroListsPage: View {
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var nav: RetroNav

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 4) {
                RetroTextButton(title: "New…", minWidth: 72) { nav.prompt = .newPlaylist }
                Spacer(minLength: 0)
            }
            RetroListBox {
                ScrollView {
                    LazyVStack(spacing: 0) {
                        smartRows
                        Rectangle()
                            .fill(Retro.faceLight)
                            .frame(height: 1)
                            .padding(.vertical, 3)
                        playlistRows
                    }
                }
            }
        }
    }

    private var smartRows: some View {
        ForEach(RetroSmartList.allCases) { list in
            RetroListRow(smart: true, title: list.title, detail: "")
                .onTapGesture { nav.open(.smart(list)) }
        }
    }

    @ViewBuilder
    private var playlistRows: some View {
        if library.playlists.isEmpty {
            RetroListNote(text: "No playlists yet. Tap New… to make one.", fill: false)
        } else {
            ForEach(library.playlists) { list in
                RetroListRow(smart: false, title: list.name, detail: Fmt.count(list.trackIDs.count, "song"))
                    .onTapGesture { nav.open(.playlist(list.id)) }
                    .contextMenu { playlistMenu(list) }
            }
        }
    }

    @ViewBuilder
    private func playlistMenu(_ p: Playlist) -> some View {
        Button { app.play(p.trackIDs) } label: { Label("Play", systemImage: "play") }
        Button { app.shufflePlay(p.trackIDs) } label: { Label("Shuffle", systemImage: "shuffle") }
        Button { nav.prompt = .rename(p) } label: { Label("Rename…", systemImage: "pencil") }
        Button(role: .destructive) { nav.alert = .deletePlaylist(p) } label: { Label("Delete…", systemImage: "trash") }
    }
}

/// A playlist line with its page icon.
struct RetroListRow: View {
    let smart: Bool
    let title: String
    let detail: String

    var body: some View {
        HStack(spacing: 7) {
            RetroListIcon(smart: smart)
                .frame(width: 16, height: 16)
            Text(title)
                .font(Retro.font(13))
                .foregroundColor(Retro.text)
                .lineLimit(1)
            Spacer(minLength: 4)
            Text(detail)
                .font(Retro.font(12))
                .foregroundColor(Retro.disabled)
                .lineLimit(1)
        }
        .padding(.horizontal, 5)
        .frame(height: 28)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Retro.list)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
    }
}
