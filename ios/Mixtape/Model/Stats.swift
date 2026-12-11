import Foundation
import Combine

// The Stats pages' numbers, worked out from the listening log (LibraryStore.plays: one PlayEvent per counted listen)
// and the songs. Pure arithmetic over copies of the two arrays, so it runs off the main thread (the log keeps up to
// 50 000 listens); StatsModel hands each result to the screen that asked.

// MARK: - Ranges and kinds

/// The stretch of time a stats page covers.
enum StatsRange: String, CaseIterable, Identifiable {
    case week, month, year, all

    var id: String { rawValue }

    /// The modern picker's words.
    var title: String {
        switch self {
        case .week: return "7 Days"
        case .month: return "30 Days"
        case .year: return "This Year"
        case .all: return "All Time"
        }
    }

    /// A heading ("Last 30 days"), also the retro drop-down's item.
    var heading: String {
        switch self {
        case .week: return "Last 7 days"
        case .month: return "Last 30 days"
        case .year: return "This year"
        case .all: return "All time"
        }
    }

    /// The end of a sentence: "Nothing played in the last 7 days."
    var phrase: String {
        switch self {
        case .week: return "in the last 7 days"
        case .month: return "in the last 30 days"
        case .year: return "this year"
        case .all: return "so far"
        }
    }

    /// Midnight of the first day the range covers; nil: from the first listen on.
    func firstDay(now: Date, calendar cal: Calendar) -> Date? {
        let today = cal.startOfDay(for: now)
        switch self {
        case .week: return cal.date(byAdding: .day, value: -6, to: today) ?? today
        case .month: return cal.date(byAdding: .day, value: -29, to: today) ?? today
        case .year: return cal.dateInterval(of: .year, for: now)?.start ?? today
        case .all: return nil
        }
    }
}

/// What a top list ranks.
enum StatsKind: String, CaseIterable, Identifiable {
    case songs, artists, albums

    var id: String { rawValue }

    var title: String {
        switch self {
        case .songs: return "Top Songs"
        case .artists: return "Top Artists"
        case .albums: return "Top Albums"
        }
    }

    var symbol: String {
        switch self {
        case .songs: return "music.note"
        case .artists: return "music.mic"
        case .albums: return "square.stack.fill"
        }
    }

    /// The retro list view's first text column.
    var nameColumn: String {
        switch self {
        case .songs: return "Song"
        case .artists: return "Artist"
        case .albums: return "Album"
        }
    }

    /// The retro list view's second text column (what `StatsEntry.detail` holds).
    var detailColumn: String {
        switch self {
        case .songs, .albums: return "Artist"
        case .artists: return "Songs"
        }
    }

    /// "The songs you played most"
    var sentence: String {
        switch self {
        case .songs: return "The songs you played most"
        case .artists: return "The artists you played most"
        case .albums: return "The albums you played most"
        }
    }
}

/// How long one bar of the activity chart is: a day for a month or less, then weeks, months, years.
enum StatsStep {
    case day, week, month, year

    var title: String {
        switch self {
        case .day: return "Plays per Day"
        case .week: return "Plays per Week"
        case .month: return "Plays per Month"
        case .year: return "Plays per Year"
        }
    }

    var component: Calendar.Component {
        switch self {
        case .day: return .day
        case .week: return .weekOfYear
        case .month: return .month
        case .year: return .year
        }
    }
}

// MARK: - The result

/// One line of a top list: a song (id = the song's id), an artist (id = the artist's name, lowercased) or an
/// album (id = its albumKey, the same id LibraryStore's Album has).
struct StatsEntry: Identifiable, Hashable {
    let id: String
    let title: String
    /// A song's or an album's artist; an artist's "12 songs".
    let detail: String
    /// A song with a cover to show (nil: the generated one from `seed`).
    let coverID: String?
    let seed: String
    let plays: Int
    let seconds: Double
}

/// One bar of a chart: a day, a week, a month or a year (ids count up from 0, left to right).
struct StatsBar: Identifiable, Hashable {
    let id: Int
    let start: Date
    /// Under the bar ("Mon", "Nov 12", "Mar", "2025").
    let label: String
    /// In a sentence ("Tue, Nov 12", "Week of Nov 10", "March 2025").
    let title: String
    let plays: Int
    let seconds: Double
}

