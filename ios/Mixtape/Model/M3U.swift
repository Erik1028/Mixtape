import Foundation
import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// Playlists in and out as M3U files, the plain list of songs every player reads (the PC app too).
/// Out: an .m3u8 (UTF-8) with each song's length, "Artist - Title" and its file name, for the share sheet.
/// In: an .m3u or .m3u8 from anywhere; its songs are found in the library by file name (wherever the list's
/// author kept them, Windows paths included), then by "Artist - Title" and length, then by a title only one song has.
enum M3U {
    /// What an imported list came to: its name, the library songs it names (in its order), and how many of its
    /// entries are not in the library.
    struct Import {
        let name: String
        let trackIDs: [String]
        let missing: Int
    }

    /// One song of a list as written: its path (or link), and the #EXTINF line before it.
    struct Entry {
        var path: String
        var display: String?
        var duration: Double?          // seconds; nil when the list does not say (-1)
    }

    /// The kinds of file the playlist importer should offer (iOS knows M3U lists by more than one name).
    static var contentTypes: [UTType] {
        var types: [UTType] = []
        let known: [UTType?] = [UTType("public.m3u-playlist"), UTType("com.apple.mpegurl"),
                                UTType(filenameExtension: "m3u"), UTType(filenameExtension: "m3u8")]
        for t in known {
            if let t, !types.contains(t) { types.append(t) }
        }
        return types.isEmpty ? [.plainText] : types
    }

    // MARK: - Export

