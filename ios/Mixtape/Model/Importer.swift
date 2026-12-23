import Foundation
import AVFoundation
import AudioToolbox
import ImageIO
import UIKit

/// What one file's tags and audio stream say.
struct FileTags {
    var title = ""
    var artist = ""
    var album = ""
    var albumArtist = ""
    var genre = ""
    var year = 0
    var trackNumber = 0
    var discNumber = 0
    var duration: Double = 0
    var artwork: Data?
    var codec = ""
    var bitrate = 0
    var sampleRate: Double = 0
    var size: Int64 = 0
    /// ReplayGain / Sound Check: dB to add for this song and for its album, and the linear sample peak (nil = no tag).
    var trackGain: Double?
    var albumGain: Double?
    var peak: Double?
}

/// Reads a song's tags (ID3, iTunes/MP4 atoms, QuickTime) through AVFoundation and its stream through
/// AVAudioFile. Nil means iOS cannot play the file, so it is not imported.
enum TagReader {
    static func read(_ url: URL) async -> FileTags? {
        var tags = FileTags()
        // The stream first: a file AVAudioFile cannot open cannot be played either.
        do {
            let f = try AVAudioFile(forReading: url)
            let rate = f.fileFormat.sampleRate
            guard rate > 0 else { return nil }
            tags.duration = Double(f.length) / rate
            tags.sampleRate = rate
            tags.codec = codecName(f.fileFormat.streamDescription.pointee.mFormatID, ext: url.pathExtension)
        } catch {
            return nil
        }
        tags.size = AudioFiles.size(of: url)
        if tags.duration > 0, tags.size > 0 {
            tags.bitrate = Int((Double(tags.size) * 8 / tags.duration / 1000).rounded())
        }

        let asset = AVURLAsset(url: url)
        var items: [AVMetadataItem] = []
        if let common = try? await asset.load(.commonMetadata) { items += common }
        if let all = try? await asset.load(.metadata) { items += all }

        tags.title = await string(items, [.commonIdentifierTitle, .id3MetadataTitleDescription, .iTunesMetadataSongName,
                                          .quickTimeMetadataTitle]) ?? ""
        tags.artist = await string(items, [.commonIdentifierArtist, .id3MetadataLeadPerformer, .iTunesMetadataArtist,
                                           .quickTimeMetadataArtist]) ?? ""
        tags.album = await string(items, [.commonIdentifierAlbumName, .id3MetadataAlbumTitle, .iTunesMetadataAlbum,
                                          .quickTimeMetadataAlbum]) ?? ""
        tags.albumArtist = await string(items, [.iTunesMetadataAlbumArtist, .id3MetadataBand]) ?? ""
        tags.genre = cleanGenre(await string(items, [.iTunesMetadataUserGenre, .id3MetadataContentType,
                                                     .quickTimeMetadataGenre]) ?? "")
        tags.year = await year(items)
        tags.trackNumber = await number(items, [.iTunesMetadataTrackNumber, .id3MetadataTrackNumber])
        tags.discNumber = await number(items, [.iTunesMetadataDiscNumber, .id3MetadataPartOfASet])
        tags.artwork = await artwork(items)

        // FLAC and Ogg keep Vorbis comments (TRACKNUMBER=3, DATE=2004, ...): read by name when the usual
        // identifiers gave nothing.
        if tags.albumArtist.isEmpty { tags.albumArtist = await named(items, ["albumartist", "album artist", "album_artist"]) ?? "" }
        if tags.genre.isEmpty { tags.genre = cleanGenre(await named(items, ["genre"]) ?? "") }
        if tags.year == 0, let s = await named(items, ["date", "year", "originaldate"]) { tags.year = firstYear(s) }
        if tags.trackNumber == 0, let s = await named(items, ["tracknumber", "track"]) { tags.trackNumber = leadingNumber(s) }
        if tags.discNumber == 0, let s = await named(items, ["discnumber", "disc"]) { tags.discNumber = leadingNumber(s) }

        // Volume levelling: what the file says about its own loudness (nil = nothing; the loudness scanner then
        // measures it).
        let gain = await levelling(items)
        tags.trackGain = gain.track
        tags.albumGain = gain.album
        tags.peak = gain.peak

        // No title in the tags: the file name, and "Artist - Title" names split the way people write them.
        if tags.title.isEmpty {
            var base = url.deletingPathExtension().lastPathComponent
            base = stripLeadingNumber(base)
            if let r = base.range(of: " - ") {
                let left = String(base[..<r.lowerBound]).trimmingCharacters(in: .whitespaces)
                let right = String(base[r.upperBound...]).trimmingCharacters(in: .whitespaces)
                if tags.artist.isEmpty, !left.isEmpty, !right.isEmpty {
                    tags.artist = left
                    base = right
                }
            }
            tags.title = base.replacingOccurrences(of: "_", with: " ")
        }
        return tags
    }

