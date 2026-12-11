import SwiftUI
import UIKit

// The modern look's "Your PC" screens: pairing with Mixtape on the PC (scan its QR code, or find it on the Wi-Fi
// and type its 6-digit code, or paste its link), then the PC's library - Songs, Albums, Artists, Playlists, search -
// with a download button on every row, album, artist and playlist pages, and the copy's progress in a glass bar at
// the bottom. The PC cover pieces and the download badges at the top are shared with the retro panel.

// MARK: - Shared pieces (both looks)

extension View {
    /// The PC store and its progress for a screen pushed or presented from the PC screens.
    func pcEnvironment(_ store: PCStore) -> some View {
        self
            .environmentObject(store)
            .environmentObject(store.transfers)
    }
}

/// A cover from the PC (one download per album cover, kept in memory), or the generated one when the PC has none.
struct PCCoverImage: View {
    @EnvironmentObject var pc: PCStore
    /// A song whose cover the PC has (nil: the generated cover).
    let song: PCSong?
    let seed: String
    var pixels: Int = 300
    @State private var image: UIImage?

    var body: some View {
        ZStack {
            if let image {
                Image(uiImage: image)
                    .resizable()
                    .scaledToFill()
            } else {
                GeneratedCover(seed: seed)
            }
        }
        .aspectRatio(1, contentMode: .fit)
        .clipped()
        .task(id: song?.art ?? "") {
            guard let song, !song.art.isEmpty, let link = pc.link else {
                image = nil
                return
            }
            if let hit = PCCovers.shared.cached(song, link: link, pixels: pixels) {
                image = hit
                return
            }
            image = await PCCovers.shared.image(song, link: link, pixels: pixels)
        }
    }
}

/// A PC cover at a fixed size (`corner` 0 for the retro look).
struct PCCoverView: View {
    let song: PCSong?
    let seed: String
    var side: CGFloat = 44
    var corner: CGFloat = 6

    var body: some View {
        PCCoverImage(song: song, seed: seed, pixels: Int(side * UIScreen.main.scale))
            .frame(width: side, height: side)
            .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
    }
}

/// Where one PC song stands for this phone.
enum PCRowState: Equatable {
    case download
    case onPhone
    case queued
    case copying(Double)
    case failed(String)

    @MainActor
    static func of(_ song: PCSong, _ pc: PCStore, _ transfers: PCTransfers) -> PCRowState {
        if pc.onPhone(song) { return .onPhone }
        guard let s = transfers.state(song.id) else { return .download }
        switch s {
        case .queued: return .queued
        case .copying(let f): return .copying(f)
        case .adding: return .copying(1)
        case .failed(let why): return .failed(why)
        }
    }
}

/// A row's tap: copy the song, or try a failed one again. Songs on the phone or on their way do nothing.
@MainActor
enum PCRowAction {
    static func tap(_ song: PCSong, _ pc: PCStore, _ transfers: PCTransfers) {
        switch PCRowState.of(song, pc, transfers) {
        case .download, .failed:
            pc.download([song])
        case .onPhone, .queued, .copying:
            break
        }
    }
}

// MARK: - The entry

/// "Your PC": the connect screen until the phone is paired, then the PC's library. Push it inside a NavStack
/// (it sets its own titles and toolbar).
struct GlassPCScreen: View {
    @ObservedObject var store: PCStore

    var body: some View {
        GlassPCContent()
            .pcEnvironment(store)
            .task { await harness() }
    }

    /// The simulator job's copy screenshot: once the library is here, an album with songs still to copy starts copying.
    private func harness() async {
        guard Harness.screen == "pcTransfer", !store.isCopying else { return }
        guard let shelf = await store.waitForShelf() else { return }
        // a moment for the "already on the phone" match to land, then an album that still has songs to copy (an
        // earlier copy screenshot may have brought the first one over already)
        try? await Task.sleep(nanoseconds: 800_000_000)
        guard let album = shelf.albums.first(where: { !store.notOnPhone($0.songIDs).isEmpty }) else { return }
        store.download(album: album)
    }
}

private struct GlassPCContent: View {
    @EnvironmentObject var pc: PCStore

    var body: some View {
        if pc.link == nil || pc.showConnect {
            PCConnectScreen()
        } else {
            switch pc.status {
            case .refused, .unreachable, .unavailable:
                PCProblemScreen()
            case .idle, .connecting, .ready:
                if let shelf = pc.shelf {
                    PCLibraryRoot(shelf: shelf)
                } else {
                    PCConnecting()
                }
            }
        }
    }
}

private struct PCConnecting: View {
    @EnvironmentObject var pc: PCStore