/// Everything a stats page shows for one range.
struct StatsReport {
    var range: StatsRange
    var now: Date
    /// Midnight of the range's first day (for all time: the day of the first listen).
    var firstDay: Date?
    var plays = 0
    /// Listening time, seconds.
    var seconds: Double = 0
    /// Different songs, artists and albums played.
    var songs = 0
    var artists = 0
    var albums = 0
    /// Days with at least one listen, and the days the range spans up to today.
    var activeDays = 0
    var days = 0
    /// Listens in the whole log (0: nothing was ever played, the pages' empty state).
    var everPlays = 0
    var topSongs: [StatsEntry] = []
    var topArtists: [StatsEntry] = []
    var topAlbums: [StatsEntry] = []
    var songsByTime: [StatsEntry] = []
    var artistsByTime: [StatsEntry] = []
    var albumsByTime: [StatsEntry] = []
    /// The activity chart: `bars` of `step` each, from the range's first day to today.
    var step: StatsStep = .day
    var bars: [StatsBar] = []
    /// One bar per day of the range (at most the last ten years).
    var daily: [StatsBar] = []
    /// Listens by hour of the day, 0 (midnight) ... 23.
    var hours = [Int](repeating: 0, count: 24)
    /// Days in a row with a listen, up to today (or yesterday: a streak is alive until a whole day goes by).
    var currentStreak = 0
    /// The most days in a row within the range, and which days.
    var longestStreak = 0
    var longestFrom: Date?
    var longestTo: Date?
    var firstListen: Date?
    var lastListen: Date?
    var busiestDay: StatsBar?
    var peakHour: Int?

    var isEmpty: Bool { plays == 0 }
    var neverPlayed: Bool { everPlays == 0 }
    /// Listening time per day of the range.
    var averagePerDay: Double { days > 0 ? seconds / Double(days) : 0 }

    func top(_ kind: StatsKind, byTime: Bool) -> [StatsEntry] {
        switch kind {
        case .songs: return byTime ? songsByTime : topSongs
        case .artists: return byTime ? artistsByTime : topArtists
        case .albums: return byTime ? albumsByTime : topAlbums
        }
    }
}

// MARK: - Working it out

enum Stats {
    /// How many lines a top list keeps.
    static let topCount = 10

    /// The harness's made-up listening: with `-mixDemoPlays 1` (or `-mixScreen stats` / `retroStats`) the stats
    /// pages read `seedDemoPlays` instead of the real log, so the CI screenshots have something to show.
    static let demoMode: Bool = {
        let d = UserDefaults.standard
        let screen = d.string(forKey: "mixScreen") ?? ""
        return d.bool(forKey: "mixDemoPlays") || screen == "stats" || screen == "retroStats"
    }()

    /// The range a stats page opens on: `-mixStatsRange week|month|year|all` for a screenshot, else 30 days.
    static let initialRange: StatsRange = StatsRange(rawValue: UserDefaults.standard.string(forKey: "mixStatsRange") ?? "") ?? .month

