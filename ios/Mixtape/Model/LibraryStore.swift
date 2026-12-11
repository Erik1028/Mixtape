import Foundation
import Combine

/// How an import is going (shown as a banner while it runs).
struct ImportProgress: Equatable {
    var done = 0
    var total = 0
    var current = ""
}

/// What an import did, in words for the toast.
struct ImportSummary {
    var added = 0
    var duplicates = 0
    var unsupported = 0
    var failed = 0
    /// The songs that went in: file name in Documents/Music -> the new song's id.
    var ids: [String: String] = [:]
    /// Songs a rescan took out because their file was gone (the player has to let go of them too).
    var removedIDs: [String] = []

    var message: String {
        var parts: [String] = []
        if added > 0 { parts.append("Added " + Fmt.count(added, "song")) }
        if duplicates > 0 { parts.append(Fmt.count(duplicates, "song") + " already in the library") }
        if unsupported > 0 { parts.append(Fmt.count(unsupported, "file") + " not audio") }
        if failed > 0 { parts.append(Fmt.count(failed, "file") + " could not be read") }
        return parts.isEmpty ? "Nothing to add" : parts.joined(separator: " · ")
    }
}

/// The songs and playlists on this phone. Main-actor state; file work and tag reading run off it.
@MainActor
final class LibraryStore: ObservableObject {
    @Published private(set) var tracks: [Track] = []          // by title
    @Published private(set) var playlists: [Playlist] = []
    @Published private(set) var albums: [Album] = []          // by title
    @Published private(set) var artists: [Artist] = []        // by name
    @Published private(set) var importProgress: ImportProgress?
    /// Every counted listen, oldest first (the Stats page). Kept to the last 50 000.
    @Published private(set) var plays: [PlayEvent] = []

    private var index: [String: Int] = [:]
    private var saveWork: DispatchWorkItem?
    /// The library file's writes, one at a time.
    private let saveQueue = DispatchQueue(label: "Mixtape.librarySave", qos: .utility)
    private var busy = false
    /// Files in Music that are not songs we can play (or repeat one we have): not tried again this session.
    private var skipped: Set<String> = []

    init() {
        Paths.ensure()
        load()
    }

    // MARK: - Reading

    func track(_ id: String) -> Track? {
        guard let i = index[id] else { return nil }
        return tracks[i]
    }

    /// The songs for these ids, in the same order; ids no longer in the library are left out.
    func tracks(_ ids: [String]) -> [Track] { ids.compactMap { track($0) } }

    func album(_ id: String) -> Album? { albums.first { $0.id == id } }
    func artist(named name: String) -> Artist? { artists.first { $0.id == name.lowercased() } }
    func playlist(_ id: String) -> Playlist? { playlists.first { $0.id == id } }

    func fileURL(_ t: Track) -> URL { Paths.music.appendingPathComponent(t.file) }

    var totalDuration: Double { tracks.reduce(0) { $0 + $1.duration } }
    var totalSize: Int64 { tracks.reduce(0) { $0 + $1.size } }

    var recentlyAdded: [Track] { Array(tracks.sorted { $0.addedAt > $1.addedAt }.prefix(100)) }
    var mostPlayed: [Track] {
        Array(tracks.filter { $0.playCount > 0 }
            .sorted { $0.playCount != $1.playCount ? $0.playCount > $1.playCount : ($0.lastPlayed ?? .distantPast) > ($1.lastPlayed ?? .distantPast) }
            .prefix(100))
    }
    var recentlyPlayed: [Track] {
        Array(tracks.filter { $0.lastPlayed != nil }.sorted { ($0.lastPlayed ?? .distantPast) > ($1.lastPlayed ?? .distantPast) }.prefix(100))
    }

    /// Songs whose title, artist or album holds `text` (case and accents ignored).
    func search(_ text: String) -> [Track] {
        let q = text.trimmingCharacters(in: .whitespaces)
        guard !q.isEmpty else { return tracks }
        let opts: String.CompareOptions = [.caseInsensitive, .diacriticInsensitive]
        return tracks.filter {
            $0.title.range(of: q, options: opts) != nil || $0.artist.range(of: q, options: opts) != nil
                || $0.album.range(of: q, options: opts) != nil || $0.albumArtist.range(of: q, options: opts) != nil
        }
    }

