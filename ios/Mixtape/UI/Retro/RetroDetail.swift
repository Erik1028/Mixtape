import SwiftUI

// Pages opened inside a tab of the retro window (an album, an artist, a playlist, a smart list), and the small
// 1995 dialog that asks for a playlist's name.

/// Picks the page's view.
struct RetroDetailPage: View {
    let page: RetroPage

    var body: some View {
        if let id = page.albumID {
            RetroAlbumDetail(albumID: id)
        } else if let name = page.artistName {
            RetroArtistDetail(name: name)
        } else if let id = page.playlistID {
            RetroPlaylistDetail(playlistID: id)
        } else if let list = page.smartList {
            RetroSmartDetail(list: list)
        }
    }
}

/// "< Back", "Play", "Shuffle" - and for a playlist "Rename…" and "Delete…".
struct RetroDetailToolbar: View {
    let ids: [String]
    var playlist: Playlist? = nil
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var nav: RetroNav

    var body: some View {
        HStack(spacing: 4) {
            RetroTextButton(title: "< Back") { nav.back() }
            RetroTextButton(title: "Play") { app.play(ids) }
                .disabled(ids.isEmpty)
            RetroTextButton(title: "Shuffle") { app.shufflePlay(ids) }
                .disabled(ids.isEmpty)
            Spacer(minLength: 0)
            if let p = playlist {
                RetroTextButton(title: "Rename…") { nav.prompt = .rename(p) }
                RetroTextButton(title: "Delete…") { nav.alert = .deletePlaylist(p) }
            }
        }
    }
}

/// The page's picture (a cover, or a playlist's icon) in a sunken picture box, its name and a line about it.
struct RetroDetailHeader: View {
    let title: String
    let subtitle: String
    var coverID: String? = nil
    /// The generated cover's name; nil: the playlist icon instead of a cover.
    var seed: String? = nil
    var smart = false

    var body: some View {
        HStack(spacing: 9) {
            picture
                .frame(width: 44, height: 44)
                .padding(2)
                .background(Retro.list)
                .overlay(RetroBevel(.sunken))
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(Retro.font(14, bold: true))
                    .foregroundColor(Retro.text)
                    .lineLimit(1)
                Text(subtitle)
                    .font(Retro.font(12))
                    .foregroundColor(Retro.text)
                    .lineLimit(2)
            }
            Spacer(minLength: 0)
        }
    }

    @ViewBuilder
    private var picture: some View {
        if let s = seed {
            CoverView(trackID: coverID, seed: s, side: 44, corner: 0)
        } else {
            RetroListIcon(smart: smart)
        }
    }
}

/// A page whose album, artist or playlist is gone.
struct RetroGone: View {
    let text: String
    @EnvironmentObject var nav: RetroNav

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 4) {
                RetroTextButton(title: "< Back") { nav.back() }
                Spacer(minLength: 0)
            }
            RetroListBox {
                RetroListNote(text: text)
            }
        }
    }
}

// MARK: - Album

struct RetroAlbumDetail: View {
    let albumID: String
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        if let album = library.album(albumID) {
            VStack(alignment: .leading, spacing: 6) {
                RetroDetailToolbar(ids: album.trackIDs)
                RetroDetailHeader(title: album.title, subtitle: RetroAlbumDetail.subtitle(album),
                                  coverID: album.artworkTrackID, seed: album.title)
                RetroListBox {
                    RetroTrackList(tracks: library.tracks(album.trackIDs), numbered: true)
                }
            }
        } else {
            RetroGone(text: "This album is no longer in the library.")
        }
    }

    static func subtitle(_ a: Album) -> String {
        var parts = [a.artist]
        if a.year > 0 { parts.append(String(a.year)) }
        parts.append("\(Fmt.count(a.trackIDs.count, "song")), \(Fmt.length(a.duration))")
        return parts.joined(separator: " · ")
    }
}

// MARK: - Artist

struct RetroArtistDetail: View {
    let name: String
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        if let artist = library.artist(named: name) {
            VStack(alignment: .leading, spacing: 6) {
                RetroDetailToolbar(ids: RetroArtistList.trackIDs(artist))
                RetroDetailHeader(title: artist.name, subtitle: RetroArtistDetail.subtitle(artist),
                                  coverID: RetroArtistList.cover(artist), seed: RetroArtistList.seed(artist))
                RetroListBox {
                    RetroAlbumList(albums: artist.albums)
                }
            }
        } else {
            RetroGone(text: "This artist is no longer in the library.")
        }
    }

    static func subtitle(_ a: Artist) -> String {
        "\(Fmt.count(a.albums.count, "album")), \(Fmt.count(a.trackCount, "song"))"
    }
}

// MARK: - Playlists

