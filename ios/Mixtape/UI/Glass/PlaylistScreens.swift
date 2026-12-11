import SwiftUI
import UIKit

// The modern look's Playlists tab: three smart lists ("Made for You") and the listener's own playlists, a
// playlist's screen (reorder, remove, rename, add songs, delete) and a smart list's screen.

// MARK: - The tab

/// The Playlists tab's root (inside its NavStack). The harness can open the first playlist directly.
struct GlassPlaylistsTab: View {
    var body: some View {
        if Harness.screen == "playlist" {
            PlaylistsHarnessRoot()
        } else {
            PlaylistsHome()
        }
    }
}

private struct PlaylistsHarnessRoot: View {
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        if let p = library.playlists.first {
            PlaylistScreen(playlistID: p.id)
        } else {
            LibraryLoading()
        }
    }
}

private struct PlaylistsHome: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @State private var showNew = false
    @State private var pendingDelete: Playlist?

    var body: some View {
        List {
            PlaylistsHeading(title: "Made for You")
                .libraryPlainRow(top: 4, bottom: 4)
            PlaylistsSmartRows()
            PlaylistsHeading(title: "My Playlists")
                .libraryPlainRow(top: 24, bottom: 4)
            PlaylistsUserRows(pendingDelete: $pendingDelete, showNew: $showNew)
        }
        .libraryList()
        .navigationTitle("Playlists")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Menu {
                    Button { showNew = true } label: { Label("New Playlist\u{2026}", systemImage: "plus") }
                    // an .m3u / .m3u8 from the Files app; its songs are found in the library
                    Button { app.importPlaylistFile() } label: {
                        Label("Import Playlist\u{2026}", systemImage: "square.and.arrow.down")
                    }
                } label: {
                    Image(systemName: "plus")
                }
                .accessibilityLabel("Add Playlist")
            }
        }
        .sheet(isPresented: $showNew) {
            PlaylistNameSheet(title: "New Playlist", confirm: "Create", initial: "") { name in
                app.newPlaylist(name, with: [])
            }
            .halfSheet()
        }
        .confirmationDialog(deleteTitle, isPresented: deleting, titleVisibility: .visible,
                            presenting: pendingDelete) { p in
            Button("Delete Playlist", role: .destructive) { library.deletePlaylist(p.id) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("The songs stay in your library.")
        }
    }

    private var deleteTitle: String {
        guard let p = pendingDelete else { return "Delete this playlist?" }
        return "Delete \u{201C}\(p.name)\u{201D}?"
    }

    private var deleting: Binding<Bool> {
        let pending = $pendingDelete
        return Binding(get: { pending.wrappedValue != nil },
                       set: { if !$0 { pending.wrappedValue = nil } })
    }
}

private struct PlaylistsHeading: View {
    let title: String

    var body: some View {
        Text(title)
            .font(.title3.bold())
            .foregroundColor(Theme.text)
    }
}

// MARK: - Made for You

private struct PlaylistsSmartRows: View {
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        PlaylistsSmartLink(title: "Recently Added", symbol: "sparkles",
                           colors: [Theme.accent, Theme.accentDeep], tracks: library.recentlyAdded)
        PlaylistsSmartLink(title: "Most Played", symbol: "flame.fill",
                           colors: [Color(red: 1.0, green: 0.62, blue: 0.25), Color(red: 0.80, green: 0.18, blue: 0.30)],
                           tracks: library.mostPlayed)
        PlaylistsSmartLink(title: "Recently Played", symbol: "clock.arrow.circlepath",
                           colors: [Color(red: 0.58, green: 0.42, blue: 1.0), Color(red: 0.16, green: 0.30, blue: 0.78)],
                           tracks: library.recentlyPlayed)
    }
}

private struct PlaylistsSmartLink: View {
    let title: String
    let symbol: String
    let colors: [Color]
    let tracks: [Track]

