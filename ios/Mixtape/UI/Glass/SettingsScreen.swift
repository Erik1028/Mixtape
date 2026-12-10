import SwiftUI

// The modern look's Settings tab: the look, adding music, the equalizer, what is in the library, and about.

/// The Settings tab's root (inside its NavStack).
struct SettingsScreen: View {
    var body: some View {
        List {
            SettingsLookSection()
            SettingsMusicSection()
            SettingsSoundSection()
            SettingsLibrarySection()
            SettingsAboutSection()
        }
        .listStyle(.insetGrouped)
        .clearListBackground()
        .background(GlassBackdrop())
        .navigationTitle("Settings")
    }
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
        } header: {
            Text("Sound")
        }
        .listRowBackground(Theme.surface)
    }
}

private struct SettingsLibrarySection: View {
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        Section {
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
