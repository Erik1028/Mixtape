import Foundation
import AVFoundation
import Combine
import UIKit

// Lyrics: an .lrc parser, the places a song's words can come from (an .lrc beside the song, the file's own tags,
// LRCLIB online, and the cache of what was found before), and the store both looks read from. The store follows
// the player's song by itself; the views only show what it has and say when they are on screen.

/// One line of a song's words. `time` is when it is sung (seconds into the song, the file's own [offset:] already
/// applied); nil for lyrics that carry no times.
struct LyricLine: Hashable {
    let time: Double?
    let text: String
}

/// A song's words, parsed. `synced`: every line has a time, in order.
struct ParsedLyrics {
    var lines: [LyricLine]
    var synced: Bool

    /// Nothing worth showing (no lines, or only blank ones).
    var isEmpty: Bool {
        lines.allSatisfy { $0.text.trimmingCharacters(in: .whitespaces).isEmpty }
    }
}

/// Where the words on screen came from.
enum LyricsSource: String {
    /// An .lrc with the song's own name beside it in Documents/Music.
    case sidecar
    /// The song file's lyrics tag.
    case tags
    /// LRCLIB's free lyrics database.
    case lrclib

    /// For the modern look's footer and menu.
    var label: String {
        switch self {
        case .sidecar: return "From the .lrc file"
        case .tags: return "From the file"
        case .lrclib: return "Lyrics from LRCLIB"
        }
    }

    /// For the retro look's status bar ("Synced - LRCLIB").
    var short: String {
        switch self {
        case .sidecar: return "LRC file"
        case .tags: return "File tags"
        case .lrclib: return "LRCLIB"
        }
    }
}

/// What the store has for the playing song.
enum LyricsStatus {
    /// No song is loaded.
    case idle
    /// Looking (the local places first, then online).
    case loading
    /// `lines` holds the words.
    case found
    /// Nowhere had any (or the song is an instrumental).
    case none
    /// Nothing on the phone, and LRCLIB could not be reached: worth another try later.
    case offline
}

/// A find: the words and where they came from.
struct LyricsHit {
    var lyrics: ParsedLyrics
    var source: LyricsSource
}

// MARK: - LRC

/// Reads .lrc text: one or more [mm:ss.xx] stamps before each line's words (a chorus sung three times is often
/// written once with three stamps), an [offset:+/-ms] tag, metadata tags ([ar:], [ti:], ...) that are skipped,
/// and word-by-word <mm:ss.xx> stamps (enhanced LRC) that are taken out of the words. Text with no stamps at all
/// is kept as plain, unsynced lines.
enum LyricsParser {
    /// Tags that are not words. "mixtape" is the cache's own note of where the words came from.
    static let metadataKeys: Set<String> = ["ar", "al", "ti", "au", "by", "re", "ve", "length", "offset", "tool",
                                            "la", "lang", "language", "id", "hash", "sign", "total", "kana", "#",
                                            "mixtape"]

    static func parse(_ text: String) -> ParsedLyrics {
        var timed: [(time: Double, order: Int, text: String)] = []
        var plainLines: [String] = []
        var offsetMs = 0.0
        var order = 0

        for raw in splitLines(text) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            var rest = Substring(line)
            var stamps: [Double] = []
            var hadTag = false
            while rest.hasPrefix("["), let close = rest.firstIndex(of: "]") {
                let inside = rest[rest.index(after: rest.startIndex)..<close]
                if let t = stamp(inside) {
                    stamps.append(t)
                } else if let meta = metaTag(inside), metadataKeys.contains(meta.key) {
                    if meta.key == "offset", let ms = milliseconds(meta.value) { offsetMs = ms }
                    hadTag = true
                } else {
                    // "[Chorus]" and the like belong to the words
                    break
                }
                rest = rest[rest.index(after: close)...]
            }
            if !stamps.isEmpty {
                let words = stripWordStamps(String(rest)).trimmingCharacters(in: .whitespaces)
                for t in stamps {
                    timed.append((time: t, order: order, text: words))
                    order += 1
                }
            } else if !hadTag {
                plainLines.append(line)
            }
        }

