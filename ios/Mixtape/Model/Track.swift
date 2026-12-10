import Foundation

/// One song in the library. The audio file itself lives in Documents/Music (`file` is its name there),
/// so it shows up in the Files app and survives updates; everything else is read from the file's tags
/// once, at import, and kept in the library file.
struct Track: Identifiable, Codable, Hashable {
    var id: String
    var file: String
    var title: String
    var artist: String
    var album: String
    var albumArtist: String
    var genre: String
    var year: Int
    var trackNumber: Int
    var discNumber: Int
    var duration: Double          // seconds
    var hasArtwork: Bool
    var addedAt: Date
    var playCount: Int
    var lastPlayed: Date?
    var rating: Int               // 0...5
    var codec: String             // "MP3", "AAC", "ALAC", "FLAC", "WAV", ...
    var bitrate: Int              // kbps (average, from the file size)
    var sampleRate: Double        // Hz
    var size: Int64               // bytes
    // Volume levelling (Settings ▸ Sound ▸ Volume Levelling): the file's own ReplayGain / Sound Check tags, read at
    // import (dB to add, nil = the file had none), and what Mixtape measured itself for files without tags
    // (integrated loudness in LUFS, nil = not measured yet).
    var trackGain: Double?
    var albumGain: Double?
    var peak: Double?             // linear sample peak, 1.0 = full scale (ReplayGain's peak tag)
    var loudness: Double?
    /// The PC song this file came from over Wi-Fi (its id on the PC's phone API), nil for songs imported on the phone.
    var sourceID: String?
    /// Lyrics: 0 = not looked for yet, 1 = found (cached in Application Support/Mixtape/lyrics), 2 = none anywhere.
    var lyricsState: Int
    /// The listener's sync nudge for this song's timed lyrics, ms (+ = the words come later).
    var lyricsOffset: Int
    /// A cover was looked for online for this song's album: nil = never, else when (so it is not asked again soon).
    var coverLookup: Date?

    init(id: String = UUID().uuidString, file: String, title: String, artist: String = "", album: String = "",
         albumArtist: String = "", genre: String = "", year: Int = 0, trackNumber: Int = 0, discNumber: Int = 0,
         duration: Double = 0, hasArtwork: Bool = false, addedAt: Date = Date(), playCount: Int = 0,
         lastPlayed: Date? = nil, rating: Int = 0, codec: String = "", bitrate: Int = 0, sampleRate: Double = 0,
         size: Int64 = 0, trackGain: Double? = nil, albumGain: Double? = nil, peak: Double? = nil,
         loudness: Double? = nil, sourceID: String? = nil, lyricsState: Int = 0, lyricsOffset: Int = 0,
         coverLookup: Date? = nil) {
        self.id = id; self.file = file; self.title = title; self.artist = artist; self.album = album
        self.albumArtist = albumArtist; self.genre = genre; self.year = year; self.trackNumber = trackNumber
        self.discNumber = discNumber; self.duration = duration; self.hasArtwork = hasArtwork; self.addedAt = addedAt
        self.playCount = playCount; self.lastPlayed = lastPlayed; self.rating = rating; self.codec = codec
        self.bitrate = bitrate; self.sampleRate = sampleRate; self.size = size
        self.trackGain = trackGain; self.albumGain = albumGain; self.peak = peak; self.loudness = loudness
        self.sourceID = sourceID; self.lyricsState = lyricsState; self.lyricsOffset = lyricsOffset
        self.coverLookup = coverLookup
    }

