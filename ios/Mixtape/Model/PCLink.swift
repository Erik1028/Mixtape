import Foundation
import UIKit
import Combine
import ImageIO

// Copying songs from Mixtape on the PC over the home Wi-Fi (ios/docs/phone-api.md). The PC serves, the phone asks:
// the link (base URL + key) comes from the QR code in the PC's Settings ▸ Phone, or from pairing with its 6-digit
// code; the library is fetched once and kept in Caches (revalidated with its ETag); songs are downloaded two at a
// time into Caches/Incoming and moved into Documents/Music only when complete, where LibraryStore reads them in.

// MARK: - The link

/// Where Mixtape on the PC answers and the key it gave this phone: http://<pc>:8780/?k=<key>.
struct PCLink: Equatable, Codable {
    var base: URL          // http://192.168.1.111:8780
    var key: String
    /// The PC's computer name (from /api/hello); empty until it answered once.
    var name: String

    static let port = 8780
    private static let store = "mix.pc"

    init(base: URL, key: String, name: String = "") {
        self.base = base
        self.key = key
        self.name = name
    }

    /// The pairing link, as the QR code holds it or as pasted.
    init?(_ text: String) {
        let s = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let comps = URLComponents(string: s),
              let scheme = comps.scheme?.lowercased(), scheme == "http" || scheme == "https",
              let host = comps.host, !host.isEmpty,
              let key = PCLink.key(in: comps), !key.isEmpty,
              let base = PCLink.makeBase(scheme: scheme, host: host, port: comps.port)
        else { return nil }
        self.init(base: base, key: key, name: "")
    }

    /// The key: after "#k=" (what the PC's QR code carries - a browser never sends a fragment, so a phone that opens
    /// the code with the Camera app does not hand the key to the network) or, from older PCs, "?k=".
    private static func key(in comps: URLComponents) -> String? {
        if let fragment = comps.fragment, !fragment.isEmpty {
            var f = URLComponents()
            f.percentEncodedQuery = fragment
            if let k = f.queryItems?.first(where: { $0.name == "k" })?.value, !k.isEmpty { return k }
        }
        return comps.queryItems?.first(where: { $0.name == "k" })?.value
    }

    /// An address as a listener types it: "192.168.1.111", "192.168.1.111:8780", "http://192.168.1.111:8780/",
    /// "desktop-1234.local". No port means Mixtape's own (8780).
    static func address(_ text: String) -> URL? {
        var s = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !s.isEmpty, !s.contains(" ") else { return nil }
        let lower = s.lowercased()
        if !lower.hasPrefix("http://") && !lower.hasPrefix("https://") { s = "http://" + s }
        guard let comps = URLComponents(string: s), let scheme = comps.scheme?.lowercased(),
              let host = comps.host, !host.isEmpty else { return nil }
        return makeBase(scheme: scheme, host: host, port: comps.port ?? port)
    }

    private static func makeBase(scheme: String, host: String, port: Int?) -> URL? {
        var b = URLComponents()
        b.scheme = scheme
        b.host = host
        b.port = port
        return b.url
    }

    /// "192.168.1.111:8780"
    var hostLabel: String {
        let h = base.host ?? "?"
        if let p = base.port { return "\(h):\(p)" }
        return h
    }

    /// The PC's name, or its address before it told us its name.
    var displayName: String { name.isEmpty ? hostLabel : name }

    static func saved() -> PCLink? {
        guard let data = UserDefaults.standard.data(forKey: store) else { return nil }
        return try? JSONDecoder().decode(PCLink.self, from: data)
    }

    func save() {
        if let data = try? JSONEncoder().encode(self) {
            UserDefaults.standard.set(data, forKey: PCLink.store)
        }
    }

    static func forget() { UserDefaults.standard.removeObject(forKey: store) }

    /// The simulator job's stand-in PC (-mixPC "http://127.0.0.1:8781/?k=simkey"): used for that run, never saved.
    static var harness: PCLink? {
        guard let text = UserDefaults.standard.string(forKey: "mixPC"), !text.isEmpty else { return nil }
        return PCLink(text)
    }
}

// MARK: - Errors

/// What went wrong, in words a listener can act on.
enum PCError: Error, LocalizedError, Equatable {
    case unreachable          // no answer: the PC is off, Mixtape is closed, Phone is off, another Wi-Fi
    case refused              // the key is old (a new link was made on the PC)
    case slowDown             // too many wrong codes or keys from this phone (429)
    case badCode              // the 6-digit code was wrong
    case pairingClosed        // pairing by code is only open while the PC shows its Phone card (and a while after)
    case busy                 // the PC is serving as many songs as it will at once
    case scanning             // the PC has not finished reading its music
    case noLibrary            // the PC has no music folders
    case gone                 // the PC no longer has that song (or cover)
    case notMixtape           // something answered, but not Mixtape
    case badLink              // not a pairing link
    case noRoom               // the file could not be written on the phone
    case bad                  // an answer this app does not understand
    case server(String)

    var errorDescription: String? { message }

    var message: String {
        switch self {
        case .unreachable:
            return "Can't reach Mixtape on your PC. Is it running with Settings \u{25B8} Safety \u{25B8} Phone turned on, and is this iPhone on the same Wi-Fi?"
        case .refused:
            return "This iPhone's link to the PC is no longer valid (a new link was made on the PC). Pair again."
        case .slowDown:
            return "Too many wrong tries. Wait ten minutes, then try again."
        case .badCode:
            return "That pairing code is not right. Check the 6 digits under the QR code on the PC."
        case .pairingClosed:
            return "Pairing is closed on the PC. Open Mixtape \u{25B8} Settings \u{25B8} Safety \u{25B8} Phone there (it shows the current code), then try again."
        case .busy:
            return "Your PC is busy sending songs. Try again in a moment."
        case .scanning:
            return "Mixtape on the PC is still reading your music. Try again in a moment."
        case .noLibrary:
            return "Mixtape on the PC has no music folders yet. Add one in its Settings, then try again."
        case .gone:
            return "The PC no longer has this song."
        case .notMixtape:
            return "Something answered at that address, but it is not Mixtape."
        case .badLink:
            return "That is not a Mixtape pairing link. It looks like http://192.168.1.20:8780/#k=\u{2026}"
        case .noRoom:
            return "The song could not be saved on this iPhone. Is there room left?"
        case .bad:
            return "Mixtape on the PC answered something this app does not understand. Update both apps."
        case .server(let why):
            return "The PC said: " + why
        }
    }
}

// MARK: - What the PC sends

/// Reading that never fails on one odd field: the PC may leave any field out or empty.
private extension KeyedDecodingContainer {
    func text(_ k: Key) -> String {
        if let s = try? decodeIfPresent(String.self, forKey: k) { return s }
        if let n = try? decodeIfPresent(Int64.self, forKey: k) { return String(n) }
        if let d = try? decodeIfPresent(Double.self, forKey: k) { return String(Int64(d)) }
        return ""
    }

    func int(_ k: Key) -> Int {
        if let n = try? decodeIfPresent(Int.self, forKey: k) { return n }
        if let d = try? decodeIfPresent(Double.self, forKey: k), d.isFinite { return Int(d) }
        if let s = try? decodeIfPresent(String.self, forKey: k) { return Int(s.trimmingCharacters(in: .whitespaces)) ?? 0 }
        return 0
    }

    func int64(_ k: Key) -> Int64 {
        if let n = try? decodeIfPresent(Int64.self, forKey: k) { return n }
        if let d = try? decodeIfPresent(Double.self, forKey: k), d.isFinite { return Int64(d) }
        if let s = try? decodeIfPresent(String.self, forKey: k) { return Int64(s.trimmingCharacters(in: .whitespaces)) ?? 0 }
        return 0
    }

    func list(_ k: Key) -> [String] {
        (try? decodeIfPresent([String].self, forKey: k)) ?? []
    }
}

/// GET /api/hello
struct PCHello: Decodable {
    var app: String
    var api: Int
    var name: String
    var version: String

    enum CodingKeys: String, CodingKey { case app, api, name, version }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        app = c.text(.app)
        api = c.int(.api)
        name = c.text(.name)
        version = c.text(.version)
    }
}

private struct PCPairAnswer: Decodable {
    var key: String
    var name: String

    enum CodingKeys: String, CodingKey { case key, name }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        key = c.text(.key)
        name = c.text(.name)
    }
}

private struct PCErrorBody: Decodable {
    let error: String
}

/// One song in the PC's Local Music.
struct PCSong: Identifiable, Hashable, Decodable {
    let id: String
    let title: String
    let artist: String
    let album: String
    let albumArtist: String
    let genre: String
    let year: Int
    let track: Int
    let disc: Int
    let ms: Int
    let size: Int64
    let ext: String
    /// Songs with the same cover share this key; "" when the song has none anywhere.
    let art: String
    let plays: Int
    let rating: Int