    var body: some View {
        VStack(spacing: 14) {
            ProgressView()
                .tint(Theme.accent)
            Text("Connecting to " + (pc.link?.displayName ?? "your PC") + "\u{2026}")
                .font(.subheadline)
                .foregroundColor(Theme.dim)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(GlassBackdrop())
        .navigationTitle("Your PC")
    }
}

// MARK: - Connect

private struct PCConnectScreen: View {
    @EnvironmentObject var pc: PCStore
    @State private var address = ""
    @State private var code = ""
    @State private var error: String?
    @State private var busy = false
    @State private var scanning = false

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                PCConnectHeader()
                    .padding(.top, 12)
                PCConnectSteps()
                    .padding(.top, 24)
                GlassPillButton(title: "Scan QR Code", systemName: "qrcode.viewfinder", prominent: true) {
                    error = nil
                    scanning = true
                }
                .padding(.top, 20)
                codeCard
                    .padding(.top, 28)
                GlassPillButton(title: "Paste Link", systemName: "doc.on.clipboard") { pasteLink() }
                    .padding(.top, 16)
                    .disabled(busy)
                if let error {
                    Text(error)
                        .font(.footnote)
                        .foregroundColor(Theme.danger)
                        .multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.top, 14)
                }
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 40)
        }
        .background(GlassBackdrop())
        .navigationTitle("Your PC")
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                if pc.link != nil && pc.showConnect {
                    Button("Cancel") { pc.showConnect = false }
                }
            }
        }
        .sheet(isPresented: $scanning) {
            PCScanSheet()
                .pcEnvironment(pc)
        }
    }

    private var codeCard: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("No camera handy?")
                .font(.headline)
                .foregroundColor(Theme.text)
            Text("Type the address and the 6-digit code shown under the QR code, or let Mixtape look for the PC on this Wi-Fi.")
                .font(.subheadline)
                .foregroundColor(Theme.dim)
                .fixedSize(horizontal: false, vertical: true)
            PCFindList(address: $address)
            PCField(placeholder: "Address, like 192.168.1.20:8780", text: $address, digits: false)
            PCField(placeholder: "6-digit code", text: codeBinding, digits: true)
            GlassPillButton(title: busy ? "Pairing\u{2026}" : "Pair", systemName: "link", prominent: canPair) {
                pairWithCode()
            }
            .disabled(!canPair)
            .opacity(canPair ? 1 : 0.5)
        }
        .padding(18)
        .glassSurface(RoundedRectangle(cornerRadius: 22, style: .continuous))
    }

    private var codeBinding: Binding<String> {
        Binding(get: { code },
                set: { code = String($0.filter { $0.isASCII && $0.isNumber }.prefix(6)) })
    }

    private var canPair: Bool {
        !busy && code.count == 6 && !address.trimmingCharacters(in: .whitespaces).isEmpty
    }

    private func pairWithCode() {
        guard canPair else { return }
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
        busy = true
        error = nil
        let a = address, c = code
        Task {
            let err = await pc.pair(address: a, code: c)
            busy = false
            error = err
        }
    }

    private func pasteLink() {
        guard !busy else { return }
        let text = UIPasteboard.general.string ?? ""
        guard !text.isEmpty else {
            error = "The clipboard is empty. Copy the link on the PC first (or scan its QR code)."
            return
        }
        busy = true
        error = nil
        Task {
            let err = await pc.use(text)
            busy = false
            error = err
        }
    }
}

private struct PCConnectHeader: View {
    var body: some View {
        VStack(spacing: 0) {
            ZStack {
                LinearGradient(colors: [Theme.accent, Theme.accentDeep], startPoint: .topLeading, endPoint: .bottomTrailing)
                Image(systemName: "desktopcomputer")
                    .font(.system(size: 38, weight: .semibold))
                    .foregroundColor(Color.white)
            }
            .frame(width: 84, height: 84)
            .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
            .shadow(color: Theme.accent.opacity(0.35), radius: 20, x: 0, y: 8)
            Text("Copy songs from your PC")
                .font(.title2.bold())
                .foregroundColor(Theme.text)
                .multilineTextAlignment(.center)
                .padding(.top, 18)
            Text("Mixtape on your PC shares its music over your home Wi-Fi. Pair once, then pick what to copy.")
                .font(.subheadline)
                .foregroundColor(Theme.dim)
                .multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, 6)
                .padding(.horizontal, 12)
        }
        .frame(maxWidth: .infinity)
    }
}

