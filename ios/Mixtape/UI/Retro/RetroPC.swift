import SwiftUI
import UIKit

// The retro look's "Your PC" tab page, the way a 1995 file-copy program would have done it: a connect dialog with
// group boxes (Address, Pairing code, Connect, Scan QR...), then a report-view list of the PC's songs, albums and
// playlists with a toolbar ("Copy to Phone"), a status bar, and the "Copying..." dialog with its segmented blue
// progress bar. Grey bevels, square corners, nothing moves.

/// The page for the PC tab of the retro window.
struct RetroPCPanel: View {
    @ObservedObject var store: PCStore

    var body: some View {
        RetroPCContent()
            .pcEnvironment(store)
            .transaction { t in t.animation = nil }
            .task { await harness() }
    }

    /// The simulator job's copy screenshot: once the library is here, an album with songs still to copy starts copying.
    private func harness() async {
        guard Harness.screen == "retroPCCopy", !store.isCopying else { return }
        guard let shelf = await store.waitForShelf() else { return }
        // a moment for the "already on the phone" match to land, then an album that still has songs to copy (an
        // earlier copy screenshot may have brought the first one over already)
        try? await Task.sleep(nanoseconds: 800_000_000)
        guard let album = shelf.albums.first(where: { !store.notOnPhone($0.songIDs).isEmpty }) else { return }
        store.download(album: album)
    }
}

private struct RetroPCContent: View {
    @EnvironmentObject var pc: PCStore

    var body: some View {
        if pc.link == nil || pc.showConnect {
            RetroPCConnect()
        } else {
            switch pc.status {
            case .refused, .unreachable, .unavailable:
                RetroPCProblem()
            case .idle, .connecting, .ready:
                if let shelf = pc.shelf {
                    RetroPCBrowser(shelf: shelf)
                } else {
                    RetroPCConnecting()
                }
            }
        }
    }
}

// MARK: - Pixel pictures

private enum RetroPCIcons {
    static let computer = [
        "................",
        ".kkkkkkkkkkkkkk.",
        ".kssssssssssssk.",
        ".kskkkkkkkkkksk.",
        ".ksknnnnnnnnksk.",
        ".ksknwnnnnnnksk.",
        ".ksknnnnnnnnksk.",
        ".ksknnnnnnnnksk.",
        ".kskkkkkkkkkksk.",
        ".ksssssssssseek.",
        ".kkkkkkkkkkkkkk.",
        "......kssk......",
        "...kkkkkkkkkk...",
        "..kssssssssssk..",
        "..kgggggggggggk.",
        "..kkkkkkkkkkkkk.",
    ]

    static let phone = [
        ".....kkkkkk.....",
        "....kssssssk....",
        "....kskkkksk....",
        "....ksknnksk....",
        "....ksknnksk....",
        "....ksknnksk....",
        "....ksknnksk....",
        "....ksknnksk....",
        "....ksknnksk....",
        "....ksknnksk....",
        "....kskkkksk....",
        "....kssssssk....",
        "....ksskkssk....",
        "....kssssssk....",
        ".....kkkkkk.....",
        "................",
    ]

    static let page = [
        "................",
        "..kkkkkkkk......",
        "..kwwwwwwkk.....",
        "..kwwwwwwkwk....",
        "..kwkkkwwkkkk...",
        "..kwwwwwwwwwk...",
        "..kwkkkkkkwwk...",
        "..kwwwwwwwwwk...",
        "..kwkkkkkwwwk...",
        "..kwwwwwwwwwk...",
        "..kwkkkkkkwwk...",
        "..kwwwwwwwwwk...",
        "..kwwwwwwwwwk...",
        "..kkkkkkkkkkk...",
        "................",
        "................",
    ]
}

/// A 16 x 16 pixel picture, at a whole multiple.
private struct RetroPCIcon: View {
    let rows: [String]

    var body: some View {
        let r = rows
        Canvas { g, size in
            RetroDraw.icon(g, size, r)
        }
    }
}

// MARK: - Connect dialog

