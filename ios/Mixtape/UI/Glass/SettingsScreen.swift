import SwiftUI

// The modern look's Settings tab: the look, adding music, the PC, playback (gapless, crossfade, volume levelling,
// the sleep timer), the equalizer, lyrics and covers online, what is in the library (and its listening stats), and
// about.

/// The Settings tab's root (inside its NavStack).
struct SettingsScreen: View {
    var body: some View {
        ScrollViewReader { proxy in
            List {
                SettingsLookSection()
                SettingsMusicSection()
                SettingsPCSection()
                SettingsPlaybackSection()
                SettingsSoundSection()
                SettingsLyricsSection()
                SettingsCoversSection()
                SettingsLibrarySection()
                SettingsAboutSection()
            }
            .listStyle(.insetGrouped)
            .clearListBackground()
            .background(GlassBackdrop())
            .navigationTitle("Settings")
            .task { await scrollForHarness(proxy) }
        }
    }

    /// The simulator job's screenshots of the lower sections: the list scrolled to the PC row (the PC and
    /// Playback) or to the equalizer row (Sound, Lyrics, Covers and the library).
    private func scrollForHarness(_ proxy: ScrollViewProxy) async {
        let target: String
        switch Harness.screen {
        case "settingsPlayback": target = SettingsAnchor.pc
        case "settingsOnline": target = SettingsAnchor.sound
        default: return
        }
        try? await Task.sleep(nanoseconds: 700_000_000)
        proxy.scrollTo(target, anchor: .top)
    }
}

/// Rows the harness scrolls to.
private enum SettingsAnchor {
    static let pc = "settings.pc"
    static let sound = "settings.sound"
}

private struct SettingsLookSection: View {
    @EnvironmentObject var app: AppModel

    var body: some View {
        Section {
            Picker("Look", selection: $app.look) {
                ForEach(Look.allCases) { look in
                    Text(look.title).tag(look)
                }
            }
            .pickerStyle(.segmented)
            .padding(.vertical, 4)
        } header: {
            Text("Look")
        } footer: {
            Text("Retro dresses Mixtape as a 1990s desktop music player: grey bevels, a green LCD and a white song list.")
        }
        .listRowBackground(Theme.surface)
    }
}

private struct SettingsMusicSection: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @State private var checking = false

    var body: some View {
        Section {
            Button { app.importFiles() } label: {
                Label("Import Files\u{2026}", systemImage: "doc.badge.plus")
            }
            Button { app.importFolder() } label: {
                Label("Import Folder\u{2026}", systemImage: "folder.badge.plus")
            }
            Button {
                Task { await lookForNewFiles() }
            } label: {
                HStack {
                    Label("Look for New Files", systemImage: "arrow.clockwise")
                    Spacer()
                    if checking { ProgressView() }
                }
            }
            .disabled(checking)
        } header: {
            Text("Add Music")
        } footer: {
            Text("You can also copy songs into Mixtape's Documents folder with the Files app (or the Inbox from Open In). Mixtape picks them up the next time it opens.")
        }
        .listRowBackground(Theme.surface)
    }

    /// Picks up files that arrived through the Files app; says so when there was nothing new.
    private func lookForNewFiles() async {
        checking = true
        let known = Set(library.tracks.map(\.id))
        await app.refresh()
        checking = false
        if !library.tracks.contains(where: { !known.contains($0.id) }) {
            app.say("Library is up to date")
        }
    }
}

private struct SettingsSoundSection: View {
    @EnvironmentObject var eq: Equalizer

    var body: some View {
        Section {
            NavigationLink(destination: EqualizerView()) {
                HStack {
                    Label("Equalizer", systemImage: "slider.vertical.3")
                    Spacer()
                    Text(eq.enabled ? "On \u{00B7} \(eq.presetName)" : "Off")
                        .foregroundColor(Theme.dim)
                        .lineLimit(1)
                }
            }
            .id(SettingsAnchor.sound)
        } header: {
            Text("Sound")
        }
        .listRowBackground(Theme.surface)
    }
}

// MARK: - Your PC

/// Pairing with Mixtape on the PC and copying songs from it: where the link stands, the PC screens, and Forget.
private struct SettingsPCSection: View {
    @EnvironmentObject var pc: PCStore
    @EnvironmentObject var transfers: PCTransfers
    @State private var confirmForget = false