    enum CodingKeys: String, CodingKey {
        case id, title, artist, album, albumArtist, genre, year, track, disc, ms, size, ext, art, plays, rating
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = c.text(.id)
        title = c.text(.title)
        artist = c.text(.artist)
        album = c.text(.album)
        albumArtist = c.text(.albumArtist)
        genre = c.text(.genre)
        year = c.int(.year)
        track = c.int(.track)
        disc = c.int(.disc)
        ms = c.int(.ms)
        size = c.int64(.size)
        ext = c.text(.ext).lowercased()
        art = c.text(.art)
        plays = c.int(.plays)
        rating = c.int(.rating)
    }

    var duration: Double { Double(max(0, ms)) / 1000 }
    var displayTitle: String { title.isEmpty ? "Untitled" : title }
    var displayArtist: String { artist.isEmpty ? "Unknown Artist" : artist }
    var displayAlbum: String { album.isEmpty ? "Unknown Album" : album }
    /// The artist an album is filed under (the same rule as the phone's own library).
    var albumOwner: String { albumArtist.isEmpty ? displayArtist : albumArtist }
    var albumKey: String { (albumOwner + "\u{1F}" + displayAlbum).lowercased() }
    /// The generated cover's name when the PC has no picture.
    var seed: String { album.isEmpty ? displayTitle : album }
}

/// One of the PC's own playlists: song ids in order.
struct PCPlaylist: Identifiable, Hashable, Decodable {
    let id: String
    let name: String
    let songs: [String]

    enum CodingKeys: String, CodingKey { case id, name, songs }

    init(id: String, name: String, songs: [String]) {
        self.id = id
        self.name = name
        self.songs = songs
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = c.text(.id)
        name = c.text(.name)
        songs = c.list(.songs)
    }

    var displayName: String { name.isEmpty ? "Playlist" : name }
}

/// GET /api/library
struct PCLibraryFile: Decodable {
    var api: Int
    var name: String
    var sig: String
    var songs: [PCSong]
    var playlists: [PCPlaylist]

    enum CodingKeys: String, CodingKey { case api, name, sig, songs, playlists }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        api = c.int(.api)
        name = c.text(.name)
        sig = c.text(.sig)
        songs = try c.decodeIfPresent([PCSong].self, forKey: .songs) ?? []
        playlists = (try? c.decodeIfPresent([PCPlaylist].self, forKey: .playlists)) ?? []
    }
}

// MARK: - The PC's library, grouped

/// An album on the PC: songs that share an album key.
struct PCAlbum: Identifiable, Hashable {
    let id: String
    let title: String
    let artist: String
    let year: Int
    let genre: String
    let songIDs: [String]          // disc, track, title
    /// A song of the album whose cover the PC has (nil: a generated cover).
    let cover: PCSong?
    let size: Int64
    let duration: Double
}

/// An artist on the PC (the album owner) and their albums, newest first.
struct PCArtist: Identifiable, Hashable {
    var id: String { name.lowercased() }
    let name: String
    let albumIDs: [String]
    let songCount: Int
    let cover: PCSong?
    let seed: String
}

/// The PC's library as the screens show it. Built once per library change, off the main thread.
struct PCShelf {
    let stamp: UUID
    let name: String
    let sig: String
    let songs: [PCSong]                  // by title
    let albums: [PCAlbum]                // by title
    let artists: [PCArtist]              // by name
    let playlists: [PCPlaylist]          // by name, only songs the library has
    private let byID: [String: PCSong]
    private let albumByID: [String: PCAlbum]
    /// The folded search text of `songs[i]`.
    private let keys: [String]

    func song(_ id: String) -> PCSong? { byID[id] }
    func songs(_ ids: [String]) -> [PCSong] { ids.compactMap { byID[$0] } }
    func album(_ id: String) -> PCAlbum? { albumByID[id] }
    func albums(_ ids: [String]) -> [PCAlbum] { ids.compactMap { albumByID[$0] } }
    func playlist(_ id: String) -> PCPlaylist? { playlists.first { $0.id == id } }

    /// All the songs of an artist, album by album.
    func songIDs(of artist: PCArtist) -> [String] { albums(artist.albumIDs).flatMap { $0.songIDs } }

    var totalSize: Int64 { songs.reduce(0) { $0 + $1.size } }

    /// Case and accents ignored, like the phone's own search.
    static func fold(_ s: String) -> String {
        s.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil)
    }

    func search(_ text: String) -> [PCSong] {
        let q = PCShelf.fold(text.trimmingCharacters(in: .whitespaces))
        guard !q.isEmpty else { return songs }
        var out: [PCSong] = []
        for (i, k) in keys.enumerated() where k.contains(q) { out.append(songs[i]) }
        return out
    }

    func searchAlbums(_ text: String) -> [PCAlbum] {
        let q = PCShelf.fold(text.trimmingCharacters(in: .whitespaces))
        guard !q.isEmpty else { return albums }
        return albums.filter { PCShelf.fold($0.title + " " + $0.artist).contains(q) }
    }

    func searchArtists(_ text: String) -> [PCArtist] {
        let q = PCShelf.fold(text.trimmingCharacters(in: .whitespaces))
        guard !q.isEmpty else { return artists }
        return artists.filter { PCShelf.fold($0.name).contains(q) }
    }

    func searchPlaylists(_ text: String) -> [PCPlaylist] {
        let q = PCShelf.fold(text.trimmingCharacters(in: .whitespaces))
        guard !q.isEmpty else { return playlists }
        return playlists.filter { PCShelf.fold($0.name).contains(q) }
    }

    /// Nil when the bytes are not a library this app can read.
    static func make(_ data: Data) -> PCShelf? {
        guard let file = try? JSONDecoder().decode(PCLibraryFile.self, from: data) else { return nil }
        return make(file)
    }

    static func make(_ file: PCLibraryFile) -> PCShelf {
        var seen = Set<String>()
        var list = file.songs.filter { !$0.id.isEmpty && seen.insert($0.id).inserted }
        list.sort { a, b in
            let c = a.displayTitle.localizedStandardCompare(b.displayTitle)
            return c != .orderedSame ? c == .orderedAscending
                : a.displayArtist.localizedStandardCompare(b.displayArtist) == .orderedAscending
        }
        var byID: [String: PCSong] = [:]
        byID.reserveCapacity(list.count)
        for s in list { byID[s.id] = s }
        let keys = list.map { fold($0.title + " " + $0.artist + " " + $0.album + " " + $0.albumArtist) }

        var groups: [String: [PCSong]] = [:]
        for s in list { groups[s.albumKey, default: []].append(s) }
        var albums: [PCAlbum] = []
        albums.reserveCapacity(groups.count)
        for (key, songs) in groups {
            let ordered = songs.sorted { a, b in
                if a.disc != b.disc { return a.disc < b.disc }
                if a.track != b.track { return a.track < b.track }
                return a.displayTitle.localizedStandardCompare(b.displayTitle) == .orderedAscending
            }
            let first = ordered[0]
            albums.append(PCAlbum(id: key, title: first.displayAlbum, artist: first.albumOwner,
                                  year: ordered.map(\.year).max() ?? 0,
                                  genre: ordered.first(where: { !$0.genre.isEmpty })?.genre ?? "",
                                  songIDs: ordered.map(\.id), cover: ordered.first(where: { !$0.art.isEmpty }),
                                  size: ordered.reduce(0) { $0 + $1.size },
                                  duration: ordered.reduce(0) { $0 + $1.duration }))
        }
        albums.sort { a, b in
            let c = a.title.localizedStandardCompare(b.title)
            return c != .orderedSame ? c == .orderedAscending : a.artist.localizedStandardCompare(b.artist) == .orderedAscending
        }
        var albumByID: [String: PCAlbum] = [:]
        for a in albums { albumByID[a.id] = a }

        var byArtist: [String: [PCAlbum]] = [:]
        var names: [String: String] = [:]
        for a in albums {
            let k = a.artist.lowercased()
            byArtist[k, default: []].append(a)
            if names[k] == nil { names[k] = a.artist }
        }
        let artists: [PCArtist] = byArtist.map { k, owned in
            let sorted = owned.sorted { $0.year != $1.year ? $0.year > $1.year : $0.title.localizedStandardCompare($1.title) == .orderedAscending }
            let face = sorted.first(where: { $0.cover != nil }) ?? sorted.first
            return PCArtist(name: names[k] ?? k, albumIDs: sorted.map(\.id),
                            songCount: sorted.reduce(0) { $0 + $1.songIDs.count },
                            cover: face?.cover, seed: face?.title ?? (names[k] ?? k))
        }.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }

        let playlists = file.playlists
            .filter { !$0.id.isEmpty }
            .map { PCPlaylist(id: $0.id, name: $0.name, songs: $0.songs.filter { byID[$0] != nil }) }
            .sorted { $0.displayName.localizedStandardCompare($1.displayName) == .orderedAscending }

        return PCShelf(stamp: UUID(), name: file.name, sig: file.sig, songs: list, albums: albums, artists: artists,
                       playlists: playlists, byID: byID, albumByID: albumByID, keys: keys)
    }
}