private struct PCConnectSteps: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            step("1", "On the PC: Mixtape \u{25B8} Settings \u{25B8} Safety \u{25B8} Phone \u{25B8} turn it on.")
            step("2", "Scan the QR code it shows with this button below.")
            step("3", "Pick songs, albums or playlists to copy.")
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(18)
        .glassSurface(RoundedRectangle(cornerRadius: 22, style: .continuous))
    }

    private func step(_ n: String, _ text: String) -> some View {
        HStack(alignment: .top, spacing: 12) {
            Text(n)
                .font(.footnote.weight(.bold))
                .foregroundColor(Theme.onAccent)
                .frame(width: 22, height: 22)
                .background(Circle().fill(Theme.accent))
            Text(text)
                .font(.subheadline)
                .foregroundColor(Theme.text)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// "Find My PC" and the PCs that answered; a tap puts one's address in the field.
private struct PCFindList: View {
    @EnvironmentObject var pc: PCStore
    @Binding var address: String

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Button {
                Task { await pc.findPCs() }
            } label: {
                HStack(spacing: 8) {
                    if pc.finding {
                        ProgressView().tint(Theme.accent)
                        Text("Looking on this Wi-Fi\u{2026}")
                    } else {
                        Image(systemName: "wifi")
                        Text("Find My PC")
                    }
                }
                .font(.system(size: 15, weight: .semibold))
                .foregroundColor(Theme.accent)
                .padding(.vertical, 4)
            }
            .buttonStyle(PressStyle())
            .disabled(pc.finding)
            ForEach(pc.found) { f in
                Button { address = f.address } label: {
                    HStack(spacing: 10) {
                        Image(systemName: "desktopcomputer")
                            .foregroundColor(Theme.accent)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(f.name)
                                .font(.system(size: 15, weight: .semibold))
                                .foregroundColor(Theme.text)
                            Text(f.address)
                                .font(.system(size: 12).monospacedDigit())
                                .foregroundColor(Theme.dim)
                        }
                        Spacer(minLength: 6)
                        if address == f.address {
                            Image(systemName: "checkmark")
                                .foregroundColor(Theme.accent)
                        }
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .background(RoundedRectangle(cornerRadius: 12, style: .continuous).fill(Theme.surface))
                }
                .buttonStyle(PressStyle())
            }
            if pc.searched && !pc.finding && pc.found.isEmpty {
                Text("No Mixtape PC answered on this Wi-Fi. Is Phone turned on in its Settings? If iOS asked about the local network, allow it and try again.")
                    .font(.footnote)
                    .foregroundColor(Theme.dim)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// A text field on a glass capsule.
private struct PCField: View {
    let placeholder: String
    @Binding var text: String
    let digits: Bool

    var body: some View {
        TextField(placeholder, text: $text)
            .font(digits ? .system(size: 20, weight: .semibold, design: .monospaced) : .system(size: 16))
            .foregroundColor(Theme.text)
            .keyboardType(digits ? .numberPad : .numbersAndPunctuation)
            .textInputAutocapitalization(.never)
            .disableAutocorrection(true)
            .submitLabel(.done)
            .padding(.horizontal, 18)
            .frame(height: 48)
            .glassSurface(Capsule())
    }
}

/// The camera, full screen: a code that is a Mixtape link pairs at once; anything else says why and looks again.
private struct PCScanSheet: View {
    @EnvironmentObject var pc: PCStore
    @Environment(\.dismiss) private var dismiss
    @State private var message: String?
    @State private var checking = false
    @State private var rearm = 0

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            QRScannerPane(retro: false, rearm: rearm) { text in handle(text) }
                .ignoresSafeArea()
            if checking {
                ProgressView()
                    .tint(Color.white)
                    .scaleEffect(1.4)
            }
            VStack {
                HStack {
                    Spacer()
                    GlassIconButton(systemName: "xmark", size: 44, label: "Close") { dismiss() }
                }
                .padding(.horizontal, 20)
                .padding(.top, 12)
                Spacer()
                VStack(spacing: 6) {
                    Text(message == nil ? "Scan the code on your PC" : "That did not work")
                        .font(.headline)
                        .foregroundColor(Theme.text)
                    Text(message ?? "On the PC: Mixtape \u{25B8} Settings \u{25B8} Safety \u{25B8} Phone. The QR code is on that page.")
                        .font(.footnote)
                        .foregroundColor(Theme.dim)
                        .multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(.horizontal, 22)
                .padding(.vertical, 16)
                .glassSurface(RoundedRectangle(cornerRadius: 24, style: .continuous))
                .padding(.horizontal, 24)
                .padding(.bottom, 30)
            }
        }
        .preferredColorScheme(.dark)
    }

    private func handle(_ text: String) {
        checking = true
        Task {
            let err = await pc.use(text)
            checking = false
            if let err {
                withAnimation(Theme.snappy) { message = err }
                rearm += 1
            } else {
                dismiss()
            }
        }
    }
}

// MARK: - Problems

/// The PC is out of reach, refused the key, or is not ready: what to do about it.
private struct PCProblemScreen: View {
    @EnvironmentObject var pc: PCStore
    @State private var confirmForget = false

    var body: some View {
        VStack(spacing: 0) {
            Spacer(minLength: 0)
            Image(systemName: symbol)
                .font(.system(size: 60, weight: .light))
                .foregroundColor(pc.status == .refused ? Theme.danger : Theme.accent)
                .padding(.bottom, 20)
            Text(pc.status.title)
                .font(.title2.bold())
                .foregroundColor(Theme.text)
                .multilineTextAlignment(.center)
            Text(pc.status.text)
                .font(.subheadline)
                .foregroundColor(Theme.dim)
                .multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, 8)
            VStack(spacing: 12) {
                if pc.status != .refused {
                    GlassPillButton(title: "Try Again", systemName: "arrow.clockwise", prominent: true) { pc.retry() }
                }
                GlassPillButton(title: "Pair Again", systemName: "qrcode.viewfinder", prominent: pc.status == .refused) {
                    pc.showConnect = true
                }
                GlassPillButton(title: "Forget This PC", systemName: "trash", destructive: true) { confirmForget = true }
            }
            .frame(maxWidth: 300)
            .padding(.top, 28)
            Spacer(minLength: 0)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 32)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(GlassBackdrop())
        .navigationTitle(pc.link?.displayName ?? "Your PC")
        .pcForgetDialog(isPresented: $confirmForget, store: pc)
    }

    private var symbol: String {
        switch pc.status {
        case .refused: return "lock.slash"
        case .unavailable: return "hourglass"
        default: return "wifi.exclamationmark"
        }
    }
}

extension View {
    /// "Forget this PC?" - the link and the PC's list go; songs already copied stay.
    func pcForgetDialog(isPresented: Binding<Bool>, store: PCStore) -> some View {
        confirmationDialog("Forget this PC?", isPresented: isPresented, titleVisibility: .visible) {
            Button("Forget PC", role: .destructive) { store.forget() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Songs you already copied stay on your iPhone. To copy more, pair again.")
        }
    }
}

// MARK: - The PC's library

private enum PCMode: String, CaseIterable, Identifiable {
    case songs = "Songs", albums = "Albums", artists = "Artists", playlists = "Playlists"

    var id: String { rawValue }
}

/// The browser, or (for the simulator job's album and copy screenshots) the first album.
private struct PCLibraryRoot: View {
    let shelf: PCShelf

    var body: some View {
        if Harness.screen == "pcAlbum" || Harness.screen == "pcTransfer", let first = shelf.albums.first {
            PCAlbumScreen(album: first)
        } else {
            PCBrowser(shelf: shelf)
        }
    }
}

private struct PCBrowser: View {
    @EnvironmentObject var pc: PCStore
    let shelf: PCShelf
    @State private var mode: PCMode = .songs
    @State private var query = ""
    @State private var confirmForget = false

    var body: some View {
        List {
            Picker("Show", selection: $mode) {
                ForEach(PCMode.allCases) { m in
                    Text(m.rawValue).tag(m)
                }
            }
            .pickerStyle(.segmented)
            .libraryPlainRow(top: 6, bottom: 10)
            if searchText.isEmpty {
                PCBrowserHeader(shelf: shelf)
                    .libraryPlainRow(top: 2, bottom: 14)
            }
            switch mode {
            case .songs:
                PCSongsSection(songs: shelf.search(searchText), query: searchText)
            case .albums:
                PCAlbumsSection(albums: shelf.searchAlbums(searchText), query: searchText)
            case .artists:
                PCArtistsSection(artists: shelf.searchArtists(searchText), query: searchText)
            case .playlists:
                PCPlaylistsSection(playlists: shelf.searchPlaylists(searchText), query: searchText)
            }
        }
        .libraryList()
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Search the PC")
        .refreshable { await pc.connect() }
        .navigationTitle(pc.link?.displayName ?? "Your PC")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                PCBrowserMenu(confirmForget: $confirmForget)
            }
        }
        .safeAreaInset(edge: .bottom, spacing: 0) { PCTransferBar() }
        .pcForgetDialog(isPresented: $confirmForget, store: pc)
    }

    private var searchText: String { query.trimmingCharacters(in: .whitespaces) }
}

private struct PCBrowserMenu: View {
    @EnvironmentObject var pc: PCStore
    @Binding var confirmForget: Bool

    var body: some View {
        Menu {
            Button { Task { await pc.connect() } } label: { Label("Refresh", systemImage: "arrow.clockwise") }
            Button { pc.showConnect = true } label: { Label("Pair Again\u{2026}", systemImage: "qrcode.viewfinder") }
            Button(role: .destructive) { confirmForget = true } label: {
                Label("Forget This PC\u{2026}", systemImage: "trash")
            }
        } label: {
            Image(systemName: "ellipsis.circle")
        }
        .accessibilityLabel("PC Options")
    }
}

/// "1,204 songs · 8.1 GB on DESKTOP-1234" and "Download All Not on iPhone" with what that is.
private struct PCBrowserHeader: View {
    @EnvironmentObject var pc: PCStore
    let shelf: PCShelf

    // built step by step: one long string sum is more than the type checker will take in a view body
    private var summary: String {
        let songs: String = Fmt.count(shelf.songs.count, "song")
        let size: String = Fmt.bytes(shelf.totalSize)
        let name: String = pc.link?.displayName ?? "your PC"
        return "\(songs) \u{00B7} \(size) on \(name)"
    }

    private var missingLine: String {
        let songs: String = Fmt.count(pc.missingCount, "song")
        let size: String = Fmt.bytes(pc.missingSize)
        return "\(songs) \u{00B7} \(size)"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(summary)
                .font(.subheadline)
                .foregroundColor(Theme.dim)
                .lineLimit(2)
            if pc.missingCount > 0 {
                GlassPillButton(title: "Download All Not on iPhone", systemName: "arrow.down.circle", prominent: true) {
                    pc.downloadAllMissing()
                }
                Text(missingLine)
                    .font(.footnote)
                    .foregroundColor(Theme.dim)
                    .frame(maxWidth: .infinity)
            } else if !shelf.songs.isEmpty {
                Label("Everything on the PC is on this iPhone.", systemImage: "checkmark.circle.fill")
                    .font(.subheadline)
                    .foregroundColor(Theme.accent)
            }
        }
    }
}