    // Every field but the file is optional on the way in, so a library written by an older build still opens.
    enum CodingKeys: String, CodingKey {
        case id, file, title, artist, album, albumArtist, genre, year, trackNumber, discNumber, duration, hasArtwork,
             addedAt, playCount, lastPlayed, rating, codec, bitrate, sampleRate, size, trackGain, albumGain, peak,
             loudness, sourceID, lyricsState, lyricsOffset, coverLookup
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        file = try c.decode(String.self, forKey: .file)
        id = try c.decodeIfPresent(String.self, forKey: .id) ?? UUID().uuidString
        title = try c.decodeIfPresent(String.self, forKey: .title) ?? file
        artist = try c.decodeIfPresent(String.self, forKey: .artist) ?? ""
        album = try c.decodeIfPresent(String.self, forKey: .album) ?? ""
        albumArtist = try c.decodeIfPresent(String.self, forKey: .albumArtist) ?? ""
        genre = try c.decodeIfPresent(String.self, forKey: .genre) ?? ""
        year = try c.decodeIfPresent(Int.self, forKey: .year) ?? 0
        trackNumber = try c.decodeIfPresent(Int.self, forKey: .trackNumber) ?? 0
        discNumber = try c.decodeIfPresent(Int.self, forKey: .discNumber) ?? 0
        duration = try c.decodeIfPresent(Double.self, forKey: .duration) ?? 0
        hasArtwork = try c.decodeIfPresent(Bool.self, forKey: .hasArtwork) ?? false
        addedAt = try c.decodeIfPresent(Date.self, forKey: .addedAt) ?? Date()
        playCount = try c.decodeIfPresent(Int.self, forKey: .playCount) ?? 0
        lastPlayed = try c.decodeIfPresent(Date.self, forKey: .lastPlayed)
        rating = try c.decodeIfPresent(Int.self, forKey: .rating) ?? 0
        codec = try c.decodeIfPresent(String.self, forKey: .codec) ?? ""
        bitrate = try c.decodeIfPresent(Int.self, forKey: .bitrate) ?? 0
        sampleRate = try c.decodeIfPresent(Double.self, forKey: .sampleRate) ?? 0
        size = try c.decodeIfPresent(Int64.self, forKey: .size) ?? 0
        trackGain = try c.decodeIfPresent(Double.self, forKey: .trackGain)
        albumGain = try c.decodeIfPresent(Double.self, forKey: .albumGain)
        peak = try c.decodeIfPresent(Double.self, forKey: .peak)
        loudness = try c.decodeIfPresent(Double.self, forKey: .loudness)
        sourceID = try c.decodeIfPresent(String.self, forKey: .sourceID)
        lyricsState = try c.decodeIfPresent(Int.self, forKey: .lyricsState) ?? 0
        lyricsOffset = try c.decodeIfPresent(Int.self, forKey: .lyricsOffset) ?? 0
        coverLookup = try c.decodeIfPresent(Date.self, forKey: .coverLookup)
    }

    var displayTitle: String { title.isEmpty ? file : title }
    var displayArtist: String { artist.isEmpty ? "Unknown Artist" : artist }
    var displayAlbum: String { album.isEmpty ? "Unknown Album" : album }
    /// The artist an album is filed under: the album artist when the tags give one.
    var albumOwner: String { albumArtist.isEmpty ? displayArtist : albumArtist }
    /// Groups songs into albums: same album title under the same album owner.
    var albumKey: String { (albumOwner + "\u{1F}" + displayAlbum).lowercased() }

    /// "MP3 · 320 kbps · 44.1 kHz" (the parts the file gave).
    var formatSummary: String {
        var parts: [String] = []
        if !codec.isEmpty { parts.append(codec) }
        if bitrate > 0 { parts.append("\(bitrate) kbps") }
        if sampleRate > 0 {
            let k = sampleRate / 1000
            parts.append(k == k.rounded() ? "\(Int(k)) kHz" : String(format: "%.1f kHz", k))
        }
        return parts.joined(separator: " · ")
    }
}

/// A playlist the listener made: an ordered list of song ids (a song can appear more than once).
struct Playlist: Identifiable, Codable, Hashable {
    var id: String = UUID().uuidString
    var name: String
    var trackIDs: [String] = []
    var createdAt: Date = Date()
}

/// One listen, for the Stats page: which song, when it was counted, and how much of it was heard (seconds).
struct PlayEvent: Codable, Hashable {
    var trackID: String
    var at: Date
    var seconds: Double
}

/// The library file on disk (Application Support/Mixtape/library.json).
struct LibraryFile: Codable {
    var version: Int = 2
    var tracks: [Track] = []
    var playlists: [Playlist] = []
    var plays: [PlayEvent] = []

    init(version: Int = 2, tracks: [Track] = [], playlists: [Playlist] = [], plays: [PlayEvent] = []) {
        self.version = version; self.tracks = tracks; self.playlists = playlists; self.plays = plays
    }

    enum CodingKeys: String, CodingKey { case version, tracks, playlists, plays }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = try c.decodeIfPresent(Int.self, forKey: .version) ?? 1
        tracks = try c.decodeIfPresent([Track].self, forKey: .tracks) ?? []
        playlists = try c.decodeIfPresent([Playlist].self, forKey: .playlists) ?? []
        plays = try c.decodeIfPresent([PlayEvent].self, forKey: .plays) ?? []
    }
}

/// An album, built from the songs that share an `albumKey`.
struct Album: Identifiable, Hashable {
    let id: String               // the albumKey
    let title: String
    let artist: String
    let year: Int
    let trackIDs: [String]       // disc, then track number, then title
    let artworkTrackID: String?  // a song of the album that carries a cover
    let duration: Double
}

/// An artist (the album owner) and their albums, newest first.
struct Artist: Identifiable, Hashable {
    var id: String { name.lowercased() }
    let name: String
    let albums: [Album]
    let trackCount: Int
}

enum RepeatMode: String, Codable, CaseIterable {
    case off, all, one
}