    var body: some View {
        NavigationLink(destination: SmartListScreen(title: title, tracks: tracks)) {
            HStack(spacing: 14) {
                PlaylistsSmartTile(symbol: symbol, colors: colors, side: 56)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.system(size: 17, weight: .semibold))
                        .foregroundColor(Theme.text)
                        .lineLimit(1)
                    Text(Fmt.count(tracks.count, "song"))
                        .font(.system(size: 13))
                        .foregroundColor(Theme.dim)
                }
            }
            .padding(.vertical, 2)
        }
        .libraryRow()
    }
}

private struct PlaylistsSmartTile: View {
    let symbol: String
    let colors: [Color]
    var side: CGFloat = 56

    var body: some View {
        ZStack {
            LinearGradient(colors: colors, startPoint: .topLeading, endPoint: .bottomTrailing)
            Image(systemName: symbol)
                .font(.system(size: side * 0.4, weight: .semibold))
                .foregroundColor(Color.white.opacity(0.95))
        }
        .frame(width: side, height: side)
        .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
    }
}

// MARK: - My Playlists

private struct PlaylistsUserRows: View {
    @EnvironmentObject var library: LibraryStore
    @Binding var pendingDelete: Playlist?
    @Binding var showNew: Bool

    var body: some View {
        if library.playlists.isEmpty {
            PlaylistsEmptyNote(showNew: $showNew)
                .libraryPlainRow(top: 10, bottom: 10)
        }
        ForEach(library.playlists) { p in
            NavigationLink(destination: PlaylistScreen(playlistID: p.id)) {
                PlaylistsRow(playlist: p)
            }
            .libraryRow()
            .swipeActions(edge: .trailing, allowsFullSwipe: false) {
                Button { pendingDelete = p } label: { Label("Delete", systemImage: "trash") }
                    .tint(Color.red)
            }
        }
    }
}

private struct PlaylistsEmptyNote: View {
    @Binding var showNew: Bool

    var body: some View {
        VStack(spacing: 14) {
            Text("Make a playlist with +, or from any song's Add to Playlist.")
                .font(.subheadline)
                .foregroundColor(Theme.dim)
                .multilineTextAlignment(.center)
            GlassPillButton(title: "New Playlist", systemName: "plus") { showNew = true }
                .frame(maxWidth: 240)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 8)
    }
}

private struct PlaylistsRow: View {
    let playlist: Playlist

    var body: some View {
        HStack(spacing: 14) {
            PlaylistMosaic(trackIDs: playlist.trackIDs, name: playlist.name, side: 56, corner: 8)
            VStack(alignment: .leading, spacing: 2) {
                Text(playlist.name)
                    .font(.system(size: 17, weight: .semibold))
                    .foregroundColor(Theme.text)
                    .lineLimit(1)
                Text(Fmt.count(playlist.trackIDs.count, "song"))
                    .font(.system(size: 13))
                    .foregroundColor(Theme.dim)
            }
        }
        .padding(.vertical, 2)
    }
}

// MARK: - Mosaic

/// A playlist's cover: its first four different album covers as a 2×2 mosaic, one cover when it has fewer,
/// a generated cover when it is empty.
struct PlaylistMosaic: View {
    @EnvironmentObject var library: LibraryStore
    let trackIDs: [String]
    let name: String
    var side: CGFloat = 56
    var corner: CGFloat = 8

    var body: some View {
        tiles(mosaicTiles)
            .frame(width: side, height: side)
            .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
    }

    @ViewBuilder private func tiles(_ list: [PlaylistMosaicTile]) -> some View {
        if list.count >= 4 {
            VStack(spacing: 0) {
                HStack(spacing: 0) {
                    cell(list[0], side / 2)
                    cell(list[1], side / 2)
                }
                HStack(spacing: 0) {
                    cell(list[2], side / 2)
                    cell(list[3], side / 2)
                }
            }
        } else if let first = list.first {
            cell(first, side)
        } else {
            GeneratedCover(seed: name)
        }
    }