struct RetroPlaylistDetail: View {
    let playlistID: String
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        if let p = library.playlist(playlistID) {
            let rows = RetroPlaylistDetail.resolve(p, in: library)
            RetroPlaylistContent(playlist: p, tracks: rows.tracks, offsets: rows.offsets)
        } else {
            RetroGone(text: "This playlist is no longer here.")
        }
    }

    /// The playlist's songs that are in the library, and where each sits in the playlist.
    static func resolve(_ p: Playlist, in library: LibraryStore) -> (tracks: [Track], offsets: [Int]) {
        var tracks: [Track] = []
        var offsets: [Int] = []
        for (i, id) in p.trackIDs.enumerated() {
            if let t = library.track(id) {
                tracks.append(t)
                offsets.append(i)
            }
        }
        return (tracks, offsets)
    }
}

struct RetroPlaylistContent: View {
    let playlist: Playlist
    let tracks: [Track]
    let offsets: [Int]

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            RetroDetailToolbar(ids: tracks.map { $0.id }, playlist: playlist)
            RetroDetailHeader(title: playlist.name, subtitle: subtitle)
            RetroListBox {
                if tracks.isEmpty {
                    RetroListNote(text: "This playlist is empty. Long-press a song and choose Add to Playlist… to put it here.")
                } else {
                    RetroTrackList(tracks: tracks, playlistID: playlist.id, offsets: offsets)
                }
            }
        }
    }

    private var subtitle: String {
        let total = tracks.reduce(0.0) { $0 + $1.duration }
        return "Playlist · \(Fmt.count(tracks.count, "song")), \(Fmt.length(total))"
    }
}

struct RetroSmartDetail: View {
    let list: RetroSmartList
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        let tracks = list.tracks(in: library)
        VStack(alignment: .leading, spacing: 6) {
            RetroDetailToolbar(ids: tracks.map { $0.id })
            RetroDetailHeader(title: list.title, subtitle: "Smart list · \(Fmt.count(tracks.count, "song"))", smart: true)
            RetroListBox {
                if tracks.isEmpty {
                    RetroListNote(text: list.emptyText)
                } else {
                    RetroTrackList(tracks: tracks)
                }
            }
        }
    }
}

// MARK: - The name dialog

/// "New Playlist" / "Rename Playlist": a small 1995 dialog on the teal desktop.
struct RetroNameSheet: View {
    let prompt: RetroPrompt
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @Environment(\.dismiss) private var dismiss
    @State private var name: String
    @FocusState private var focused: Bool

    init(prompt: RetroPrompt) {
        self.prompt = prompt
        _name = State(initialValue: prompt.initialName)
    }

    var body: some View {
        ZStack(alignment: .top) {
            Retro.desk.ignoresSafeArea()
            dialog
                .padding(.horizontal, 16)
                .padding(.top, 30)
        }
        .preferredColorScheme(.light)
        .transaction { t in t.animation = nil }
        .task {
            try? await Task.sleep(nanoseconds: 450_000_000)
            focused = true
        }
    }

    private var dialog: some View {
        VStack(spacing: 0) {
            RetroDialogCaption(title: prompt.title) { dismiss() }
            VStack(alignment: .leading, spacing: 10) {
                Text("Name:")
                    .font(Retro.font(13))
                    .foregroundColor(Retro.text)
                field
                buttons
            }
            .padding(10)
        }
        .padding(3)
        .background(Retro.face)
        .overlay(RetroBevel(.raised))
    }

    private var field: some View {
        TextField("", text: $name)
            .font(Retro.font(14))
            .foregroundColor(Retro.text)
            .textFieldStyle(.plain)
            .disableAutocorrection(true)
            .focused($focused)
            .submitLabel(.done)
            .onSubmit(commit)
            .padding(.horizontal, 5)
            .frame(height: 28)
            .background(Retro.list)
            .overlay(RetroBevel(.sunken))
    }

    private var buttons: some View {
        HStack(spacing: 6) {
            Spacer(minLength: 0)
            RetroTextButton(title: "OK", minWidth: 76) { commit() }
                .disabled(clean.isEmpty)
            RetroTextButton(title: "Cancel", minWidth: 76) { dismiss() }
        }
    }

    private var clean: String {
        name.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func commit() {
        let newName = clean
        guard !newName.isEmpty else { return }
        switch prompt {
        case .newPlaylist:
            app.newPlaylist(newName, with: [])
        case .rename(let p):
            library.renamePlaylist(p.id, to: newName)
        }
        dismiss()
    }
}

/// A dialog's navy caption with its close box.
struct RetroDialogCaption: View {
    let title: String
    let close: () -> Void

    var body: some View {
        HStack(spacing: 4) {
            Text(title)
                .font(Retro.font(13, bold: true))
                .foregroundColor(.white)
                .lineLimit(1)
            Spacer(minLength: 4)
            Button(action: close) {
                RetroCaptionButton(kind: .close)
            }
            .buttonStyle(RetroPlainStyle())
            .accessibilityLabel("Close")
        }
        .padding(.leading, 4)
        .padding(.trailing, 2)
        .frame(height: 20)
        .background(Retro.navy)
    }
}