private struct RetroPCConnect: View {
    @EnvironmentObject var pc: PCStore
    @State private var address = ""
    @State private var code = ""
    @State private var error: String?
    @State private var busy = false
    @State private var scanning = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 10) {
                HStack(alignment: .top, spacing: 9) {
                    RetroPCIcon(rows: RetroPCIcons.computer)
                        .frame(width: 32, height: 32)
                    Text("Copy songs from Mixtape on your PC to this iPhone, over your home Wi-Fi.")
                        .font(Retro.font(13))
                        .foregroundColor(Retro.text)
                        .fixedSize(horizontal: false, vertical: true)
                }
                RetroGroupBox(title: "Step 1: On the PC") {
                    Text("Open Mixtape \u{25B8} Settings \u{25B8} Safety \u{25B8} Phone and turn it on. The page shows a QR code, the PC's address and a pairing code.")
                        .font(Retro.font(12))
                        .foregroundColor(Retro.text)
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                RetroGroupBox(title: "Step 2: Connect") {
                    connectBox
                }
                if busy {
                    HStack(spacing: 6) {
                        Image(systemName: "hourglass")
                            .font(.system(size: 11))
                        Text("Connecting\u{2026}")
                            .font(Retro.font(12))
                    }
                    .foregroundColor(Retro.text)
                }
                if let error {
                    Text(error)
                        .font(Retro.font(12))
                        .foregroundColor(Color(red: 0.6, green: 0, blue: 0))
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(6)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Retro.info)
                        .overlay(Rectangle().stroke(Color.black, lineWidth: 1))
                }
                if pc.link != nil && pc.showConnect {
                    HStack {
                        Spacer(minLength: 0)
                        RetroTextButton(title: "Cancel", minWidth: 76) { pc.showConnect = false }
                    }
                }
            }
            .padding(2)
        }
        .sheet(isPresented: $scanning) {
            RetroPCScanDialog()
                .pcEnvironment(pc)
        }
    }

    private var connectBox: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 6) {
                RetroPCLabel(text: "Address:")
                RetroPCField(placeholder: "192.168.1.20:8780", text: $address, digits: false)
                RetroTextButton(title: pc.finding ? "Wait\u{2026}" : "Find", minWidth: 56) {
                    Task { await pc.findPCs() }
                }
                .disabled(pc.finding)
            }
            RetroPCFoundList(address: $address)
            HStack(spacing: 6) {
                RetroPCLabel(text: "Pairing code:")
                RetroPCField(placeholder: "000000", text: codeBinding, digits: true)
                    .frame(width: 104)
                Spacer(minLength: 0)
            }
            HStack(spacing: 6) {
                RetroTextButton(title: "Scan QR\u{2026}") {
                    error = nil
                    scanning = true
                }
                RetroTextButton(title: "Paste Link") { pasteLink() }
                    .disabled(busy)
                Spacer(minLength: 0)
                RetroDefaultButton(title: "Connect", minWidth: 80) { pairWithCode() }
                    .disabled(!canPair)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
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
            error = "The clipboard is empty. Copy the link on the PC first, or scan its QR code."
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

private struct RetroPCLabel: View {
    let text: String

    var body: some View {
        Text(text)
            .font(Retro.font(13))
            .foregroundColor(Retro.text)
            .lineLimit(1)
            .frame(width: 92, alignment: .leading)
    }
}

/// A sunken white edit box.
private struct RetroPCField: View {
    let placeholder: String
    @Binding var text: String
    let digits: Bool

    var body: some View {
        TextField(placeholder, text: $text)
            .font(digits ? Retro.lcdFont(15) : Retro.font(14))
            .foregroundColor(Retro.text)
            .textFieldStyle(.plain)
            .keyboardType(digits ? .numberPad : .numbersAndPunctuation)
            .textInputAutocapitalization(.never)
            .disableAutocorrection(true)
            .submitLabel(.done)
            .padding(.horizontal, 5)
            .frame(height: 26)
            .background(Retro.list)
            .overlay(RetroBevel(.sunken))
    }
}

/// The dialog's default button: the one Enter would press, with the era's black outline around it.
private struct RetroDefaultButton: View {
    let title: String
    var minWidth: CGFloat = 0
    let action: () -> Void

    var body: some View {
        RetroTextButton(title: title, minWidth: minWidth, action: action)
            .padding(1)
            .border(Color.black, width: 1)
    }
}

/// The PCs "Find" turned up on this Wi-Fi; a tap puts one's address in the box.
private struct RetroPCFoundList: View {
    @EnvironmentObject var pc: PCStore
    @Binding var address: String

    var body: some View {
        if pc.finding {
            HStack(spacing: 6) {
                Image(systemName: "hourglass")
                    .font(.system(size: 11))
                Text("Looking for Mixtape on this network\u{2026}")
                    .font(Retro.font(12))
            }
            .foregroundColor(Retro.text)
        } else if !pc.found.isEmpty {
            VStack(spacing: 0) {
                ForEach(pc.found) { f in
                    let on = address == f.address
                    HStack(spacing: 6) {
                        RetroPCIcon(rows: RetroPCIcons.computer)
                            .frame(width: 16, height: 16)
                        Text(f.name + " (" + f.address + ")")
                            .font(Retro.font(13))
                            .lineLimit(1)
                        Spacer(minLength: 0)
                    }
                    .foregroundColor(on ? Color.white : Retro.text)
                    .padding(.horizontal, 4)
                    .frame(height: 22)
                    .background(on ? Retro.navy : Retro.list)
                    .contentShape(Rectangle())
                    .onTapGesture { address = f.address }
                }
            }
            .padding(2)
            .background(Retro.list)
            .overlay(RetroBevel(.sunken))
        } else if pc.searched {
            Text("No Mixtape PC answered on this network. Is Phone turned on in its Settings? If iOS asked about the local network, allow it.")
                .font(Retro.font(12))
                .foregroundColor(Retro.text)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// "Scan QR Code": the camera in a sunken frame inside a 1995 dialog on the teal desktop.
private struct RetroPCScanDialog: View {
    @EnvironmentObject var pc: PCStore
    @Environment(\.dismiss) private var dismiss
    @State private var message: String?
    @State private var checking = false
    @State private var rearm = 0

    var body: some View {
        ZStack(alignment: .top) {
            Retro.desk.ignoresSafeArea()
            VStack(spacing: 0) {
                RetroDialogCaption(title: "Scan QR Code") { dismiss() }
                VStack(alignment: .leading, spacing: 8) {
                    Text(message ?? "Hold this iPhone up to the QR code in Mixtape \u{25B8} Settings \u{25B8} Safety \u{25B8} Phone on the PC.")
                        .font(Retro.font(12))
                        .foregroundColor(message == nil ? Retro.text : Color(red: 0.6, green: 0, blue: 0))
                        .fixedSize(horizontal: false, vertical: true)
                    QRScannerPane(retro: true, rearm: rearm) { text in handle(text) }
                        .frame(height: 300)
                        .clipped()
                        .padding(2)
                        .background(Retro.list)
                        .overlay(RetroBevel(.sunken))
                    HStack(spacing: 6) {
                        if checking {
                            Image(systemName: "hourglass")
                                .font(.system(size: 11))
                            Text("Connecting\u{2026}")
                                .font(Retro.font(12))
                        }
                        Spacer(minLength: 0)
                        RetroTextButton(title: "Cancel", minWidth: 76) { dismiss() }
                    }
                    .foregroundColor(Retro.text)
                }
                .padding(10)
            }
            .padding(3)
            .background(Retro.face)
            .overlay(RetroBevel(.raised))
            .padding(.horizontal, 12)
            .padding(.top, 24)
        }
        .preferredColorScheme(.light)
        .transaction { t in t.animation = nil }
    }

    private func handle(_ text: String) {
        checking = true
        Task {
            let err = await pc.use(text)
            checking = false
            if let err {
                message = err
                rearm += 1
            } else {
                dismiss()
            }
        }
    }
}

// MARK: - Connecting, problems

private struct RetroPCConnecting: View {
    @EnvironmentObject var pc: PCStore

    var body: some View {
        RetroGroupBox(title: "Your PC") {
            HStack(spacing: 9) {
                RetroPCIcon(rows: RetroPCIcons.computer)
                    .frame(width: 32, height: 32)
                Image(systemName: "hourglass")
                    .font(.system(size: 11))
                Text("Connecting to " + (pc.link?.displayName ?? "your PC") + "\u{2026}")
                    .font(Retro.font(13))
                    .lineLimit(2)
                Spacer(minLength: 0)
            }
            .foregroundColor(Retro.text)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }
}

/// The PC is out of reach, refused the key, or is not ready.
private struct RetroPCProblem: View {
    @EnvironmentObject var pc: PCStore
    @State private var confirmForget = false

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            RetroGroupBox(title: pc.link?.displayName ?? "Your PC") {
                VStack(alignment: .leading, spacing: 10) {
                    HStack(alignment: .top, spacing: 9) {
                        RetroPCIcon(rows: RetroPCIcons.computer)
                            .frame(width: 32, height: 32)
                        VStack(alignment: .leading, spacing: 4) {
                            Text(pc.status.title)
                                .font(Retro.font(13, bold: true))
                            Text(pc.status.text)
                                .font(Retro.font(12))
                                .fixedSize(horizontal: false, vertical: true)
                        }
                        .foregroundColor(Retro.text)
                        Spacer(minLength: 0)
                    }
                    HStack(spacing: 6) {
                        if pc.status != .refused {
                            RetroDefaultButton(title: "Retry", minWidth: 70) { pc.retry() }
                        }
                        RetroTextButton(title: "Pair Again\u{2026}") { pc.showConnect = true }
                        Spacer(minLength: 0)
                        RetroTextButton(title: "Forget PC") { confirmForget = true }
                    }
                }
            }
            Spacer(minLength: 0)
        }
        .retroPCForgetAlert(isPresented: $confirmForget, store: pc)
    }
}

private extension View {
    func retroPCForgetAlert(isPresented: Binding<Bool>, store: PCStore) -> some View {
        alert("Forget this PC?", isPresented: isPresented) {
            Button("Forget", role: .destructive) { store.forget() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Songs you already copied stay on this iPhone. To copy more, pair again.")
        }
    }
}

// MARK: - The PC's library

private enum RetroPCMode: Int, CaseIterable, Identifiable {
    case songs, albums, lists

    var id: Int { rawValue }

    var title: String {
        switch self {
        case .songs: return "Songs"
        case .albums: return "Albums"
        case .lists: return "Lists"
        }
    }
}

/// An album or a playlist opened inside the page.
private enum RetroPCPage: Equatable {
    case album(PCAlbum)
    case playlist(PCPlaylist)
}

private struct RetroPCBrowser: View {
    @EnvironmentObject var pc: PCStore
    let shelf: PCShelf
    @State private var mode: RetroPCMode = .songs
    @State private var search = ""
    @State private var selected = Set<String>()
    @State private var page: RetroPCPage?
    @State private var confirmForget = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let page {
                RetroPCPageView(page: page) { self.page = nil }
                    .id(pageID(page))
            } else {
                toolbar
                HStack(spacing: 4) {
                    RetroSearchField(text: $search)
                    menu
                }
                list
            }
            RetroPCStatusBar(shelf: shelf)
        }
        .overlay(RetroPCCopyDialog())
        .retroPCForgetAlert(isPresented: $confirmForget, store: pc)
        .onChange(of: mode) { _ in selected = [] }
    }

    private var toolbar: some View {
        HStack(spacing: 3) {
            ForEach(RetroPCMode.allCases) { m in
                Button { mode = m } label: {
                    Text(m.title)
                        .font(Retro.font(13))
                        .lineLimit(1)
                        .padding(.horizontal, 7)
                        .frame(height: 26)
                }
                .buttonStyle(RetroButtonStyle(latched: mode == m))
                .accessibilityAddTraits(mode == m ? AccessibilityTraits.isSelected : AccessibilityTraits())
            }
            Spacer(minLength: 4)
            RetroTextButton(title: "Copy to Phone") { copySelected() }
                .disabled(selected.isEmpty)
        }
    }

    private var menu: some View {
        Menu {
            Button { pc.downloadAllMissing() } label: {
                Label("Copy All New Songs (\(pc.missingCount))", systemImage: "arrow.down.circle")
            }
            .disabled(pc.missingCount == 0)
            Button { Task { await pc.connect() } } label: { Label("Refresh", systemImage: "arrow.clockwise") }
            Divider()
            Button { pc.showConnect = true } label: { Label("Pair Again\u{2026}", systemImage: "qrcode.viewfinder") }
            Button(role: .destructive) { confirmForget = true } label: { Label("Forget This PC\u{2026}", systemImage: "trash") }
        } label: {
            RetroMenuButtonLabel(title: "PC")
        }
        .accessibilityLabel("PC menu")
    }

    @ViewBuilder
    private var list: some View {
        switch mode {
        case .songs:
            let songs = shelf.search(search)
            RetroPCListBox(detailTitle: "Status") {
                if songs.isEmpty {
                    RetroListNote(text: search.isEmpty ? "The PC has no songs to share yet." : "No songs on the PC match \u{201C}\(search)\u{201D}.")
                } else {
                    RetroPCSongList(songs: songs, selected: $selected, multiple: true, numbered: false)
                }
            }
        case .albums:
            let albums = shelf.searchAlbums(search)
            RetroPCListBox(detailTitle: "Songs") {
                if albums.isEmpty {
                    RetroListNote(text: search.isEmpty ? "The PC has no albums to share yet." : "No albums on the PC match \u{201C}\(search)\u{201D}.")
                } else {
                    ScrollView {
                        LazyVStack(spacing: 0) {
                            ForEach(albums) { a in
                                RetroPCGroupLine(icon: .cover(a.cover, a.title), text: a.title + " - " + a.artist,
                                                 ids: a.songIDs, selected: selected.contains(a.id))
                                    .onTapGesture { tapGroup(a.id, open: .album(a)) }
                            }
                        }
                    }
                }
            }
        case .lists:
            let lists = shelf.searchPlaylists(search)
            RetroPCListBox(detailTitle: "Songs") {
                if lists.isEmpty {
                    RetroListNote(text: search.isEmpty ? "The PC has no playlists." : "No playlists on the PC match \u{201C}\(search)\u{201D}.")
                } else {
                    ScrollView {
                        LazyVStack(spacing: 0) {
                            ForEach(lists) { p in
                                RetroPCGroupLine(icon: .playlist, text: p.displayName, ids: p.songs,
                                                 selected: selected.contains(p.id))
                                    .onTapGesture { tapGroup(p.id, open: .playlist(p)) }
                            }
                        }
                    }
                }
            }
        }
    }

    /// Albums and playlists: a tap selects, a tap on the selected one opens it.
    private func tapGroup(_ id: String, open: RetroPCPage) {
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
        if selected.contains(id) {
            selected = []
            page = open
        } else {
            selected = [id]
        }
    }

    private func copySelected() {
        let picked = selected
        guard !picked.isEmpty else { return }
        switch mode {
        case .songs:
            pc.download(shelf.songs.filter { picked.contains($0.id) })
        case .albums:
            for a in shelf.albums where picked.contains(a.id) { pc.download(album: a) }
        case .lists:
            for p in shelf.playlists where picked.contains(p.id) { pc.download(playlist: p) }
        }
        selected = []
    }

    private func pageID(_ p: RetroPCPage) -> String {
        switch p {
        case .album(let a): return "album-" + a.id
        case .playlist(let l): return "list-" + l.id
        }
    }
}

/// A white sunken list box with a report view's column headers (Name, and one detail column).
private struct RetroPCListBox<Content: View>: View {
    let detailTitle: String
    @ViewBuilder var content: () -> Content

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                RetroPCHeaderCell(title: "Name")
                    .frame(maxWidth: .infinity)
                RetroPCHeaderCell(title: detailTitle)
                    .frame(width: RetroPCMetrics.detailWidth)
            }
            content()
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .padding(2)
        .background(Retro.list)
        .overlay(RetroBevel(.sunken))
    }
}