private struct PCSongsSection: View {
    let songs: [PCSong]
    let query: String

    var body: some View {
        if songs.isEmpty {
            PCEmptyNote(query: query, what: "songs")
        } else {
            ForEach(songs) { s in
                PCSongButton(song: s)
            }
        }
    }
}

private struct PCAlbumsSection: View {
    @EnvironmentObject var pc: PCStore
    let albums: [PCAlbum]
    let query: String

    var body: some View {
        if albums.isEmpty {
            PCEmptyNote(query: query, what: "albums")
        } else {
            ForEach(albums) { a in
                NavigationLink(destination: PCAlbumScreen(album: a).pcEnvironment(pc)) {
                    PCAlbumRow(album: a)
                }
                .libraryRow()
            }
        }
    }
}

private struct PCArtistsSection: View {
    @EnvironmentObject var pc: PCStore
    let artists: [PCArtist]
    let query: String

    var body: some View {
        if artists.isEmpty {
            PCEmptyNote(query: query, what: "artists")
        } else {
            ForEach(artists) { a in
                NavigationLink(destination: PCArtistScreen(artist: a).pcEnvironment(pc)) {
                    PCArtistRow(artist: a)
                }
                .libraryRow()
            }
        }
    }
}

private struct PCPlaylistsSection: View {
    @EnvironmentObject var pc: PCStore
    let playlists: [PCPlaylist]
    let query: String