    /// Writes the playlist as "<name>.m3u8" in a temporary folder and returns the file, for a share sheet.
    @MainActor
    static func export(_ playlist: Playlist, library: LibraryStore) throws -> URL {
        var text = "#EXTM3U\n#PLAYLIST:" + oneLine(playlist.name) + "\n"
        for t in library.tracks(playlist.trackIDs) {
            let seconds = t.duration > 0 ? Int(t.duration.rounded()) : -1
            let label = t.artist.isEmpty ? t.displayTitle : t.artist + " - " + t.displayTitle
            // a file named "#9 Dream.mp3" would read as a comment line (here and in every other player), so it
            // goes out as "./#9 Dream.mp3": the same file, and the import takes the part after the slash
            let path = t.file.hasPrefix("#") ? "./" + t.file : t.file
            text += "#EXTINF:\(seconds),\(oneLine(label))\n\(path)\n"
        }
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("Playlists", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let url = dir.appendingPathComponent(safeFileName(playlist.name) + ".m3u8")
        try Data(text.utf8).write(to: url, options: .atomic)
        return url
    }

    private static func oneLine(_ s: String) -> String {
        s.components(separatedBy: CharacterSet.newlines).joined(separator: " ")
    }

    private static func safeFileName(_ name: String) -> String {
        let bad = CharacterSet(charactersIn: "/\\:?%*|\"<>").union(.controlCharacters).union(.newlines)
        let clean = name.components(separatedBy: bad).joined(separator: "-")
            .trimmingCharacters(in: CharacterSet.whitespaces.union(CharacterSet(charactersIn: ".")))
        return clean.isEmpty ? "Playlist" : String(clean.prefix(120))
    }

    // MARK: - Import

    /// Reads the list the listener picked (a security-scoped file from the Files app), makes a playlist of the
    /// songs the library has, and says what happened, for a toast.
    @MainActor
    static func importPlaylist(_ url: URL, library: LibraryStore) async -> String {
        let listName = url.lastPathComponent
        let read: String? = await Task.detached(priority: .userInitiated) { M3U.readText(url) }.value
        guard let text = read else { return "Could not read \u{201C}\(listName)\u{201D}" }
        let parsed = parse(text)
        guard !parsed.entries.isEmpty else { return "No songs in \u{201C}\(listName)\u{201D}" }
        let result = match(parsed.entries, name: parsed.name ?? url.deletingPathExtension().lastPathComponent,
                           library: library)
        guard !result.trackIDs.isEmpty else {
            return "None of the songs in \u{201C}\(result.name)\u{201D} are on this phone"
        }
        let made = library.createPlaylist(result.name, trackIDs: result.trackIDs)
        var message = "Made \u{201C}\(made.name)\u{201D} · " + Fmt.count(result.trackIDs.count, "song")
        if result.missing > 0 { message += " · \(result.missing) not found" }
        return message
    }

    /// The file's text: UTF-8 (with or without a BOM), UTF-16 with a BOM, else Windows-1252 / Latin-1, as lists
    /// written by older Windows players are.
    static func readText(_ url: URL) -> String? {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        var data: Data?
        var coordError: NSError?
        // coordinated, so a list still in iCloud is downloaded first
        NSFileCoordinator(filePresenter: nil).coordinate(readingItemAt: url, options: [], error: &coordError) { readURL in
            data = try? Data(contentsOf: readURL)
        }
        if data == nil { data = try? Data(contentsOf: url) }
        guard let d = data, !d.isEmpty, d.count < 16_000_000 else { return nil }
        if d.starts(with: [0xFF, 0xFE]) || d.starts(with: [0xFE, 0xFF]) {
            if let s = String(data: d, encoding: .utf16) { return s }
        }
        if let s = String(data: d, encoding: .utf8) { return s }
        if let s = String(data: d, encoding: .windowsCP1252) { return s }
        return String(data: d, encoding: .isoLatin1)
    }

    /// The list's entries in order, and its name when it carries one (#PLAYLIST:). Blank lines and other comments
    /// are skipped; Windows line ends are fine.
    static func parse(_ text: String) -> (name: String?, entries: [Entry]) {
        var name: String?
        var entries: [Entry] = []
        var display: String?
        var duration: Double?
        let trim = CharacterSet.whitespaces.union(CharacterSet(charactersIn: "\u{FEFF}\0"))
        for raw in text.components(separatedBy: CharacterSet.newlines) {
            let line = raw.trimmingCharacters(in: trim)
            if line.isEmpty { continue }
            if line.hasPrefix("#") {
                let upper = line.uppercased()
                if upper.hasPrefix("#EXTINF:") {
                    // #EXTINF:215,Artist - Title (attributes may sit between the length and the comma)
                    let body = String(line.dropFirst(8))
                    if let comma = body.firstIndex(of: ",") {
                        duration = seconds(String(body[..<comma]))
                        let shown = body[body.index(after: comma)...].trimmingCharacters(in: .whitespaces)
                        display = shown.isEmpty ? nil : shown
                    } else {
                        duration = seconds(body)
                        display = nil
                    }
                } else if upper.hasPrefix("#PLAYLIST:") {
                    let n = line.dropFirst(10).trimmingCharacters(in: .whitespaces)
                    if !n.isEmpty { name = n }
                }
                continue
            }
            entries.append(Entry(path: line, display: display, duration: duration))
            display = nil
            duration = nil
        }
        return (name, entries)
    }

    /// The leading number of an #EXTINF length ("215", "215.4", "-1", "215 tvg-id=..."); nil when unknown.
    private static func seconds(_ s: String) -> Double? {
        var num = ""
        for ch in s.trimmingCharacters(in: .whitespaces) {
            if ch.isASCII, ch.isNumber || ch == "." || (num.isEmpty && ch == "-") { num.append(ch) } else { break }
        }
        guard let v = Double(num), v > 0, v.isFinite else { return nil }
        return v
    }

    /// The library songs the entries name, in order (a song may come more than once, as in the list).
    @MainActor
    static func match(_ entries: [Entry], name: String, library: LibraryStore) -> Import {
        var byFile: [String: String] = [:]
        var byStem: [String: [Track]] = [:]
        var byTitle: [String: [Track]] = [:]
        for t in library.tracks {
            byFile[t.file.lowercased()] = t.id
            byStem[stem(t.file), default: []].append(t)
            byTitle[fold(t.displayTitle), default: []].append(t)
        }

        func find(_ e: Entry) -> String? {
            // the length within 2 seconds, when the list gives one
            func fits(_ t: Track) -> Bool {
                guard let d = e.duration, t.duration > 0 else { return true }
                return abs(t.duration - d) <= 2
            }
            // 1. the file name, wherever the list's author kept it
            let file = fileName(of: e.path)
            if !file.isEmpty {
                if let id = byFile[file.lowercased()] { return id }
                // the same song in another format ("Song.flac" on the PC, "Song.m4a" here), when only one fits
                let sameStem = (byStem[stem(file)] ?? []).filter(fits)
                if sameStem.count == 1 { return sameStem[0].id }
            }
            // "Artist - Title" from the #EXTINF line, else from the file name ("03 - Artist - Title.mp3")
            var shown: String?
            if let d = e.display {
                shown = d
            } else if !file.isEmpty {
                shown = stripNumber(stem(file))
            }
            let titles = shown.map { [$0] } ?? []
            let pairs = shown.map { splits($0) } ?? []
            // 2. artist and title (and the length)
            for p in pairs {
                let artist = fold(p.artist)
                if let hit = (byTitle[fold(p.title)] ?? []).first(where: { t in
                    (fold(t.artist) == artist || fold(t.albumArtist) == artist) && fits(t)
                }) { return hit.id }
            }
            // 3. a title only one song has (of the right length)
            for title in titles + pairs.map({ $0.title }) {
                let same = (byTitle[fold(title)] ?? []).filter(fits)
                if same.count == 1 { return same[0].id }
            }
            return nil
        }

        var ids: [String] = []
        var missing = 0
        for e in entries {
            if let id = find(e) { ids.append(id) } else { missing += 1 }
        }
        let clean = name.trimmingCharacters(in: .whitespacesAndNewlines)
        return Import(name: clean.isEmpty ? "Imported Playlist" : clean, trackIDs: ids, missing: missing)
    }

    /// The last part of a path or link: "C:\Music\Artist\Song.mp3", "../Song.mp3", "file:///.../Song%20Name.mp3".
    static func fileName(of path: String) -> String {
        var p = path
        if p.contains("://"), let u = URL(string: p), !u.path.isEmpty { p = u.path }
        let last = p.split(whereSeparator: { $0 == "/" || $0 == "\\" }).last.map(String.init) ?? p
        return last.trimmingCharacters(in: .whitespaces)
    }

    /// A file name without its extension, folded for comparing.
    private static func stem(_ file: String) -> String {
        fold((file as NSString).deletingPathExtension)
    }

    /// Case, accents and width ignored, outer spaces trimmed.
    private static func fold(_ s: String) -> String {
        s.folding(options: [.caseInsensitive, .diacriticInsensitive, .widthInsensitive], locale: nil)
            .trimmingCharacters(in: .whitespaces)
    }

    /// "Artist - Title" read every way it can be split ("A - B - C": "A" / "B - C" and "A - B" / "C").
    private static func splits(_ s: String) -> [(artist: String, title: String)] {
        var out: [(artist: String, title: String)] = []
        var from = s.startIndex
        while let r = s.range(of: " - ", range: from..<s.endIndex) {
            let artist = String(s[..<r.lowerBound]).trimmingCharacters(in: .whitespaces)
            let title = String(s[r.upperBound...]).trimmingCharacters(in: .whitespaces)
            if !artist.isEmpty, !title.isEmpty { out.append((artist, title)) }
            from = r.upperBound
        }
        return out
    }

    /// "01 - Song", "01. Song" -> "Song" (a file name's track number).
    private static func stripNumber(_ s: String) -> String {
        var i = s.startIndex
        while i < s.endIndex, s[i].isASCII, s[i].isNumber { i = s.index(after: i) }
        guard i != s.startIndex, i < s.endIndex, " .-_)".contains(s[i]) else { return s }
        while i < s.endIndex, " .-_)".contains(s[i]) { i = s.index(after: i) }
        let rest = String(s[i...])
        return rest.isEmpty ? s : rest
    }
}

/// A file waiting for the share sheet (`.sheet(item:)` wants something Identifiable).
struct ExportedFile: Identifiable {
    let url: URL
    var id: String { url.path }
}

/// The system share sheet for files or text (iOS 15 has no ShareLink). Shown from `.sheet`.
struct ShareSheet: UIViewControllerRepresentable {
    let items: [Any]
    var onDone: (() -> Void)? = nil

    func makeUIViewController(context: Context) -> UIActivityViewController {
        let controller = UIActivityViewController(activityItems: items, applicationActivities: nil)
        let done = onDone
        controller.completionWithItemsHandler = { _, _, _, _ in done?() }
        return controller
    }

    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}
