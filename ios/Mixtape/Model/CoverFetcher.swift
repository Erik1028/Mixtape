import Foundation
import ImageIO
import Combine

/// Looks covers up online for albums that have none (Settings ▸ "Find covers online"): Apple's music search
/// first, then MusicBrainz with the Cover Art Archive. One album at a time, politely spaced (Apple's search is
/// asked at most every 3 seconds, MusicBrainz and the archive at most once a second, as they ask), in the
/// background. A cover is only taken when both the album title and the artist clearly match; a wrong cover is
/// worse than the generated one. Every album asked about is stamped (`coverLookup`, found or not), so it is not
/// asked again for 30 days; `findNow` asks again straight away.
@MainActor
final class CoverFetcher: ObservableObject {
    static let shared = CoverFetcher()

    @Published private(set) var isRunning = false
    /// Albums looked up in this pass.
    @Published private(set) var done = 0
    /// This pass's albums: looked up plus still waiting.
    @Published private(set) var total = 0
    /// Covers found in this pass.
    @Published private(set) var found = 0
    /// One line for the Settings row: "Looking for covers: 3 of 20", "Found 12 covers", ...
    @Published private(set) var status = ""

    /// MusicBrainz asks every client to name itself and say where to find out about it.
    static let userAgent = "Mixtape-iOS/1.0 (+https://github.com/Erik1028/Mixtape)"
    private static let askAgainAfter: TimeInterval = 30 * 24 * 3600

    private let session: URLSession
    private var task: Task<Void, Never>?
    private var generation = 0
    private weak var library: LibraryStore?
    private var lastApple = Date.distantPast
    private var lastBrainz = Date.distantPast
    private var lastArchive = Date.distantPast

    private init() {
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 20
        config.timeoutIntervalForResource = 60
        config.waitsForConnectivity = false
        config.urlCache = nil
        session = URLSession(configuration: config)
    }

    /// Looks up the albums without a cover that were not asked about in the last 30 days, when the setting is on.
    /// Safe to call again and again (launch, after an import, the app coming back): a running pass carries on.
    func run(_ library: LibraryStore) {
        self.library = library
        guard Prefs.shared.coversOnline, task == nil else { return }
        start(library, force: false)
    }

    /// The listener asked (a "Find covers now" button): every album without a cover, however recently it was
    /// asked about, also with the setting off and in Low Data Mode. `library` may be left out after a `run`.
    func findNow(_ library: LibraryStore? = nil) {
        guard let lib = library ?? self.library else { return }
        self.library = lib
        halt()
        start(lib, force: true)
    }

    /// Stops at once (the app going to the background). The album it was on is asked about again next time.
    func pause() {
        let wasRunning = isRunning
        halt()
        if wasRunning { status = found > 0 ? "Found " + Fmt.count(found, "cover") : "" }
    }

    private func halt() {
        generation += 1
        task?.cancel()
        task = nil
        isRunning = false
    }

    private func start(_ library: LibraryStore, force: Bool) {
        generation += 1
        let gen = generation
        task = Task { await self.work(library, force: force, gen: gen) }
    }

    // MARK: - The pass

    private enum Outcome {
        case found(Data)
        case notFound
        case failed            // the network or a service let us down: not stamped, asked again next time
    }

    private func work(_ library: LibraryStore, force: Bool, gen: Int) async {
        isRunning = true
        done = 0
        total = 0
        found = 0
        var tried: Set<String> = []
        var failures = 0
        var unreachable = false
        defer {
            if gen == generation {
                isRunning = false
                task = nil
            }
        }

        while gen == generation, !Task.isCancelled, force || Prefs.shared.coversOnline {
            let todo = candidates(library, force: force).filter { !tried.contains($0.album.id) }
            total = done + todo.count
            guard let next = todo.first else { break }
            tried.insert(next.album.id)
            status = "Looking for covers: \(done + 1) of \(total)"

            let outcome = await lookup(artist: next.artist, album: next.title, anyNetwork: force)
            guard gen == generation, !Task.isCancelled else { break }
            // the album's songs now (one may have gone, or come, while we waited)
            let ids = library.album(next.album.id)?.trackIDs ?? next.album.trackIDs.filter { library.track($0) != nil }
            switch outcome {
            case .found(let data):
                failures = 0
                // a cover may have arrived meanwhile (from the PC): never paint over one
                let bare = ids.filter { library.track($0)?.hasArtwork == false }
                var saved: [String] = []
                if !bare.isEmpty { saved = await save(data, for: bare) }
                stamp(ids, in: library)
                if !saved.isEmpty {
                    library.coverAdded(saved)
                    found += 1
                }
            case .notFound:
                failures = 0
                stamp(ids, in: library)
            case .failed:
                failures += 1
            }
            done += 1
            // twice in a row: offline, or the services are down; try again another time
            if failures >= 2 {
                unreachable = true
                break
            }
        }

        guard gen == generation else { return }
        let foundText = "Found " + Fmt.count(found, "cover")
        if unreachable {
            status = found > 0 ? foundText + " · then could not reach the cover services"
                : "Could not reach the cover services"
        } else if done > 0 {
            status = found > 0 ? foundText : "No covers found"
        } else if !library.albums.contains(where: { $0.artworkTrackID == nil }) {
            status = "Every album has a cover"
        } else if force {
            status = "No album without a cover has an artist and album name to search by"
        }
    }