    private func cell(_ tile: PlaylistMosaicTile, _ size: CGFloat) -> some View {
        CoverImage(trackID: tile.trackID, seed: tile.seed, pixels: Int(size * UIScreen.main.scale))
            .frame(width: size, height: size)
            .clipped()
    }

    /// One cover per album, in playlist order, at most four (the first 400 songs are enough to look at).
    private var mosaicTiles: [PlaylistMosaicTile] {
        var seen = Set<String>()
        var out: [PlaylistMosaicTile] = []
        for id in trackIDs.prefix(400) {
            guard let t = library.track(id) else { continue }
            if seen.contains(t.albumKey) { continue }
            seen.insert(t.albumKey)
            out.append(PlaylistMosaicTile(trackID: t.coverID, seed: t.album.isEmpty ? t.displayTitle : t.album))
            if out.count == 4 { break }
        }
        return out
    }
}

private struct PlaylistMosaicTile {
    let trackID: String?
    let seed: String
}

// MARK: - A playlist

/// A playlist: the mosaic, the name, "N songs, M min", Play / Shuffle and the songs, which can be reordered
/// and removed (Edit), plus Rename…, Add Songs… and Delete Playlist… in the menu.
struct PlaylistScreen: View {
    @EnvironmentObject var library: LibraryStore
    let playlistID: String

    var body: some View {
        if let p = library.playlist(playlistID) {
            PlaylistDetail(playlist: p)
        } else {
            LibraryNote(symbol: "music.note.list", title: "Playlist Deleted",
                        text: "This playlist is no longer on your iPhone.")
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(GlassBackdrop())
        }
    }
}

private enum PlaylistSheetKind: String, Identifiable {
    case rename, addSongs
    var id: String { rawValue }
}

/// One row of a playlist: its place (a song can be in a playlist twice) and the song.
private struct PlaylistEntry: Identifiable {
    let id: Int
    let track: Track
}

private struct PlaylistDetail: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @Environment(\.dismiss) private var dismiss
    let playlist: Playlist
    @State private var sheet: PlaylistSheetKind?
    @State private var confirmDelete = false
    /// The playlist written as an .m3u8, waiting in the share sheet.
    @State private var exported: ExportedFile?

    var body: some View {
        List {
            PlaylistHeader(playlist: playlist)
                .libraryPlainRow(top: 8, bottom: 16)
            if playlist.trackIDs.isEmpty {
                PlaylistEmptyNote(sheet: $sheet)
                    .libraryPlainRow(top: 10, bottom: 10)
            }
            rows
        }
        .libraryList()
        .navigationTitle("")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItemGroup(placement: .navigationBarTrailing) {
                EditButton()
                PlaylistMenu(sheet: $sheet, confirmDelete: $confirmDelete) {
                    exported = app.exportPlaylist(library.playlist(playlist.id) ?? playlist)
                }
            }
        }
        .sheet(item: $sheet) { kind in
            sheetContent(kind)
        }
        // a second sheet hangs off a background view (one view presents one sheet reliably on iOS 15)
        .background(
            Color.clear
                .sheet(item: $exported) { file in
                    ShareSheet(items: [file.url])
                        .ignoresSafeArea()
                }
        )
        .confirmationDialog("Delete \u{201C}\(playlist.name)\u{201D}?", isPresented: $confirmDelete,
                            titleVisibility: .visible) {
            Button("Delete Playlist", role: .destructive) { deletePlaylist() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("The songs stay in your library.")
        }
    }

    private var entries: [PlaylistEntry] {
        playlist.trackIDs.enumerated().map { pair in
            PlaylistEntry(id: pair.offset,
                          track: library.track(pair.element) ?? Track(id: pair.element, file: "", title: "Missing Song"))
        }
    }

    private var rows: some View {
        let ids = playlist.trackIDs
        let list = playlist.id
        return ForEach(entries) { e in
            Button {
                app.play(ids, startAt: e.id)
            } label: {
                SongRow(track: e.track)
            }
            .buttonStyle(LibraryRowButtonStyle())
            .songActions(track: e.track, list: ids, position: e.id,
                         onRemove: { library.removeFromPlaylist(list, at: IndexSet(integer: e.id)) })
            .libraryRow()
        }
        .onMove { from, to in library.movePlaylistTracks(list, from: from, to: to) }
        .onDelete { offsets in library.removeFromPlaylist(list, at: offsets) }
    }

    @ViewBuilder private func sheetContent(_ kind: PlaylistSheetKind) -> some View {
        switch kind {
        case .rename:
            PlaylistNameSheet(title: "Rename Playlist", confirm: "Save", initial: playlist.name) { name in
                library.renamePlaylist(playlist.id, to: name)
            }
            .halfSheet()
        case .addSongs:
            PlaylistAddSongsSheet(playlist: playlist)
                .environmentObject(app)
                .environmentObject(library)
                .environmentObject(app.player)
        }
    }

    /// Back to the list first, then the playlist goes (so this screen never shows "deleted" on its way out).
    private func deletePlaylist() {
        let id = playlist.id
        let lib = library
        dismiss()
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 400_000_000)
            lib.deletePlaylist(id)
        }
    }
}