// MARK: - Which PC songs this phone already has

/// A PC song is on the phone when a song here came from it (same `sourceID`), or has the same title, artist and
/// album with lengths within a second and a half (the rule the phone's import uses for duplicates).
enum PCMatcher {
    struct Index {
        private var bySource: [String: String] = [:]
        private var byTags: [String: [(id: String, length: Double)]] = [:]

        init(_ tracks: [Track]) {
            bySource.reserveCapacity(tracks.count)
            for t in tracks {
                if let s = t.sourceID, !s.isEmpty { bySource[s] = t.id }
                byTags[PCMatcher.key(t.title, t.artist, t.album), default: []].append((id: t.id, length: t.duration))
            }
        }

        /// The phone song for this PC song, nil when the phone does not have it.
        func match(_ s: PCSong) -> String? {
            if let id = bySource[s.id] { return id }
            guard !s.title.isEmpty, let list = byTags[PCMatcher.key(s.title, s.artist, s.album)] else { return nil }
            for entry in list where s.ms <= 0 || abs(entry.length - s.duration) < 1.5 { return entry.id }
            return nil
        }
    }

    struct Result {
        var ids: [String: String] = [:]     // PC song id -> phone song id
        var missingCount = 0
        var missingSize: Int64 = 0
    }

    static func key(_ title: String, _ artist: String, _ album: String) -> String {
        (title + "\u{1F}" + artist + "\u{1F}" + album).lowercased()
    }

    static func run(_ songs: [PCSong], _ tracks: [Track]) -> Result {
        let index = Index(tracks)
        var out = Result()
        out.ids.reserveCapacity(min(songs.count, tracks.count))
        for s in songs {
            if let id = index.match(s) {
                out.ids[s.id] = id
            } else {
                out.missingCount += 1
                out.missingSize += s.size
            }
        }
        return out
    }
}

// MARK: - The library cache (Caches)

/// The last library the PC sent and its ETag, so a reopen shows the list at once and the PC answers 304 when
/// nothing changed.
enum PCCache {
    static let caches: URL = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
    static let dir: URL = caches.appendingPathComponent("PC", isDirectory: true)
    /// Downloads in progress; moved into Documents/Music only when complete.
    static let incoming: URL = caches.appendingPathComponent("Incoming", isDirectory: true)
    private static var dataFile: URL { dir.appendingPathComponent("library.json") }
    private static var metaFile: URL { dir.appendingPathComponent("library-meta.json") }

    private struct Meta: Codable {
        var host: String
        var etag: String
    }

    static func load(for base: URL) -> (data: Data, etag: String)? {
        guard let m = try? Data(contentsOf: metaFile),
              let meta = try? JSONDecoder().decode(Meta.self, from: m),
              meta.host == base.absoluteString,
              let data = try? Data(contentsOf: dataFile) else { return nil }
        return (data, meta.etag)
    }

    static func save(_ data: Data, etag: String?, for base: URL) {
        let fm = FileManager.default
        try? fm.createDirectory(at: dir, withIntermediateDirectories: true)
        guard (try? data.write(to: dataFile, options: .atomic)) != nil else { return }
        if let meta = try? JSONEncoder().encode(Meta(host: base.absoluteString, etag: etag ?? "")) {
            try? meta.write(to: metaFile, options: .atomic)
        }
    }

    static func clear() {
        try? FileManager.default.removeItem(at: dir)
    }

    /// Half-downloaded files from a run that ended (the app was closed mid-copy).
    static func clearIncoming() {
        try? FileManager.default.removeItem(at: incoming)
    }
}

// MARK: - The API client

/// A finished download: the bytes in Caches/Incoming and the PC's file name for them (X-Mixtape-File).
struct PCDownloaded {
    let file: URL
    let name: String?
}

/// Holds a running download so it can be cancelled from anywhere and its progress read while it runs.
final class PCDownloadBox: @unchecked Sendable {
    private let lock = NSLock()
    private var task: URLSessionTask?
    private var cancelled = false

    func attach(_ t: URLSessionTask) {
        lock.lock()
        task = t
        let stop = cancelled
        lock.unlock()
        if stop { t.cancel() }
    }

    func cancel() {
        lock.lock()
        cancelled = true
        let t = task
        lock.unlock()
        t?.cancel()
    }

    /// Bytes so far, and the length the PC announced (0 = not known yet).
    var bytes: (received: Int64, expected: Int64) {
        lock.lock()
        let t = task
        lock.unlock()
        guard let t else { return (0, 0) }
        return (t.countOfBytesReceived, max(0, t.countOfBytesExpectedToReceive))
    }
}

/// Every request to the PC: the key as a bearer header (except hello and pair), JSON in, JSON out.
struct PCClient {
    let base: URL
    let key: String?

    /// JSON calls: no URL cache (the library's ETag is handled by hand, so a 304 reaches us as a 304).
    static let api: URLSession = {
        let c = URLSessionConfiguration.default
        c.timeoutIntervalForRequest = 15
        c.waitsForConnectivity = false
        c.urlCache = nil
        c.requestCachePolicy = .reloadIgnoringLocalCacheData
        c.httpMaximumConnectionsPerHost = 4
        return URLSession(configuration: c)
    }()

    /// Songs: long transfers, nothing cached (the files go to disk anyway).
    static let transfers: URLSession = {
        let c = URLSessionConfiguration.default
        c.timeoutIntervalForRequest = 30
        c.timeoutIntervalForResource = 6 * 3600
        c.waitsForConnectivity = false
        c.urlCache = nil
        c.requestCachePolicy = .reloadIgnoringLocalCacheData
        c.httpMaximumConnectionsPerHost = 4
        return URLSession(configuration: c)
    }()

    /// Covers: the PC lets them be cached for a day.
    static let pictures: URLSession = {
        let c = URLSessionConfiguration.default
        c.timeoutIntervalForRequest = 15
        c.waitsForConnectivity = false
        c.urlCache = URLCache(memoryCapacity: 8 << 20, diskCapacity: 64 << 20)
        c.requestCachePolicy = .useProtocolCachePolicy
        c.httpMaximumConnectionsPerHost = 4
        return URLSession(configuration: c)
    }()

    /// Looking for a PC on the subnet: one quick question per address.
    static let probing: URLSession = {
        let c = URLSessionConfiguration.ephemeral
        c.timeoutIntervalForRequest = 0.6
        c.timeoutIntervalForResource = 1.5
        c.waitsForConnectivity = false
        c.urlCache = nil
        c.requestCachePolicy = .reloadIgnoringLocalCacheData
        c.httpMaximumConnectionsPerHost = 1
        return URLSession(configuration: c)
    }()

    func url(_ path: String, _ query: [URLQueryItem] = []) -> URL {
        let u = base.appendingPathComponent(path)
        guard !query.isEmpty, var c = URLComponents(url: u, resolvingAgainstBaseURL: false) else { return u }
        c.queryItems = query
        return c.url ?? u
    }

    /// `signed`: send the key. Not for hello or pair: whatever answers at a saved address (another device that got
    /// the PC's old address) must not be handed the key before it has said it is Mixtape.
    func request(_ url: URL, timeout: TimeInterval = 15, cached: Bool = false, signed: Bool = true) -> URLRequest {
        var r = URLRequest(url: url, cachePolicy: cached ? .useProtocolCachePolicy : .reloadIgnoringLocalCacheData,
                           timeoutInterval: timeout)
        if signed, let key, !key.isEmpty { r.setValue("Bearer " + key, forHTTPHeaderField: "Authorization") }
        return r
    }

    func send(_ r: URLRequest, on session: URLSession = PCClient.api) async throws -> (Data, HTTPURLResponse) {
        let data: Data
        let resp: URLResponse
        do {
            (data, resp) = try await session.data(for: r)
        } catch {
            throw PCClient.network(error)
        }
        guard let http = resp as? HTTPURLResponse else { throw PCError.bad }
        return (data, http)
    }

    /// A failed connection: cancelled stays cancelled, a download the phone could not write is this phone's lack of
    /// room, everything else means the PC is out of reach.
    static func network(_ error: Error) -> Error {
        if error is CancellationError { return error }
        if let u = error as? URLError, u.code == .cancelled { return CancellationError() }
        // the system could not write the download's temporary file (the phone is full): not the PC's fault
        if let u = error as? URLError, u.code == .cannotWriteToFile || u.code == .cannotCreateFile { return PCError.noRoom }
        return PCError.unreachable
    }