    static func codecName(_ id: AudioFormatID, ext: String) -> String {
        switch id {
        case kAudioFormatMPEGLayer3: return "MP3"
        case kAudioFormatMPEGLayer2: return "MP2"
        case kAudioFormatMPEG4AAC, kAudioFormatMPEG4AAC_HE, kAudioFormatMPEG4AAC_HE_V2, kAudioFormatMPEG4AAC_LD,
             kAudioFormatMPEG4AAC_ELD: return "AAC"
        case kAudioFormatAppleLossless: return "ALAC"
        case kAudioFormatFLAC: return "FLAC"
        case kAudioFormatOpus: return "Opus"
        case kAudioFormatAMR: return "AMR"
        case kAudioFormatLinearPCM:
            let e = ext.lowercased()
            if e.hasPrefix("aif") { return "AIFF" }
            if e == "caf" { return "CAF" }
            return "WAV"
        default:
            return ext.uppercased()
        }
    }

    private static func string(_ items: [AVMetadataItem], _ ids: [AVMetadataIdentifier]) async -> String? {
        for id in ids {
            for item in AVMetadataItem.metadataItems(from: items, filteredByIdentifier: id) {
                if let s = try? await item.load(.stringValue) {
                    let t = s.trimmingCharacters(in: .whitespacesAndNewlines)
                    if !t.isEmpty { return t }
                }
            }
        }
        return nil
    }

    /// "3/12" (ID3) or the iTunes 8-byte pair; the first number.
    private static func number(_ items: [AVMetadataItem], _ ids: [AVMetadataIdentifier]) async -> Int {
        for id in ids {
            for item in AVMetadataItem.metadataItems(from: items, filteredByIdentifier: id) {
                if let s = try? await item.load(.stringValue) {
                    let head = s.split(separator: "/").first.map(String.init) ?? s
                    if let n = Int(head.trimmingCharacters(in: .whitespaces)), n > 0 { return n }
                }
                if let d = try? await item.load(.dataValue), d.count >= 4 {
                    let b = [UInt8](d)
                    let n = Int(b[2]) << 8 | Int(b[3])
                    if n > 0 { return n }
                }
                if let num = try? await item.load(.numberValue), num.intValue > 0 { return num.intValue }
            }
        }
        return 0
    }

    private static func year(_ items: [AVMetadataItem]) async -> Int {
        let ids: [AVMetadataIdentifier] = [.id3MetadataYear, .id3MetadataRecordingTime, .iTunesMetadataReleaseDate,
                                           .quickTimeMetadataYear, .commonIdentifierCreationDate]
        guard let s = await string(items, ids) else { return 0 }
        return firstYear(s)
    }

    /// The first run of four digits: "2004", "2004-05-01", "2004-05-01T00:00:00Z".
    private static func firstYear(_ s: String) -> Int {
        var digits = ""
        for ch in s {
            if ch.isASCII, ch.isNumber {
                digits.append(ch)
                if digits.count == 4 { break }
            } else if !digits.isEmpty {
                digits = ""
            }
        }
        if digits.count == 4, let y = Int(digits), y > 1000 { return y }
        return 0
    }

    /// "3/12" -> 3.
    private static func leadingNumber(_ s: String) -> Int {
        let head = s.split(separator: "/").first.map(String.init) ?? s
        return max(0, Int(head.trimmingCharacters(in: .whitespaces)) ?? 0)
    }

