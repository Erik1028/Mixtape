import SwiftUI
import UniformTypeIdentifiers

@main
struct MixtapeApp: App {
    @StateObject private var app = AppModel()
    @Environment(\.scenePhase) private var phase

    var body: some Scene {
        WindowGroup {
            RootSwitch()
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
        }
        .onChange(of: phase) { p in
            switch p {
            case .active:
                Task { await app.refresh() }
            case .background:
                app.player.saveState()
                app.library.saveNow()
                app.pauseBackgroundWork()
            default:
                break
            }
        }
    }
}

/// Picks the look, and holds what both looks share: the file importer, the toast, the import banner, Cover Flow.
struct RootSwitch: View {
    @EnvironmentObject var app: AppModel

    var body: some View {
        Group {
            switch app.look {
            case .glass:
                GlassRoot()
                    .preferredColorScheme(.dark)
                    .tint(Theme.accent)
            case .retro:
                RetroRoot()
                    .preferredColorScheme(.light)
                    .tint(Retro.navy)
            }
        }
        // the phone turned on its side, or Cover Flow picked from a menu (shown turned, ready for the phone to be)
        .coverFlowOnRotate()
        .overlay(CoverFlowFromMenu())
        .overlay(ToastOverlay())
        .overlay(ImportBanner(), alignment: .top)
        // one importer for songs, folders and playlists (a view keeps only one working file importer)
        .fileImporter(isPresented: $app.showImporter,
                      allowedContentTypes: importTypes,
                      allowsMultipleSelection: !app.importPlaylist) { result in
            app.imported(result)
        }
        // "Open in Mixtape" / Share > Mixtape (the document types in project.yml). A copy the system put in
        // Documents (its Inbox) is moved in by the rescan; a file opened in place is copied in like a picked one.
        .onOpenURL { url in
            guard url.isFileURL else { return }
            let folder = url.deletingLastPathComponent()
            if Paths.same(folder, Paths.inbox) || Paths.same(folder, Paths.documents) {
                Task { await app.refresh() }
            } else {
                // a song, whatever the importer was last opened for (a cancelled pick leaves its mode behind)
                app.importPlaylist = false
                app.imported(.success([url]))
            }
        }
    }

    private var importTypes: [UTType] {
        if app.importPlaylist { return M3U.contentTypes }
        return app.importFolders ? [.folder] : [.audio]
    }
}

/// Cover Flow opened from a menu (View ▸ Cover Flow in the retro look): laid out for a phone held on its left
/// side, so it works with the orientation lock on too. Its close button puts it away.
private struct CoverFlowFromMenu: View {
    @EnvironmentObject var app: AppModel

    var body: some View {
        if app.showCoverFlow {
            CoverFlowScreen(turn: .left) { app.showCoverFlow = false }
        }
    }
}