    /// An HTTP error in words (the body's "error" string tells some apart).
    static func failure(_ code: Int, _ data: Data) -> PCError {
        let reason = ((try? JSONDecoder().decode(PCErrorBody.self, from: data))?.error ?? "").lowercased()
        switch code {
        case 401: return .refused
        case 403: return reason == "code" ? .badCode : reason == "closed" ? .pairingClosed : .refused
        case 429: return .slowDown
        case 404: return .gone
        case 503: return reason.contains("scan") ? .scanning : reason == "busy" ? .busy : .noLibrary
        default: return reason.isEmpty ? .bad : .server(reason)
        }
    }

    /// GET /api/hello: is it Mixtape, and what is the PC called.
    func hello(timeout: TimeInterval = 6) async throws -> PCHello {
        let (data, http) = try await send(request(url("api/hello"), timeout: timeout, signed: false))
        guard http.statusCode == 200,
              let h = try? JSONDecoder().decode(PCHello.self, from: data),
              h.app.caseInsensitiveCompare("Mixtape") == .orderedSame else { throw PCError.notMixtape }
        return h
    }

    /// POST /api/pair with the 6-digit code: the key, and the PC's name.
    func pair(code: String, device: String) async throws -> (key: String, name: String) {
        var r = request(url("api/pair"), signed: false)
        r.httpMethod = "POST"
        r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        r.httpBody = try? JSONSerialization.data(withJSONObject: ["code": code, "device": device])
        let (data, http) = try await send(r)
        guard http.statusCode == 200 else { throw PCClient.failure(http.statusCode, data) }
        guard let a = try? JSONDecoder().decode(PCPairAnswer.self, from: data), !a.key.isEmpty else { throw PCError.bad }
        return (a.key, a.name)
    }

    /// GET /api/library. `data` is nil when the PC answered 304 (the cached copy is still right).
    func library(etag: String?) async throws -> (data: Data?, etag: String?) {
        var r = request(url("api/library"), timeout: 60)
        if let etag, !etag.isEmpty { r.setValue(etag, forHTTPHeaderField: "If-None-Match") }
        let (data, http) = try await send(r)
        if http.statusCode == 304 { return (nil, etag) }
        guard http.statusCode == 200 else { throw PCClient.failure(http.statusCode, data) }
        return (data, http.value(forHTTPHeaderField: "ETag"))
    }

    /// GET /api/cover/<id>?size=N (JPEG).
    func cover(_ songID: String, size: Int) async throws -> Data {
        let u = url("api/cover/" + songID, [URLQueryItem(name: "size", value: String(size))])
        let (data, http) = try await send(request(u, cached: true), on: PCClient.pictures)
        guard http.statusCode == 200, !data.isEmpty else { throw PCClient.failure(http.statusCode, data) }
        return data
    }

    /// GET /api/song/<id> into a file of its own in `dir` (the system's temporary file is moved there before it
    /// goes away). Cancelling the calling task cancels the transfer.
    func download(_ songID: String, into dir: URL, box: PCDownloadBox) async throws -> PCDownloaded {
        let req = request(url("api/song/" + songID), timeout: 30)
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { (cont: CheckedContinuation<PCDownloaded, Error>) in
                let task = PCClient.transfers.downloadTask(with: req) { tmp, response, error in
                    if let error {
                        cont.resume(throwing: PCClient.network(error))
                        return
                    }
                    guard let http = response as? HTTPURLResponse else {
                        cont.resume(throwing: PCError.bad)
                        return
                    }
                    guard (200..<300).contains(http.statusCode), let tmp else {
                        let body = tmp.flatMap { try? Data(contentsOf: $0) } ?? Data()
                        cont.resume(throwing: PCClient.failure(http.statusCode, body))
                        return
                    }
                    let fm = FileManager.default
                    let dest = dir.appendingPathComponent(UUID().uuidString + ".part")
                    do {
                        try fm.createDirectory(at: dir, withIntermediateDirectories: true)
                        try fm.moveItem(at: tmp, to: dest)
                    } catch {
                        cont.resume(throwing: PCError.noRoom)
                        return
                    }
                    let header = http.value(forHTTPHeaderField: "X-Mixtape-File")
                    cont.resume(returning: PCDownloaded(file: dest, name: header.map { $0.removingPercentEncoding ?? $0 }))
                }
                box.attach(task)
                task.resume()
            }
        } onCancel: {
            box.cancel()
        }
    }

    /// GET /api/hello on one address with the finder's short timeout; nil when nothing (or not Mixtape) answers.
    static func probe(_ base: URL) async -> PCHello? {
        let c = PCClient(base: base, key: nil)
        guard let answer = try? await PCClient.probing.data(for: c.request(c.url("api/hello"), timeout: 0.6)),
              let http = answer.1 as? HTTPURLResponse, http.statusCode == 200,
              let h = try? JSONDecoder().decode(PCHello.self, from: answer.0),
              h.app.caseInsensitiveCompare("Mixtape") == .orderedSame else { return nil }
        return h
    }
}

// MARK: - Finding the PC on the Wi-Fi

/// A Mixtape PC that answered on this phone's subnet.
struct PCFound: Identifiable, Hashable {
    var id: String { address }
    let base: URL
    let address: String       // "192.168.1.111:8780"
    let name: String
}

/// Asks /api/hello on every address of the phone's own /24 (32 at a time, 600 ms each).
enum PCFinder {
    /// The phone's Wi-Fi IPv4 address and netmask (host byte order). en0 is the Wi-Fi; another en* interface
    /// stands in when there is no en0 (the simulator).
    static func localIPv4() -> (host: UInt32, mask: UInt32)? {
        var first: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&first) == 0, let head = first else { return nil }
        defer { freeifaddrs(first) }
        var wifi: (UInt32, UInt32)?
        var other: (UInt32, UInt32)?
        var cursor: UnsafeMutablePointer<ifaddrs>? = head
        while let p = cursor {
            let ifa = p.pointee
            cursor = ifa.ifa_next
            guard let addr = ifa.ifa_addr, addr.pointee.sa_family == sa_family_t(AF_INET),
                  (ifa.ifa_flags & UInt32(IFF_UP)) != 0, (ifa.ifa_flags & UInt32(IFF_LOOPBACK)) == 0 else { continue }
            let name = String(cString: ifa.ifa_name)
            let raw = addr.withMemoryRebound(to: sockaddr_in.self, capacity: 1) { $0.pointee.sin_addr.s_addr }
            var rawMask: UInt32 = UInt32(0xFFFF_FF00).bigEndian
            if let m = ifa.ifa_netmask {
                rawMask = m.withMemoryRebound(to: sockaddr_in.self, capacity: 1) { $0.pointee.sin_addr.s_addr }
            }
            let pair = (UInt32(bigEndian: raw), UInt32(bigEndian: rawMask))
            if name == "en0" {
                wifi = pair
                break
            }
            if other == nil, name.hasPrefix("en") { other = pair }
        }
        guard let found = wifi ?? other else { return nil }
        return (host: found.0, mask: found.1)
    }

    static func dotted(_ ip: UInt32) -> String {
        "\(ip >> 24 & 255).\(ip >> 16 & 255).\(ip >> 8 & 255).\(ip & 255)"
    }

    /// Every Mixtape PC on the subnet, by name. Empty when the phone is not on a Wi-Fi.
    static func scan() async -> [PCFound] {
        guard let me = localIPv4() else { return [] }
        let net = me.host & 0xFFFF_FF00
        let hosts: [UInt32] = (1...254).map { net | UInt32($0) }.filter { $0 != me.host }
        let width = 32
        let found: [PCFound] = await withTaskGroup(of: PCFound?.self, returning: [PCFound].self) { group in
            var next = 0
            while next < min(width, hosts.count) {
                let ip = hosts[next]
                group.addTask { await PCFinder.ask(ip) }
                next += 1
            }
            var out: [PCFound] = []
            while let answer = await group.next() {
                if let answer { out.append(answer) }
                if next < hosts.count {
                    let ip = hosts[next]
                    group.addTask { await PCFinder.ask(ip) }
                    next += 1
                }
            }
            return out
        }
        return found.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    private static func ask(_ ip: UInt32) async -> PCFound? {
        let address = dotted(ip) + ":\(PCLink.port)"
        guard let base = PCLink.address(address), let hello = await PCClient.probe(base) else { return nil }
        return PCFound(base: base, address: address, name: hello.name.isEmpty ? address : hello.name)
    }
}

// MARK: - Files