        if !timed.isEmpty {
            // LRC's offset: a positive value makes every line come sooner
            let shift = offsetMs / 1000
            let sorted = timed.sorted { $0.time != $1.time ? $0.time < $1.time : $0.order < $1.order }
            return ParsedLyrics(lines: sorted.map { LyricLine(time: max(0, $0.time - shift), text: $0.text) },
                                synced: true)
        }
        return ParsedLyrics(lines: tidy(plainLines).map { LyricLine(time: nil, text: $0) }, synced: false)
    }

    /// Plain words (LRCLIB's plain lyrics, the cache's .txt): every line as it is, no stamps looked for.
    static func plain(_ text: String) -> ParsedLyrics {
        var lines: [String] = []
        for raw in splitLines(text) {
            let line = raw.trimmingCharacters(in: .whitespaces)
            if line.hasPrefix("[mixtape:") { continue }
            lines.append(line)
        }
        return ParsedLyrics(lines: tidy(lines).map { LyricLine(time: nil, text: $0) }, synced: false)
    }

    /// The line being sung at `t` seconds: the last one whose time has come (nil before the first).
    static func index(at t: Double, in lines: [LyricLine]) -> Int? {
        var lo = 0
        var hi = lines.count - 1
        var hit: Int?
        while lo <= hi {
            let mid = (lo + hi) / 2
            if let s = lines[mid].time, s <= t {
                hit = mid
                lo = mid + 1
            } else {
                hi = mid - 1
            }
        }
        return hit
    }

    /// Lines split on any of the three line endings (Windows, old Mac, Unix), byte-order marks dropped.
    static func splitLines(_ text: String) -> [String] {
        let unified = text
            .replacingOccurrences(of: "\u{FEFF}", with: "")
            .replacingOccurrences(of: "\r\n", with: "\n")
            .replacingOccurrences(of: "\r", with: "\n")
        return unified.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
    }

    /// "mm:ss", "mm:ss.xx", "mm:ss.xxx", "mm:ss,xx", "mm:ss:xx" or "h:mm:ss.xx", in seconds.
    static func stamp(_ s: Substring) -> Double? {
        let parts = s.split(separator: ":", omittingEmptySubsequences: false)
        guard parts.count == 2 || parts.count == 3, parts.allSatisfy({ !$0.isEmpty }) else { return nil }
        if parts.count == 2 {
            guard let m = whole(parts[0]), let sec = seconds(parts[1]) else { return nil }
            return Double(m) * 60 + sec
        }
        if parts[2].contains(".") || parts[2].contains(",") {
            guard let h = whole(parts[0]), let m = whole(parts[1]), let sec = seconds(parts[2]) else { return nil }
            return Double(h) * 3600 + Double(m) * 60 + sec
        }
        // the hundredths after a colon, as some old players wrote them
        guard let m = whole(parts[0]), let sec = whole(parts[1]), let frac = whole(parts[2]) else { return nil }
        return Double(m) * 60 + Double(sec) + Double(frac) / pow(10, Double(parts[2].count))
    }

    /// Digits only (a handful at most), as a number.
    private static func whole(_ s: Substring) -> Int? {
        guard !s.isEmpty, s.count <= 6, s.allSatisfy({ $0.isASCII && $0.isNumber }) else { return nil }
        return Int(s)
    }

    /// "05", "05.2", "05.23", "05.234", "05,23".
    private static func seconds(_ s: Substring) -> Double? {
        let normal = s.replacingOccurrences(of: ",", with: ".")
        let pieces = normal.split(separator: ".", omittingEmptySubsequences: false)
        guard pieces.count == 1 || pieces.count == 2, let w = whole(pieces[0]) else { return nil }
        var value = Double(w)
        if pieces.count == 2 {
            guard let f = whole(pieces[1]) else { return nil }
            value += Double(f) / pow(10, Double(pieces[1].count))
        }
        return value
    }

    /// "+500", "-250", "300" (milliseconds).
    private static func milliseconds(_ s: String) -> Double? {
        var t = s.trimmingCharacters(in: .whitespaces)
        var sign = 1.0
        if t.hasPrefix("+") {
            t.removeFirst()
        } else if t.hasPrefix("-") {
            t.removeFirst()
            sign = -1
        }
        guard let v = Double(t) else { return nil }
        return sign * v
    }

    /// "ar:Someone" -> ("ar", "Someone").
    private static func metaTag(_ s: Substring) -> (key: String, value: String)? {
        guard let colon = s.firstIndex(of: ":") else { return nil }
        let key = s[..<colon].trimmingCharacters(in: .whitespaces).lowercased()
        guard !key.isEmpty else { return nil }
        return (key: key, value: String(s[s.index(after: colon)...]))
    }

    /// Enhanced LRC's word stamps ("<00:12.34>word") out of the words.
    private static func stripWordStamps(_ s: String) -> String {
        guard s.contains("<") else { return s }
        var out = ""
        var i = s.startIndex
        while i < s.endIndex {
            if s[i] == "<", let close = s[i...].firstIndex(of: ">"), stamp(s[s.index(after: i)..<close]) != nil {
                i = s.index(after: close)
            } else {
                out.append(s[i])
                i = s.index(after: i)
            }
        }
        return out.replacingOccurrences(of: "  ", with: " ")
    }

    /// No blank lines at the top or the bottom, and never two in a row.
    private static func tidy(_ raw: [String]) -> [String] {
        var out: [String] = []
        for line in raw {
            if line.isEmpty, out.last?.isEmpty ?? true { continue }
            out.append(line)
        }
        while out.last?.isEmpty == true { out.removeLast() }
        return out
    }
}

