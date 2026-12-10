import SwiftUI
import UIKit

/// "Up Next": the playing song, then the rest of the queue. Tap a song to play it, swipe to take it out, drag
/// to reorder (long-press on iOS 16+, or Edit). Shuffle and repeat in the bar; Clear empties what is left.
struct QueueView: View {
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var player: Player
    @Environment(\.dismiss) private var dismiss

    @State private var editMode: EditMode = .inactive

    var body: some View {
        NavStack {
            list
                .navigationTitle("Up Next")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar { toolbarItems }
        }
        .preferredColorScheme(.dark)
    }

    private var list: some View {
        List {
            Section {
                UpNextNowRow()
                    .listRowBackground(Theme.surface)
            }
            Section {
                upNextRows
            } header: {
                upNextHeader
            }
        }
        .listStyle(.insetGrouped)
        .clearListBackground()
        .background(UpNextGround().ignoresSafeArea())
        .environment(\.editMode, $editMode)
        .onChange(of: player.upNext.isEmpty) { empty in
            if empty { editMode = .inactive }
        }
    }

    @ViewBuilder
    private var upNextRows: some View {
        if player.upNext.isEmpty {
            HStack(spacing: 10) {
                Image(systemName: "music.note.list")
                    .foregroundColor(Theme.faint)
                Text("Nothing up next")
                    .foregroundColor(Theme.dim)
            }
            .padding(.vertical, 6)
            .listRowBackground(Theme.surface)
        } else {
            ForEach(Array(player.upNext.enumerated()), id: \.offset) { offset, trackID in
                Button {
                    jump(offset)
                } label: {
                    UpNextSongRow(trackID: trackID)
                }
                .listRowBackground(Theme.surface)
            }
            .onMove { source, destination in
                player.moveUpNext(from: source, to: destination)
            }
            .onDelete { offsets in
                player.removeUpNext(at: offsets)
            }
        }
    }

    private var upNextHeader: some View {
        HStack {
            Text(summary)
                .textCase(nil)
            Spacer()
            if !player.upNext.isEmpty {
                Button(editTitle) {
                    withAnimation { editMode = editMode.isEditing ? .inactive : .active }
                }
                .font(.footnote.weight(.semibold))
                .foregroundColor(Theme.accent)
                .textCase(nil)
            }
        }
    }

    private var summary: String {
        let next = player.upNext
        guard !next.isEmpty else { return "Up Next" }
        let total = next.reduce(0.0) { $0 + (library.track($1)?.duration ?? 0) }
        return Fmt.count(next.count, "song") + " \u{00B7} " + Fmt.length(total)
    }

    @ToolbarContentBuilder
    private var toolbarItems: some ToolbarContent {
        ToolbarItem(placement: .navigationBarLeading) {
            Button("Clear") {
                withAnimation(Theme.snappy) { player.clearUpNext() }
            }
            .disabled(player.upNext.isEmpty)
        }
        ToolbarItemGroup(placement: .navigationBarTrailing) {
            Button {
                player.setShuffle(!player.shuffle)
            } label: {
                Image(systemName: "shuffle")
                    .foregroundColor(player.shuffle ? Theme.accent : Theme.dim)
            }
            .accessibilityLabel(shuffleLabel)
            Button {
                player.cycleRepeat()
            } label: {
                Image(systemName: repeatSymbol)
                    .foregroundColor(player.repeatMode == .off ? Theme.dim : Theme.accent)
            }
            .accessibilityLabel(repeatLabel)
            Button("Done") { dismiss() }
                .font(.body.weight(.semibold))
        }
    }

    private var editTitle: String { editMode.isEditing ? "Done" : "Edit" }

    private var shuffleLabel: String { player.shuffle ? "Shuffle On" : "Shuffle Off" }

    private var repeatSymbol: String { player.repeatMode == .one ? "repeat.1" : "repeat" }

    private var repeatLabel: String {
        switch player.repeatMode {
        case .off: return "Repeat Off"
        case .all: return "Repeat All"
        case .one: return "Repeat One"
        }
    }

    private func jump(_ offset: Int) {
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        player.jump(to: player.index + 1 + offset)
    }
}

/// The song that is playing, at the top of the queue.
private struct UpNextNowRow: View {
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var player: Player

    private var track: Track? {
        guard let c = player.current else { return nil }
        return library.track(c.id) ?? c
    }

    var body: some View {
        HStack(spacing: 14) {
            artwork
            VStack(alignment: .leading, spacing: 3) {
                if let t = track {
                    HStack(spacing: 5) {
                        Image(systemName: player.isPlaying ? "speaker.wave.2.fill" : "pause.fill")
                        Text("Now Playing")
                    }
                    .font(.caption.weight(.semibold))
                    .foregroundColor(Theme.accent)
                    Text(t.displayTitle)
                        .font(.headline)
                        .foregroundColor(Theme.text)
                        .lineLimit(1)
                    Text(t.displayArtist)
                        .font(.subheadline)
                        .foregroundColor(Theme.dim)
                        .lineLimit(1)
                } else {
                    Text("Not Playing")
                        .font(.headline)
                        .foregroundColor(Theme.dim)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(.vertical, 4)
    }

    @ViewBuilder
    private var artwork: some View {
        if let t = track {
            CoverView(trackID: t.coverID, seed: t.album.isEmpty ? t.title : t.album, side: 56, corner: 8)
        } else {
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(Theme.surface2)
                .frame(width: 56, height: 56)
                .overlay(
                    Image(systemName: "music.note")
                        .font(.system(size: 22, weight: .semibold))
                        .foregroundColor(Theme.faint)
                )
        }
    }
}

/// One song waiting in the queue.
private struct UpNextSongRow: View {
    let trackID: String
    @EnvironmentObject var library: LibraryStore

    private var track: Track? { library.track(trackID) }

    var body: some View {
        HStack(spacing: 12) {
            CoverView(trackID: track?.coverID, seed: seed, side: 44, corner: 6)
            VStack(alignment: .leading, spacing: 2) {
                Text(track?.displayTitle ?? "Missing Song")
                    .font(.body)
                    .foregroundColor(Theme.text)
                    .lineLimit(1)
                Text(track?.displayArtist ?? "")
                    .font(.subheadline)
                    .foregroundColor(Theme.dim)
                    .lineLimit(1)
            }
            Spacer(minLength: 8)
            Text(Fmt.time(track?.duration ?? 0))
                .font(.footnote.monospacedDigit())
                .foregroundColor(Theme.faint)
        }
        .padding(.vertical, 2)
        .contentShape(Rectangle())
    }

    private var seed: String {
        guard let t = track else { return trackID }
        return t.album.isEmpty ? t.title : t.album
    }
}

/// Behind the list: the app's dark ground, or nothing on iOS 26 so the glass sheet shows through.
private struct UpNextGround: View {
    var body: some View {
        if #available(iOS 26.0, *) {
            Color.clear
        } else {
            Theme.bg
        }
    }
}