    /// A tag found by its own name, whatever key space it is in (Vorbis comments have no AVFoundation identifiers).
    private static func named(_ items: [AVMetadataItem], _ names: Set<String>) async -> String? {
        for item in items {
            guard let raw = item.identifier?.rawValue else { continue }
            let last = (raw.split(separator: "/").last.map(String.init) ?? raw).lowercased()
            guard names.contains(last) else { continue }
            if let v = try? await item.load(.stringValue) {
                let t = v.trimmingCharacters(in: .whitespacesAndNewlines)
                if !t.isEmpty { return t }
            }
        }
        return nil
    }

    // MARK: - ReplayGain and Sound Check

    /// Only the levelling tags, for songs imported before Mixtape read them (the loudness scanner asks first and
    /// measures only when the file has none).
    static func gainTags(_ url: URL) async -> (track: Double?, album: Double?, peak: Double?) {
        let asset = AVURLAsset(url: url)
        var items: [AVMetadataItem] = []
        if let common = try? await asset.load(.commonMetadata) { items += common }
        if let all = try? await asset.load(.metadata) { items += all }
        return await levelling(items)
    }

    /// The file's own levelling tags, wherever its tagger kept them: ReplayGain as ID3 TXXX frames (MP3), iTunes
    /// freeform atoms ("----" com.apple.iTunes:replaygain_track_gain, M4A) or Vorbis comments (FLAC); R128 gains
    /// (Opus) when there is no ReplayGain; iTunes' Sound Check (iTunNORM, in an MP4 atom or an ID3 comment) last.
    /// Gains are dB to add, the peak is linear (1.0 = full scale).
    private static func levelling(_ items: [AVMetadataItem]) async -> (track: Double?, album: Double?, peak: Double?) {
        var track: Double?
        var album: Double?
        var peak: Double?
        var r128Track: Double?
        var r128Album: Double?
        var soundCheck: (gain: Double, peak: Double?)?
        for item in items {
            guard let tag = await gainTag(item) else { continue }
            let name = tag.name
            if name.contains("replaygain_track_gain") {
                if track == nil { track = decibels(tag.value) }
            } else if name.contains("replaygain_album_gain") {
                if album == nil { album = decibels(tag.value) }
            } else if name.contains("replaygain_track_peak") {
                if peak == nil { peak = linearPeak(tag.value) }
            } else if name.contains("r128_track_gain") {
                if r128Track == nil { r128Track = r128(tag.value) }
            } else if name.contains("r128_album_gain") {
                if r128Album == nil { r128Album = r128(tag.value) }
            } else if name.contains("itunnorm") {
                if soundCheck == nil { soundCheck = soundCheckGain(tag.value) }
            }
        }
        if track == nil { track = r128Track ?? soundCheck?.gain }
        if album == nil { album = r128Album }
        if peak == nil { peak = soundCheck?.peak }
        return (track, album, peak)
    }

    private static let gainNames = ["replaygain_track_gain", "replaygain_album_gain", "replaygain_track_peak",
                                    "r128_track_gain", "r128_album_gain", "itunnorm"]

    /// A tag that may be about loudness: its name as one lower-cased string (the identifier, its key, and the
    /// description an ID3 TXXX or COMM frame or an iTunes freeform atom carries in its extra attributes) and its
    /// value as text. Nil for every other tag.
    private static func gainTag(_ item: AVMetadataItem) async -> (name: String, value: String)? {
        var name = (item.identifier?.rawValue ?? "").lowercased()
        if let key = item.key as? String { name += " " + key.lowercased() }
        var known = gainNames.contains { name.contains($0) }
        // ID3 TXXX (TXX in old v2.2 tags) / COMM frames and iTunes "----" atoms: named by their description
        let userDefined = name.contains("/txx") || name.contains("/comm") || name.contains("----")
        // A user-defined frame keeps its own name in the description, not in the identifier ("id3/TXXX"):
        // AVFoundation hands it over as an extra attribute (.info), so every text attribute is read.
        if !known, userDefined {
            if let extra = try? await item.load(.extraAttributes) {
                if let info = extra[.info] as? String { name += " " + info.lowercased() }
                for (key, value) in extra where key != .info {
                    if let s = value as? String { name += " " + s.lowercased() }
                }
            }
            known = gainNames.contains { name.contains($0) }
        }
        guard known || userDefined, var value = await text(of: item) else { return nil }
        // Some taggers put the description into the value itself ("REPLAYGAIN_TRACK_GAIN=-6.54 dB"): read the
        // name from there and keep what follows it.
        if !known {
            let lower = value.lowercased()
            guard let hit = gainNames.first(where: { lower.contains($0) }),
                  let r = lower.range(of: hit) else { return nil }
            let offset = lower.distance(from: lower.startIndex, to: r.upperBound)
            value = String(value.dropFirst(offset))
                .trimmingCharacters(in: CharacterSet(charactersIn: "=: \t\0"))
            name += " " + hit
        }
        return (name, value)
    }