// MARK: - On the phone

/// The local places: the listener's own .lrc beside the song, the song file's tags, and the cache in
/// Application Support/Mixtape/lyrics (<song id>.lrc for timed words, .txt for plain ones, .none for "looked
/// online, nothing there", whose date says when). Plain file work; callers keep it off the main thread where it
/// reads more than a few bytes.
enum LyricsFiles {
    static let folder: URL = Paths.support.appendingPathComponent("lyrics", isDirectory: true)

    static func cacheURL(_ id: String, synced: Bool) -> URL {
        folder.appendingPathComponent(id + (synced ? ".lrc" : ".txt"))
    }

    static func missURL(_ id: String) -> URL {
        folder.appendingPathComponent(id + ".none")
    }

    /// "<song name>.lrc" beside the song in Documents/Music.
    static func readSidecar(beside audio: URL) -> LyricsHit? {
        let base = audio.deletingPathExtension()
        let fm = FileManager.default
        for ext in ["lrc", "LRC", "Lrc"] {
            let url = base.appendingPathExtension(ext)
            guard fm.fileExists(atPath: url.path), let text = readText(url) else { continue }
            let parsed = LyricsParser.parse(text)
            if !parsed.isEmpty { return LyricsHit(lyrics: parsed, source: .sidecar) }
        }
        return nil
    }

    /// What was found for this song before.
    static func readCache(_ id: String) -> LyricsHit? {
        for synced in [true, false] {
            guard let text = readText(cacheURL(id, synced: synced)) else { continue }
            let parsed = synced ? LyricsParser.parse(text) : LyricsParser.plain(text)
            if !parsed.isEmpty { return LyricsHit(lyrics: parsed, source: cachedSource(text) ?? .lrclib) }
        }
        return nil
    }

    /// Keeps what was found (the text as it came, under a one-line note of where from), and forgets an earlier
    /// "nothing there".
    static func save(_ text: String, synced: Bool, source: LyricsSource, for id: String) {
        let fm = FileManager.default
        try? fm.createDirectory(at: folder, withIntermediateDirectories: true)
        try? fm.removeItem(at: cacheURL(id, synced: !synced))
        try? fm.removeItem(at: missURL(id))
        let body = "[mixtape:\(source.rawValue)]\n" + text
        if let data = body.data(using: .utf8) {
            try? data.write(to: cacheURL(id, synced: synced), options: .atomic)
        }
    }

