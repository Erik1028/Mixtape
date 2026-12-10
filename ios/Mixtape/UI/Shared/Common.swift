import SwiftUI
import UIKit

/// Times, counts and sizes in words.
enum Fmt {
    /// 3:05, 1:02:09
    static func time(_ seconds: Double) -> String {
        guard seconds.isFinite, seconds > 0 else { return "0:00" }
        let s = Int(seconds.rounded(.down))
        let h = s / 3600, m = (s % 3600) / 60, r = s % 60
        return h > 0 ? String(format: "%d:%02d:%02d", h, m, r) : String(format: "%d:%02d", m, r)
    }

    /// "1 song", "12 songs"
    static func count(_ n: Int, _ noun: String) -> String {
        "\(n) \(noun)\(n == 1 ? "" : "s")"
    }

    /// "42 min", "1 hr 12 min"
    static func length(_ seconds: Double) -> String {
        let m = Int((seconds / 60).rounded())
        if m < 60 { return "\(max(m, seconds > 0 ? 1 : 0)) min" }
        return "\(m / 60) hr \(m % 60) min"
    }

    static func bytes(_ b: Int64) -> String {
        ByteCountFormatter.string(fromByteCount: b, countStyle: .file)
    }

    /// A stable 0...1 hue for a name (String.hashValue changes between launches; this does not).
    static func hue(_ seed: String) -> Double {
        var h: UInt32 = 2_166_136_261
        for b in seed.lowercased().utf8 { h = (h ^ UInt32(b)) &* 16_777_619 }
        return Double(h % 360) / 360
    }
}

/// A song's or album's cover, filling the frame it is given (square). Songs without a cover get a generated
/// one: a gradient in the album name's own hue with a cassette on it, like the PC app's generated covers.
struct CoverImage: View {
    /// A song whose cover to show (nil, or a song with no cover: the generated one).
    let trackID: String?
    /// The name the generated cover's colour comes from (the album, or the title).
    let seed: String
    /// About how many pixels wide it is drawn (decode size).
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
        .task(id: trackID) {
            guard let id = trackID else { image = nil; return }
            if let hit = ArtworkStore.shared.cached(id, pixels: pixels) { image = hit; return }
            image = await ArtworkStore.shared.image(id, pixels: pixels)
        }
    }
}

/// A cover at a fixed size with rounded corners.
struct CoverView: View {
    let trackID: String?
    let seed: String
    var side: CGFloat = 48
    var corner: CGFloat = 6

    var body: some View {
        CoverImage(trackID: trackID, seed: seed, pixels: Int(side * UIScreen.main.scale))
            .frame(width: side, height: side)
            .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
    }
}

struct GeneratedCover: View {
    let seed: String

    var body: some View {
        let h = Fmt.hue(seed)
        GeometryReader { g in
            ZStack {
                LinearGradient(colors: [Color(hue: h, saturation: 0.55, brightness: 0.62),
                                        Color(hue: (h + 0.09).truncatingRemainder(dividingBy: 1), saturation: 0.70, brightness: 0.26)],
                               startPoint: .topLeading, endPoint: .bottomTrailing)
                Image(systemName: "recordingtape")
                    .font(.system(size: g.size.width * 0.36, weight: .regular))
                    .foregroundColor(Color.white.opacity(0.55))
            }
            .frame(width: g.size.width, height: g.size.height)
        }
    }
}

extension Track {
    /// The cover id to show for this song (nil when it has none).
    var coverID: String? { hasArtwork ? id : nil }
}

extension View {
    /// Marks a view that shows the spectrum: the analyzer runs only while one is on screen.
    func spectrumViewer(_ spectrum: SpectrumModel) -> some View {
        self
            .onAppear { spectrum.attachViewer() }
            .onDisappear { spectrum.detachViewer() }
    }
}

/// Says what happened (a few seconds, tap to dismiss), styled for the look.
struct ToastOverlay: View {
    @EnvironmentObject var app: AppModel

    var body: some View {
        VStack {
            Spacer()
            if let text = app.toast {
                Group {
                    if app.look == .retro {
                        Text(text)
                            .font(Retro.font(12))
                            .foregroundColor(Retro.text)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 5)
                            .background(Retro.info)
                            .overlay(Rectangle().stroke(Color.black, lineWidth: 1))
                    } else {
                        Text(text)
                            .font(.subheadline.weight(.semibold))
                            .foregroundColor(Theme.text)
                            .multilineTextAlignment(.center)
                            .padding(.horizontal, 18)
                            .padding(.vertical, 12)
                            .glassSurface(Capsule())
                            .transition(.move(edge: .bottom).combined(with: .opacity))
                    }
                }
                .padding(.horizontal, 24)
                .padding(.bottom, app.look == .retro ? 40 : 150)
                .onTapGesture { app.toast = nil }
            }
        }
        .allowsHitTesting(app.toast != nil)
    }
}

