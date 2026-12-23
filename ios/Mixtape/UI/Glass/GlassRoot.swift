import SwiftUI

// The modern look: four tabs (Home, Library, Playlists, Settings) on Mixtape's dark ground, the mini player above the
// tab bar (the tab view's own bottom accessory on iOS 26), Now Playing as a full-screen cover, and the sheets any
// screen can raise (Add to Playlist, Get Info, Your PC).

/// The modern look's root.
struct GlassRoot: View {
    @EnvironmentObject var app: AppModel
    @State private var tab: GlassRootTab = .initial
    @State private var harnessOpened = false

    var body: some View {
        ZStack {
            GlassBackdrop()
            tabs
        }
        // While Now Playing is up these two are presented from inside it (GlassNowPlayingHost): a view that is
        // already presenting cannot present again.
        .sheet(item: gated($app.addToPlaylist, blocked: app.showNowPlaying)) { request in
            PlaylistPickerSheet(request: request)
                .glassRootEnvironment(app)
        }
        .background(
            Color.clear
                .sheet(item: gated($app.infoFor, blocked: app.showNowPlaying)) { track in
                    TrackInfoSheet(track: track)
                        .glassRootEnvironment(app)
                }
        )
        .background(
            Color.clear
                .sheet(isPresented: gatedFlag($app.showPC, blocked: app.showNowPlaying)) {
                    GlassPCSheet()
                        .glassRootEnvironment(app)
                }
        )
        .fullScreenCover(isPresented: $app.showNowPlaying) {
            GlassNowPlayingHost()
                .glassRootEnvironment(app)
        }
        .task { await openHarnessScreen() }
    }

    private var tabs: some View {
        TabView(selection: $tab) {
            NavStack { GlassHomeTab() }
                .glassMiniPlayerInset()
                .tabItem { Label("Home", systemImage: "house.fill") }
                .tag(GlassRootTab.home)
            NavStack { GlassLibraryTab() }
                .glassMiniPlayerInset()
                .tabItem { Label("Library", systemImage: "square.stack.fill") }
                .tag(GlassRootTab.library)
            NavStack { GlassPlaylistsTab() }
                .glassMiniPlayerInset()
                .tabItem { Label("Playlists", systemImage: "music.note.list") }
                .tag(GlassRootTab.playlists)
            NavStack { GlassSettingsTab() }
                .glassMiniPlayerInset()
                .tabItem { Label("Settings", systemImage: "gearshape.fill") }
                .tag(GlassRootTab.settings)
        }
        .modifier(GlassTabBarAccessory())
    }

    /// A sheet binding that reads as empty while `blocked` (the request waits in the model meanwhile).
    private func gated<T>(_ base: Binding<T?>, blocked: Bool) -> Binding<T?> {
        Binding(get: { blocked ? nil : base.wrappedValue },
                set: { base.wrappedValue = $0 })
    }

    /// The same for a sheet shown by a flag.
    private func gatedFlag(_ base: Binding<Bool>, blocked: Bool) -> Binding<Bool> {
        Binding(get: { blocked ? false : base.wrappedValue },
                set: { base.wrappedValue = $0 })
    }

    /// The harness's Now Playing screens open a moment after the tabs (NowPlayingView opens the queue or the
    /// equalizer itself for "queue" and "eq").
    private func openHarnessScreen() async {
        guard !harnessOpened else { return }
        harnessOpened = true
        switch Harness.screen {
        case "nowplaying", "queue", "eq", "lyrics":
            try? await Task.sleep(nanoseconds: 1_000_000_000)
            app.showNowPlaying = true
        default:
            break
        }
    }
}

private enum GlassRootTab: Hashable {
    case home, library, playlists, settings

    /// Home, or the tab the harness's screen lives in.
    static var initial: GlassRootTab {
        guard Harness.active else { return .home }
        switch Harness.screen {
        case "home": return .home
        case "playlists", "playlist": return .playlists
        case "settings", "settingsPlayback", "settingsOnline", "stats", "playbackLog": return .settings
        default: return Harness.screen.hasPrefix("pc") ? .settings : .library
        }
    }
}

/// The Settings tab's root. The harness can open Listening Stats or the "Your PC" screens there directly (both
/// push their own pages, so they need the tab's NavStack).
private struct GlassSettingsTab: View {
    @EnvironmentObject var app: AppModel

    var body: some View {
        if Harness.screen == "stats" {
            GlassStatsScreen()
        } else if Harness.screen == "playbackLog" {
            PlaybackLogScreen()
        } else if Harness.screen.hasPrefix("pc") {
            GlassPCScreen(store: app.pc)
        } else {
            SettingsScreen()
        }
    }
}