    /// Notes that nothing was found anywhere, now.
    static func markMissing(_ id: String) {
        let fm = FileManager.default
        try? fm.createDirectory(at: folder, withIntermediateDirectories: true)
        try? fm.removeItem(at: cacheURL(id, synced: true))
        try? fm.removeItem(at: cacheURL(id, synced: false))
        try? Data().write(to: missURL(id), options: .atomic)
    }

    /// When the last online search came back empty (nil: never, or the note is gone).
    static func lastMiss(_ id: String) -> Date? {
        let attrs = try? FileManager.default.attributesOfItem(atPath: missURL(id).path)
        return attrs?[.modificationDate] as? Date
    }

    /// Drops everything kept for a song (when it leaves the library).
    static func forget(_ id: String) {
        let fm = FileManager.default
        try? fm.removeItem(at: cacheURL(id, synced: true))
        try? fm.removeItem(at: cacheURL(id, synced: false))
        try? fm.removeItem(at: missURL(id))
    }

    /// The words in the song file's own tags: ID3 USLT, the iTunes lyrics atom, and anything else whose key is
    /// called lyrics (QuickTime metadata, the LYRICS= / UNSYNCEDLYRICS= Vorbis comments of FLAC and Ogg files).
    static func embedded(_ audio: URL) async -> String? {
        let asset = AVURLAsset(url: audio)
        var items: [AVMetadataItem] = []
        if let all = try? await asset.load(.metadata) { items += all }
        guard !items.isEmpty else { return nil }

        let ids: [AVMetadataIdentifier] = [.id3MetadataUnsynchronizedLyric, .iTunesMetadataLyrics]
        for id in ids {
            for item in AVMetadataItem.metadataItems(from: items, filteredByIdentifier: id) {
                if let s = try? await item.load(.stringValue), !blank(s) { return s }
            }
        }
        let names: Set<String> = ["lyrics", "lyric", "unsyncedlyrics", "unsynced lyrics", "unsyncedlyric", "uslt",
                                  "%a9lyr", "\u{00A9}lyr"]
        for item in items {
            guard let raw = item.identifier?.rawValue.lowercased() else { continue }
            let last = raw.split(separator: "/").last.map(String.init) ?? raw
            let tail = last.split(separator: ".").last.map(String.init) ?? last
            guard names.contains(last) || names.contains(tail) else { continue }
            if let s = try? await item.load(.stringValue), !blank(s) { return s }
        }
        return nil
    }

    /// A text file in whatever encoding it was saved in (UTF-8, UTF-16 with its mark, or Windows Western, as old
    /// .lrc files often are). Nil for a missing, empty or oversized file.
    static func readText(_ url: URL) -> String? {
        guard let data = try? Data(contentsOf: url), !data.isEmpty, data.count < 1_000_000 else { return nil }
        let bytes = [UInt8](data.prefix(2))
        if bytes == [0xFF, 0xFE] || bytes == [0xFE, 0xFF] { return String(data: data, encoding: .utf16) }
        if let s = String(data: data, encoding: .utf8) { return s }
        return String(data: data, encoding: .windowsCP1252) ?? String(data: data, encoding: .isoLatin1)
    }

    /// The cache's note of where its words came from ("[mixtape:lrclib]" on the first line).
    private static func cachedSource(_ text: String) -> LyricsSource? {
        let head = "[mixtape:"
        guard text.hasPrefix(head), let close = text.firstIndex(of: "]") else { return nil }
        let start = text.index(text.startIndex, offsetBy: head.count)
        guard start <= close else { return nil }
        return LyricsSource(rawValue: String(text[start..<close]))
    }

    static func blank(_ s: String) -> Bool {
        s.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }
}

// MARK: - LRCLIB