/// Names for downloaded songs in Documents/Music.
enum PCFiles {
    /// The PC's file name made safe for the phone's file system; "<artist> - <title>.<ext>" when it sent none.
    static func name(header: String?, song: PCSong) -> String {
        let ext = song.ext
        var name = sanitize(header ?? "")
        if name.isEmpty {
            name = sanitize(song.displayArtist + " - " + song.displayTitle + (ext.isEmpty ? "" : "." + ext))
        }
        if name.isEmpty { name = "Song" + (ext.isEmpty ? "" : "." + ext) }
        if (name as NSString).pathExtension.isEmpty, !ext.isEmpty { name += "." + ext }
        return name
    }

    static func sanitize(_ text: String) -> String {
        let bad = CharacterSet(charactersIn: "/\\:*?\"<>|").union(.controlCharacters).union(.newlines)
        var out = ""
        for u in text.unicodeScalars { out.unicodeScalars.append(bad.contains(u) ? "_" : u) }
        out = out.trimmingCharacters(in: .whitespaces)
        while out.hasPrefix(".") { out.removeFirst() }
        if out.count > 120 {
            let ext = (out as NSString).pathExtension
            let stem = String((out as NSString).deletingPathExtension.prefix(110))
            out = ext.isEmpty ? stem : stem + "." + ext
        }
        return out
    }
}

// MARK: - State the screens show

/// Where the phone stands with the PC.
enum PCStatus: Equatable {
    case idle
    case connecting
    case ready
    case unreachable
    case refused
    /// The PC answered but cannot share now (still scanning, no music folders, an odd answer).
    case unavailable(String)

    var title: String {
        switch self {
        case .idle: return "Not Connected"
        case .connecting: return "Connecting\u{2026}"
        case .ready: return "Connected"
        case .unreachable: return "Can't Reach Your PC"
        case .refused: return "Pair Again"
        case .unavailable: return "Your PC Isn't Ready"
        }
    }

    var text: String {
        switch self {
        case .idle: return "Pair with Mixtape on your PC to copy songs from it."
        case .connecting: return "Asking Mixtape on your PC for its music\u{2026}"
        case .ready: return "Connected"
        case .unreachable: return PCError.unreachable.message
        case .refused: return PCError.refused.message
        case .unavailable(let why): return why
        }
    }
}

/// One PC song in the copy queue (songs not in the queue have no state).
enum PCSongState: Equatable {
    case queued
    case copying(Double)        // 0...1
    case adding                 // downloaded, being read into the library
    case failed(String)
}

/// The whole copy: "3 of 12", the song being copied, bytes so far.
struct PCTransferSummary: Equatable {
    var total = 0
    var done = 0
    var failed = 0
    var current = ""
    var bytesTotal: Int64 = 0
    var bytesDone: Int64 = 0

    var finished: Int { done + failed }
    /// The song being copied now, counting from 1.
    var position: Int { min(total, finished + 1) }

    var fraction: Double {
        if bytesTotal > 0 { return min(1, max(0, Double(bytesDone) / Double(bytesTotal))) }
        return total > 0 ? Double(finished) / Double(total) : 0
    }
}

/// The copy's progress, kept apart from PCStore so that the few views that draw progress redraw several times a
/// second, not the long song lists.
@MainActor
final class PCTransfers: ObservableObject {
    @Published fileprivate(set) var states: [String: PCSongState] = [:]
    @Published fileprivate(set) var summary: PCTransferSummary?

    func state(_ id: String) -> PCSongState? { states[id] }

    /// The share of these songs copied so far (queued ones count as 0, ones on the phone as 1), nil when none of them
    /// is in the queue. `onPhone` is PCStore.phoneIDs: a song that lands leaves the queue and is put there at the same
    /// moment, so the share only grows while songs finish.
    func fraction(of ids: [String], onPhone: [String: String]) -> Double? {
        var any = false
        var sum = 0.0
        for id in ids {
            guard let s = states[id] else {
                if onPhone[id] != nil { sum += 1 }
                continue
            }
            switch s {
            case .queued: any = true
            case .copying(let f): any = true; sum += f
            case .adding: any = true; sum += 1
            case .failed: break
            }
        }
        guard any, !ids.isEmpty else { return nil }
        return sum / Double(ids.count)
    }
}

// MARK: - The store

/// The PC link, the PC's library and the copy queue. Both looks' PC screens read it.
@MainActor
final class PCStore: ObservableObject {
    @Published private(set) var link: PCLink?
    @Published private(set) var status: PCStatus = .idle
    @Published private(set) var shelf: PCShelf?
    /// PC song id -> the phone song that is the same song (the PC songs this phone already has).
    @Published private(set) var phoneIDs: [String: String] = [:]
    /// The PC's songs that are not on this phone, and their size.
    @Published private(set) var missingCount = 0
    @Published private(set) var missingSize: Int64 = 0
    /// The connect screen over a link that is still kept (Pair Again after the PC moved or made a new link).
    @Published var showConnect = false
    @Published private(set) var finding = false
    @Published private(set) var found: [PCFound] = []
    /// A search for PCs has finished at least once (so "none found" can be said).
    @Published private(set) var searched = false

    let transfers = PCTransfers()
    /// Says what a copy did (the app's toast). Set by the app model.
    var onMessage: ((String) -> Void)?
    /// The run uses the simulator job's link (-mixPC): nothing is saved.
    let isHarness: Bool

    private let library: LibraryStore
    private var bag = Set<AnyCancellable>()
    private var connectGen = 0
    private var matchTask: Task<Void, Never>?

    // The copy queue: songs wait in `pending`, two copy at once (`active`), finished files wait in `arrived` for
    // the library to read them in small batches.
    private var pending: [PCSong] = []
    private var pendingAt = 0
    private var queued = Set<String>()
    private var active: [String: (token: Int, task: Task<Void, Never>)] = [:]
    private var nextToken = 0
    private var arrived: [(file: URL, song: PCSong)] = []
    private var adopting = false
    /// The songs of the batch being read in now (taken out of `arrived`), so a Stop meanwhile still lets them land.
    private var adoptingIDs = Set<String>()
    /// How often a song's transfer broke off while the PC still answered (each is tried again twice).
    private var retries: [String: Int] = [:]
    /// No new song starts: transfers broke off while the app was away from the screen, and the queue waits for the
    /// app to be in front again.
    private var paused = false
    /// Counts the app's trips to and from the background, so a copy can tell it was suspended while it ran.
    private var awayCount = 0
    /// PC playlist id -> the phone playlist a copy made from it. Only that one is refreshed by a later copy, never a
    /// playlist the listener made that has the same name.
    private var madeLists: [String: String] = [:]
    private static let madeListsKey = "mix.pc.playlists"
    private var playlistsToMake: [PCPlaylist] = []
    private var coverData: [String: Data] = [:]
    private var noCover = Set<String>()
    private var partial: [String: Int64] = [:]
    private var finishedBytes: Int64 = 0
    private var cancelled = false
    private var stopReason: PCError?
    private var idleBefore: Bool?
    private var background: UIBackgroundTaskIdentifier = .invalid

    init(library: LibraryStore) {
        let harness = PCLink.harness
        self.library = library
        self.isHarness = harness != nil
        self.link = harness ?? PCLink.saved()
        if !isHarness {
            madeLists = UserDefaults.standard.dictionary(forKey: PCStore.madeListsKey) as? [String: String] ?? [:]
        }
        DispatchQueue.global(qos: .utility).async { PCCache.clearIncoming() }
        // a song added or deleted on the phone changes which PC songs are "on the phone"
        library.$tracks
            .debounce(for: .milliseconds(400), scheduler: DispatchQueue.main)
            .sink { [weak self] _ in self?.rematch() }
            .store(in: &bag)
        // a transfer that breaks off after the app was in the background was cut by iOS suspending the app, not by
        // the PC going away
        NotificationCenter.default.publisher(for: UIApplication.didEnterBackgroundNotification)
            .merge(with: NotificationCenter.default.publisher(for: UIApplication.willEnterForegroundNotification))
            .sink { [weak self] _ in self?.awayCount += 1 }
            .store(in: &bag)
        NotificationCenter.default.publisher(for: UIApplication.didBecomeActiveNotification)
            .sink { [weak self] _ in self?.becameActive() }
            .store(in: &bag)
        if link != nil {
            Task { await self.connect() }
        }
    }

    // MARK: Reading

    var isCopying: Bool { transfers.summary != nil }

    func onPhone(_ song: PCSong) -> Bool { phoneIDs[song.id] != nil }

    /// Every one of these songs is on the phone.
    func allOnPhone(_ ids: [String]) -> Bool {
        let have = phoneIDs
        return !ids.isEmpty && ids.allSatisfy { have[$0] != nil }
    }

