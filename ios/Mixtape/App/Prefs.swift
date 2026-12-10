import SwiftUI

/// Volume levelling: off, per song (every song as loud as the next), or per album (an album keeps its own quiet and
/// loud songs, and albums match each other).
enum Levelling: String, CaseIterable, Identifiable, Codable {
    case off, track, album
    var id: String { rawValue }
    var title: String {
        switch self {
        case .off: return "Off"
        case .track: return "Song"
        case .album: return "Album"
        }
    }
}

/// The listener's settings that are not the look or the equalizer (those keep their own keys). Saved in UserDefaults
/// as they change. Shared by both looks' settings pages and read by the player, the lyrics and the cover finder.
@MainActor
final class Prefs: ObservableObject {
    static let shared = Prefs()

    /// The next song starts on the exact sample the last one ends (albums that run on, live records). On by default.
    @Published var gapless: Bool { didSet { save("gapless", gapless) } }
    /// Seconds the end of one song and the start of the next overlap, 0 = off. 1...12. Never between songs of the same
    /// album played in order (those stay gapless).
    @Published var crossfade: Double { didSet { save("crossfade", crossfade) } }
    @Published var levelling: Levelling { didSet { save("levelling", levelling.rawValue) } }
    /// Measure the loudness of songs whose files carry no ReplayGain / Sound Check tag (in the background, once).
    @Published var measureLoudness: Bool { didSet { save("measureLoudness", measureLoudness) } }
    /// Look lyrics up online (LRCLIB) when the file has none and no .lrc lies beside it.
    @Published var lyricsOnline: Bool { didSet { save("lyricsOnline", lyricsOnline) } }
    /// Look covers up online (Apple's music search, then MusicBrainz / Cover Art Archive) for albums without one.
    @Published var coversOnline: Bool { didSet { save("coversOnline", coversOnline) } }

    private init() {
        let d = UserDefaults.standard
        gapless = d.object(forKey: "mix.pref.gapless") as? Bool ?? true
        crossfade = min(12, max(0, d.object(forKey: "mix.pref.crossfade") as? Double ?? 0))
        levelling = Levelling(rawValue: d.string(forKey: "mix.pref.levelling") ?? "") ?? .track
        measureLoudness = d.object(forKey: "mix.pref.measureLoudness") as? Bool ?? true
        lyricsOnline = d.object(forKey: "mix.pref.lyricsOnline") as? Bool ?? true
        coversOnline = d.object(forKey: "mix.pref.coversOnline") as? Bool ?? true
    }

    private func save(_ key: String, _ value: Any) {
        UserDefaults.standard.set(value, forKey: "mix.pref." + key)
    }
}