private struct RetroPCHeaderCell: View {
    let title: String

    var body: some View {
        Text(title)
            .font(Retro.font(12))
            .foregroundColor(Retro.text)
            .lineLimit(1)
            .padding(.horizontal, 5)
            .frame(maxWidth: .infinity, alignment: .leading)
            .frame(height: 19)
            .background(Retro.face)
            .overlay(RetroBevel(.raisedThin))
    }
}

private enum RetroPCMetrics {
    /// The width of a report view's detail column (Status, Songs).
    static let detailWidth: CGFloat = 78
}

/// One report-view line: the name, and the detail column; navy and white when selected, grey when the song is
/// already on the phone.
private struct RetroPCRow<Icon: View>: View {
    let text: String
    let detail: String
    let selected: Bool
    var dim = false
    var failed = false
    @ViewBuilder var icon: () -> Icon

    var body: some View {
        HStack(spacing: 0) {
            HStack(spacing: 5) {
                icon()
                Text(text)
                    .font(Retro.font(13))
                    .lineLimit(1)
            }
            .padding(.horizontal, 4)
            .frame(maxWidth: .infinity, alignment: .leading)
            Text(detail)
                .font(Retro.font(12).monospacedDigit())
                .lineLimit(1)
                .foregroundColor(detailColor)
                .padding(.horizontal, 5)
                .frame(width: RetroPCMetrics.detailWidth, alignment: .leading)
        }
        .foregroundColor(selected ? Color.white : (dim ? Retro.disabled : Retro.text))
        .frame(height: 22)
        .frame(maxWidth: .infinity)
        .background(selected ? Retro.navy : Retro.list)
        .contentShape(Rectangle())
    }