private struct PlaylistMenu: View {
    @Binding var sheet: PlaylistSheetKind?
    @Binding var confirmDelete: Bool
    /// Writes the playlist as an .m3u8 and offers it to the share sheet.
    let export: () -> Void

    var body: some View {
        Menu {
            Button { sheet = .rename } label: { Label("Rename\u{2026}", systemImage: "pencil") }
            Button { sheet = .addSongs } label: { Label("Add Songs\u{2026}", systemImage: "plus") }
            Button(action: export) { Label("Export as M3U\u{2026}", systemImage: "square.and.arrow.up") }
            Button(role: .destructive) { confirmDelete = true } label: {
                Label("Delete Playlist\u{2026}", systemImage: "trash")
            }
        } label: {
            Image(systemName: "ellipsis.circle")
        }
        .accessibilityLabel("Playlist Options")
    }
}

private struct PlaylistHeader: View {
    @EnvironmentObject var library: LibraryStore
    let playlist: Playlist

    var body: some View {
        VStack(spacing: 0) {
            PlaylistMosaic(trackIDs: playlist.trackIDs, name: playlist.name, side: 200, corner: 14)
                .shadow(color: Color.black.opacity(0.5), radius: 20, x: 0, y: 10)
                .padding(.bottom, 20)
            Text(playlist.name)
                .font(.title2.bold())
                .foregroundColor(Theme.text)
                .multilineTextAlignment(.center)
                .lineLimit(3)
            Text(summary)
                .font(.subheadline)
                .foregroundColor(Theme.dim)
                .padding(.top, 4)
            LibraryPlayShuffle(ids: playlist.trackIDs)
                .padding(.top, 20)
        }
        .frame(maxWidth: .infinity)
    }

    /// "12 songs, 48 min"
    private var summary: String {
        if playlist.trackIDs.isEmpty { return "No songs yet" }
        let total = library.tracks(playlist.trackIDs).reduce(0.0) { $0 + $1.duration }
        return Fmt.count(playlist.trackIDs.count, "song") + ", " + Fmt.length(total)
    }
}

private struct PlaylistEmptyNote: View {
    @Binding var sheet: PlaylistSheetKind?

    var body: some View {
        VStack(spacing: 14) {
            Text("This playlist is empty.")
                .font(.subheadline)
                .foregroundColor(Theme.dim)
            GlassPillButton(title: "Add Songs", systemName: "plus") { sheet = .addSongs }
                .frame(maxWidth: 240)
        }
        .frame(maxWidth: .infinity)
    }
}

// MARK: - Sheets

/// A name for a playlist: a new one, or a rename.
struct PlaylistNameSheet: View {
    @Environment(\.dismiss) private var dismiss
    let title: String
    let confirm: String
    let onSave: (String) -> Void
    @State private var name: String
    @FocusState private var focused: Bool