    var body: some View {
        Section {
            NavigationLink(destination: GlassPCScreen(store: pc)) {
                HStack {
                    Label(pc.link == nil ? "Pair with Your PC" : (pc.link?.displayName ?? "Your PC"),
                          systemImage: "desktopcomputer")
                        .lineLimit(1)
                    Spacer(minLength: 12)
                    Text(statusText)
                        .foregroundColor(Theme.dim)
                        .lineLimit(1)
                }
            }
            .id(SettingsAnchor.pc)
            if pc.link != nil {
                Button(role: .destructive) { confirmForget = true } label: {
                    Label("Forget This PC", systemImage: "xmark.circle")
                        .foregroundColor(Theme.danger)
                }
                .pcForgetDialog(isPresented: $confirmForget, store: pc)
            }
        } header: {
            Text("Your PC")
        } footer: {
            Text("Copy songs from Mixtape on your PC over your home Wi-Fi. Pair once with the QR code or the 6-digit code its Settings \u{25B8} Safety \u{25B8} Phone page shows.")
        }
        .listRowBackground(Theme.surface)
    }

    /// "Copying 3 of 12", "12 new songs", "Connected", "Not paired", ...
    private var statusText: String {
        guard pc.link != nil else { return "Not paired" }
        if let sum = transfers.summary { return "Copying \(sum.position) of \(sum.total)" }
        switch pc.status {
        case .ready:
            return pc.missingCount > 0 ? Fmt.count(pc.missingCount, "new song") : "Up to date"
        case .connecting:
            return "Connecting\u{2026}"
        case .idle:
            return "Paired"
        case .unreachable, .refused, .unavailable:
            return pc.status.title
        }
    }
}

// MARK: - Playback

/// Gapless, crossfade, volume levelling (with the loudness measuring behind it), and the sleep timer.
private struct SettingsPlaybackSection: View {
    @EnvironmentObject var prefs: Prefs
    @EnvironmentObject var player: Player
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var loud: LoudnessScanner

    var body: some View {
        Section {
            Toggle(isOn: $prefs.gapless) {
                Label("Gapless Playback", systemImage: "arrow.right.to.line")
            }
            .tint(Theme.accent)
            crossfade
            levelling
            Toggle(isOn: $prefs.measureLoudness) {
                Label("Measure Untagged Songs", systemImage: "waveform")
            }
            .tint(Theme.accent)
            measuring
            sleepTimer
        } header: {
            Text("Playback")
        } footer: {
            Text("Crossfade never runs between songs of one album played in order: those stay gapless. Volume Levelling uses the songs' own ReplayGain or Sound Check tags; songs without them are measured once, in the background.")
        }
        .listRowBackground(Theme.surface)
    }

    private var crossfade: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Label("Crossfade", systemImage: "waveform.path")
                Spacer()
                Text(prefs.crossfade < 0.5 ? "Off" : "\(Int(prefs.crossfade.rounded())) s")
                    .foregroundColor(Theme.dim)
                    .monospacedDigit()
            }
            Slider(value: $prefs.crossfade, in: 0...12, step: 1)
                .tint(Theme.accent)
                .accessibilityLabel("Crossfade")
                .accessibilityValue(prefs.crossfade < 0.5 ? "Off" : "\(Int(prefs.crossfade.rounded())) seconds")
        }
        .padding(.vertical, 4)
    }

    private var levelling: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Label("Volume Levelling", systemImage: "speaker.wave.2")
                Spacer()
                if prefs.levelling != .off, player.current != nil {
                    Text(String(format: "%+.1f dB", player.levelGainDB))
                        .foregroundColor(Theme.dim)
                        .monospacedDigit()
                        .accessibilityLabel("The playing song's gain")
                }
            }
            Picker("Volume Levelling", selection: $prefs.levelling) {
                ForEach(Levelling.allCases) { l in
                    Text(l.title).tag(l)
                }
            }
            .pickerStyle(.segmented)
        }
        .padding(.vertical, 4)
    }

    @ViewBuilder private var measuring: some View {
        if loud.isRunning {
            VStack(alignment: .leading, spacing: 6) {
                Text(loud.status.isEmpty ? "Measuring loudness\u{2026}" : loud.status)
                    .font(.footnote)
                    .foregroundColor(Theme.dim)
                ProgressView(value: Double(loud.measured), total: Double(max(loud.total, 1)))
                    .tint(Theme.accent)
            }
            .padding(.vertical, 2)
        } else {
            let waiting = loud.waiting(in: library)
            SettingsValueRow(label: "Loudness",
                             value: waiting == 0 ? "Every song has a level" : Fmt.count(waiting, "song") + " not measured yet")
        }
    }

    private var sleepTimer: some View {
        Menu {
            ForEach(SleepTimerChoices.minutes, id: \.self) { m in
                Button(SleepTimerChoices.title(m)) { player.setSleepTimer(minutes: m) }
            }
            Button("End of Song") { player.sleepAfterCurrentSong() }
                .disabled(player.current == nil)
            Divider()
            Button("Off") { player.setSleepTimer(minutes: nil) }
        } label: {
            HStack {
                Label("Sleep Timer", systemImage: "moon.zzz")
                    .foregroundColor(Theme.text)
                Spacer()
                SleepTimerCountdown()
                    .foregroundColor(sleeping ? Theme.accent : Theme.dim)
            }
            .contentShape(Rectangle())
        }
    }

    private var sleeping: Bool { player.sleepEndsAt != nil || player.sleepAfterSong }
}