    /// The numbers for `range`, from the songs and the log (oldest first, as the library keeps it; any order works).
    /// A listen without its own length counts the song's length (builds before the log kept one); a listen of a
    /// song since deleted counts toward the totals but not the top lists.
    static func compute(tracks: [Track], plays: [PlayEvent], range: StatsRange, now: Date = Date(),
                        calendar: Calendar = Calendar.current) -> StatsReport {
        let cal = calendar
        var report = StatsReport(range: range, now: now)
        let today = cal.startOfDay(for: now)
        let rangeStart = range.firstDay(now: now, calendar: cal)

        var byID: [String: Track] = [:]
        byID.reserveCapacity(tracks.count)
        for t in tracks { byID[t.id] = t }

        var songTally: [String: StatsTally] = [:]
        var artistTally: [String: StatsGroupTally] = [:]
        var albumTally: [String: StatsGroupTally] = [:]
        var dayTally: [Date: StatsTally] = [:]
        var everDays = Set<Date>()
        var hours = [Int](repeating: 0, count: 24)
        var firstEver: Date?
        // the log is in time order, so most listens fall on the day before them: the day is worked out once per day
        var dayStart = Date.distantPast
        var dayEnd = Date.distantPast

        for e in plays {
            if !(e.at >= dayStart && e.at < dayEnd) {
                dayStart = cal.startOfDay(for: e.at)
                dayEnd = nextDay(dayStart, cal)
            }
            let day = dayStart
            everDays.insert(day)
            if let f = firstEver, f <= e.at {} else { firstEver = e.at }
            if let s = rangeStart, e.at < s { continue }

            let song = byID[e.trackID]
            let secs = e.seconds > 0 ? e.seconds : (song?.duration ?? 0)
            report.plays += 1
            report.seconds += secs
            songTally[e.trackID, default: StatsTally()].add(secs)
            dayTally[day, default: StatsTally()].add(secs)
            let h = cal.component(.hour, from: e.at)
            if h >= 0 && h < 24 { hours[h] += 1 }
            if let f = report.firstListen, f <= e.at {} else { report.firstListen = e.at }
            if let l = report.lastListen, l >= e.at {} else { report.lastListen = e.at }

            if let t = song {
                artistTally[t.displayArtist.lowercased(), default: StatsGroupTally(title: t.displayArtist, detail: "",
                                                                                   seed: t.displayAlbum)].add(t, secs)
                albumTally[t.albumKey, default: StatsGroupTally(title: t.displayAlbum, detail: t.albumOwner,
                                                               seed: t.displayAlbum)].add(t, secs)
            }
        }

        report.everPlays = plays.count
        report.songs = songTally.count
        report.artists = artistTally.count
        report.albums = albumTally.count
        report.activeDays = dayTally.count
        report.hours = hours
        if report.plays > 0, let peak = hours.indices.max(by: { hours[$0] < hours[$1] }) {
            report.peakHour = peak
        }

        // top lists
        var songEntries: [StatsEntry] = []
        songEntries.reserveCapacity(songTally.count)
        for (id, tally) in songTally {
            guard let t = byID[id] else { continue }
            songEntries.append(StatsEntry(id: id, title: t.displayTitle, detail: t.displayArtist, coverID: t.coverID,
                                          seed: t.album.isEmpty ? t.displayTitle : t.album, plays: tally.plays,
                                          seconds: tally.seconds))
        }
        let artistEntries = artistTally.map { key, g in
            StatsEntry(id: key, title: g.title, detail: Fmt.count(g.songs.count, "song"), coverID: g.coverID,
                       seed: g.seed, plays: g.plays, seconds: g.seconds)
        }
        let albumEntries = albumTally.map { key, g in
            StatsEntry(id: key, title: g.title, detail: g.detail, coverID: g.coverID, seed: g.seed, plays: g.plays,
                       seconds: g.seconds)
        }
        report.topSongs = ranked(songEntries, byTime: false)
        report.songsByTime = ranked(songEntries, byTime: true)
        report.topArtists = ranked(artistEntries, byTime: false)
        report.artistsByTime = ranked(artistEntries, byTime: true)
        report.topAlbums = ranked(albumEntries, byTime: false)
        report.albumsByTime = ranked(albumEntries, byTime: true)

        // the days the range spans
        let firstDay: Date
        if let s = rangeStart {
            firstDay = s
        } else if let f = firstEver {
            firstDay = min(cal.startOfDay(for: f), today)
        } else {
            firstDay = today
        }
        report.firstDay = firstDay
        let span = max(1, (cal.dateComponents([.day], from: firstDay, to: today).day ?? 0) + 1)
        report.days = span

        // one bar a day
        let dayLabel = formatter(span <= 7 ? "EEE" : "MMMd", cal)
        let dayTitle = formatter("EEEMMMd", cal)
        var daily: [StatsBar] = []
        var d = span > 3660 ? cal.startOfDay(for: cal.date(byAdding: .day, value: -3659, to: today) ?? firstDay) : firstDay
        while d <= today && daily.count < 3700 {
            let tally = dayTally[d] ?? StatsTally()
            daily.append(StatsBar(id: daily.count, start: d, label: dayLabel.string(from: d),
                                  title: dayTitle.string(from: d), plays: tally.plays, seconds: tally.seconds))
            d = nextDay(d, cal)
        }
        report.daily = daily
        if let busiest = daily.max(by: { $0.plays < $1.plays }), busiest.plays > 0 {
            report.busiestDay = busiest
        }

        // the chart's bars: days for a month or less, then weeks, months, years
        let step: StatsStep = span <= 31 ? .day : (span <= 371 ? .week : (span <= 1830 ? .month : .year))
        report.step = step
        if step == .day {
            report.bars = daily
        } else {
            report.bars = buckets(step, from: firstDay, to: today, days: dayTally, cal)
        }

        // streaks
        var best = 0
        var bestFrom: Date?
        var bestTo: Date?
        var run = 0
        var runFrom: Date?
        var previous: Date?
        for day in dayTally.keys.sorted() {
            if let p = previous, nextDay(p, cal) == day {
                run += 1
            } else {
                run = 1
                runFrom = day
            }
            if run > best {
                best = run
                bestFrom = runFrom
                bestTo = day
            }
            previous = day
        }
        report.longestStreak = best
        report.longestFrom = bestFrom
        report.longestTo = bestTo

        var current = 0
        var back = everDays.contains(today) ? today : previousDay(today, cal)
        while everDays.contains(back) && current < 100_000 {
            current += 1
            back = previousDay(back, cal)
        }
        report.currentStreak = current
        return report
    }

