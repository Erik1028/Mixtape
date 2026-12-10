import Foundation
import UniformTypeIdentifiers

/// Where everything lives. The songs go into Documents/Music, so they show in the Files app (and anything
/// dropped into Documents there is picked up on the next launch); the library file and the cover cache live in
/// Application Support, out of the listener's way.
enum Paths {
    static let documents: URL = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
    static let music: URL = documents.appendingPathComponent("Music", isDirectory: true)
    static let inbox: URL = documents.appendingPathComponent("Inbox", isDirectory: true)
    static let support: URL = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        .appendingPathComponent("Mixtape", isDirectory: true)
    static let artwork: URL = support.appendingPathComponent("Artwork", isDirectory: true)
    static let libraryFile: URL = support.appendingPathComponent("library.json")

    static func ensure() {
        let fm = FileManager.default
        for dir in [music, support, artwork] where !fm.fileExists(atPath: dir.path) {
            try? fm.createDirectory(at: dir, withIntermediateDirectories: true)
        }
    }

    /// Same folder, however the path was spelled (LiveContainer runs the app from a redirected home).
    static func same(_ a: URL, _ b: URL) -> Bool {
        a.standardizedFileURL.resolvingSymlinksInPath().path == b.standardizedFileURL.resolvingSymlinksInPath().path
    }
}

enum AudioFiles {
    /// The kinds of file iOS can decode (AVAudioFile). Video containers (.mp4/.mov) are left out on purpose.
    static let extensions: Set<String> = ["mp3", "m4a", "m4b", "m4p", "aac", "adts", "flac", "wav", "wave", "aif",
                                          "aiff", "aifc", "caf", "opus", "amr", "3gp", "3g2", "snd", "au"]

    static func isAudio(_ url: URL) -> Bool {
        let ext = url.pathExtension.lowercased()
        if ext.isEmpty { return false }
        if extensions.contains(ext) { return true }
        if let t = UTType(filenameExtension: ext), t.conforms(to: .audio) { return true }
        return false
    }

    /// The dedupe key a file is known by: its name and its size.
    static func key(name: String, size: Int64) -> String { name.lowercased() + "|" + String(size) }

    static func size(of url: URL) -> Int64 {
        let v = try? url.resourceValues(forKeys: [.fileSizeKey])
        return Int64(v?.fileSize ?? 0)
    }
}