    private var detailColor: Color {
        if selected { return Color.white }
        if failed { return Color(red: 0.75, green: 0, blue: 0) }
        return dim ? Retro.disabled : Retro.text
    }
}

/// Songs in a report view. `multiple`: taps pick several (the song page of the browser); else one.
private struct RetroPCSongList: View {
    let songs: [PCSong]
    @Binding var selected: Set<String>
    let multiple: Bool
    let numbered: Bool

    var body: some View {
        ScrollView {
            LazyVStack(spacing: 0) {
                ForEach(songs.indices, id: \.self) { i in
                    let s = songs[i]
                    RetroPCSongLine(song: s, text: label(s, i), selected: selected.contains(s.id))
                        .onTapGesture { toggle(s.id) }
                }
            }
        }
    }

    private func label(_ s: PCSong, _ i: Int) -> String {
        guard numbered else { return s.displayArtist + " - " + s.displayTitle }
        let n = s.track > 0 ? s.track : i + 1
        return (n < 10 ? "0\(n)" : "\(n)") + ". " + s.displayTitle
    }

    private func toggle(_ id: String) {
        UIApplication.shared.sendAction(#selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil)
        if selected.contains(id) {
            selected.remove(id)
        } else if multiple {
            selected.insert(id)
        } else {
            selected = [id]
        }
    }
}

/// A song line that follows its own copy progress (so the long list around it does not redraw while songs copy).
private struct RetroPCSongLine: View {
    @EnvironmentObject var pc: PCStore
    @EnvironmentObject var transfers: PCTransfers
    let song: PCSong
    let text: String
    let selected: Bool