/// LRCLIB (lrclib.net), a free, open lyrics database with timed lyrics. First the exact signature (artist, title,
/// album, length); when that misses, a search by title and artist, taking a result whose length is within two
/// seconds of the song's, so a live take or a radio edit does not get the album version's timings.
enum LyricsOnline {
    enum Outcome {
        case lyrics(synced: String?, plain: String?)
        case instrumental
        case notFound
        /// No answer (no connection, a timeout, the service down): nothing is remembered, so it is tried again.
        case unreachable
    }

    static let userAgent = "Mixtape-iOS/1.0 (+https://github.com/Erik1028/Mixtape)"

    private struct Record: Decodable {
        var duration: Double?
        var instrumental: Bool?
        var plainLyrics: String?
        var syncedLyrics: String?
    }

    private enum Reply {
        case ok(Data)
        case missing
        case failed
    }

    /// No cookies, no cache, and an answer within eight seconds or none.
    private static let session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 8
        config.timeoutIntervalForResource = 8
        config.waitsForConnectivity = false
        config.requestCachePolicy = .reloadIgnoringLocalCacheData
        return URLSession(configuration: config)
    }()

    static func lookup(title: String, artist: String, album: String, duration: Double) async -> Outcome {
        let name = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return .notFound }
        let by = artist.trimmingCharacters(in: .whitespacesAndNewlines)
        let seconds = duration > 0 ? Int(duration.rounded()) : 0

        if !by.isEmpty {
            var query: [(String, String)] = [("track_name", name), ("artist_name", by)]
            let on = album.trimmingCharacters(in: .whitespacesAndNewlines)
            if !on.isEmpty { query.append(("album_name", on)) }
            if seconds > 0 { query.append(("duration", String(seconds))) }
            switch await fetch("get", query) {
            case .ok(let data):
                if let r = try? JSONDecoder().decode(Record.self, from: data) {
                    if r.instrumental == true { return .instrumental }
                    if let words = lyrics(r) { return words }
                }
            case .missing:
                break
            case .failed:
                return .unreachable
            }
        }

        var query: [(String, String)] = [("track_name", name)]
        if !by.isEmpty { query.append(("artist_name", by)) }
        switch await fetch("search", query) {
        case .ok(let data):
            guard let list = try? JSONDecoder().decode([Record].self, from: data) else { return .notFound }
            let near = list.filter { r in
                guard duration > 0 else { return true }
                guard let d = r.duration else { return false }
                return abs(d - duration) <= 2
            }
            let timed = near.first { $0.instrumental != true && has($0.syncedLyrics) }
            let plain = near.first { $0.instrumental != true && has($0.plainLyrics) }
            if let r = timed ?? plain, let words = lyrics(r) { return words }
            if near.contains(where: { $0.instrumental == true }) { return .instrumental }
            return .notFound
        case .missing:
            return .notFound
        case .failed:
            return .unreachable
        }
    }

    private static func lyrics(_ r: Record) -> Outcome? {
        let synced = has(r.syncedLyrics) ? r.syncedLyrics : nil
        let plain = has(r.plainLyrics) ? r.plainLyrics : nil
        if synced == nil && plain == nil { return nil }
        return .lyrics(synced: synced, plain: plain)
    }

    private static func has(_ s: String?) -> Bool {
        guard let s else { return false }
        return !LyricsFiles.blank(s)
    }

    private static func fetch(_ endpoint: String, _ query: [(String, String)]) async -> Reply {
        let pairs = query.map { encode($0.0) + "=" + encode($0.1) }.joined(separator: "&")
        guard let url = URL(string: "https://lrclib.net/api/" + endpoint + "?" + pairs) else { return .failed }
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 8)
        request.setValue(userAgent, forHTTPHeaderField: "User-Agent")
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        do {
            let (data, response) = try await session.data(for: request)
            let code = (response as? HTTPURLResponse)?.statusCode ?? 0
            switch code {
            case 200: return .ok(data)
            case 400, 404: return .missing           // 400: a signature it would not take (an odd field)
            default: return .failed
            }
        } catch {
            return .failed
        }
    }

    /// Everything but the unreserved characters percent-encoded (URLQueryItem leaves "+" and "&" alone in some
    /// places, and a title like "Rock & Roll + Me" has to arrive whole).
    private static let unreserved = CharacterSet(
        charactersIn: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~")

    private static func encode(_ s: String) -> String {
        s.addingPercentEncoding(withAllowedCharacters: unreserved) ?? ""
    }
}

