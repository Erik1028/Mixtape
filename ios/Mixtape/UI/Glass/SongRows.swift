import SwiftUI

// The modern look's song rows and the pieces every list on the dark ground shares: the row itself, the song
// actions (context menu, swipes, the delete confirmation), the Play / Shuffle pair and the list chrome.

// MARK: - The row

/// One song in a list: its cover, the title, "artist · album" under it and the length. The playing song's
/// title is in the accent, with a small speaker beside it.
struct SongRow: View {
    @EnvironmentObject var player: Player
    let track: Track

    var body: some View {
        HStack(spacing: 12) {
            CoverView(trackID: track.coverID, seed: track.album.isEmpty ? track.displayTitle : track.album,
                      side: 44, corner: 6)
            SongRowLabels(track: track, current: player.currentID == track.id)
            Spacer(minLength: 8)
            Text(Fmt.time(track.duration))
                .font(.system(size: 13).monospacedDigit())
                .foregroundColor(Theme.faint)
        }
        .contentShape(Rectangle())
    }
}

private struct SongRowLabels: View {
    let track: Track
    let current: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 5) {
                if current {
                    Image(systemName: "speaker.wave.2.fill")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundColor(Theme.accent)
                }
                Text(track.displayTitle)
                    .font(.system(size: 16, weight: current ? .semibold : .regular))
                    .foregroundColor(current ? Theme.accent : Theme.text)
                    .lineLimit(1)
            }
            Text(subtitle)
                .font(.system(size: 13))
                .foregroundColor(Theme.dim)
                .lineLimit(1)
        }
    }

    private var subtitle: String {
        track.album.isEmpty ? track.displayArtist : track.displayArtist + " \u{00B7} " + track.album
    }
}

/// Rows for a list of songs (each song once): tapping one plays the whole list from it.
struct SongListRows: View {
    @EnvironmentObject var app: AppModel
    let tracks: [Track]

    var body: some View {
        let ids = tracks.map(\.id)
        ForEach(Array(tracks.enumerated()), id: \.element.id) { i, t in
            Button {
                app.play(ids, startAt: i)
            } label: {
                SongRow(track: t)
            }
            .buttonStyle(LibraryRowButtonStyle())
            .songActions(track: t, list: ids, position: i)
            .libraryRow()
        }
    }
}

/// A list row's press: a faint wash over the whole row (the row's own button, so a photo cover is never tinted).
struct LibraryRowButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .background(
                Color.white.opacity(configuration.isPressed ? 0.08 : 0)
                    .padding(.horizontal, -16)
                    .padding(.vertical, -6)
            )
    }
}

// MARK: - Song actions

extension View {
    /// The song actions: a context menu (Play, Play Next, Add to Queue, Add to Playlist…, Get Info, Delete…),
    /// a leading swipe (Play Next, Add to Queue) and a trailing one (Delete, confirmed first).
    /// `list` is the list the song is in (Play plays it from this song); `position` is the song's place in it
    /// (a playlist can hold a song twice). With `onRemove` (a playlist), the trailing swipe takes the song out
    /// of that list instead, and the menu offers it too.
    func songActions(track: Track, list: [String], position: Int? = nil,
                     onRemove: (() -> Void)? = nil) -> some View {
        modifier(SongActionsModifier(track: track, list: list, position: position, onRemove: onRemove))
    }
}

struct SongActionsModifier: ViewModifier {
    @EnvironmentObject var app: AppModel
    let track: Track
    let list: [String]
    let position: Int?
    let onRemove: (() -> Void)?
    @State private var confirmDelete = false

    func body(content: Content) -> some View {
        content
            .contextMenu { menu }
            .swipeActions(edge: .leading, allowsFullSwipe: true) { leading }
            .swipeActions(edge: .trailing, allowsFullSwipe: false) { trailing }
            .confirmationDialog("Delete this song from your iPhone?", isPresented: $confirmDelete,
                                titleVisibility: .visible) {
                Button("Delete Song", role: .destructive) { app.delete([track.id]) }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("\u{201C}\(track.displayTitle)\u{201D} and its file are removed from Mixtape and from every playlist.")
            }
    }