    var body: some View {
        let state = PCRowState.of(song, pc, transfers)
        RetroPCRow(text: text, detail: RetroPCSongLine.detail(state, song), selected: selected,
                   dim: state == .onPhone, failed: RetroPCSongLine.isFailed(state)) {
            EmptyView()
        }
        .contextMenu {
            if let why = RetroPCSongLine.reason(state) {
                Text(why)
            }
            if state == .download || RetroPCSongLine.isFailed(state) {
                Button { pc.download([song]) } label: { Label("Copy to Phone", systemImage: "arrow.down.circle") }
            }
        }
        .accessibilityElement(children: .combine)
    }

    static func detail(_ state: PCRowState, _ song: PCSong) -> String {
        switch state {
        case .download: return song.size > 0 ? Fmt.bytes(song.size) : Fmt.time(song.duration)
        case .onPhone: return "On phone"
        case .queued: return "Waiting"
        case .copying(let f): return "\(Int((f * 100).rounded()))%"
        case .failed: return "Failed"
        }
    }

    static func isFailed(_ state: PCRowState) -> Bool {
        if case .failed = state { return true }
        return false
    }

    static func reason(_ state: PCRowState) -> String? {
        if case .failed(let why) = state { return why }
        return nil
    }
}

private enum RetroPCLineIcon {
    case cover(PCSong?, String)
    case playlist
}

/// An album or playlist line: a small picture, the name, and "On phone", the share copied, or its song count.
private struct RetroPCGroupLine: View {
    @EnvironmentObject var pc: PCStore
    @EnvironmentObject var transfers: PCTransfers
    let icon: RetroPCLineIcon
    let text: String
    let ids: [String]
    let selected: Bool