    /// An item's value as text, whichever way the container stored it.
    private static func text(of item: AVMetadataItem) async -> String? {
        if let s = try? await item.load(.stringValue) {
            let t = s.trimmingCharacters(in: .whitespacesAndNewlines)
            if !t.isEmpty { return t }
        }
        if let d = try? await item.load(.dataValue), !d.isEmpty,
           let s = String(data: d, encoding: .utf8) ?? String(data: d, encoding: .isoLatin1) {
            let t = s.trimmingCharacters(in: CharacterSet.whitespacesAndNewlines.union(CharacterSet(charactersIn: "\0")))
            if !t.isEmpty { return t }
        }
        if let n = try? await item.load(.numberValue) { return n.stringValue }
        return nil
    }

    /// The leading number of "-6.54 dB", "+3.20 dB", "-6,54": nil when there is none.
    private static func leadingDecimal(_ s: String) -> Double? {
        var num = ""
        for ch in s.replacingOccurrences(of: ",", with: ".").replacingOccurrences(of: "\u{2212}", with: "-") {
            if num.isEmpty, ch == " " || ch == "\t" { continue }
            let digit = ch.isASCII && (ch.isNumber || ch == ".")
            let sign = num.isEmpty && (ch == "-" || ch == "+")
            if digit || sign { num.append(ch) } else { break }
        }
        if num.hasPrefix("+") { num.removeFirst() }
        guard let v = Double(num), v.isFinite else { return nil }
        return v
    }

    /// A ReplayGain gain in dB; anything beyond +-60 dB is not a real gain.
    private static func decibels(_ s: String) -> Double? {
        guard let v = leadingDecimal(s), abs(v) <= 60 else { return nil }
        return v
    }

    /// A ReplayGain peak: linear, 1.0 = full scale (floating-point files can go a little over).
    private static func linearPeak(_ s: String) -> Double? {
        guard let v = leadingDecimal(s), v > 0, v <= 10 else { return nil }
        return v
    }

    /// An R128 gain (Opus): a Q7.8 integer, dB relative to -23 LUFS. ReplayGain aims at -18 LUFS, so 5 dB more.
    private static func r128(_ s: String) -> Double? {
        guard let q = Int(s.trimmingCharacters(in: .whitespacesAndNewlines)) else { return nil }
        let db = Double(q) / 256 + 5
        return abs(db) <= 60 ? db : nil
    }

    /// Sound Check (iTunNORM): ten hex words. The first two are the left and right channel's loudness on a
    /// 1000-is-0-dB scale (the louder one counts), the seventh and eighth their sample peaks on a 16-bit scale.
    private static func soundCheckGain(_ s: String) -> (gain: Double, peak: Double?)? {
        let words = s.split(whereSeparator: { $0 == " " || $0 == "\t" || $0 == "\0" || $0 == "\n" || $0 == "\r" })
            .compactMap { UInt32($0, radix: 16) }
        guard words.count >= 2 else { return nil }
        let loudest = max(words[0], words[1])
        guard loudest > 0 else { return nil }
        let gain = min(24, max(-24, -10 * log10(Double(loudest) / 1000)))
        var peak: Double?
        if words.count >= 8 {
            let p = Double(max(words[6], words[7])) / 32768
            if p > 0, p <= 2 { peak = p }
        }
        return (gain, peak)
    }

    private static func artwork(_ items: [AVMetadataItem]) async -> Data? {
        let ids: [AVMetadataIdentifier] = [.commonIdentifierArtwork, .id3MetadataAttachedPicture, .iTunesMetadataCoverArt]
        for id in ids {
            for item in AVMetadataItem.metadataItems(from: items, filteredByIdentifier: id) {
                if let d = try? await item.load(.dataValue), !d.isEmpty { return d }
            }
        }
        return nil
    }