    var body: some View {
        if playlists.isEmpty {
            PCEmptyNote(query: query, what: "playlists")
        } else {
            ForEach(playlists) { p in
                NavigationLink(destination: PCPlaylistScreen(playlist: p).pcEnvironment(pc)) {
                    PCPlaylistRow(playlist: p)
                }
                .libraryRow()
            }
        }
    }
}

private struct PCEmptyNote: View {
    let query: String
    let what: String

    var body: some View {
        Group {
            if query.isEmpty {
                LibraryNote(symbol: "desktopcomputer", title: "No " + what.capitalized,
                            text: "Mixtape on the PC has no " + what + " to share yet.")
            } else {
                LibraryNote(symbol: "magnifyingglass", title: "No Results",
                            text: "No " + what + " on the PC match \u{201C}\(query)\u{201D}.")
            }
        }
        .libraryPlainRow()
    }
}

// MARK: - Rows

/// A PC song as a list row: a tap copies it (or tries a failed one again).
struct PCSongButton: View {
    @EnvironmentObject var pc: PCStore
    @EnvironmentObject var transfers: PCTransfers
    let song: PCSong
    /// The album page shows the track number instead of the cover.
    var number: Int? = nil

    var body: some View {
        let state = PCRowState.of(song, pc, transfers)
        Button {
            PCRowAction.tap(song, pc, transfers)
        } label: {
            PCSongRow(song: song, number: number, state: state)
        }
        .buttonStyle(LibraryRowButtonStyle())
        .libraryRow()
    }
}

private struct PCSongRow: View {
    let song: PCSong
    let number: Int?
    let state: PCRowState

    var body: some View {
        HStack(spacing: 12) {
            if let number {
                Text(String(number))
                    .font(.system(size: 15).monospacedDigit())
                    .foregroundColor(Theme.faint)
                    .frame(width: 26)
            } else {
                PCCoverView(song: song.art.isEmpty ? nil : song, seed: song.seed, side: 44, corner: 6)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(song.displayTitle)
                    .font(.system(size: 16))
                    .foregroundColor(state == .onPhone ? Theme.dim : Theme.text)
                    .lineLimit(1)
                Text(subtitle)
                    .font(.system(size: 13))
                    .foregroundColor(failed ? Theme.danger : Theme.dim)
                    .lineLimit(1)
            }
            Spacer(minLength: 8)
            PCBadge(state: state)
        }
        .padding(.vertical, number == nil ? 0 : 4)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityHint(hint)
    }

    private var hint: String {
        switch state {
        case .download: return "Copies the song to this iPhone"
        case .failed: return "Tries the copy again"
        case .onPhone, .queued, .copying: return ""
        }
    }

    private var failed: Bool {
        if case .failed = state { return true }
        return false
    }

    private var subtitle: String {
        if case .failed(let why) = state { return why }
        var parts: [String] = []
        if number == nil {
            parts.append(song.album.isEmpty ? song.displayArtist : song.displayArtist + " \u{00B7} " + song.album)
        }
        if song.ms > 0 { parts.append(Fmt.time(song.duration)) }
        if song.size > 0 { parts.append(Fmt.bytes(song.size)) }
        return parts.joined(separator: " \u{00B7} ")
    }
}