    /// The songs of these that are not on the phone yet.
    func notOnPhone(_ ids: [String]) -> [PCSong] {
        guard let shelf else { return [] }
        let have = phoneIDs
        return shelf.songs(ids).filter { have[$0.id] == nil }
    }

    /// Waits (15 s at most) until the PC's library is here; for the simulator job's screenshots.
    func waitForShelf() async -> PCShelf? {
        for _ in 0..<75 {
            if let s = shelf, status == .ready { return s }
            try? await Task.sleep(nanoseconds: 200_000_000)
        }
        return shelf
    }

    // MARK: Connecting

    /// Asks the PC for its library (the cached copy shows first, then the PC says whether it changed).
    func connect() async {
        guard let current = link else { return }
        connectGen += 1
        let gen = connectGen
        status = .connecting
        let client = PCClient(base: current.base, key: current.key)
        let base = current.base
        let cached = await Task.detached(priority: .userInitiated) { PCCache.load(for: base) }.value
        if shelf == nil, let cached {
            let data = cached.data
            let built = await Task.detached(priority: .userInitiated) { PCShelf.make(data) }.value
            guard gen == connectGen else { return }
            if let built {
                shelf = built
                rematch()
            }
        }
        do {
            // a quick hello first: a PC that is off is known in seconds, not after the library's long timeout.
            // Asked twice: the very first connection of the app waits on iOS's "Local Network" question and
            // fails while it is up; once the listener has answered it, the second try gets through.
            let hello: PCHello
            do {
                hello = try await client.hello()
            } catch PCError.unreachable {
                try? await Task.sleep(nanoseconds: 2_000_000_000)
                guard gen == connectGen else { return }
                hello = try await client.hello()
            }
            guard gen == connectGen else { return }
            if !hello.name.isEmpty, hello.name != link?.name { rename(hello.name) }
            let answer = try await client.library(etag: shelf != nil ? cached?.etag : nil)
            guard gen == connectGen else { return }
            if let data = answer.data {
                let built = await Task.detached(priority: .userInitiated) { PCShelf.make(data) }.value
                guard gen == connectGen else { return }
                guard let built else {
                    status = .unavailable(PCError.bad.message)
                    return
                }
                shelf = built
                let tag = answer.etag
                DispatchQueue.global(qos: .utility).async { PCCache.save(data, etag: tag, for: base) }
                rematch()
            }
            status = .ready
        } catch let e as PCError {
            guard gen == connectGen else { return }
            switch e {
            case .refused: status = .refused
            case .unreachable: status = .unreachable
            default: status = .unavailable(e.message)
            }
        } catch {
            guard gen == connectGen else { return }
            status = .unreachable
        }
    }

    func retry() {
        Task { await connect() }
    }

    /// The text of the QR code (or a pasted link). Nil when it worked; else what went wrong.
    func use(_ text: String) async -> String? {
        guard var next = PCLink(text) else { return PCError.badLink.message }
        do {
            let hello = try await PCClient(base: next.base, key: next.key).hello()
            next.name = hello.name
        } catch let e as PCError {
            return e.message
        } catch {
            return PCError.unreachable.message
        }
        adopt(next)
        await connect()
        return nil
    }

    /// Pairs with the PC at `address` using the 6-digit code it shows. Nil when it worked; else what went wrong.
    func pair(address: String, code: String) async -> String? {
        guard let base = PCLink.address(address) else {
            return "Type the address the PC shows under its QR code, like 192.168.1.20:8780."
        }
        let digits = code.filter { $0.isASCII && $0.isNumber }
        guard digits.count == 6 else { return "The pairing code has 6 digits." }
        let client = PCClient(base: base, key: nil)
        do {
            let hello = try await client.hello()
            let answer = try await client.pair(code: digits, device: UIDevice.current.name)
            adopt(PCLink(base: base, key: answer.key, name: answer.name.isEmpty ? hello.name : answer.name))
            await connect()
            return nil
        } catch let e as PCError {
            return e.message
        } catch {
            return PCError.unreachable.message
        }
    }

    /// Looks for Mixtape PCs on this phone's Wi-Fi.
    func findPCs() async {
        guard !finding else { return }
        finding = true
        found = []
        let list = await PCFinder.scan()
        found = list
        searched = true
        finding = false
    }

    /// Forgets the PC: the link, its library, the cached copy. Songs already copied stay.
    func forget() {
        if isCopying { cancelAll() }
        connectGen += 1
        link = nil
        if !isHarness { PCLink.forget() }
        shelf = nil
        phoneIDs = [:]
        missingCount = 0
        missingSize = 0
        status = .idle
        showConnect = false
        transfers.states = [:]
        DispatchQueue.global(qos: .utility).async { PCCache.clear() }
    }

    private func adopt(_ next: PCLink) {
        if let old = link, old.base != next.base || old.key != next.key {
            if isCopying { cancelAll() }
            shelf = nil
            phoneIDs = [:]
            transfers.states = [:]
            DispatchQueue.global(qos: .utility).async { PCCache.clear() }
        }
        connectGen += 1
        link = next
        if !isHarness { next.save() }
        showConnect = false
        status = .idle
    }

    private func rename(_ name: String) {
        guard var l = link else { return }
        l.name = name
        link = l
        if !isHarness { l.save() }
    }

    /// Which PC songs are on the phone, worked out off the main thread whenever either library changes.
    private func rematch() {
        matchTask?.cancel()
        guard let current = shelf else {
            if !phoneIDs.isEmpty { phoneIDs = [:] }
            missingCount = 0
            missingSize = 0
            return
        }
        let songs = current.songs
        let tracks = library.tracks
        let stamp = current.stamp
        matchTask = Task { [weak self] in
            let result = await Task.detached(priority: .utility) { PCMatcher.run(songs, tracks) }.value
            guard let self, !Task.isCancelled, self.shelf?.stamp == stamp else { return }
            if self.phoneIDs != result.ids { self.phoneIDs = result.ids }
            if self.missingCount != result.missingCount { self.missingCount = result.missingCount }
            if self.missingSize != result.missingSize { self.missingSize = result.missingSize }
        }
    }

    // MARK: Copying

    /// Queues songs for copying (the ones on the phone or already queued are skipped). With `playlist`, a phone
    /// playlist is made from these songs once the copy ends (or the one an earlier copy of it made is refreshed).
    func download(_ songs: [PCSong], playlist: PCPlaylist? = nil) {
        guard link != nil else { return }
        if let playlist, !playlistsToMake.contains(where: { $0.id == playlist.id }) {
            playlistsToMake.append(playlist)
        }
        let have = phoneIDs
        var states = transfers.states
        var added = 0
        var bytes: Int64 = 0
        for s in songs where have[s.id] == nil && !queued.contains(s.id) {
            queued.insert(s.id)
            pending.append(s)
            states[s.id] = .queued
            added += 1
            bytes += s.size
        }
        if added > 0 {
            if cancelled || stopReason != nil {
                // a stopped copy is still reading in its last songs: this starts a new copy (its own count, bytes
                // and closing message) that those last songs join, not more of the stopped one
                cancelled = false
                stopReason = nil
                finishedBytes = 0
                retries.removeAll()
                transfers.summary = PCTransferSummary(total: waitingToLand.count)
            }
            transfers.states = states
            var sum = transfers.summary ?? PCTransferSummary()
            sum.total += added
            sum.bytesTotal += bytes
            transfers.summary = sum
            keepAwake(true)
        }
        pump()
    }

    func download(album: PCAlbum) {
        download(shelf?.songs(album.songIDs) ?? [])
    }

    func download(artist: PCArtist) {
        guard let shelf else { return }
        download(shelf.songs(shelf.songIDs(of: artist)))
    }

    func download(playlist: PCPlaylist) {
        download(shelf?.songs(playlist.songs) ?? [], playlist: playlist)
    }

    /// Every PC song that is not on the phone.
    func downloadAllMissing() {
        guard let shelf else { return }
        let have = phoneIDs
        download(shelf.songs.filter { have[$0.id] == nil })
    }

    /// Stops the copy. Songs already copied stay; the one being copied is dropped.
    func cancelAll() {
        guard isCopying else { return }
        cancelled = true
        dropQueue()
    }

    private func pump() {
        while !paused, active.count < 2, pendingAt < pending.count {
            let song = pending[pendingAt]
            pendingAt += 1
            guard queued.contains(song.id), active[song.id] == nil else { continue }
            nextToken += 1
            let token = nextToken
            let task = Task<Void, Never> { [weak self] in
                guard let self else { return }
                await self.copy(song, token: token)
            }
            active[song.id] = (token: token, task: task)
        }
        if active.isEmpty, pendingAt >= pending.count, arrived.isEmpty, !adopting {
            finishQueue()
        }
    }