// MARK: - Lyrics and covers

private struct SettingsLyricsSection: View {
    @EnvironmentObject var prefs: Prefs

    var body: some View {
        Section {
            Toggle(isOn: $prefs.lyricsOnline) {
                Label("Find Lyrics Online", systemImage: "quote.bubble")
            }
            .tint(Theme.accent)
        } header: {
            Text("Lyrics")
        } footer: {
            Text("Looks up words on LRCLIB (lrclib.net) for songs with no .lrc file beside them and no lyrics in their tags. In Now Playing, the quote button shows them.")
        }
        .listRowBackground(Theme.surface)
    }
}

private struct SettingsCoversSection: View {
    @EnvironmentObject var prefs: Prefs
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var covers: CoverFetcher

    var body: some View {
        Section {
            Toggle(isOn: $prefs.coversOnline) {
                Label("Find Covers Online", systemImage: "photo.on.rectangle")
            }
            .tint(Theme.accent)
            Button {
                covers.findNow(library)
            } label: {
                HStack {
                    Label("Find Missing Covers Now", systemImage: "magnifyingglass")
                    Spacer()
                    if covers.isRunning { ProgressView() }
                }
            }
            .disabled(covers.isRunning)
            if covers.isRunning || !covers.status.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    Text(covers.status.isEmpty ? "Looking for covers\u{2026}" : covers.status)
                        .font(.footnote)
                        .foregroundColor(Theme.dim)
                    if covers.isRunning {
                        ProgressView(value: Double(covers.done), total: Double(max(covers.total, 1)))
                            .tint(Theme.accent)
                    }
                }
                .padding(.vertical, 2)
            }
        } header: {
            Text("Covers")
        } footer: {
            Text("Album and artist names are sent to Apple's music search and MusicBrainz. A cover is only taken when both clearly match, and never replaces one a song already has.")
        }
        .listRowBackground(Theme.surface)
    }
}

private struct SettingsLibrarySection: View {
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        Section {
            NavigationLink(destination: GlassStatsScreen()) {
                Label("Listening Stats", systemImage: "chart.bar.xaxis")
            }
            SettingsValueRow(label: "Songs", value: String(library.tracks.count))
            SettingsValueRow(label: "Albums", value: String(library.albums.count))
            SettingsValueRow(label: "Artists", value: String(library.artists.count))
            SettingsValueRow(label: "Total Length", value: Fmt.length(library.totalDuration))
            SettingsValueRow(label: "Storage Used", value: Fmt.bytes(library.totalSize))
        } header: {
            Text("Library")
        }
        .listRowBackground(Theme.surface)
    }
}

private struct SettingsAboutSection: View {
    private var version: String {
        let info = Bundle.main.infoDictionary
        let short = info?["CFBundleShortVersionString"] as? String ?? "1.0"
        let build = info?["CFBundleVersion"] as? String ?? ""
        return build.isEmpty || build == short ? short : short + " (" + build + ")"
    }

    var body: some View {
        Section {
            HStack(spacing: 14) {
                SettingsAppTile()
                VStack(alignment: .leading, spacing: 2) {
                    Text("Mixtape for iPhone")
                        .font(.headline)
                        .foregroundColor(Theme.text)
                    Text("Version " + version)
                        .font(.subheadline)
                        .foregroundColor(Theme.dim)
                }
            }
            .padding(.vertical, 4)
            Text("The phone sibling of Mixtape for Windows.")
                .font(.subheadline)
                .foregroundColor(Theme.dim)
        } header: {
            Text("About")
        }
        .listRowBackground(Theme.surface)
    }
}

/// The app's tile: the cassette on Mixtape's teal-to-deep gradient.
private struct SettingsAppTile: View {
    var body: some View {
        ZStack {
            LinearGradient(colors: [Theme.accent, Theme.accentDeep], startPoint: .topLeading, endPoint: .bottomTrailing)
            Image(systemName: "recordingtape")
                .font(.system(size: 22, weight: .semibold))
                .foregroundColor(Color.white)
        }
        .frame(width: 48, height: 48)
        .clipShape(RoundedRectangle(cornerRadius: 11, style: .continuous))
    }
}

private struct SettingsValueRow: View {
    let label: String
    let value: String

    var body: some View {
        HStack {
            Text(label)
                .foregroundColor(Theme.text)
            Spacer(minLength: 16)
            Text(value)
                .foregroundColor(Theme.dim)
                .lineLimit(1)
        }
    }
}