/// The download button's face: an arrow, the progress ring, a tick when the song is on the phone, a warning when
/// the copy failed (a tap tries again).
struct PCBadge: View {
    let state: PCRowState

    var body: some View {
        Group {
            switch state {
            case .download:
                Image(systemName: "arrow.down.circle")
                    .font(.system(size: 24))
                    .foregroundColor(Theme.accent)
            case .onPhone:
                Image(systemName: "checkmark.circle.fill")
                    .font(.system(size: 22))
                    .foregroundColor(Theme.accent.opacity(0.85))
            case .queued:
                PCRing(fraction: 0, waiting: true)
            case .copying(let f):
                PCRing(fraction: f)
            case .failed:
                Image(systemName: "exclamationmark.arrow.circlepath")
                    .font(.system(size: 21))
                    .foregroundColor(Theme.danger)
            }
        }
        .frame(width: 30, height: 30)
        .accessibilityLabel(label)
    }

    private var label: String {
        switch state {
        case .download: return "Download"
        case .onPhone: return "On this iPhone"
        case .queued: return "Waiting to copy"
        case .copying(let f): return "Copying, \(Int((f * 100).rounded())) percent"
        case .failed: return "Could not copy. Tap to try again"
        }
    }
}

/// A progress ring. `waiting`: a dashed ring (queued, not started). No stop mark in the middle: a row's tap does
/// not stop its copy (the transfer bar's button stops the whole copy).
struct PCRing: View {
    let fraction: Double
    var waiting = false
    var side: CGFloat = 22

    var body: some View {
        ZStack {
            Circle()
                .stroke(Theme.faint.opacity(0.6), style: StrokeStyle(lineWidth: 2.5, dash: waiting ? [2, 3] : []))
            if !waiting {
                Circle()
                    .trim(from: 0, to: CGFloat(min(1, max(0.02, fraction))))
                    .stroke(Theme.accent, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
                    .rotationEffect(.degrees(-90))
            }
        }
        .frame(width: side, height: side)
        .animation(.linear(duration: 0.3), value: fraction)
    }
}

/// An album's, artist's or playlist's mark: a tick when all of it is on the phone, a ring while it copies.
private struct PCGroupBadge: View {
    @EnvironmentObject var pc: PCStore
    @EnvironmentObject var transfers: PCTransfers
    let ids: [String]

    var body: some View {
        if pc.allOnPhone(ids) {
            Image(systemName: "checkmark.circle.fill")
                .font(.system(size: 20))
                .foregroundColor(Theme.accent.opacity(0.85))
                .accessibilityLabel("On this iPhone")
        } else if let f = transfers.fraction(of: ids, onPhone: pc.phoneIDs) {
            PCRing(fraction: f)
        }
    }
}

private struct PCAlbumRow: View {
    let album: PCAlbum

    var body: some View {
        HStack(spacing: 14) {
            PCCoverView(song: album.cover, seed: album.title, side: 56, corner: 8)
            VStack(alignment: .leading, spacing: 2) {
                Text(album.title)
                    .font(.system(size: 17, weight: .semibold))
                    .foregroundColor(Theme.text)
                    .lineLimit(1)
                Text(album.artist + " \u{00B7} " + Fmt.count(album.songIDs.count, "song"))
                    .font(.system(size: 13))
                    .foregroundColor(Theme.dim)
                    .lineLimit(1)
            }
            Spacer(minLength: 8)
            PCGroupBadge(ids: album.songIDs)
        }
        .padding(.vertical, 2)
    }
}

private struct PCArtistRow: View {
    @EnvironmentObject var pc: PCStore
    let artist: PCArtist

    var body: some View {
        HStack(spacing: 14) {
            PCCoverView(song: artist.cover, seed: artist.seed, side: 48, corner: 24)
                .clipShape(Circle())
            VStack(alignment: .leading, spacing: 2) {
                Text(artist.name)
                    .font(.system(size: 17, weight: .semibold))
                    .foregroundColor(Theme.text)
                    .lineLimit(1)
                Text(Fmt.count(artist.albumIDs.count, "album") + " \u{00B7} " + Fmt.count(artist.songCount, "song"))
                    .font(.system(size: 13))
                    .foregroundColor(Theme.dim)
                    .lineLimit(1)
            }
            Spacer(minLength: 8)
            PCGroupBadge(ids: pc.shelf?.songIDs(of: artist) ?? [])
        }
        .padding(.vertical, 2)
    }
}

private struct PCPlaylistRow: View {
    let playlist: PCPlaylist