    private func copy(_ song: PCSong, token: Int) async {
        defer {
            if active[song.id]?.token == token { active[song.id] = nil }
            pump()
        }
        guard let current = link else { return }
        let client = PCClient(base: current.base, key: current.key)
        let away = awayCount
        setState(song.id, .copying(0))
        if var sum = transfers.summary {
            sum.current = song.displayTitle
            transfers.summary = sum
        }
        let box = PCDownloadBox()
        let meter = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 300_000_000)
                if Task.isCancelled { return }
                self?.measure(song, box.bytes, token: token)
            }
        }
        defer { meter.cancel() }
        do {
            let got = try await client.download(song.id, into: PCCache.incoming, box: box)
            guard active[song.id]?.token == token else {
                try? FileManager.default.removeItem(at: got.file)
                return
            }
            guard let file = place(got, song: song) else {
                fail(song, PCError.noRoom.message)
                return
            }
            finished(song)
            setState(song.id, .adding)
            arrived.append((file: file, song: song))
            flushArrived()
        } catch let e as PCError {
            guard active[song.id]?.token == token else { return }
            if e == .unreachable {
                let inFront = UIApplication.shared.applicationState == .active
                if awayCount != away || !inFront {
                    // the app left the screen while this song copied: once its background time runs out iOS
                    // suspends it and the transfer breaks off, though the PC is fine. The song waits in the queue
                    // again, and the queue waits for the app to be in front again; nothing is reported.
                    requeue(song)
                    if !inFront { paused = true }
                    return
                }
                // a transfer also breaks off on a Wi-Fi blip: only a PC that no longer answers stops the copy
                let alive = (try? await client.hello(timeout: 4)) != nil
                guard active[song.id]?.token == token else { return }
                if !alive {
                    stop(e)
                } else if retries[song.id, default: 0] < 2 {
                    retries[song.id, default: 0] += 1
                    requeue(song)
                } else {
                    fail(song, "The transfer kept breaking off. Try this song again.")
                }
            } else if e == .refused {
                stop(e)
            } else {
                fail(song, e.message)
            }
        } catch {
            // cancelled: the song just leaves the queue
            guard active[song.id]?.token == token else { return }
            setState(song.id, nil)
            queued.remove(song.id)
            partial[song.id] = nil
        }
    }

    private func measure(_ song: PCSong, _ bytes: (received: Int64, expected: Int64), token: Int) {
        guard active[song.id]?.token == token, case .copying = transfers.states[song.id] ?? .queued else { return }
        let total = bytes.expected > 0 ? bytes.expected : song.size
        let f = total > 0 ? min(1, max(0, Double(bytes.received) / Double(total))) : 0
        partial[song.id] = bytes.received
        setState(song.id, .copying(f))
        if var sum = transfers.summary {
            sum.bytesDone = finishedBytes + partial.values.reduce(0, +)
            transfers.summary = sum
        }
    }

    private func finished(_ song: PCSong) {
        let got = partial[song.id] ?? 0
        partial[song.id] = nil
        finishedBytes += max(song.size, got)
        if var sum = transfers.summary {
            sum.bytesDone = finishedBytes + partial.values.reduce(0, +)
            transfers.summary = sum
        }
    }

    /// Moves a finished download into Documents/Music under the PC's file name (made unique). On the main actor
    /// so two songs finishing together never pick the same name.
    private func place(_ got: PCDownloaded, song: PCSong) -> URL? {
        Paths.ensure()
        let dest = FileStager.uniqueDestination(for: PCFiles.name(header: got.name, song: song))
        do {
            try FileManager.default.moveItem(at: got.file, to: dest)
            return dest
        } catch {
            try? FileManager.default.removeItem(at: got.file)
            return nil
        }
    }

    /// Hands finished files to the library a few at a time, so songs show up as they arrive.
    private func flushArrived() {
        guard !adopting, !arrived.isEmpty else { return }
        adopting = true
        let batch = Array(arrived.prefix(6))
        arrived.removeFirst(batch.count)
        adoptingIDs = Set(batch.map { $0.song.id })
        Task { [weak self] in
            guard let self else { return }
            await self.bringIn(batch)
            self.adoptingIDs = []
            self.adopting = false
            if self.arrived.isEmpty {
                self.pump()
            } else {
                self.flushArrived()
            }
        }
    }

    private func bringIn(_ batch: [(file: URL, song: PCSong)]) async {
        let summary = await library.adoptDownloads(batch.map { $0.file }, sourceIDs: batch.map { $0.song.id })
        var needCover: [(trackID: String, song: PCSong)] = []
        var index: PCMatcher.Index?
        for item in batch {
            if let tid = summary.ids[item.file.lastPathComponent] {
                landed(item.song, as: tid)
                if let t = library.track(tid), !t.hasArtwork, !item.song.art.isEmpty {
                    needCover.append((trackID: tid, song: item.song))
                }
                continue
            }
            // not taken in: delete the file. The same song may be here under another name already (the library
            // keeps the one it has): then it counts as copied, and remembers the PC song it is. The library judges
            // that by the tags iOS reads from the file, which can differ from the PC's (another artist field, a
            // VBR length), so the file is read here the same way first; only a file iOS cannot read is unplayable.
            let file = item.file
            let tags = await Task.detached(priority: .utility) { await TagReader.read(file) }.value
            try? FileManager.default.removeItem(at: file)
            var same = tags.flatMap { sameSong(as: $0) }
            if same == nil {
                if index == nil { index = PCMatcher.Index(library.tracks) }
                same = index?.match(item.song)
            }
            if let tid = same {
                if library.track(tid)?.sourceID == nil {
                    let source = item.song.id
                    library.modify(tid) { $0.sourceID = source }
                }
                landed(item.song, as: tid)
            } else if tags == nil {
                fail(item.song, "iOS can't play this file, so it was not kept.")
            } else {
                fail(item.song, "The library did not take this song in.")
            }
        }
        var covered: [String] = []
        for need in needCover {
            let saved = await saveCover(for: need.trackID, from: need.song)
            if saved { covered.append(need.trackID) }
        }
        if !covered.isEmpty { library.coverAdded(covered) }
    }

    /// The phone song the library's import takes to be the same as a file with these tags (its duplicate rule: same
    /// title, artist and album, lengths within a second and a half).
    private func sameSong(as tags: FileTags) -> String? {
        library.tracks.first { t in
            t.title.caseInsensitiveCompare(tags.title) == .orderedSame
                && t.artist.caseInsensitiveCompare(tags.artist) == .orderedSame
                && t.album.caseInsensitiveCompare(tags.album) == .orderedSame
                && abs(t.duration - tags.duration) < 1.5
        }?.id
    }

    /// The PC's cover for a song whose file carried none (one download per album cover).
    private func saveCover(for trackID: String, from song: PCSong) async -> Bool {
        guard let current = link, !noCover.contains(song.art) else { return false }
        var data = coverData[song.art]
        if data == nil {
            data = try? await PCClient(base: current.base, key: current.key).cover(song.id, size: 900)
            if let d = data {
                if coverData.count >= 48 { coverData.removeAll() }
                coverData[song.art] = d
            } else {
                noCover.insert(song.art)
            }
        }
        guard let bytes = data else { return false }
        return await Task.detached(priority: .utility) { ArtworkStore.shared.save(bytes, for: trackID) }.value
    }

    /// A song is on the phone now (as `trackID`). Its row shows the tick at once; the full match catches up.
    private func landed(_ song: PCSong, as trackID: String) {
        setState(song.id, nil)
        queued.remove(song.id)
        if phoneIDs[song.id] == nil {
            phoneIDs[song.id] = trackID
            missingCount = max(0, missingCount - 1)
            missingSize = max(0, missingSize - song.size)
        }
        if var sum = transfers.summary {
            sum.done += 1
            transfers.summary = sum
        }
    }

    private func fail(_ song: PCSong, _ why: String) {
        setState(song.id, .failed(why))
        queued.remove(song.id)
        partial[song.id] = nil
        if var sum = transfers.summary {
            sum.failed += 1
            transfers.summary = sum
        }
    }

    private func setState(_ id: String, _ state: PCSongState?) {
        if transfers.states[id] != state { transfers.states[id] = state }
    }

    /// Puts a song whose transfer broke off back at the end of the queue (it is still in `queued`, so pump starts
    /// it again); its row shows it waiting, and its bytes so far no longer count.
    private func requeue(_ song: PCSong) {
        partial[song.id] = nil
        setState(song.id, .queued)
        pending.append(song)
        if var sum = transfers.summary {
            sum.bytesDone = finishedBytes + partial.values.reduce(0, +)
            transfers.summary = sum
        }
    }

    /// Copied songs still waiting to be read into the library, or being read in now (not counted as done yet).
    private var waitingToLand: Set<String> {
        Set(arrived.map { $0.song.id }).union(adoptingIDs).intersection(queued)
    }

    /// The app is in front again: the next trip to the background gets its own time, and a queue that waited for
    /// the app goes on.
    private func becameActive() {
        guard isCopying else { return }
        keepAwake(true)
        if paused {
            paused = false
            pump()
        }
    }

    /// The PC went away or refused the key: the rest of the queue is dropped (each would only time out).
    private func stop(_ e: PCError) {
        stopReason = e
        dropQueue()
        status = e == .refused ? .refused : .unreachable
    }

    private func dropQueue() {
        for (_, a) in active { a.task.cancel() }
        active.removeAll()
        pending.removeAll()
        pendingAt = 0
        // the songs already copied (waiting to be read in, or in the batch being read in now) still go in
        let keep = waitingToLand
        queued = keep
        partial.removeAll()
        retries.removeAll()
        paused = false
        transfers.states = transfers.states.filter { pair in
            if keep.contains(pair.key) { return true }
            if case .failed = pair.value { return true }
            return false
        }
        // the dropped songs no longer count: the bar shows only what is still being read in
        if var sum = transfers.summary {
            sum.total = sum.finished + keep.count
            sum.bytesTotal = finishedBytes
            sum.bytesDone = finishedBytes
            transfers.summary = sum
        }
        pump()
    }

    /// The queue ran dry: make the playlists, say what happened, let the screen sleep again.
    private func finishQueue() {
        let sum = transfers.summary
        let lists = makePlaylists()
        var parts: [String] = []
        if let s = sum {
            if let e = stopReason {
                parts.append(e == .refused ? "Copying stopped: pair with the PC again" : "Copying stopped: the PC can't be reached")
                if s.done > 0 { parts.append(Fmt.count(s.done, "song") + " copied") }
            } else if cancelled {
                parts.append(s.done > 0 ? "Stopped \u{00B7} " + Fmt.count(s.done, "song") + " copied" : "Copying cancelled")
            } else {
                parts.append("Copied " + Fmt.count(s.done, "song") + " from " + (link?.displayName ?? "your PC"))
                if s.failed > 0 { parts.append("\(s.failed) could not be copied") }
            }
        }
        if let lists { parts.append(lists) }
        pending.removeAll()
        pendingAt = 0
        coverData.removeAll()
        noCover.removeAll()
        partial.removeAll()
        retries.removeAll()
        paused = false
        finishedBytes = 0
        cancelled = false
        stopReason = nil
        if transfers.summary != nil { transfers.summary = nil }
        keepAwake(false)
        if !parts.isEmpty { onMessage?(parts.joined(separator: " \u{00B7} ")) }
    }

    /// The phone playlists for the PC playlists that were copied: made, or refreshed to the PC's songs in its
    /// order (the songs that are on the phone). Only a playlist an earlier copy made is refreshed; a playlist the
    /// listener made is never touched, even when it has the same name (the copy is then named "<name> (PC)").
    private func makePlaylists() -> String? {
        guard !playlistsToMake.isEmpty else { return nil }
        let lists = playlistsToMake
        playlistsToMake = []
        guard let shelf else { return nil }
        let index = PCMatcher.Index(library.tracks)
        var names: [String] = []
        for pl in lists {
            let ids = shelf.songs(pl.songs).compactMap { index.match($0) }
            guard !ids.isEmpty else { continue }
            // the name as the library keeps it (it trims), so it can be compared with the name it was given
            let trimmed = pl.displayName.trimmingCharacters(in: .whitespacesAndNewlines)
            let name = trimmed.isEmpty ? "Playlist" : trimmed
            // the PC numbers its playlists by position ("pc:0"), so the one made from this id is only refreshed
            // while it still has the name it was given: renamed on the phone it is the listener's, and a PC
            // playlist deleted on the PC may have handed its id to another
            if let madeID = madeLists[pl.id], let made = library.playlist(madeID),
               made.name == name || made.name == name + " (PC)" {
                if made.trackIDs != ids {
                    if !made.trackIDs.isEmpty {
                        library.removeFromPlaylist(made.id, at: IndexSet(integersIn: 0..<made.trackIDs.count))
                    }
                    library.addToPlaylist(made.id, trackIDs: ids)
                }
                names.append(made.name)
            } else {
                let taken = library.playlists.contains { $0.name.caseInsensitiveCompare(name) == .orderedSame }
                let made = library.createPlaylist(taken ? name + " (PC)" : name, trackIDs: ids)
                madeLists[pl.id] = made.id
                names.append(made.name)
            }
        }
        // playlists deleted on the phone are forgotten, so the list stays small
        madeLists = madeLists.filter { library.playlist($0.value) != nil }
        if !isHarness { UserDefaults.standard.set(madeLists, forKey: PCStore.madeListsKey) }
        if names.isEmpty { return nil }
        return names.count == 1 ? "Playlist \u{201C}\(names[0])\u{201D} is on your iPhone"
            : "\(names.count) playlists are on your iPhone"
    }

    /// The screen stays on while songs copy (and the app gets a little time if it goes to the background).
    private func keepAwake(_ on: Bool) {
        let app = UIApplication.shared
        if on {
            if idleBefore == nil {
                idleBefore = app.isIdleTimerDisabled
                app.isIdleTimerDisabled = true
            }
            if background == .invalid {
                background = app.beginBackgroundTask(withName: "Copying songs from the PC") { [weak self] in
                    // iOS calls this on the main thread and suspends the app (or ends it, if the time is still
                    // held) once it returns, so the time is handed back here and now, not in a task for later
                    MainActor.assumeIsolated {
                        guard let self else { return }
                        self.endBackgroundTime()
                    }
                }
            }
        } else {
            if let before = idleBefore {
                app.isIdleTimerDisabled = before
                idleBefore = nil
            }
            endBackgroundTime()
        }
    }

    private func endBackgroundTime() {
        guard background != .invalid else { return }
        UIApplication.shared.endBackgroundTask(background)
        background = .invalid
    }
}