    /// Most plays first (ties: more time), or most time first (ties: more plays); then by name.
    private static func ranked(_ list: [StatsEntry], byTime: Bool) -> [StatsEntry] {
        let sorted = list.sorted { a, b in
            if byTime {
                if a.seconds != b.seconds { return a.seconds > b.seconds }
                if a.plays != b.plays { return a.plays > b.plays }
            } else {
                if a.plays != b.plays { return a.plays > b.plays }
                if a.seconds != b.seconds { return a.seconds > b.seconds }
            }
            let c = a.title.localizedStandardCompare(b.title)
            if c != .orderedSame { return c == .orderedAscending }
            return a.id < b.id
        }
        return Array(sorted.prefix(topCount))
    }

    /// Weeks, months or years from the one holding `from` to the one holding `to`, each with its days' listens.
    private static func buckets(_ step: StatsStep, from: Date, to: Date, days: [Date: StatsTally],
                                _ cal: Calendar) -> [StatsBar] {
        func start(_ d: Date) -> Date { cal.dateInterval(of: step.component, for: d)?.start ?? d }
        var sums: [Date: StatsTally] = [:]
        for (day, tally) in days { sums[start(day), default: StatsTally()].merge(tally) }

        let label: DateFormatter
        let title: DateFormatter
        var prefix = ""
        switch step {
        case .day, .week:
            label = formatter("MMMd", cal)
            title = formatter("MMMd", cal)
            prefix = step == .week ? "Week of " : ""
        case .month:
            let yearsApart = cal.component(.year, from: from) != cal.component(.year, from: to)
            label = formatter(yearsApart ? "MMMyy" : "MMM", cal)
            title = formatter("MMMMy", cal)
        case .year:
            label = formatter("y", cal)
            title = formatter("y", cal)
        }

        var out: [StatsBar] = []
        var b = start(from)
        let last = start(to)
        while b <= last && out.count < 400 {
            let tally = sums[b] ?? StatsTally()
            out.append(StatsBar(id: out.count, start: b, label: label.string(from: b),
                                title: prefix + title.string(from: b), plays: tally.plays, seconds: tally.seconds))
            guard let next = cal.date(byAdding: step.component, value: 1, to: b) else { break }
            let n = start(next)
            if n <= b { break }
            b = n
        }
        return out
    }

    /// Midnight of the next day (by way of 26 hours, so a day that is 23 or 25 hours long still lands right).
    private static func nextDay(_ day: Date, _ cal: Calendar) -> Date {
        cal.startOfDay(for: day.addingTimeInterval(26 * 3600))
    }

    private static func previousDay(_ day: Date, _ cal: Calendar) -> Date {
        cal.startOfDay(for: day.addingTimeInterval(-2 * 3600))
    }