    private struct Candidate {
        let album: Album
        let artist: String
        let title: String
    }

    /// Albums with no cover on any song whose tags name both the album and its artist (nothing to search by
    /// otherwise), not asked about in the last 30 days unless `force`.
    private func candidates(_ library: LibraryStore, force: Bool) -> [Candidate] {
        let cutoff = Date().addingTimeInterval(-Self.askAgainAfter)
        var out: [Candidate] = []
        for album in library.albums where album.artworkTrackID == nil {
            let songs = library.tracks(album.trackIDs)
            guard let first = songs.first else { continue }
            let title = first.album.trimmingCharacters(in: .whitespacesAndNewlines)
            let artist = (first.albumArtist.isEmpty ? first.artist : first.albumArtist)
                .trimmingCharacters(in: .whitespacesAndNewlines)
            guard !title.isEmpty, !artist.isEmpty else { continue }
            if !force, !songs.contains(where: { ($0.coverLookup ?? .distantPast) < cutoff }) { continue }
            out.append(Candidate(album: album, artist: artist, title: title))
        }
        return out
    }

    private func stamp(_ ids: [String], in library: LibraryStore) {
        let now = Date()
        for id in ids { library.modify(id) { $0.coverLookup = now } }
    }

    /// Stores the cover for every song of the album: decoded and scaled once, then copied. The ids it went in for.
    private func save(_ data: Data, for ids: [String]) async -> [String] {
        await Task.detached(priority: .utility) { () -> [String] in
            guard let first = ids.first, ArtworkStore.shared.save(data, for: first) else { return [] }
            var saved = [first]
            let fm = FileManager.default
            let source = ArtworkStore.shared.url(first)
            for id in ids.dropFirst() {
                let dest = ArtworkStore.shared.url(id)
                try? fm.removeItem(at: dest)
                do {
                    try fm.copyItem(at: source, to: dest)
                    saved.append(id)
                } catch {
                    if ArtworkStore.shared.save(data, for: id) { saved.append(id) }
                }
            }
            return saved
        }.value
    }

    // MARK: - The services

    private func lookup(artist: String, album: String, anyNetwork: Bool) async -> Outcome {
        let apple = await fromApple(artist: artist, album: album, anyNetwork: anyNetwork)
        if case .found = apple { return apple }
        if Task.isCancelled { return .failed }
        let brainz = await fromMusicBrainz(artist: artist, album: album, anyNetwork: anyNetwork)
        if case .found = brainz { return brainz }
        if case .failed = apple { return .failed }
        return brainz
    }

    /// Apple's search: albums by the artist and title; the artwork link asks for 1000 x 1000 instead of 100.
    private func fromApple(artist: String, album: String, anyNetwork: Bool) async -> Outcome {
        let term = artist + " " + CoverMatch.searchTitle(album)
        guard let url = CoverMatch.url("https://itunes.apple.com/search",
                                       [("term", term), ("media", "music"), ("entity", "album"), ("limit", "10")])
        else { return .notFound }
        await waitTurn(since: lastApple, gap: 3)
        lastApple = Date()
        let reply = await get(url, anyNetwork: anyNetwork)
        switch reply {
        case .failed:
            return .failed
        case .missing:
            return .notFound
        case .ok(let data):
            guard let search = try? JSONDecoder().decode(AppleSearch.self, from: data) else { return .notFound }
            var failed = false
            for result in search.results ?? [] {
                guard CoverMatch.same(album: result.collectionName ?? "", album),
                      CoverMatch.same(artist: result.artistName ?? "", artist),
                      let small = result.artworkUrl100,
                      let big = URL(string: CoverMatch.bigArtwork(small)) else { continue }
                if Task.isCancelled { return .failed }
                let image = await get(big, anyNetwork: anyNetwork)
                switch image {
                case .ok(let bytes) where CoverMatch.isImage(bytes):
                    return .found(bytes)
                case .failed:
                    failed = true
                default:
                    break
                }
            }
            return failed ? .failed : .notFound
        }
    }