    /// ID3v1-style genres come as "(17)" or "(17)Rock": keep the words.
    private static func cleanGenre(_ g: String) -> String {
        var s = g
        while s.hasPrefix("("), let close = s.firstIndex(of: ")") {
            s = String(s[s.index(after: close)...])
        }
        return s.trimmingCharacters(in: .whitespaces)
    }

    /// "01 - Song", "01. Song", "1 Song" -> "Song" (only when something is left).
    private static func stripLeadingNumber(_ s: String) -> String {
        var i = s.startIndex
        var sawDigit = false
        while i < s.endIndex, s[i].isASCII, s[i].isNumber { i = s.index(after: i); sawDigit = true }
        guard sawDigit, i < s.endIndex else { return s }
        while i < s.endIndex, " .-_)".contains(s[i]) { i = s.index(after: i) }
        let rest = String(s[i...])
        return rest.isEmpty || i == s.startIndex ? s : rest
    }
}

extension UIImage {
    /// What the decoded picture takes in memory (four bytes a pixel).
    var decodedBytes: Int { Int(size.width * scale) * Int(size.height * scale) * 4 }
}

/// Covers are kept as JPEGs (one per song that had one), downscaled once at import, and decoded at the size a
/// view needs through ImageIO, which never holds the full picture in memory.
final class ArtworkStore: @unchecked Sendable {
    static let shared = ArtworkStore()
    private let cache = NSCache<NSString, UIImage>()

    /// Bounded by size, not only by number: 400 large covers would be over a gigabyte, and iOS closes the biggest
    /// apps in the background first, music or not.
    init() {
        cache.countLimit = 400
        cache.totalCostLimit = 96 * 1_048_576
    }

    /// Lets every decoded cover go (the app went to the background, or memory is short). Views keep the ones they show.
    func trim() { cache.removeAllObjects() }

    func url(_ trackID: String) -> URL { Paths.artwork.appendingPathComponent(trackID + ".jpg") }

    /// Stores a song's cover from the bytes in its tags. False when they were not a picture.
    @discardableResult
    func save(_ data: Data, for trackID: String) -> Bool {
        guard let src = CGImageSourceCreateWithData(data as CFData, nil),
              let cg = CGImageSourceCreateThumbnailAtIndex(src, 0, [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceThumbnailMaxPixelSize: 900,
              ] as CFDictionary) else { return false }
        guard let jpeg = UIImage(cgImage: cg).jpegData(compressionQuality: 0.88) else { return false }
        do {
            try jpeg.write(to: url(trackID), options: .atomic)
            return true
        } catch {
            return false
        }
    }

    func delete(_ trackID: String) {
        try? FileManager.default.removeItem(at: url(trackID))
        cache.removeAllObjects()
    }

    func cached(_ trackID: String, pixels: Int) -> UIImage? {
        cache.object(forKey: key(trackID, pixels))
    }

    /// The cover at about `pixels` on its longer side (decoded off the main thread).
    func image(_ trackID: String, pixels: Int) async -> UIImage? {
        let k = key(trackID, pixels)
        if let hit = cache.object(forKey: k) { return hit }
        let file = url(trackID)
        let img: UIImage? = await Task.detached(priority: .userInitiated) {
            guard let src = CGImageSourceCreateWithURL(file as CFURL, nil),
                  let cg = CGImageSourceCreateThumbnailAtIndex(src, 0, [
                    kCGImageSourceCreateThumbnailFromImageAlways: true,
                    kCGImageSourceCreateThumbnailWithTransform: true,
                    kCGImageSourceShouldCacheImmediately: true,
                    kCGImageSourceThumbnailMaxPixelSize: max(16, pixels),
                  ] as CFDictionary) else { return nil }
            return UIImage(cgImage: cg)
        }.value
        if let img { cache.setObject(img, forKey: k, cost: img.decodedBytes) }
        return img
    }

