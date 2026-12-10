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

    init(id: String = UUID().uuidString, file: String, title: String, artist: String = "", album: String = "",
         albumArtist: String = "", genre: String = "", year: Int = 0, trackNumber: Int = 0, discNumber: Int = 0,
         duration: Double = 0, hasArtwork: Bool = false, addedAt: Date = Date(), playCount: Int = 0,
         lastPlayed: Date? = nil, rating: Int = 0, codec: String = "", bitrate: Int = 0, sampleRate: Double = 0,
         size: Int64 = 0) {
        self.id = id; self.file = file; self.title = title; self.artist = artist; self.album = album
        self.albumArtist = albumArtist; self.genre = genre; self.year = year; self.trackNumber = trackNumber
        self.discNumber = discNumber; self.duration = duration; self.hasArtwork = hasArtwork; self.addedAt = addedAt
        self.playCount = playCount; self.lastPlayed = lastPlayed; self.rating = rating; self.codec = codec
        self.bitrate = bitrate; self.sampleRate = sampleRate; self.size = size
    }

    // Every field but the file is optional on the way in, so a library written by an older build still opens.
    enum CodingKeys: String, CodingKey {
        case id, file, title, artist, album, albumArtist, genre, year, trackNumber, discNumber, duration, hasArtwork,
             addedAt, playCount, lastPlayed, rating, codec, bitrate, sampleRate, size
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

/// The library file on disk (Application Support/Mixtape/library.json).
struct LibraryFile: Codable {
    var version: Int = 1
    var tracks: [Track] = []
    var playlists: [Playlist] = []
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