// MARK: - Covers from the PC

/// The PC's covers for the browse screens: one download per cover key and size, kept in memory; a cover the PC
/// does not have is not asked for again.
@MainActor
final class PCCovers {
    static let shared = PCCovers()
    private let cache = NSCache<NSString, UIImage>()
    private var inflight: [String: Task<(UIImage?, Bool), Never>] = [:]
    private var missing = Set<String>()

    init() {
        cache.countLimit = 300
        cache.totalCostLimit = 48 * 1_048_576
    }

    func trim() { cache.removeAllObjects() }

    /// Sizes are bucketed so rows and headers share downloads.
    static func bucket(_ pixels: Int) -> Int { pixels <= 128 ? 128 : (pixels <= 300 ? 300 : 600) }

    private func key(_ song: PCSong, _ link: PCLink, _ size: Int) -> String {
        link.base.absoluteString + "|" + song.art + "@" + String(size)
    }

    func cached(_ song: PCSong, link: PCLink, pixels: Int) -> UIImage? {
        guard !song.art.isEmpty else { return nil }
        return cache.object(forKey: key(song, link, PCCovers.bucket(pixels)) as NSString)
    }

    func image(_ song: PCSong, link: PCLink, pixels: Int) async -> UIImage? {
        guard !song.art.isEmpty else { return nil }
        let size = PCCovers.bucket(pixels)
        let k = key(song, link, size)
        if let hit = cache.object(forKey: k as NSString) { return hit }
        if missing.contains(k) { return nil }
        let task: Task<(UIImage?, Bool), Never>
        if let running = inflight[k] {
            task = running
        } else {
            let client = PCClient(base: link.base, key: link.key)
            let id = song.id
            task = Task.detached(priority: .utility) { () -> (UIImage?, Bool) in
                do {
                    let data = try await client.cover(id, size: size)
                    return (PCCovers.decode(data, pixels: size), false)
                } catch let e as PCError {
                    return (nil, e == .gone)
                } catch {
                    return (nil, false)
                }
            }
            inflight[k] = task
        }
        let (img, gone) = await task.value
        inflight[k] = nil
        if let img {
            cache.setObject(img, forKey: k as NSString, cost: img.decodedBytes)
        } else if gone {
            missing.insert(k)
        }
        return img
    }

    nonisolated static func decode(_ data: Data, pixels: Int) -> UIImage? {
        guard let src = CGImageSourceCreateWithData(data as CFData, nil),
              let cg = CGImageSourceCreateThumbnailAtIndex(src, 0, [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceShouldCacheImmediately: true,
                kCGImageSourceThumbnailMaxPixelSize: max(16, pixels),
              ] as CFDictionary) else { return nil }
        return UIImage(cgImage: cg)
    }
}
