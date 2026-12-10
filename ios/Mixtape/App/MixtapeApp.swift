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
        }
        .onChange(of: phase) { p in
            switch p {
            case .active:
                Task { await app.refresh() }
            case .background:
                app.player.saveState()
                app.library.saveNow()
            default:
                break
            }
        }
    }
}

/// Picks the look, and holds what both looks share: the file importer, the toast, the import banner.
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
        .overlay(ToastOverlay())
        .overlay(ImportBanner(), alignment: .top)
        .fileImporter(isPresented: $app.showImporter,
                      allowedContentTypes: app.importFolders ? [.folder] : [.audio],
                      allowsMultipleSelection: true) { result in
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
                app.imported(.success([url]))
            }
        }
    }
}