    init(title: String, confirm: String, initial: String, onSave: @escaping (String) -> Void) {
        self.title = title
        self.confirm = confirm
        self.onSave = onSave
        _name = State(initialValue: initial)
    }

    private var clean: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        NavStack {
            List {
                Section {
                    TextField("Playlist Name", text: $name)
                        .focused($focused)
                        .submitLabel(.done)
                        .onSubmit { save() }
                }
                .listRowBackground(Theme.surface2)
            }
            .listStyle(.insetGrouped)
            .clearListBackground()
            .background(GlassBackdrop())
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(confirm) { save() }
                        .disabled(clean.isEmpty)
                }
            }
        }
        .task {
            // the sheet has to be up before the keyboard can come
            try? await Task.sleep(nanoseconds: 450_000_000)
            focused = true
        }
    }

    private func save() {
        guard !clean.isEmpty else { return }
        onSave(clean)
        dismiss()
    }
}

/// Every song in the library with a tick to pick it; "Add" puts the picked ones at the end of the playlist.
private struct PlaylistAddSongsSheet: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @Environment(\.dismiss) private var dismiss
    let playlist: Playlist
    @State private var picked = Set<String>()
    @State private var filter = ""

    var body: some View {
        NavStack {
            List {
                ForEach(library.search(filter)) { t in
                    Button {
                        toggle(t.id)
                    } label: {
                        PlaylistPickRow(track: t, on: picked.contains(t.id))
                    }
                    .buttonStyle(LibraryRowButtonStyle())
                    .libraryRow()
                }
            }
            .libraryList()
            .searchable(text: $filter, placement: .navigationBarDrawer(displayMode: .always), prompt: "Find songs")
            .navigationTitle("Add Songs")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(addTitle) { add() }
                        .disabled(picked.isEmpty)
                }
            }
        }
    }

    private var addTitle: String { picked.isEmpty ? "Add" : "Add (\(picked.count))" }

    private func toggle(_ id: String) {
        if picked.contains(id) { picked.remove(id) } else { picked.insert(id) }
    }

    private func add() {
        let ids = library.tracks.filter { picked.contains($0.id) }.map(\.id)
        guard !ids.isEmpty else { return }
        library.addToPlaylist(playlist.id, trackIDs: ids)
        app.say(Fmt.count(ids.count, "song") + " added to \u{201C}\(playlist.name)\u{201D}")
        dismiss()
    }
}

private struct PlaylistPickRow: View {
    let track: Track
    let on: Bool

    var body: some View {
        HStack(spacing: 12) {
            CoverView(trackID: track.coverID, seed: track.album.isEmpty ? track.displayTitle : track.album,
                      side: 40, corner: 6)
            VStack(alignment: .leading, spacing: 2) {
                Text(track.displayTitle)
                    .font(.system(size: 16))
                    .foregroundColor(Theme.text)
                    .lineLimit(1)
                Text(track.displayArtist)
                    .font(.system(size: 13))
                    .foregroundColor(Theme.dim)
                    .lineLimit(1)
            }
            Spacer(minLength: 8)
            Image(systemName: on ? "checkmark.circle.fill" : "circle")
                .font(.system(size: 22))
                .foregroundColor(on ? Theme.accent : Theme.faint)
        }
        .contentShape(Rectangle())
    }
}

// MARK: - A smart list

/// Recently Added, Most Played or Recently Played: Play / Shuffle and the songs (no editing).
struct SmartListScreen: View {
    let title: String
    let tracks: [Track]

    var body: some View {
        List {
            if tracks.isEmpty {
                LibraryNote(symbol: "music.note", title: "Nothing Here Yet",
                            text: "Songs show up here as you add and play music.")
                    .libraryPlainRow()
            } else {
                LibraryPlayShuffle(ids: tracks.map(\.id))
                    .libraryPlainRow(top: 8, bottom: 14)
                SongListRows(tracks: tracks)
            }
        }
        .libraryList()
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.large)
    }
}