    /// MusicBrainz's release search, then each clearly matching release's front cover at the Cover Art Archive.
    private func fromMusicBrainz(artist: String, album: String, anyNetwork: Bool) async -> Outcome {
        let query = "release:\"\(CoverMatch.lucene(CoverMatch.searchTitle(album)))\" AND artist:\"\(CoverMatch.lucene(artist))\""
        guard let url = CoverMatch.url("https://musicbrainz.org/ws/2/release/",
                                       [("query", query), ("fmt", "json"), ("limit", "5")])
        else { return .notFound }
        await waitTurn(since: lastBrainz, gap: 1.1)
        lastBrainz = Date()
        let reply = await get(url, anyNetwork: anyNetwork)
        switch reply {
        case .failed:
            return .failed
        case .missing:
            return .notFound
        case .ok(let data):
            guard let search = try? JSONDecoder().decode(BrainzSearch.self, from: data) else { return .notFound }
            let matches = (search.releases ?? []).filter { r in
                (r.score ?? 0) >= 80 && CoverMatch.isMBID(r.id)
                    && CoverMatch.same(album: r.title ?? "", album) && CoverMatch.same(artist: r.credit, artist)
            }
            var failed = false
            for release in matches.prefix(3) {
                if Task.isCancelled { return .failed }
                guard let front = URL(string: "https://coverartarchive.org/release/\(release.id)/front-500") else { continue }
                await waitTurn(since: lastArchive, gap: 1.1)
                lastArchive = Date()
                let image = await get(front, anyNetwork: anyNetwork)
                switch image {
                case .ok(let bytes) where CoverMatch.isImage(bytes):
                    return .found(bytes)
                case .failed:
                    failed = true
                default:
                    break                                  // this release has no front cover: the next one
                }
            }
            return failed ? .failed : .notFound
        }
    }

    private enum Reply {
        case ok(Data)
        case missing           // the service answered: there is nothing
        case failed            // no answer, or an error that may pass
    }

    /// One GET. `anyNetwork` false: not over a connection in Low Data Mode (the background passes).
    private func get(_ url: URL, anyNetwork: Bool) async -> Reply {
        var request = URLRequest(url: url)
        request.setValue(Self.userAgent, forHTTPHeaderField: "User-Agent")
        request.allowsConstrainedNetworkAccess = anyNetwork
        do {
            let (data, response) = try await session.data(for: request)
            let code = (response as? HTTPURLResponse)?.statusCode ?? 0
            switch code {
            case 200..<300: return data.isEmpty ? .missing : .ok(data)
            case 400, 404, 410: return .missing
            default: return .failed
            }
        } catch {
            return .failed
        }
    }

    private func waitTurn(since last: Date, gap: TimeInterval) async {
        let wait = gap - Date().timeIntervalSince(last)
        if wait > 0 { try? await Task.sleep(nanoseconds: UInt64(wait * 1_000_000_000)) }
    }
}

/// Telling whether a search result is the album we have: names compared without case, accents, punctuation, a
/// leading "The" and edition suffixes ("(Deluxe Edition)", "[2011 Remaster]", " - Single").
enum CoverMatch {
    static func same(album a: String, _ b: String) -> Bool {
        let x = normal(searchTitle(a)), y = normal(searchTitle(b))
        return !x.isEmpty && x == y
    }

    /// The same artist, or one is the other with more after it ("Artist" / "Artist & The Band").
    static func same(artist a: String, _ b: String) -> Bool {
        let x = normal(a), y = normal(b)
        guard !x.isEmpty, !y.isEmpty else { return false }
        if x == y { return true }
        let (short, long) = x.count <= y.count ? (x, y) : (y, x)
        return short.count >= 4 && long.hasPrefix(short + " ")
    }

    /// Lower case, no accents, no apostrophes, "&" as "and", every other run of punctuation one space, no
    /// leading "the".
    static func normal(_ s: String) -> String {
        let folded = s.folding(options: [.caseInsensitive, .diacriticInsensitive, .widthInsensitive], locale: nil)
            .lowercased()
            .replacingOccurrences(of: "&", with: " and ")
        var out = ""
        var gap = false
        for ch in folded {
            if ch == "'" || ch == "\u{2019}" || ch == "`" { continue }   // "don't" and "dont" are one word
            if ch.isLetter || ch.isNumber {
                if gap, !out.isEmpty { out.append(" ") }
                gap = false
                out.append(ch)
            } else {
                gap = true
            }
        }
        if out.hasPrefix("the ") { out.removeFirst(4) }
        return out
    }

