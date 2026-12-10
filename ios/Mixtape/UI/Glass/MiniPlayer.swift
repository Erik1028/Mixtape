import SwiftUI
import UIKit

/// The playing song as a compact bar over the tabs: cover, title and artist, play/pause and next, and a thin
/// progress line along the bottom. A tap anywhere but the buttons opens Now Playing.
/// `standalone`: the bar draws its own glass card (iOS 15-18); false inside iOS 26's tab-bar accessory, which
/// brings the glass itself, so the bar only fills the height it is given.
struct MiniPlayer: View {
    var standalone: Bool

    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var player: Player

    var body: some View {
        if standalone {
            bar(cover: 40)
                .frame(height: 60)
                .overlay(MiniPlayerProgress().padding(.horizontal, 20).padding(.bottom, 4), alignment: .bottom)
                .glassSurface(RoundedRectangle(cornerRadius: 22, style: .continuous))
                .shadow(color: Color.black.opacity(0.25), radius: 14, x: 0, y: 6)
        } else {
            bar(cover: 32)
                .frame(maxHeight: .infinity)
                .overlay(MiniPlayerProgress().padding(.horizontal, 24).padding(.bottom, 2), alignment: .bottom)
        }
    }

    /// The song as the library has it now (a Get Info edit shows at once), else as the player loaded it.
    private var track: Track? {
        guard let c = player.current else { return nil }
        return library.track(c.id) ?? c
    }

    private func bar(cover side: CGFloat) -> some View {
        HStack(spacing: 12) {
            artwork(side)
            titles
            Spacer(minLength: 4)
            HStack(spacing: 0) {
                playButton
                nextButton
            }
        }
        .padding(.leading, standalone ? 10 : 12)
        .padding(.trailing, standalone ? 6 : 8)
        .contentShape(Rectangle())
        .onTapGesture { open() }
    }

    @ViewBuilder
    private func artwork(_ side: CGFloat) -> some View {
        if let t = track {
            CoverView(trackID: t.coverID, seed: t.album.isEmpty ? t.title : t.album, side: side, corner: 8)
        } else {
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(Theme.surface2)
                .frame(width: side, height: side)
                .overlay(
                    Image(systemName: "music.note")
                        .font(.system(size: side * 0.42, weight: .semibold))
                        .foregroundColor(Theme.faint)
                )
        }
    }

    private var titles: some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(track?.displayTitle ?? "Not Playing")
                .font(.subheadline.weight(.semibold))
                .foregroundColor(track == nil ? Theme.dim : Theme.text)
                .lineLimit(1)
            if let t = track {
                Text(t.displayArtist)
                    .font(.footnote)
                    .foregroundColor(Theme.dim)
                    .lineLimit(1)
            }
        }
    }

    private var playButton: some View {
        Button {
            // nothing loaded: resume() picks the queue up where it was
            player.togglePlayPause()
        } label: {
            Image(systemName: player.isPlaying ? "pause.fill" : "play.fill")
                .font(.system(size: 20, weight: .semibold))
                .foregroundColor(Theme.text)
                .frame(width: 42, height: 42)
                .contentShape(Rectangle())
        }
        .buttonStyle(PressStyle())
        .opacity(track == nil ? 0.4 : 1)
        .disabled(track == nil && !player.hasQueue)
        .accessibilityLabel(playLabel)
    }

    private var nextButton: some View {
        Button {
            player.next()
        } label: {
            Image(systemName: "forward.fill")
                .font(.system(size: 20, weight: .semibold))
                .foregroundColor(Theme.text)
                .frame(width: 42, height: 42)
                .contentShape(Rectangle())
        }
        .buttonStyle(PressStyle())
        .opacity(player.hasQueue ? 1 : 0.4)
        .disabled(!player.hasQueue)
        .accessibilityLabel("Next")
    }

    private var playLabel: String { player.isPlaying ? "Pause" : "Play" }

    private func open() {
        withAnimation(Theme.spring) { app.showNowPlaying = true }
    }
}

/// The 2 pt line under the mini player. Its own view, so only it redraws as the clock ticks.
private struct MiniPlayerProgress: View {
    @EnvironmentObject var clock: PlaybackClock

    var body: some View {
        GeometryReader { g in
            ZStack(alignment: .leading) {
                Capsule().fill(Color.white.opacity(0.14))
                Capsule().fill(Theme.accent).frame(width: g.size.width * fraction)
            }
        }
        .frame(height: 2)
        .opacity(clock.duration > 0 ? 1 : 0)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private var fraction: CGFloat {
        guard clock.duration > 0 else { return 0 }
        return CGFloat(min(1, max(0, clock.position / clock.duration)))
    }
}
