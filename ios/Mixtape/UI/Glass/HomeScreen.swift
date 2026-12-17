import SwiftUI

// The modern look's Home tab, after the PC app's Home page: what is playing (or the album to jump back into), the
// albums added and played lately as two shelves, the most played songs, and this week's listening.

/// The Home tab's root (inside its NavStack).
struct GlassHomeTab: View {
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        Group {
            if library.tracks.isEmpty && library.importProgress == nil {
                LibraryEmptyState()
            } else {
                HomeFeed()
            }
        }
        .navigationTitle("Home")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                AddMusicMenu()
            }
        }
    }
}

private struct HomeFeed: View {
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        let byID = Dictionary(library.albums.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        let added = HomeFeed.albums(of: library.recentlyAdded, in: byID)
        let played = HomeFeed.albums(of: library.recentlyPlayed, in: byID)
        let top = Array(library.mostPlayed.prefix(5))
        ScrollView {
            VStack(alignment: .leading, spacing: 30) {
                HomeHero()
                    .padding(.horizontal, 16)
                if !added.isEmpty {
                    HomeShelf(title: "Recently Added", albums: added)
                }
                if !played.isEmpty {
                    HomeShelf(title: "Recently Played", albums: played)
                }
                if !top.isEmpty {
                    HomeTopSongs(tracks: top)
                }
                HomeListening()
                    .padding(.horizontal, 16)
            }
            .padding(.top, 6)
            .padding(.bottom, 28)
        }
        .background(GlassBackdrop())
    }

    /// The albums of these songs, each once, in the songs' order (at most 12).
    static func albums(of tracks: [Track], in byID: [String: Album]) -> [Album] {
        var seen = Set<String>()
        var out: [Album] = []
        for t in tracks {
            let key = t.albumKey
            guard !seen.contains(key), let album = byID[key] else { continue }
            seen.insert(key)
            out.append(album)
            if out.count == 12 { break }
        }
        return out
    }
}

/// A section's title on Home.
private struct HomeHeading: View {
    let title: String

    var body: some View {
        Text(title)
            .font(.title3.bold())
            .foregroundColor(Theme.text)
            .padding(.horizontal, 16)
    }
}

// MARK: - The top card

/// What is playing (tap: Now Playing), else the album last played (tap: the album), else a shuffle of everything.
private struct HomeHero: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var player: Player

    var body: some View {
        if let t = player.current, let album = library.album(t.albumKey) {
            ZStack(alignment: .trailing) {
                Button { app.showNowPlaying = true } label: {
                    HomeHeroCard(label: "Now Playing", title: t.displayTitle, detail: album.title + " \u{00B7} " + album.artist,
                                 coverID: t.coverID, seed: album.title)
                }
                .buttonStyle(PressStyle())
                HomeRoundButton(systemName: player.isPlaying ? "pause.fill" : "play.fill",
                                label: player.isPlaying ? "Pause" : "Play") {
                    player.togglePlayPause()
                }
                .padding(.trailing, 16)
            }
        } else if let t = library.recentlyPlayed.first, let album = library.album(t.albumKey) {
            ZStack(alignment: .trailing) {
                NavigationLink(destination: AlbumScreen(album: album)) {
                    HomeHeroCard(label: "Jump Back In", title: album.title, detail: album.artist,
                                 coverID: album.artworkTrackID, seed: album.title)
                }
                .buttonStyle(PressStyle())
                HomeRoundButton(systemName: "play.fill", label: "Play " + album.title) {
                    player.setShuffle(false)
                    app.play(album.trackIDs)
                }
                .padding(.trailing, 16)
            }
        } else {
            ZStack(alignment: .trailing) {
                HomeHeroCard(label: "Your Library", title: "Shuffle Everything",
                             detail: Fmt.count(library.tracks.count, "song") + " \u{00B7} " + Fmt.length(library.totalDuration),
                             coverID: nil, seed: "Mixtape", logo: true)
                HomeRoundButton(systemName: "shuffle", label: "Shuffle All") {
                    app.shufflePlay(library.tracks.map(\.id))
                }
                .padding(.trailing, 16)
            }
        }
    }
}

private struct HomeHeroCard: View {
    let label: String
    let title: String
    let detail: String
    let coverID: String?
    let seed: String
    var logo: Bool = false

    var body: some View {
        HStack(spacing: 14) {
            Group {
                if logo {
                    Image("Logo").resizable().interpolation(.high)
                } else {
                    CoverView(trackID: coverID, seed: seed, side: 88, corner: 12)
                }
            }
            .frame(width: 88, height: 88)
            .shadow(color: Color.black.opacity(0.35), radius: 10, x: 0, y: 5)
            VStack(alignment: .leading, spacing: 3) {
                Text(label.uppercased())
                    .font(.system(size: 11, weight: .bold))
                    .tracking(0.6)
                    .foregroundColor(Color.white.opacity(0.75))
                Text(title)
                    .font(.system(size: 19, weight: .bold))
                    .foregroundColor(Color.white)
                    .lineLimit(2)
                Text(detail)
                    .font(.system(size: 14))
                    .foregroundColor(Color.white.opacity(0.78))
                    .lineLimit(1)
            }
            Spacer(minLength: 64)   // room for the round button over the card
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(HomeCardGround(coverID: coverID, seed: seed))
        .clipShape(RoundedRectangle(cornerRadius: 22, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 22, style: .continuous).stroke(Color.white.opacity(0.10), lineWidth: 1))
        .contentShape(RoundedRectangle(cornerRadius: 22, style: .continuous))
    }
}

/// The top card's ground: the cover's blurred colours (the generated cover's hue without one), darkened for the
/// white text.
private struct HomeCardGround: View {
    let coverID: String?
    let seed: String
    @State private var image: UIImage?