// MARK: - The store

/// The playing song's lyrics, for both looks. Follows the player: each new song is looked up in order - the
/// listener's own .lrc beside it, the cache, the file's tags, then LRCLIB (when Settings allows it) - and what is
/// found is cached, so a song is looked up online once. A song with nothing anywhere is not asked about online
/// again for 14 days unless the listener taps Search Again.
///
/// The lit line follows the playhead only while a lyrics view is on screen (`lyricsViewer`), like the spectrum.
@MainActor
final class LyricsStore: ObservableObject {
    /// The song these lyrics are for (the player's current song).
    @Published private(set) var trackID: String?
    @Published private(set) var lines: [LyricLine] = []
    /// The lines carry times (the lit line follows the song; a tap on a line plays from it).
    @Published private(set) var synced = false
    @Published private(set) var state: LyricsStatus = .idle
    @Published private(set) var source: LyricsSource?
    /// LRCLIB says the song has no words.
    @Published private(set) var instrumental = false
    /// The listener's sync nudge for this song, ms (+ = the words come later).
    @Published private(set) var offsetMs = 0
    /// The line being sung (nil before the first, and for lyrics without times).
    @Published private(set) var currentIndex: Int?
    /// The words of that line ("" when none is lit), for the retro LCD.
    @Published private(set) var currentLineText = ""

    /// "Lyrics from LRCLIB", "From the file", ...
    var sourceLabel: String { source?.label ?? "" }
    /// Timed lines are on screen: the sync nudge means something.
    var canNudge: Bool { state == .found && synced }

    /// A song with no lyrics anywhere is not looked up online again for this long.
    static let retryAfter: TimeInterval = 14 * 24 * 60 * 60

    private let library: LibraryStore
    private let player: Player
    private var bag = Set<AnyCancellable>()
    private var work: Task<Void, Never>?
    private var viewers = 0
    private var ticker: AnyCancellable?
    /// The app is on screen. A lyrics view stays "up" in the background (nothing disappears when the phone is
    /// locked), so the ticker also asks this.
    private var foreground = true
    /// The player's clock at its last tick, and when that was.
    private var clockValue: Double = 0
    private var clockStamp = Date()

    init(library: LibraryStore, player: Player) {
        self.library = library
        self.player = player
        player.$current
            .map { $0?.id }
            .removeDuplicates()
            .receive(on: DispatchQueue.main)
            .sink { [weak self] id in self?.start(id, force: false) }
            .store(in: &bag)
        // straight through (no hop): a seek has moved the clock by the time `seek(toLine:)` reads it
        player.clock.$position
            .sink { [weak self] p in self?.clockMoved(p) }
            .store(in: &bag)
        // the ticker runs only while the song plays and the app is on screen (the retro LCD is up for the whole
        // session, and a locked phone playing for hours would otherwise wake ten times a second for nothing).
        // After the hop to the main queue, player.isPlaying holds the new value.
        player.$isPlaying
            .removeDuplicates()
            .receive(on: DispatchQueue.main)
            .sink { [weak self] _ in self?.updateTicker() }
            .store(in: &bag)
        let nc = NotificationCenter.default
        nc.publisher(for: UIApplication.didEnterBackgroundNotification)
            .receive(on: DispatchQueue.main)
            .sink { [weak self] _ in self?.appMoved(foreground: false) }
            .store(in: &bag)
        nc.publisher(for: UIApplication.willEnterForegroundNotification)
            .receive(on: DispatchQueue.main)
            .sink { [weak self] _ in self?.appMoved(foreground: true) }
            .store(in: &bag)
    }