    private static func formatter(_ template: String, _ cal: Calendar) -> DateFormatter {
        let f = DateFormatter()
        f.calendar = cal
        f.timeZone = cal.timeZone
        f.locale = Locale.current
        f.setLocalizedDateFormatFromTemplate(template)
        return f
    }

    // MARK: Words

    /// "45 min", "12 h 5 min", "312 h"
    static func duration(_ seconds: Double) -> String {
        let m = Int((max(0, seconds) / 60).rounded())
        if m < 60 { return "\(m) min" }
        let h = m / 60
        if h >= 100 || m % 60 == 0 { return "\(h) h" }
        return "\(h) h \(m % 60) min"
    }

    /// The hours of the day the way the phone writes them ("9 PM", "21"), 0 ... 23 (made once: charts ask often).
    static let hourNames: [String] = {
        let cal = Calendar.current
        let f = formatter("j", cal)
        let base = cal.startOfDay(for: Date())
        return (0..<24).map { h in
            let at = cal.date(bySettingHour: h, minute: 0, second: 0, of: base) ?? base
            return f.string(from: at)
        }
    }()

    static func hourName(_ hour: Int) -> String {
        hourNames[max(0, min(23, hour))]
    }

    /// "Nov 3 – 17, 2026"
    static func dayRange(_ from: Date, _ to: Date) -> String {
        let f = DateIntervalFormatter()
        f.dateStyle = .medium
        f.timeStyle = .none
        return f.string(from: from, to: to)
    }

    /// "Dec 11, 2026"
    static func day(_ date: Date) -> String {
        date.formatted(date: .abbreviated, time: .omitted)
    }

    /// "Dec 11, 2026 at 9:41 PM"
    static func moment(_ date: Date) -> String {
        date.formatted(date: .abbreviated, time: .shortened)
    }

    /// "1,234"
    static func number(_ n: Int) -> String {
        NumberFormatter.localizedString(from: NSNumber(value: n), number: .decimal)
    }

    // MARK: Playing a line

    /// What playing a top-list line plays: the song; the album in its order; the artist's songs in the library.
    @MainActor
    static func trackIDs(for entry: StatsEntry, kind: StatsKind, in library: LibraryStore) -> [String] {
        switch kind {
        case .songs:
            return library.track(entry.id) == nil ? [] : [entry.id]
        case .albums:
            return library.album(entry.id)?.trackIDs ?? []
        case .artists:
            let key = entry.id
            return library.tracks.filter { $0.displayArtist.lowercased() == key }.map(\.id)
        }
    }

    // MARK: Demo listening (CI)

    /// About 300 made-up listens over the last 60 days, from the songs in the library: the same every run (a fixed
    /// seed, songs in title order), with favourites, evening peaks, busier weekends, a streak running up to today
    /// and a longer one before it. The library's own log is never touched: StatsModel reads these instead of it in
    /// `demoMode`.
    @MainActor
    static func seedDemoPlays(_ library: LibraryStore, now: Date = Date(),
                              calendar: Calendar = Calendar.current) -> [PlayEvent] {
        let songs = library.tracks
        guard !songs.isEmpty else { return [] }
        var dice = StatsDemoDice(seed: 0x4D49_5854_4150_45)

        // the first songs (in title order) come up most: a gentle falling curve
        var songEdges: [Double] = []
        var songSum = 0.0
        for i in songs.indices {
            songSum += 1 / pow(Double(i) + 1.6, 0.85)
            songEdges.append(songSum)
        }
        // a little at breakfast and lunch, most in the evening
        let hourWeights: [Double] = [1, 0.3, 0, 0, 0, 0, 0.5, 3, 6, 4, 2, 2, 5, 4, 2, 2, 3, 6, 8, 9, 10, 9, 6, 3]
        var hourEdges: [Double] = []
        var hourSum = 0.0
        for w in hourWeights {
            hourSum += w
            hourEdges.append(hourSum)
        }
        func pick(_ edges: [Double], _ total: Double, _ u: Double) -> Int {
            let x = u * total
            return edges.firstIndex(where: { $0 > x }) ?? (edges.count - 1)
        }

        let today = calendar.startOfDay(for: now)
        // days without music: they break the 60 days into streaks (0 = today, so the current streak is 10 days)
        let restDays: Set<Int> = [10, 26, 27, 41, 48, 55]
        var events: [PlayEvent] = []
        for back in 0..<60 where !restDays.contains(back) {
            guard let day = calendar.date(byAdding: .day, value: -back, to: today) else { continue }
            let weekday = calendar.component(.weekday, from: day)
            let weekend = weekday == 1 || weekday == 7
            let count = 3 + dice.below(5) + (weekend ? 2 : 0)
            for _ in 0..<count {
                let song = songs[pick(songEdges, songSum, dice.unit())]
                let hour = pick(hourEdges, hourSum, dice.unit())
                var at = day.addingTimeInterval(Double(hour * 3600 + dice.below(3600)))
                if at > now { at = now.addingTimeInterval(-Double(60 + dice.below(5 * 3600))) }
                let length = song.duration > 0 ? song.duration : 200
                let heard = (length * (0.7 + 0.3 * dice.unit())).rounded()
                events.append(PlayEvent(trackID: song.id, at: at, seconds: heard))
            }
        }
        events.sort { $0.at < $1.at }
        return events
    }
}