    var body: some View {
        RetroPCRow(text: text, detail: detail, selected: selected, dim: pc.allOnPhone(ids)) {
            picture
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
        .accessibilityHint("Tap again to open")
    }

    @ViewBuilder
    private var picture: some View {
        switch icon {
        case .cover(let song, let seed):
            PCCoverView(song: song, seed: seed, side: 16, corner: 0)
        case .playlist:
            RetroListIcon(smart: false)
                .frame(width: 16, height: 16)
        }
    }

    private var detail: String {
        if pc.allOnPhone(ids) { return "On phone" }
        if let f = transfers.fraction(of: ids, onPhone: pc.phoneIDs) { return "\(Int((f * 100).rounded()))%" }
        return String(ids.count)
    }
}

/// An album's or playlist's songs, with "Copy Album" / "Copy Playlist" (or the picked songs).
private struct RetroPCPageView: View {
    @EnvironmentObject var pc: PCStore
    let page: RetroPCPage
    let close: () -> Void
    @State private var selected = Set<String>()

    var body: some View {
        let songs = pc.shelf?.songs(songIDs) ?? []
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 4) {
                RetroTextButton(title: "< Back") { close() }
                Spacer(minLength: 0)
                RetroTextButton(title: selected.isEmpty ? wholeTitle : "Copy Selected") { copy(songs) }
                    .disabled(songs.isEmpty)
            }
            HStack(spacing: 9) {
                picture
                    .frame(width: 44, height: 44)
                    .padding(2)
                    .background(Retro.list)
                    .overlay(RetroBevel(.sunken))
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(Retro.font(14, bold: true))
                        .lineLimit(1)
                    Text(subtitle(songs))
                        .font(Retro.font(12))
                        .lineLimit(2)
                }
                .foregroundColor(Retro.text)
                Spacer(minLength: 0)
            }
            RetroPCListBox(detailTitle: "Status") {
                if songs.isEmpty {
                    RetroListNote(text: "Nothing here on the PC.")
                } else {
                    RetroPCSongList(songs: songs, selected: $selected, multiple: true, numbered: isAlbum)
                }
            }
        }
    }

    private var isAlbum: Bool {
        if case .album = page { return true }
        return false
    }

    private var songIDs: [String] {
        switch page {
        case .album(let a): return a.songIDs
        case .playlist(let p): return p.songs
        }
    }

    private var title: String {
        switch page {
        case .album(let a): return a.title
        case .playlist(let p): return p.displayName
        }
    }

    private var wholeTitle: String { isAlbum ? "Copy Album" : "Copy Playlist" }

    private func subtitle(_ songs: [PCSong]) -> String {
        let total = songs.reduce(0.0) { $0 + $1.duration }
        let size = songs.reduce(Int64(0)) { $0 + $1.size }
        switch page {
        case .album(let a):
            var parts = [a.artist]
            if a.year > 0 { parts.append(String(a.year)) }
            parts.append("\(Fmt.count(songs.count, "song")), \(Fmt.length(total)), \(Fmt.bytes(size))")
            return parts.joined(separator: " \u{00B7} ")
        case .playlist:
            return "Playlist on the PC \u{00B7} \(Fmt.count(songs.count, "song")), \(Fmt.length(total))"
                + ". Copying it makes the playlist here too."
        }
    }

    @ViewBuilder
    private var picture: some View {
        switch page {
        case .album(let a):
            PCCoverView(song: a.cover, seed: a.title, side: 44, corner: 0)
        case .playlist:
            RetroListIcon(smart: false)
        }
    }

    private func copy(_ songs: [PCSong]) {
        if selected.isEmpty {
            switch page {
            case .album(let a): pc.download(album: a)
            case .playlist(let p): pc.download(playlist: p)
            }
        } else {
            let picked = selected
            pc.download(songs.filter { picked.contains($0.id) })
            selected = []
        }
    }
}