    /// The album title without edition suffixes, in its own spelling (what is searched for).
    static func searchTitle(_ album: String) -> String {
        var s = album.trimmingCharacters(in: .whitespaces)
        var changed = true
        while changed {
            changed = false
            // "(Deluxe Edition)", "[2011 Remaster]"
            if let last = s.last, last == ")" || last == "]" {
                let open: Character = last == ")" ? "(" : "["
                if let i = s.lastIndex(of: open) {
                    let inside = String(s[s.index(after: i)..<s.index(before: s.endIndex)])
                    if isEdition(inside) {
                        s = String(s[..<i]).trimmingCharacters(in: .whitespaces)
                        changed = true
                        continue
                    }
                }
            }
            // "Album - Single", "Album - Remastered 2011"
            if let r = s.range(of: " - ", options: .backwards), isEdition(String(s[r.upperBound...])) {
                s = String(s[..<r.lowerBound]).trimmingCharacters(in: .whitespaces)
                changed = true
            }
        }
        return s.isEmpty ? album : s
    }

    // Not "version": "(Deluxe Version)" goes by "deluxe" anyway, and a re-recording sold as "(... Version)" is
    // another album with another cover.
    private static let editionWords: Set<String> = ["ep", "lp", "single", "mono", "stereo", "explicit", "clean"]
    private static let editionStems = ["deluxe", "remaster", "edition", "expanded", "anniversary", "bonus", "special",
                                       "collector", "reissue"]

    private static func isEdition(_ text: String) -> Bool {
        let words = text.lowercased().split(whereSeparator: { !$0.isLetter })
        return words.contains { word in
            editionWords.contains(String(word)) || editionStems.contains { word.hasPrefix($0) }
        }
    }

    /// Apple's artwork links name their size: ask for 1000 x 1000 instead of 100 x 100.
    static func bigArtwork(_ link: String) -> String {
        if link.contains("100x100bb") { return link.replacingOccurrences(of: "100x100bb", with: "1000x1000bb") }
        return link.replacingOccurrences(of: "100x100", with: "1000x1000")
    }

    /// A phrase inside a Lucene query: its quotes and backslashes escaped.
    static func lucene(_ s: String) -> String {
        s.replacingOccurrences(of: "\\", with: "\\\\").replacingOccurrences(of: "\"", with: "\\\"")
    }

    /// A MusicBrainz id (a UUID): only hex digits and dashes go into the archive's link.
    static func isMBID(_ s: String) -> Bool {
        !s.isEmpty && s.count <= 40 && s.allSatisfy { $0.isHexDigit || $0 == "-" }
    }

    private static let unreserved = CharacterSet(charactersIn:
        "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~")

    /// `base?k=v&...`, every value percent-encoded (spaces, "&", "+", quotes and accents included).
    static func url(_ base: String, _ query: [(String, String)]) -> URL? {
        let parts = query.map { pair in
            pair.0 + "=" + (pair.1.addingPercentEncoding(withAllowedCharacters: unreserved) ?? "")
        }
        return URL(string: base + "?" + parts.joined(separator: "&"))
    }

    /// Bytes ImageIO can read as a picture (a service may answer an error page with 200).
    static func isImage(_ data: Data) -> Bool {
        guard data.count > 256, let src = CGImageSourceCreateWithData(data as CFData, nil) else { return false }
        return CGImageSourceGetCount(src) > 0 && CGImageSourceGetType(src) != nil
    }
}

// MARK: - What the services answer (only the fields used)

private struct AppleSearch: Decodable {
    let results: [AppleAlbum]?
}

private struct AppleAlbum: Decodable {
    let collectionName: String?
    let artistName: String?
    let artworkUrl100: String?
}

private struct BrainzSearch: Decodable {
    let releases: [BrainzRelease]?
}

private struct BrainzRelease: Decodable {
    let id: String
    let score: Int?
    let title: String?
    let credits: [BrainzCredit]?

    enum CodingKeys: String, CodingKey {
        case id, score, title
        case credits = "artist-credit"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        title = try? c.decodeIfPresent(String.self, forKey: .title)
        credits = try? c.decodeIfPresent([BrainzCredit].self, forKey: .credits)
        // a number in today's answers, a string in older ones
        if let n = try? c.decodeIfPresent(Int.self, forKey: .score) {
            score = n
        } else if let s = try? c.decodeIfPresent(String.self, forKey: .score) {
            score = Int(s)
        } else {
            score = nil
        }
    }

    /// The credited artists as one name ("Artist feat. Other").
    var credit: String {
        (credits ?? []).map { ($0.name ?? $0.artist?.name ?? "") + ($0.joinphrase ?? "") }.joined()
    }
}

private struct BrainzCredit: Decodable {
    let name: String?
    let joinphrase: String?
    let artist: BrainzArtist?
}

private struct BrainzArtist: Decodable {
    let name: String?
}