    // MARK: Asking

    /// Looks again, past the cache and the 14-day rest (the listener's "Search Again").
    func searchAgain() {
        guard let id = trackID else { return }
        start(id, force: true)
    }

    /// Moves the words `ms` later (negative: sooner), saved with the song.
    func nudge(ms: Int) {
        setOffset(offsetMs + ms)
    }

    func resetOffset() {
        setOffset(0)
    }

    /// Plays from line `i` (timed lyrics only).
    func seek(toLine i: Int) {
        guard canNudge, lines.indices.contains(i), let t = lines[i].time else { return }
        // a hair past the stamp, so the line is lit at once
        player.seek(to: max(0, t + Double(offsetMs) / 1000 + 0.01))
        updateCurrent()
    }

    /// "+0.25 s", "-0.50 s", "0.00 s".
    nonisolated static func offsetText(_ ms: Int) -> String {
        ms == 0 ? "0.00 s" : String(format: "%+.2f s", Double(ms) / 1000)
    }

    // MARK: Viewers

    /// A lyrics view came on screen / went away: the lit line follows the playhead only while somebody looks.
    func attachViewer() {
        viewers += 1
        updateCurrent()
        updateTicker()
    }

    func detachViewer() {
        viewers = max(0, viewers - 1)
        updateTicker()
    }

    /// The app went to the background or came back: the lit line catches up with the song on the way back.
    private func appMoved(foreground now: Bool) {
        foreground = now
        if now { updateCurrent() }
        updateTicker()
    }

    // MARK: Finding

    private func start(_ id: String?, force: Bool) {
        work?.cancel()
        trackID = id
        lines = []
        synced = false
        source = nil
        instrumental = false
        currentIndex = nil
        currentLineText = ""
        guard let id else {
            state = .idle
            offsetMs = 0
            updateTicker()
            return
        }
        offsetMs = library.track(id)?.lyricsOffset ?? 0
        state = .loading
        updateTicker()
        work = Task { [weak self] in
            await self?.find(id, force: force)
        }
    }

    /// Still the song this search is for.
    private func isCurrent(_ id: String) -> Bool {
        !Task.isCancelled && trackID == id
    }

    /// Online searches happen when Settings allows them, and never in the simulator job (its screenshots should not
    /// depend on a third-party service).
    private var onlineAllowed: Bool {
        Prefs.shared.lyricsOnline && !Harness.active
    }

    private func find(_ id: String, force: Bool) async {
        let fromPlayer: Track? = player.current?.id == id ? player.current : nil
        guard let track = library.track(id) ?? fromPlayer else {
            missing(id, remember: false)
            return
        }
        let audio = library.fileURL(track)

        // 1. the listener's own .lrc (always first: it may have been edited since anything was cached),
        // 2. what was found before (skipped by Search Again)
        let local: LyricsHit? = await Task.detached(priority: .userInitiated) { () -> LyricsHit? in
            if let hit = LyricsFiles.readSidecar(beside: audio) { return hit }
            return force ? nil : LyricsFiles.readCache(id)
        }.value
        guard isCurrent(id) else { return }
        if let hit = local {
            found(hit, id: id)
            return
        }

        // 3. the song file's own tags (some taggers put timed LRC text there too)
        if let text = await LyricsFiles.embedded(audio) {
            guard isCurrent(id) else { return }
            let parsed = LyricsParser.parse(text)
            if !parsed.isEmpty {
                LyricsFiles.save(text, synced: parsed.synced, source: .tags, for: id)
                found(LyricsHit(lyrics: parsed, source: .tags), id: id)
                return
            }
        }
        guard isCurrent(id) else { return }

        // 4. online
        guard onlineAllowed else {
            missing(id, remember: false)
            return
        }
        if !force, track.lyricsState == 2, let last = LyricsFiles.lastMiss(id),
           Date().timeIntervalSince(last) < LyricsStore.retryAfter {
            missing(id, remember: false)
            return
        }
        let title = track.title.isEmpty ? track.displayTitle : track.title
        let artist = track.artist.isEmpty ? track.albumArtist : track.artist
        let outcome = await LyricsOnline.lookup(title: title, artist: artist, album: track.album,
                                                duration: track.duration)
        guard isCurrent(id) else { return }
        switch outcome {
        case .lyrics(let syncedText, let plainText):
            if let text = syncedText {
                let parsed = LyricsParser.parse(text)
                if parsed.synced, !parsed.isEmpty {
                    LyricsFiles.save(text, synced: true, source: .lrclib, for: id)
                    found(LyricsHit(lyrics: parsed, source: .lrclib), id: id)
                    return
                }
            }
            if let text = plainText {
                let parsed = LyricsParser.plain(text)
                if !parsed.isEmpty {
                    LyricsFiles.save(text, synced: false, source: .lrclib, for: id)
                    found(LyricsHit(lyrics: parsed, source: .lrclib), id: id)
                    return
                }
            }
            missing(id, remember: true)
        case .instrumental:
            instrumental = true
            missing(id, remember: true)
        case .notFound:
            missing(id, remember: true)
        case .unreachable:
            state = .offline
            updateTicker()
        }
    }