/// The page's status bar: what the PC has, and what is new to this phone.
private struct RetroPCStatusBar: View {
    @EnvironmentObject var pc: PCStore
    let shelf: PCShelf

    var body: some View {
        HStack(spacing: 2) {
            RetroStatusCell(text: Fmt.count(shelf.songs.count, "song") + " on " + (pc.link?.displayName ?? "the PC"),
                            flexible: true)
            RetroStatusCell(text: pc.missingCount > 0 ? "\(pc.missingCount) new, " + Fmt.bytes(pc.missingSize) : "All on phone",
                            flexible: false)
        }
        .frame(height: 20)
    }
}

// MARK: - The copy dialog

/// "Copying...": the song, "From <PC> to this iPhone", the segmented progress bar, "n of m", Cancel. Over the page
/// while songs copy, like the file-copy dialog of the era (without its flying pages: the retro look keeps still).
private struct RetroPCCopyDialog: View {
    @EnvironmentObject var pc: PCStore
    @EnvironmentObject var transfers: PCTransfers

    var body: some View {
        if let s = transfers.summary {
            VStack(spacing: 0) {
                RetroDialogCaption(title: "Copying\u{2026}") { pc.cancelAll() }
                VStack(alignment: .leading, spacing: 8) {
                    HStack(spacing: 4) {
                        RetroPCIcon(rows: RetroPCIcons.computer)
                            .frame(width: 32, height: 32)
                        RetroPCIcon(rows: RetroPCIcons.page)
                            .frame(width: 32, height: 32)
                        RetroPCIcon(rows: RetroPCIcons.phone)
                            .frame(width: 32, height: 32)
                        Spacer(minLength: 0)
                    }
                    Text(s.current.isEmpty ? "Getting ready\u{2026}" : s.current)
                        .font(Retro.font(13))
                        .lineLimit(1)
                    Text("From " + (pc.link?.displayName ?? "your PC") + " to this iPhone")
                        .font(Retro.font(12))
                        .lineLimit(1)
                    RetroPCProgressBar(fraction: s.fraction)
                        .frame(height: 18)
                    Text(counts(s))
                        .font(Retro.font(12))
                        .lineLimit(1)
                    HStack {
                        Spacer(minLength: 0)
                        RetroTextButton(title: "Cancel", minWidth: 76) { pc.cancelAll() }
                    }
                }
                .foregroundColor(Retro.text)
                .padding(10)
            }
            .padding(3)
            .background(Retro.face)
            .overlay(RetroBevel(.raised))
            .frame(maxWidth: 320)
            .padding(14)
        }
    }