    var body: some View {
        HStack(spacing: 14) {
            PCPlaylistTile(side: 56)
            VStack(alignment: .leading, spacing: 2) {
                Text(playlist.displayName)
                    .font(.system(size: 17, weight: .semibold))
                    .foregroundColor(Theme.text)
                    .lineLimit(1)
                Text(Fmt.count(playlist.songs.count, "song") + " \u{00B7} On the PC")
                    .font(.system(size: 13))
                    .foregroundColor(Theme.dim)
                    .lineLimit(1)
            }
            Spacer(minLength: 8)
            PCGroupBadge(ids: playlist.songs)
        }
        .padding(.vertical, 2)
    }
}

private struct PCPlaylistTile: View {
    let side: CGFloat

    var body: some View {
        ZStack {
            LinearGradient(colors: [Color(red: 0.25, green: 0.45, blue: 1.0), Theme.accentDeep],
                           startPoint: .topLeading, endPoint: .bottomTrailing)
            Image(systemName: "music.note.list")
                .font(.system(size: side * 0.4, weight: .semibold))
                .foregroundColor(Color.white.opacity(0.95))
        }
        .frame(width: side, height: side)
        .clipShape(RoundedRectangle(cornerRadius: side * 0.15, style: .continuous))
    }
}

/// "Download Album" with what that is; "On Your iPhone" when it all is; the share copied while it copies.
/// `doneTitle`: what the button does when everything is on the phone already (a playlist: make it here).
private struct PCDownloadPill: View {
    @EnvironmentObject var pc: PCStore
    @EnvironmentObject var transfers: PCTransfers
    let ids: [String]
    let title: String
    var doneTitle: String? = nil
    let action: () -> Void

    var body: some View {
        let missing = pc.notOnPhone(ids)
        let size = missing.reduce(Int64(0)) { $0 + $1.size }
        VStack(spacing: 6) {
            if let f = transfers.fraction(of: ids, onPhone: pc.phoneIDs) {
                GlassPillButton(title: "Copying\u{2026} \(Int((f * 100).rounded()))%", systemName: "arrow.down.circle") {}
                    .disabled(true)
            } else if missing.isEmpty {
                if let doneTitle {
                    GlassPillButton(title: doneTitle, systemName: "music.note.list", prominent: true, action: action)
                } else {
                    GlassPillButton(title: "On Your iPhone", systemName: "checkmark.circle.fill") {}
                        .disabled(true)
                        .opacity(0.75)
                }
            } else {
                GlassPillButton(title: title, systemName: "arrow.down.circle", prominent: true, action: action)
                Text(Fmt.count(missing.count, "song") + " \u{00B7} " + Fmt.bytes(size))
                    .font(.footnote)
                    .foregroundColor(Theme.dim)
            }
        }
        .frame(maxWidth: .infinity)
    }
}

// MARK: - Album, artist, playlist

/// An album on the PC: its cover, "Download Album" and the numbered songs.
struct PCAlbumScreen: View {
    @EnvironmentObject var pc: PCStore
    let album: PCAlbum

    var body: some View {
        let songs = pc.shelf?.songs(album.songIDs) ?? []
        List {
            PCAlbumHeader(album: album)
                .libraryPlainRow(top: 8, bottom: 16)
            ForEach(Array(songs.enumerated()), id: \.element.id) { i, s in
                PCSongButton(song: s, number: s.track > 0 ? s.track : i + 1)
            }
            Text("\(Fmt.count(songs.count, "song")), \(Fmt.length(album.duration)) \u{00B7} \(Fmt.bytes(album.size))")
                .font(.footnote)
                .foregroundColor(Theme.dim)
                .libraryPlainRow(top: 14, bottom: 30)
        }
        .libraryList()
        .navigationTitle("")
        .navigationBarTitleDisplayMode(.inline)
        .safeAreaInset(edge: .bottom, spacing: 0) { PCTransferBar() }
    }
}

private struct PCAlbumHeader: View {
    @EnvironmentObject var pc: PCStore
    let album: PCAlbum

    var body: some View {
        VStack(spacing: 0) {
            PCCoverView(song: album.cover, seed: album.title, side: 240, corner: 14)
                .shadow(color: Color.black.opacity(0.5), radius: 22, x: 0, y: 12)
                .padding(.bottom, 22)
            Text(album.title)
                .font(.title2.bold())
                .foregroundColor(Theme.text)
                .multilineTextAlignment(.center)
                .lineLimit(3)
            Text(album.artist)
                .font(.title3)
                .foregroundColor(Theme.accent)
                .multilineTextAlignment(.center)
                .lineLimit(2)
                .padding(.top, 3)
            if !meta.isEmpty {
                Text(meta)
                    .font(.footnote)
                    .foregroundColor(Theme.dim)
                    .padding(.top, 5)
            }
            PCDownloadPill(ids: album.songIDs, title: "Download Album") { pc.download(album: album) }
                .padding(.top, 20)
        }
        .frame(maxWidth: .infinity)
    }

    /// "Rock · 1994 · On DESKTOP-1234"
    private var meta: String {
        var parts: [String] = []
        if !album.genre.isEmpty { parts.append(album.genre) }
        if album.year > 0 { parts.append(String(album.year)) }
        parts.append("On " + (pc.link?.displayName ?? "your PC"))
        return parts.joined(separator: " \u{00B7} ")
    }
}

/// An artist on the PC: their albums, and "Download All by Artist".
struct PCArtistScreen: View {
    @EnvironmentObject var pc: PCStore
    let artist: PCArtist