    private func found(_ hit: LyricsHit, id: String) {
        lines = hit.lyrics.lines
        synced = hit.lyrics.synced
        source = hit.source
        instrumental = false
        state = .found
        if library.track(id)?.lyricsState != 1 {
            library.modify(id) { $0.lyricsState = 1 }
        }
        updateCurrent()
        updateTicker()
    }

    /// Nothing to show. `remember`: an online search came back empty, so the song rests for 14 days.
    private func missing(_ id: String, remember: Bool) {
        lines = []
        synced = false
        source = nil
        state = .none
        if remember {
            LyricsFiles.markMissing(id)
            if library.track(id)?.lyricsState != 2 {
                library.modify(id) { $0.lyricsState = 2 }
            }
        }
        updateCurrent()
        updateTicker()
    }

    // MARK: Sync

    private func setOffset(_ value: Int) {
        guard let id = trackID else { return }
        let v = max(-60_000, min(60_000, value))
        offsetMs = v
        library.modify(id) { $0.lyricsOffset = v }
        updateCurrent()
    }

    private func clockMoved(_ p: Double) {
        clockValue = p
        clockStamp = Date()
        // the ticker rests while the song is paused: a seek then still moves the lit line
        if ticker == nil, viewers > 0, foreground { updateCurrent() }
    }

    /// Where the song is now. The player's clock ticks four times a second; while the song plays, the time since
    /// the last tick is added, so a line lights when it is sung rather than up to a quarter second later.
    private var playhead: Double {
        guard player.isPlaying else { return clockValue }
        return clockValue + min(0.3, max(0, Date().timeIntervalSince(clockStamp)))
    }

    /// The lit line, from the playhead less the listener's nudge. Publishes only when the line changes.
    private func updateCurrent() {
        guard canNudge, !lines.isEmpty else {
            if currentIndex != nil { currentIndex = nil }
            if !currentLineText.isEmpty { currentLineText = "" }
            return
        }
        let t = playhead - Double(offsetMs) / 1000
        let i = LyricsParser.index(at: t, in: lines)
        if i != currentIndex {
            currentIndex = i
            currentLineText = i.map { lines[$0].text } ?? ""
        }
    }

    /// Ten looks a second, only while a lyrics view is up, there are timed lines to light, the song plays (paused,
    /// the clock moves only by a seek, which `clockMoved` follows) and the app is on screen.
    private func updateTicker() {
        let wanted = viewers > 0 && canNudge && player.isPlaying && foreground
        if wanted, ticker == nil {
            ticker = Timer.publish(every: 0.1, on: .main, in: .common).autoconnect().sink { [weak self] _ in
                self?.updateCurrent()
            }
        } else if !wanted, ticker != nil {
            ticker?.cancel()
            ticker = nil
        }
    }
}