    @ViewBuilder private var menu: some View {
        Button { playFromHere() } label: { Label("Play", systemImage: "play") }
        Button { app.playNext([track.id]) } label: { Label("Play Next", systemImage: "text.insert") }
        Button { app.addToQueue([track.id]) } label: { Label("Add to Queue", systemImage: "text.append") }
        Button { app.askPlaylist(for: [track.id]) } label: { Label("Add to Playlist\u{2026}", systemImage: "text.badge.plus") }
        Button { app.infoFor = track } label: { Label("Get Info", systemImage: "info.circle") }
        if let onRemove {
            Button(role: .destructive) { onRemove() } label: { Label("Remove from Playlist", systemImage: "minus.circle") }
        }
        Button(role: .destructive) { confirmDelete = true } label: { Label("Delete\u{2026}", systemImage: "trash") }
    }

    @ViewBuilder private var leading: some View {
        Button { app.playNext([track.id]) } label: { Label("Play Next", systemImage: "text.insert") }
            .tint(Theme.accent)
        Button { app.addToQueue([track.id]) } label: { Label("Add to Queue", systemImage: "text.append") }
            .tint(Theme.accentDeep)
    }

    @ViewBuilder private var trailing: some View {
        if let onRemove {
            Button { onRemove() } label: { Label("Remove", systemImage: "minus.circle") }
                .tint(Color.orange)
        } else {
            // not role .destructive: that would take the row away before the listener confirms
            Button { confirmDelete = true } label: { Label("Delete", systemImage: "trash") }
                .tint(Color.red)
        }
    }

    private func playFromHere() {
        guard !list.isEmpty else {
            app.play([track.id])
            return
        }
        let at = position ?? list.firstIndex(of: track.id) ?? 0
        app.play(list, startAt: min(max(0, at), list.count - 1))
    }
}

// MARK: - Shared pieces

/// "Play" and "Shuffle", side by side. Play plays in order (shuffle off); Shuffle shuffles.
struct LibraryPlayShuffle: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var player: Player
    let ids: [String]
    /// The Play button's fill (an album's cover accent), Mixtape's teal when nil.
    var accent: Color? = nil

    var body: some View {
        HStack(spacing: 12) {
            GlassPillButton(title: "Play", systemName: "play.fill", prominent: true, accent: accent) {
                player.setShuffle(false)
                app.play(ids)
            }
            GlassPillButton(title: "Shuffle", systemName: "shuffle") {
                app.shufflePlay(ids)
            }
        }
        .disabled(ids.isEmpty)
        .opacity(ids.isEmpty ? 0.45 : 1)
    }
}

/// A quiet centred note in a list: a symbol, a title and a line.
struct LibraryNote: View {
    let symbol: String
    let title: String
    let text: String

    var body: some View {
        VStack(spacing: 8) {
            Image(systemName: symbol)
                .font(.system(size: 34, weight: .light))
                .foregroundColor(Theme.faint)
                .padding(.bottom, 4)
            Text(title)
                .font(.headline)
                .foregroundColor(Theme.text)
            Text(text)
                .font(.subheadline)
                .foregroundColor(Theme.dim)
                .multilineTextAlignment(.center)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 40)
        .padding(.horizontal, 16)
    }
}

/// While the library is still being read (the harness's first launch): a spinner on the ground.
struct LibraryLoading: View {
    var body: some View {
        ProgressView()
            .tint(Theme.accent)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(GlassBackdrop())
    }
}

extension View {
    /// A song (or artist, or playlist) row on the dark ground: no fill, a faint separator, the app's insets.
    func libraryRow() -> some View {
        self
            .listRowBackground(Color.clear)
            .listRowSeparatorTint(Theme.line)
            .listRowInsets(EdgeInsets(top: 6, leading: 16, bottom: 6, trailing: 16))
    }

    /// A row that is not a list item (headers, pickers, buttons, notes): no fill, no separator.
    func libraryPlainRow(top: CGFloat = 6, bottom: CGFloat = 6) -> some View {
        self
            .listRowBackground(Color.clear)
            .listRowSeparator(.hidden)
            .listRowInsets(EdgeInsets(top: top, leading: 16, bottom: bottom, trailing: 16))
    }

    /// A plain list on the modern look's ground.
    func libraryList() -> some View {
        self
            .listStyle(.plain)
            .clearListBackground()
            .background(GlassBackdrop())
    }
}