    private func key(_ id: String, _ px: Int) -> NSString {
        // sizes are bucketed so a list and a grid share their decodes
        let bucket = px <= 96 ? 96 : (px <= 256 ? 256 : (px <= 600 ? 600 : 900))
        return "\(id)@\(bucket)" as NSString
    }
}

/// Copies picked files and folders into Documents/Music. Synchronous file work: run it off the main thread.
enum FileStager {
    enum Mode { case copied, moved, inPlace }

    struct Staged {
        let url: URL          // the file in Documents/Music
        let key: String       // its dedupe key (name|size of the original)
        let source: URL       // where it came from
        let mode: Mode
    }

    /// Undoes the staging of a file that is not going into the library: a copy is deleted, a moved file goes
    /// back where the listener put it, a file that was already in Music stays (the caller remembers to skip it).
    static func discard(_ s: Staged) {
        let fm = FileManager.default
        switch s.mode {
        case .copied:
            try? fm.removeItem(at: s.url)
        case .moved:
            if !fm.fileExists(atPath: s.source.path) { try? fm.moveItem(at: s.url, to: s.source) }
        case .inPlace:
            break
        }
    }

    struct Outcome {
        var staged: [Staged] = []
        var duplicates = 0
        var unsupported = 0
        var failed = 0
    }

    /// `move`: files already inside the app's Documents (Files-app drops, the Inbox) are moved, not copied.
    static func stage(_ urls: [URL], known: Set<String>, move: Bool, progress: @escaping (String) -> Void) -> Outcome {
        var out = Outcome()
        var seen = known
        let fm = FileManager.default
        Paths.ensure()

        func handle(_ file: URL) {
            guard AudioFiles.isAudio(file) else { out.unsupported += 1; return }
            let size = AudioFiles.size(of: file)
            let key = AudioFiles.key(name: file.lastPathComponent, size: size)
            if seen.contains(key) {
                out.duplicates += 1                          // the listener's own file is left where it is
                return
            }
            progress(file.deletingPathExtension().lastPathComponent)
            // already in Documents/Music (a rescan): import in place
            if Paths.same(file.deletingLastPathComponent(), Paths.music) {
                seen.insert(key)
                out.staged.append(Staged(url: file, key: key, source: file, mode: .inPlace))
                return
            }
            let dest = uniqueDestination(for: file.lastPathComponent)
            var ok = false
            var coordError: NSError?
            NSFileCoordinator(filePresenter: nil).coordinate(readingItemAt: file, options: [], error: &coordError) { readURL in
                do {
                    if move { try fm.moveItem(at: readURL, to: dest) } else { try fm.copyItem(at: readURL, to: dest) }
                    ok = true
                } catch {
                    ok = false
                }
            }
            if ok {
                seen.insert(key)
                out.staged.append(Staged(url: dest, key: key, source: file, mode: move ? .moved : .copied))
            } else {
                out.failed += 1
            }
        }

        for url in urls {
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            var isDir: ObjCBool = false
            guard fm.fileExists(atPath: url.path, isDirectory: &isDir) else { out.failed += 1; continue }
            if isDir.boolValue {
                // a folder: every audio file in it and below, in name order (album folders come out in track order)
                var files: [URL] = []
                if let e = fm.enumerator(at: url, includingPropertiesForKeys: [.isRegularFileKey],
                                         options: [.skipsHiddenFiles, .skipsPackageDescendants]) {
                    for case let f as URL in e {
                        let regular = (try? f.resourceValues(forKeys: [.isRegularFileKey]))?.isRegularFile ?? false
                        if regular, AudioFiles.isAudio(f) { files.append(f) }
                    }
                }
                files.sort { $0.path.localizedStandardCompare($1.path) == .orderedAscending }
                for f in files { handle(f) }
            } else {
                handle(url)
            }
        }
        return out
    }

    static func uniqueDestination(for name: String) -> URL {
        let fm = FileManager.default
        var dest = Paths.music.appendingPathComponent(name)
        let base = (name as NSString).deletingPathExtension
        let ext = (name as NSString).pathExtension
        var n = 2
        while fm.fileExists(atPath: dest.path) {
            dest = Paths.music.appendingPathComponent(ext.isEmpty ? "\(base) \(n)" : "\(base) \(n).\(ext)")
            n += 1
        }
        return dest
    }
}