/// A count and a time.
struct StatsTally {
    var plays = 0
    var seconds: Double = 0

    mutating func add(_ secs: Double) {
        plays += 1
        seconds += secs
    }

    mutating func merge(_ other: StatsTally) {
        plays += other.plays
        seconds += other.seconds
    }
}

/// An artist's or an album's listens, with the songs heard and a cover to show.
struct StatsGroupTally {
    let title: String
    let detail: String
    let seed: String
    var plays = 0
    var seconds: Double = 0
    var coverID: String?
    var songs = Set<String>()

    init(title: String, detail: String, seed: String) {
        self.title = title
        self.detail = detail
        self.seed = seed
    }

    mutating func add(_ t: Track, _ secs: Double) {
        plays += 1
        seconds += secs
        songs.insert(t.id)
        if coverID == nil, t.hasArtwork { coverID = t.id }
    }
}

/// A small fixed-seed generator (a 64-bit LCG), so the demo log comes out the same on every run.
private struct StatsDemoDice {
    var state: UInt64

    init(seed: UInt64) { state = seed }

    mutating func next() -> UInt64 {
        state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
        return state >> 33
    }

    mutating func below(_ n: Int) -> Int {
        n <= 0 ? 0 : Int(next() % UInt64(n))
    }

    mutating func unit() -> Double {
        Double(next() % 1_000_000) / 1_000_000
    }
}

// MARK: - The model the screens keep

/// The numbers for one stats screen, worked out off the main thread whenever the range changes or the screen asks
/// (the log grew, songs came or went). Each screen keeps its own as a @StateObject and calls `attach` on appear.
@MainActor
final class StatsModel: ObservableObject {
    @Published var range: StatsRange = Stats.initialRange {
        didSet { if range != oldValue { refresh() } }
    }
    /// nil until the first result is in.
    @Published private(set) var report: StatsReport?
    @Published private(set) var working = false

    private weak var library: LibraryStore?
    private var generation = 0
    private var demo: [PlayEvent] = []
    private var demoSongs = -1

    func attach(_ library: LibraryStore) {
        self.library = library
        refresh()
    }

    func refresh() {
        guard let library = library else { return }
        let tracks = library.tracks
        let plays: [PlayEvent]
        if Stats.demoMode {
            // made once per library size (the harness's first launch imports while the page is up)
            if demoSongs != tracks.count {
                demo = Stats.seedDemoPlays(library)
                demoSongs = tracks.count
            }
            plays = demo
        } else {
            plays = library.plays
        }
        let range = self.range
        let now = Date()
        generation += 1
        let ticket = generation
        working = true
        Task {
            let made = await Task.detached(priority: .userInitiated) {
                Stats.compute(tracks: tracks, plays: plays, range: range, now: now)
            }.value
            // a newer request (another range, more listens) wins
            guard ticket == self.generation else { return }
            self.report = made
            self.working = false
        }
    }
}