    // MARK: - Import

    /// Copies the picked files and folders into Documents/Music and adds them. Safe to call while another
    /// import runs: it waits its turn.
    @discardableResult
    func importItems(_ urls: [URL]) async -> ImportSummary {
        await run(urls, move: false)
    }

    /// Adds files a download already put in Documents/Music (Wi-Fi transfer from the PC): read in place, and each
    /// song remembers the PC song it came from (`sourceIDs[i]` for `files[i]`). The summary's `ids` says which went
    /// in; a file left out (unplayable, or a song the library already has) is the caller's to delete.
    @discardableResult
    func adoptDownloads(_ files: [URL], sourceIDs: [String]) async -> ImportSummary {
        var summary = await run(files, move: false)
        var changed = false
        for (n, url) in files.enumerated() where n < sourceIDs.count {
            let name = url.lastPathComponent
            // a rescan (the app coming to the front) may have taken the file in first: it is ours all the same
            if summary.ids[name] == nil, let had = tracks.first(where: { $0.file == name }) { summary.ids[name] = had.id }
            if let id = summary.ids[name], let i = index[id] {
                tracks[i].sourceID = sourceIDs[n]
                changed = true
            }
        }
        if changed { scheduleSave() }
        return summary
    }

    /// Picks up audio files that reached Documents some other way (the Files app, "Open in", a copy over USB)
    /// and forgets songs whose file was deleted there (their ids are in the summary's `removedIDs`).
    @discardableResult
    func rescanDocuments() async -> ImportSummary {
        let fm = FileManager.default
        // songs whose file is gone
        let missing = tracks.filter { !fm.fileExists(atPath: fileURL($0).path) }.map(\.id)
        if !missing.isEmpty { remove(missing, deleteFiles: false) }

        // files in Music the library does not know, and audio dropped into Documents or the Inbox
        let known = Set(tracks.map { $0.file.lowercased() })
        var inMusic: [URL] = []
        var loose: [URL] = []
        if let list = try? fm.contentsOfDirectory(at: Paths.music, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles]) {
            inMusic = list.filter {
                let name = $0.lastPathComponent.lowercased()
                return AudioFiles.isAudio($0) && !known.contains(name) && !skipped.contains(name)
            }
        }
        for dir in [Paths.documents, Paths.inbox] {
            if let list = try? fm.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles]) {
                loose += list.filter { AudioFiles.isAudio($0) && !skipped.contains("loose:" + $0.lastPathComponent.lowercased()) }
            }
        }
        var summary = ImportSummary()
        summary.removedIDs = missing
        if !inMusic.isEmpty {
            let s = await run(inMusic, move: false)
            summary.added += s.added; summary.failed += s.failed
        }
        if !loose.isEmpty {
            let s = await run(loose, move: true)
            summary.added += s.added; summary.duplicates += s.duplicates; summary.failed += s.failed
        }
        return summary
    }

    private func run(_ urls: [URL], move: Bool) async -> ImportSummary {
        while busy { try? await Task.sleep(nanoseconds: 150_000_000) }
        busy = true
        defer { busy = false; importProgress = nil }

        importProgress = ImportProgress(done: 0, total: 0, current: "")
        let known = Set(tracks.map { AudioFiles.key(name: $0.file, size: $0.size) })
        let report: @Sendable (String) -> Void = { [weak self] name in
            Task { @MainActor in
                guard let self, var p = self.importProgress else { return }
                p.current = name
                self.importProgress = p
            }
        }
        let outcome: FileStager.Outcome = await Task.detached(priority: .userInitiated) {
            FileStager.stage(urls, known: known, move: move, progress: report)
        }.value

        var summary = ImportSummary(added: 0, duplicates: outcome.duplicates, unsupported: outcome.unsupported,
                                    failed: outcome.failed)
        let staged = outcome.staged
        importProgress = ImportProgress(done: 0, total: staged.count, current: "")
        var fresh: [Track] = []
        for (n, item) in staged.enumerated() {
            importProgress = ImportProgress(done: n, total: staged.count,
                                            current: item.url.deletingPathExtension().lastPathComponent)
            let url = item.url
            let id = UUID().uuidString
            let made: Track? = await Task.detached(priority: .userInitiated) { () async -> Track? in
                guard let tags = await TagReader.read(url) else { return nil }
                var hasArt = false
                if let art = tags.artwork { hasArt = ArtworkStore.shared.save(art, for: id) }
                return Track(id: id, file: url.lastPathComponent, title: tags.title, artist: tags.artist, album: tags.album,
                             albumArtist: tags.albumArtist, genre: tags.genre, year: tags.year,
                             trackNumber: tags.trackNumber, discNumber: tags.discNumber, duration: tags.duration,
                             hasArtwork: hasArt, addedAt: Date(), codec: tags.codec, bitrate: tags.bitrate,
                             sampleRate: tags.sampleRate, size: tags.size, trackGain: tags.trackGain,
                             albumGain: tags.albumGain, peak: tags.peak)
            }.value
            if let t = made {
                if isDuplicate(t, among: fresh) {
                    // the same song under another file name: keep the one we have
                    FileStager.discard(item)
                    remember(item)
                    if t.hasArtwork { ArtworkStore.shared.delete(t.id) }
                    summary.duplicates += 1
                } else {
                    fresh.append(t)
                    summary.added += 1
                    summary.ids[t.file] = t.id
                }
            } else {
                // iOS cannot play it: nothing of ours is left behind, and the listener's file is where it was
                FileStager.discard(item)
                remember(item)
                summary.failed += 1
            }
            // show songs as they arrive, a few at a time
            if fresh.count >= 12 { add(fresh); fresh.removeAll() }
        }
        if !fresh.isEmpty { add(fresh) }
        return summary
    }

    /// A file that did not go in is not tried again this session.
    private func remember(_ item: FileStager.Staged) {
        switch item.mode {
        case .inPlace: skipped.insert(item.url.lastPathComponent.lowercased())
        case .moved: skipped.insert("loose:" + item.source.lastPathComponent.lowercased())
        case .copied: break
        }
    }

    /// Same title, artist and album, and lengths within a second and a half.
    private func isDuplicate(_ t: Track, among pending: [Track]) -> Bool {
        func same(_ a: Track) -> Bool {
            a.title.caseInsensitiveCompare(t.title) == .orderedSame
                && a.artist.caseInsensitiveCompare(t.artist) == .orderedSame
                && a.album.caseInsensitiveCompare(t.album) == .orderedSame
                && abs(a.duration - t.duration) < 1.5
        }
        return tracks.contains(where: same) || pending.contains(where: same)
    }

    // MARK: - Changes

    private func add(_ new: [Track]) {
        tracks += new
        rebuild()
        scheduleSave()
    }

    /// Takes songs out of the library (and every playlist), with the cover and cached lyrics Mixtape kept for
    /// them. `deleteFiles`: also delete the audio files.
    func remove(_ ids: [String], deleteFiles: Bool = true) {
        let gone = Set(ids)
        guard !gone.isEmpty else { return }
        for t in tracks where gone.contains(t.id) {
            if deleteFiles { try? FileManager.default.removeItem(at: fileURL(t)) }
            // these go whichever way the song left (a rescan finding its file deleted in the Files app too): a
            // re-added song gets a new id, so they would never be used or cleaned up again. The cover file is tried
            // whatever hasArtwork says (one saved by a lookup that had not noted it yet); a missing one is no harm.
            ArtworkStore.shared.delete(t.id)
            LyricsFiles.forget(t.id)
        }
        tracks.removeAll { gone.contains($0.id) }
        for i in playlists.indices { playlists[i].trackIDs.removeAll { gone.contains($0) } }
        rebuild()
        scheduleSave()
    }

    /// A song reached the point where it counts as played (half of it, or four minutes, like the PC app).
    /// `seconds`: how long it had played by then (the Stats page adds up listening time from these).
    func notePlayed(_ id: String, seconds: Double = 0) {
        guard let i = index[id] else { return }
        tracks[i].playCount += 1
        tracks[i].lastPlayed = Date()
        plays.append(PlayEvent(trackID: id, at: Date(), seconds: max(0, seconds)))
        if plays.count > 50_000 { plays.removeFirst(plays.count - 50_000) }
        scheduleSave()
    }

    /// Changes one song in place without regrouping albums (levelling, lyrics state, cover lookups, ...).
    /// Use `update(_:)` for edits that can move a song to another album or artist.
    func modify(_ id: String, _ change: (inout Track) -> Void) {
        guard let i = index[id] else { return }
        change(&tracks[i])
        scheduleSave()
    }

    /// The same for several songs at once (the loudness pass's batches): the list changes in one go, so the views
    /// hear of it once and the library is saved once. Ids no longer in the library are skipped.
    func modify(each ids: [String], _ change: (inout Track) -> Void) {
        var changed = tracks
        var any = false
        for id in ids {
            guard let i = index[id] else { continue }
            change(&changed[i])
            any = true
        }
        guard any else { return }
        tracks = changed
        scheduleSave()
    }

    /// A cover was found for these songs after import (online, or from the PC): their rows and albums show it.
    func coverAdded(_ ids: [String]) {
        var any = false
        for id in ids { if let i = index[id], !tracks[i].hasArtwork { tracks[i].hasArtwork = true; any = true } }
        if any { rebuild(); scheduleSave() }
    }

    func setRating(_ id: String, _ stars: Int) {
        guard let i = index[id] else { return }
        tracks[i].rating = max(0, min(5, stars))
        scheduleSave()
    }

    /// Get Info edits (kept in the library; the file's own tags are left as they are).
    func update(_ t: Track) {
        guard let i = index[t.id] else { return }
        let before = tracks[i]
        tracks[i] = t
        if before.title != t.title || before.artist != t.artist || before.album != t.album
            || before.albumArtist != t.albumArtist || before.year != t.year || before.trackNumber != t.trackNumber
            || before.discNumber != t.discNumber {
            rebuild()
        }
        scheduleSave()
    }

    // MARK: - Playlists

    @discardableResult
    func createPlaylist(_ name: String, trackIDs: [String] = []) -> Playlist {
        let clean = name.trimmingCharacters(in: .whitespacesAndNewlines)
        let p = Playlist(name: clean.isEmpty ? "New Playlist" : clean, trackIDs: trackIDs)
        playlists.append(p)
        sortPlaylists()
        scheduleSave()
        return p
    }

    func renamePlaylist(_ id: String, to name: String) {
        let clean = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !clean.isEmpty, let i = playlists.firstIndex(where: { $0.id == id }) else { return }
        playlists[i].name = clean
        sortPlaylists()
        scheduleSave()
    }

    func deletePlaylist(_ id: String) {
        playlists.removeAll { $0.id == id }
        scheduleSave()
    }

    func addToPlaylist(_ id: String, trackIDs: [String]) {
        guard let i = playlists.firstIndex(where: { $0.id == id }) else { return }
        playlists[i].trackIDs += trackIDs
        scheduleSave()
    }

    func removeFromPlaylist(_ id: String, at offsets: IndexSet) {
        guard let i = playlists.firstIndex(where: { $0.id == id }) else { return }
        for o in offsets.sorted(by: >) where playlists[i].trackIDs.indices.contains(o) {
            playlists[i].trackIDs.remove(at: o)
        }
        scheduleSave()
    }

    func movePlaylistTracks(_ id: String, from source: IndexSet, to destination: Int) {
        guard let i = playlists.firstIndex(where: { $0.id == id }) else { return }
        var ids = playlists[i].trackIDs
        let moving = source.sorted().compactMap { ids.indices.contains($0) ? ids[$0] : nil }
        let before = source.filter { $0 < destination }.count
        for o in source.sorted(by: >) where ids.indices.contains(o) { ids.remove(at: o) }
        let at = max(0, min(ids.count, destination - before))
        ids.insert(contentsOf: moving, at: at)
        playlists[i].trackIDs = ids
        scheduleSave()
    }

    private func sortPlaylists() {
        playlists.sort { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    // MARK: - Shape

    private func rebuild() {
        tracks.sort { a, b in
            let c = a.displayTitle.localizedStandardCompare(b.displayTitle)
            return c != .orderedSame ? c == .orderedAscending : a.displayArtist.localizedStandardCompare(b.displayArtist) == .orderedAscending
        }
        var idx: [String: Int] = [:]
        for (i, t) in tracks.enumerated() { idx[t.id] = i }
        index = idx

        var groups: [String: [Track]] = [:]
        for t in tracks { groups[t.albumKey, default: []].append(t) }
        var built: [Album] = []
        for (key, songs) in groups {
            let ordered = songs.sorted { a, b in
                if a.discNumber != b.discNumber { return a.discNumber < b.discNumber }
                if a.trackNumber != b.trackNumber { return a.trackNumber < b.trackNumber }
                return a.displayTitle.localizedStandardCompare(b.displayTitle) == .orderedAscending
            }
            let first = ordered[0]
            built.append(Album(id: key, title: first.displayAlbum, artist: first.albumOwner,
                               year: ordered.map(\.year).max() ?? 0, trackIDs: ordered.map(\.id),
                               artworkTrackID: ordered.first(where: { $0.hasArtwork })?.id,
                               duration: ordered.reduce(0) { $0 + $1.duration }))
        }
        built.sort { a, b in
            let c = a.title.localizedStandardCompare(b.title)
            return c != .orderedSame ? c == .orderedAscending : a.artist.localizedStandardCompare(b.artist) == .orderedAscending
        }
        albums = built

        var byArtist: [String: [Album]] = [:]
        var names: [String: String] = [:]
        for a in built {
            let k = a.artist.lowercased()
            byArtist[k, default: []].append(a)
            if names[k] == nil { names[k] = a.artist }
        }
        artists = byArtist.map { k, list in
            let sorted = list.sorted { $0.year != $1.year ? $0.year > $1.year : $0.title.localizedStandardCompare($1.title) == .orderedAscending }
            return Artist(name: names[k] ?? k, albums: sorted, trackCount: list.reduce(0) { $0 + $1.trackIDs.count })
        }.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    // MARK: - Disk

    private func load() {
        guard let data = try? Data(contentsOf: Paths.libraryFile) else { rebuild(); return }
        do {
            let file = try JSONDecoder().decode(LibraryFile.self, from: data)
            tracks = file.tracks
            playlists = file.playlists
            plays = file.plays
            sortPlaylists()
        } catch {
            // a library this build cannot read is kept aside rather than overwritten
            let aside = Paths.support.appendingPathComponent("library-unreadable-\(Int(Date().timeIntervalSince1970)).json")
            try? FileManager.default.copyItem(at: Paths.libraryFile, to: aside)
        }
        rebuild()
    }

    private func scheduleSave() {
        saveWork?.cancel()
        let work = DispatchWorkItem { [weak self] in
            Task { @MainActor in self?.saveNow() }
        }
        saveWork = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.6, execute: work)
    }

    /// Writes the library file now (also called when the app goes to the background).
    func saveNow() {
        saveWork?.cancel()
        saveWork = nil
        let file = LibraryFile(version: 2, tracks: tracks, playlists: playlists, plays: plays)
        // one write after another, in the order asked: on a shared queue a large library's older snapshot could
        // finish last and be what is left on disk
        saveQueue.async {
            guard let data = try? JSONEncoder().encode(file) else { return }
            try? data.write(to: Paths.libraryFile, options: .atomic)
        }
    }
}