/// "Your PC" as a sheet (Library ▸ + ▸ From Your PC…), with its own NavStack for the album and playlist pages.
private struct GlassPCSheet: View {
    @EnvironmentObject var app: AppModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavStack {
            GlassPCScreen(store: app.pc)
                .toolbar {
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Done") { dismiss() }
                    }
                }
        }
        .preferredColorScheme(.dark)
    }
}

/// Now Playing, able to raise Add to Playlist and Get Info over itself.
private struct GlassNowPlayingHost: View {
    @EnvironmentObject var app: AppModel

    var body: some View {
        ZStack {
            NowPlayingView()
                .sheet(item: $app.addToPlaylist) { request in
                    PlaylistPickerSheet(request: request)
                        .glassRootEnvironment(app)
                }
        }
        .background(
            Color.clear
                .sheet(item: $app.infoFor) { track in
                    TrackInfoSheet(track: track)
                        .glassRootEnvironment(app)
                }
        )
        // the root's toast sits under this cover: "Added to …" and player errors show here while it is up
        .overlay(ToastOverlay())
    }
}

// MARK: - Mini player hosting

/// iOS 26: the mini player is the tab view's bottom accessory (Liquid Glass, over the tab bar, folding into it
/// when the tab bar minimizes on scroll), from 26.1 only while a song is loaded (26.0 cannot switch it off, so
/// there it says "Not Playing"). Before 26 the tabs carry it themselves (glassMiniPlayerInset).
private struct GlassTabBarAccessory: ViewModifier {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var player: Player

    @ViewBuilder
    func body(content: Content) -> some View {
        if #available(iOS 26.1, *) {
            content
                .tabViewBottomAccessory(isEnabled: player.current != nil) {
                    MiniPlayer(standalone: false)
                        .glassRootEnvironment(app)
                }
                .tabBarMinimizeBehavior(.onScrollDown)
        } else if #available(iOS 26.0, *) {
            content
                .tabViewBottomAccessory {
                    MiniPlayer(standalone: false)
                        .glassRootEnvironment(app)
                }
                .tabBarMinimizeBehavior(.onScrollDown)
        } else {
            content
        }
    }
}

/// Before iOS 26: the mini player sits just above the tab bar while something is loaded, and the tab's lists
/// scroll clear of it. On iOS 26 the tab view's accessory does this, so here it is nothing.
private struct GlassMiniPlayerInset: ViewModifier {
    @EnvironmentObject var player: Player

    @ViewBuilder
    func body(content: Content) -> some View {
        if #available(iOS 26.0, *) {
            content
        } else {
            content
                .safeAreaInset(edge: .bottom, spacing: 0) {
                    if player.current != nil {
                        MiniPlayer(standalone: true)
                            .padding(.horizontal, 10)
                            .padding(.bottom, 6)
                    }
                }
        }
    }
}

extension View {
    /// A tab's root content carries the mini player above the tab bar (before iOS 26; nothing on iOS 26, where
    /// the tab view's bottom accessory holds it).
    func glassMiniPlayerInset() -> some View {
        modifier(GlassMiniPlayerInset())
    }
}

private extension View {
    /// Everything a presented screen may read, handed on explicitly.
    func glassRootEnvironment(_ app: AppModel) -> some View {
        self
            .environmentObject(app)
            .environmentObject(app.library)
            .environmentObject(app.player)
            .environmentObject(app.player.clock)
            .environmentObject(app.eq)
            .environmentObject(app.spectrum)
            .environmentObject(app.lyrics)
            .environmentObject(app.pc)
            .environmentObject(app.pc.transfers)
            .environmentObject(Prefs.shared)
            .environmentObject(LoudnessScanner.shared)
            .environmentObject(CoverFetcher.shared)
            .tint(Theme.accent)
    }
}

// MARK: - Ground

/// The modern look's ground: near-black Graphite with soft teal and blue glows.
struct GlassBackdrop: View {
    var body: some View {
        ZStack {
            Theme.bg
            RadialGradient(colors: [Theme.accent.opacity(0.20), Color.clear],
                           center: UnitPoint(x: 0.06, y: -0.04), startRadius: 0, endRadius: 520)
            RadialGradient(colors: [Color(red: 0.25, green: 0.45, blue: 1.0).opacity(0.17), Color.clear],
                           center: UnitPoint(x: 1.06, y: 0.34), startRadius: 0, endRadius: 470)
            RadialGradient(colors: [Theme.accentDeep.opacity(0.34), Color.clear],
                           center: UnitPoint(x: 0.30, y: 1.08), startRadius: 0, endRadius: 540)
        }
        .ignoresSafeArea()
    }
}