    var body: some View {
        ZStack {
            let h = Fmt.hue(seed)
            LinearGradient(colors: [Color(hue: h, saturation: 0.55, brightness: 0.48),
                                    Color(hue: (h + 0.09).truncatingRemainder(dividingBy: 1), saturation: 0.70,
                                          brightness: 0.22)],
                           startPoint: .topLeading, endPoint: .bottomTrailing)
            if let image {
                Color.clear
                    .overlay(Image(uiImage: image).resizable().scaledToFill())
                    .clipped()
                    .transition(.opacity)
            }
            LinearGradient(colors: [Color.black.opacity(0.30), Color.black.opacity(0.50)],
                           startPoint: .leading, endPoint: .trailing)
        }
        .task(id: coverID) {
            guard let id = coverID else { image = nil; return }
            let made = await CoverBlur.image(for: id)
            if Task.isCancelled { return }
            withAnimation(.easeInOut(duration: 0.35)) { image = made }
        }
    }
}

private struct HomeRoundButton: View {
    let systemName: String
    let label: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: systemName)
                .font(.system(size: 20, weight: .bold))
                .foregroundStyle(Theme.onAccent)
                .frame(width: 52, height: 52)
                .contentShape(Circle())
                .glassSurface(Circle(), tint: Theme.accent, interactive: true)
        }
        .buttonStyle(PressStyle())
        .accessibilityLabel(label)
    }
}

// MARK: - Shelves

/// A row of album tiles that scrolls sideways (each shelf has its own zoom namespace: an album may be on both).
private struct HomeShelf: View {
    let title: String
    let albums: [Album]
    @Namespace private var zoom

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HomeHeading(title: title)
            ScrollView(.horizontal, showsIndicators: false) {
                LazyHStack(alignment: .top, spacing: 14) {
                    ForEach(albums) { album in
                        LibraryAlbumLink(album: album, ns: zoom)
                            .frame(width: 148)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.bottom, 6)   // the tiles' shadow
            }
        }
    }
}

/// The five most played songs; tapping one plays the five from it.
private struct HomeTopSongs: View {
    @EnvironmentObject var app: AppModel
    let tracks: [Track]

    var body: some View {
        let ids = tracks.map(\.id)
        VStack(alignment: .leading, spacing: 8) {
            HomeHeading(title: "Most Played")
            VStack(spacing: 0) {
                ForEach(Array(tracks.enumerated()), id: \.element.id) { i, t in
                    Button {
                        app.play(ids, startAt: i)
                    } label: {
                        SongRow(track: t)
                            .padding(.horizontal, 16)
                            .padding(.vertical, 7)
                    }
                    .buttonStyle(LibraryRowButtonStyle())
                    .songActions(track: t, list: ids, position: i)
                    if i < tracks.count - 1 {
                        Rectangle()
                            .fill(Theme.line)
                            .frame(height: 1 / UIScreen.main.scale)
                            .padding(.leading, 72)
                    }
                }
            }
        }
    }
}

// MARK: - This week

/// The last seven days' listening: time and plays, opening Listening Stats.
private struct HomeListening: View {
    @EnvironmentObject var library: LibraryStore
    @State private var week: (seconds: Double, plays: Int) = (0, 0)

    var body: some View {
        NavigationLink(destination: GlassStatsScreen()) {
            HStack(spacing: 14) {
                Image(systemName: "chart.bar.fill")
                    .font(.system(size: 20, weight: .semibold))
                    .foregroundColor(Theme.accent)
                    .frame(width: 44, height: 44)
                    .background(Circle().fill(Theme.accent.opacity(0.16)))
                VStack(alignment: .leading, spacing: 2) {
                    Text("This Week")
                        .font(.system(size: 17, weight: .semibold))
                        .foregroundColor(Theme.text)
                    Text(summary)
                        .font(.system(size: 14))
                        .foregroundColor(Theme.dim)
                        .lineLimit(1)
                }
                Spacer(minLength: 8)
                Image(systemName: "chevron.right")
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(Theme.faint)
            }
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .glassSurface(RoundedRectangle(cornerRadius: 20, style: .continuous), tint: nil, interactive: true)
            .contentShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
        }
        .buttonStyle(PressStyle())
        .task(id: library.plays.count) { week = HomeListening.lastWeek(library) }
    }

    private var summary: String {
        week.plays == 0 ? "Nothing played in the last seven days"
            : Fmt.length(week.seconds) + " \u{00B7} " + Fmt.count(week.plays, "play")
    }

    /// Time and plays in the last seven days (the harness's made-up plays under -mixDemoPlays).
    static func lastWeek(_ library: LibraryStore) -> (seconds: Double, plays: Int) {
        let since = Date().addingTimeInterval(-7 * 24 * 3600)
        let plays = Stats.demoMode ? Stats.seedDemoPlays(library) : library.plays
        var seconds = 0.0
        var count = 0
        for p in plays where p.at >= since {
            seconds += p.seconds
            count += 1
        }
        return (seconds, count)
    }
}