    /// "3 of 12 · 12 MB of 96 MB"
    private func counts(_ s: PCTransferSummary) -> String {
        var parts = ["\(s.position) of \(s.total)"]
        if s.bytesTotal > 0 { parts.append(Fmt.bytes(s.bytesDone) + " of " + Fmt.bytes(s.bytesTotal)) }
        if s.failed > 0 { parts.append("\(s.failed) failed") }
        return parts.joined(separator: " \u{00B7} ")
    }
}

/// The era's progress bar: a thin sunken trough filled with navy blocks.
private struct RetroPCProgressBar: View {
    let fraction: Double

    var body: some View {
        let f = CGFloat(min(1, max(0, fraction)))
        Canvas { g, size in
            let w = floor(size.width), h = floor(size.height)
            guard w > 8, h > 6 else { return }
            RetroDraw.rect(g, 0, 0, w, h, Retro.face)
            RetroDraw.bevel(g, CGRect(x: 0, y: 0, width: w, height: h), .sunkenThin)
            let inner = w - 4
            let filled = floor(inner * f)
            let block: CGFloat = 8
            let gap: CGFloat = 2
            var blocks = Path()
            var x: CGFloat = 2
            while x < 2 + filled {
                let bw = min(block, 2 + inner - x)
                if bw > 0 { blocks.addRect(CGRect(x: x, y: 2, width: bw, height: h - 4)) }
                x += block + gap
            }
            g.fill(blocks, with: .color(Retro.navy))
        }
        .accessibilityElement()
        .accessibilityLabel("Copied")
        .accessibilityValue("\(Int((fraction * 100).rounded())) percent")
    }
}