/// "Importing 3 of 12 · Song Name" while an import runs.
struct ImportBanner: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        if let p = library.importProgress {
            let label = p.total > 0 ? "Importing \(min(p.done + 1, p.total)) of \(p.total)" : "Copying…"
            if app.look == .retro {
                HStack(spacing: 6) {
                    Image(systemName: "hourglass").font(.system(size: 11))
                    Text(p.current.isEmpty ? label : "\(label) · \(p.current)").font(Retro.font(12)).lineLimit(1)
                }
                .foregroundColor(Retro.text)
                .padding(.horizontal, 8).padding(.vertical, 4)
                .background(Retro.info)
                .overlay(Rectangle().stroke(Color.black, lineWidth: 1))
                .padding(.top, 4)
            } else {
                HStack(spacing: 10) {
                    ProgressView().tint(Theme.accent)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(label).font(.subheadline.weight(.semibold))
                        if !p.current.isEmpty {
                            Text(p.current).font(.caption).foregroundColor(Theme.dim).lineLimit(1)
                        }
                    }
                }
                .padding(.horizontal, 16).padding(.vertical, 10)
                .glassSurface(Capsule())
                .padding(.horizontal, 24)
                .padding(.top, 6)
            }
        }
    }
}

/// "Add to Playlist": the playlists, and a new one. Used by both looks (system form, in the look's scheme).
struct PlaylistPickerSheet: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @Environment(\.dismiss) private var dismiss
    let request: AppModel.AddRequest
    @State private var newName = ""

    var body: some View {
        NavStack {
            List {
                Section {
                    HStack {
                        TextField("New Playlist", text: $newName)
                            .onSubmit(makeNew)
                        Button("Create", action: makeNew)
                            .disabled(newName.trimmingCharacters(in: .whitespaces).isEmpty)
                    }
                }
                if !library.playlists.isEmpty {
                    Section("Playlists") {
                        ForEach(library.playlists) { p in
                            Button {
                                app.add(request.trackIDs, to: p)
                                dismiss()
                            } label: {
                                HStack {
                                    Image(systemName: "music.note.list")
                                    Text(p.name)
                                    Spacer()
                                    Text(Fmt.count(p.trackIDs.count, "song")).foregroundColor(.secondary).font(.footnote)
                                }
                            }
                        }
                    }
                }
            }
            .navigationTitle(request.trackIDs.count == 1 ? "Add Song to Playlist" : "Add \(request.trackIDs.count) Songs")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            }
        }
    }

    private func makeNew() {
        let name = newName.trimmingCharacters(in: .whitespaces)
        guard !name.isEmpty else { return }
        app.newPlaylist(name, with: request.trackIDs)
        dismiss()
    }
}

/// "Get Info": the song's details, editable (kept in the library; the file's tags are not rewritten).
struct TrackInfoSheet: View {
    @EnvironmentObject var library: LibraryStore
    @Environment(\.dismiss) private var dismiss
    @State var track: Track

    var body: some View {
        NavStack {
            Form {
                Section {
                    HStack(spacing: 14) {
                        CoverView(trackID: track.coverID, seed: track.album.isEmpty ? track.title : track.album, side: 72, corner: 8)
                        VStack(alignment: .leading, spacing: 3) {
                            Text(track.displayTitle).font(.headline).lineLimit(2)
                            Text(track.displayArtist).font(.subheadline).foregroundColor(.secondary).lineLimit(1)
                        }
                    }
                    .padding(.vertical, 4)
                }
                Section("Details") {
                    field("Title", $track.title)
                    field("Artist", $track.artist)
                    field("Album", $track.album)
                    field("Album Artist", $track.albumArtist)
                    field("Genre", $track.genre)
                    numberField("Year", $track.year)
                    numberField("Track", $track.trackNumber)
                    numberField("Disc", $track.discNumber)
                }
                Section("File") {
                    row("Length", Fmt.time(track.duration))
                    if !track.formatSummary.isEmpty { row("Format", track.formatSummary) }
                    row("Size", Fmt.bytes(track.size))
                    row("Plays", "\(track.playCount)")
                    row("Added", track.addedAt.formatted(date: .abbreviated, time: .omitted))
                    row("File", track.file)
                }
            }
            .navigationTitle("Get Info")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") {
                        library.update(track)
                        dismiss()
                    }
                }
            }
        }
    }

    private func field(_ label: String, _ text: Binding<String>) -> some View {
        HStack {
            Text(label).foregroundColor(.secondary).frame(width: 104, alignment: .leading)
            TextField(label, text: text)
        }
    }

    private func numberField(_ label: String, _ value: Binding<Int>) -> some View {
        HStack {
            Text(label).foregroundColor(.secondary).frame(width: 104, alignment: .leading)
            TextField(label, text: Binding(
                get: { value.wrappedValue == 0 ? "" : String(value.wrappedValue) },
                set: { value.wrappedValue = Int($0.filter(\.isNumber)) ?? 0 }))
                .keyboardType(.numberPad)
        }
    }

    private func row(_ label: String, _ value: String) -> some View {
        HStack(alignment: .firstTextBaseline) {
            Text(label).foregroundColor(.secondary)
            Spacer(minLength: 16)
            Text(value).multilineTextAlignment(.trailing).lineLimit(2)
        }
    }
}