    var body: some View {
        let albums = pc.shelf?.albums(artist.albumIDs) ?? []
        let ids = albums.flatMap { $0.songIDs }
        List {
            VStack(alignment: .leading, spacing: 14) {
                Text(Fmt.count(albums.count, "album") + " \u{00B7} " + Fmt.count(ids.count, "song"))
                    .font(.subheadline)
                    .foregroundColor(Theme.dim)
                PCDownloadPill(ids: ids, title: "Download All by Artist") { pc.download(artist: artist) }
            }
            .libraryPlainRow(top: 8, bottom: 14)
            ForEach(albums) { a in
                NavigationLink(destination: PCAlbumScreen(album: a).pcEnvironment(pc)) {
                    PCAlbumRow(album: a)
                }
                .libraryRow()
            }
        }
        .libraryList()
        .navigationTitle(artist.name)
        .navigationBarTitleDisplayMode(.large)
        .safeAreaInset(edge: .bottom, spacing: 0) { PCTransferBar() }
    }
}

/// One of the PC's playlists: "Download Playlist" copies its songs and makes the playlist on the phone too.
struct PCPlaylistScreen: View {
    @EnvironmentObject var pc: PCStore
    let playlist: PCPlaylist

    var body: some View {
        let songs = pc.shelf?.songs(playlist.songs) ?? []
        List {
            VStack(spacing: 0) {
                PCPlaylistTile(side: 160)
                    .shadow(color: Color.black.opacity(0.5), radius: 20, x: 0, y: 10)
                    .padding(.bottom, 20)
                Text(playlist.displayName)
                    .font(.title2.bold())
                    .foregroundColor(Theme.text)
                    .multilineTextAlignment(.center)
                    .lineLimit(3)
                Text("\(Fmt.count(songs.count, "song")), \(Fmt.length(songs.reduce(0.0) { (sum: Double, s: PCSong) -> Double in sum + s.duration }))")
                    .font(.subheadline)
                    .foregroundColor(Theme.dim)
                    .padding(.top, 4)
                PCDownloadPill(ids: playlist.songs, title: "Download Playlist", doneTitle: "Make It on This iPhone") {
                    pc.download(playlist: playlist)
                }
                .padding(.top, 20)
                Text("Also makes the playlist \u{201C}\(playlist.displayName)\u{201D} on this iPhone, in the same order.")
                    .font(.footnote)
                    .foregroundColor(Theme.faint)
                    .multilineTextAlignment(.center)
                    .padding(.top, 8)
            }
            .frame(maxWidth: .infinity)
            .libraryPlainRow(top: 8, bottom: 16)
            ForEach(Array(songs.enumerated()), id: \.offset) { _, s in
                PCSongButton(song: s)
            }
        }
        .libraryList()
        .navigationTitle("")
        .navigationBarTitleDisplayMode(.inline)
        .safeAreaInset(edge: .bottom, spacing: 0) { PCTransferBar() }
    }
}

// MARK: - The copy's progress

/// "Copying 3 of 12", the song, the bytes, and a button to stop - a glass bar over the bottom of the PC screens.
struct PCTransferBar: View {
    @EnvironmentObject var pc: PCStore
    @EnvironmentObject var transfers: PCTransfers

    var body: some View {
        if let s = transfers.summary {
            HStack(spacing: 12) {
                PCRing(fraction: s.fraction, side: 28)
                VStack(alignment: .leading, spacing: 1) {
                    Text("Copying \(s.position) of \(s.total)")
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(Theme.text)
                    Text(detail(s))
                        .font(.caption)
                        .foregroundColor(Theme.dim)
                        .lineLimit(1)
                }
                Spacer(minLength: 6)
                Button {
                    pc.cancelAll()
                } label: {
                    Image(systemName: "xmark")
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundColor(Theme.text)
                        .frame(width: 38, height: 38)
                        .contentShape(Circle())
                        .glassSurface(Circle(), interactive: true)
                }
                .buttonStyle(PressStyle())
                .accessibilityLabel("Stop Copying")
            }
            .padding(.leading, 14)
            .padding(.trailing, 6)
            .padding(.vertical, 6)
            .glassSurface(Capsule())
            .padding(.horizontal, 12)
            .padding(.bottom, 8)
        }
    }

    /// "Song Title · 12 MB of 96 MB"
    private func detail(_ s: PCTransferSummary) -> String {
        var parts: [String] = []
        if !s.current.isEmpty { parts.append(s.current) }
        if s.bytesTotal > 0 { parts.append(Fmt.bytes(s.bytesDone) + " of " + Fmt.bytes(s.bytesTotal)) }
        if s.failed > 0 { parts.append("\(s.failed) failed") }
        return parts.joined(separator: " \u{00B7} ")
    }
}
