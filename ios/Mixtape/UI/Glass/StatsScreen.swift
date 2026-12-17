import SwiftUI

// The modern look's Listening Stats: a period picker, the listening time and three number tiles, the activity chart
// and the hour-of-day chart (drawn with shapes: Swift Charts is iOS 16), the streaks, the top songs, artists and
// albums with their covers, and a little history. Before anything has been played, a friendly empty page.

/// The page (inside a NavStack: pushed from Settings, or the harness's root for "stats").
struct GlassStatsScreen: View {
    @EnvironmentObject var library: LibraryStore
    @StateObject private var stats = StatsModel()
    @State private var byTime = false
    /// The period to open on (Home's "This Week" opens on 7 Days); nil: the usual one.
    let initialRange: StatsRange?
    @State private var rangeSet = false

    init(initialRange: StatsRange? = nil) {
        self.initialRange = initialRange
    }

    var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                Picker("Period", selection: $stats.range) {
                    ForEach(StatsRange.allCases) { r in
                        Text(r.title).tag(r)
                    }
                }
                .pickerStyle(.segmented)
                content
            }
            .padding(.horizontal, 16)
            .padding(.top, 6)
            .padding(.bottom, 32)
        }
        .background(GlassBackdrop())
        .navigationTitle("Listening Stats")
        .onAppear {
            if !rangeSet, let r = initialRange { stats.range = r }
            rangeSet = true
            stats.attach(library)
        }
        .onChange(of: library.plays.count) { _ in stats.refresh() }
        .onChange(of: library.tracks.count) { _ in stats.refresh() }
    }

    @ViewBuilder private var content: some View {
        if let report = stats.report {
            if report.neverPlayed {
                GlassStatsEmpty()
            } else {
                GlassStatsBody(report: report, byTime: $byTime)
            }
        } else {
            ProgressView()
                .tint(Theme.accent)
                .frame(maxWidth: .infinity)
                .padding(.vertical, 90)
        }
    }
}

private struct GlassStatsBody: View {
    let report: StatsReport
    @Binding var byTime: Bool

    var body: some View {
        VStack(spacing: 16) {
            GlassStatsHero(report: report)
            GlassStatsTiles(report: report)
            if report.isEmpty {
                GlassStatsQuiet(range: report.range)
            } else {
                GlassStatsActivity(report: report)
                GlassStatsHours(report: report)
            }
            GlassStatsStreaks(report: report)
            if !report.isEmpty {
                GlassStatsTopHeader(byTime: $byTime)
                ForEach(StatsKind.allCases) { kind in
                    GlassStatsTopCard(kind: kind, entries: report.top(kind, byTime: byTime), byTime: byTime)
                        .id(kind.rawValue + report.range.rawValue)
                }
                GlassStatsHistory(report: report)
            }
        }
    }
}

// MARK: - Cards

/// A glass card with the page's insets.
private struct GlassStatsCard<Content: View>: View {
    var padding: CGFloat = 16
    var tint: Color? = nil
    @ViewBuilder var content: () -> Content

    var body: some View {
        content()
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .glassSurface(RoundedRectangle(cornerRadius: 22, style: .continuous), tint: tint)
    }
}

/// A card's title row: a small accent symbol, the title, and a note on the right.
private struct GlassStatsCardTitle: View {
    let title: String
    let symbol: String
    var note: String = ""

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: symbol)
                .font(.system(size: 13, weight: .semibold))
                .foregroundColor(Theme.accent)
            Text(title)
                .font(.system(size: 15, weight: .semibold))
                .foregroundColor(Theme.text)
                .lineLimit(1)
            Spacer(minLength: 8)
            if !note.isEmpty {
                Text(note)
                    .font(.system(size: 12))
                    .foregroundColor(Theme.dim)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
            }
        }
    }
}

// MARK: - Big numbers

/// The listening time, large, with how much a day that makes.
private struct GlassStatsHero: View {
    let report: StatsReport

    var body: some View {
        GlassStatsCard(padding: 20, tint: Theme.accentDeep.opacity(0.55)) {
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 7) {
                    Image(systemName: "headphones")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundColor(Theme.accent)
                    Text("LISTENING TIME")
                        .font(.system(size: 11, weight: .semibold))
                        .kerning(0.8)
                        .foregroundColor(Theme.dim)
                }
                GlassStatsDuration(seconds: report.seconds)
                Text(line)
                    .font(.subheadline)
                    .foregroundColor(Theme.dim)
                    .lineLimit(2)
            }
        }
    }

    private var line: String {
        let head = report.range.heading
        guard report.plays > 0 else { return head }
        return head + " \u{00B7} about " + Stats.duration(report.averagePerDay) + " a day"
    }
}

/// "12 h 5 min" with big numbers and small units.
private struct GlassStatsDuration: View {
    let seconds: Double

    var body: some View {
        let minutes = Int((max(0, seconds) / 60).rounded())
        let h = minutes / 60
        let m = minutes % 60
        Group {
            if h == 0 {
                number(String(minutes)) + unit(" min")
            } else if h >= 100 || m == 0 {
                number(Stats.number(h)) + unit(" h")
            } else {
                number(String(h)) + unit(" h ") + number(String(m)) + unit(" min")
            }
        }
        .lineLimit(1)
        .minimumScaleFactor(0.6)
        .accessibilityLabel(Stats.duration(seconds))
    }

    private func number(_ s: String) -> Text {
        Text(s)
            .font(.system(size: 46, weight: .bold, design: .rounded))
            .foregroundColor(Theme.text)
    }

    private func unit(_ s: String) -> Text {
        Text(s)
            .font(.system(size: 20, weight: .semibold, design: .rounded))
            .foregroundColor(Theme.dim)
    }
}

/// Plays, songs and artists.
private struct GlassStatsTiles: View {
    let report: StatsReport

    var body: some View {
        HStack(spacing: 12) {
            GlassStatsTile(value: report.plays, label: report.plays == 1 ? "Play" : "Plays", symbol: "play.fill")
            GlassStatsTile(value: report.songs, label: report.songs == 1 ? "Song" : "Songs", symbol: "music.note")
            GlassStatsTile(value: report.artists, label: report.artists == 1 ? "Artist" : "Artists",
                           symbol: "music.mic")
        }
    }
}

private struct GlassStatsTile: View {
    let value: Int
    let label: String
    let symbol: String

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Image(systemName: symbol)
                .font(.system(size: 13, weight: .semibold))
                .foregroundColor(Theme.accent)
            Text(Stats.number(value))
                .font(.system(size: 26, weight: .bold, design: .rounded))
                .foregroundColor(Theme.text)
                .lineLimit(1)
                .minimumScaleFactor(0.5)
            Text(label)
                .font(.system(size: 12, weight: .medium))
                .foregroundColor(Theme.dim)
                .lineLimit(1)
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .glassSurface(RoundedRectangle(cornerRadius: 18, style: .continuous))
        .accessibilityElement(children: .combine)
    }
}

/// Listening, but none in this range.
private struct GlassStatsQuiet: View {
    let range: StatsRange

    var body: some View {
        GlassStatsCard {
            HStack(spacing: 14) {
                Image(systemName: "moon.zzz.fill")
                    .font(.system(size: 26))
                    .foregroundColor(Theme.faint)
                VStack(alignment: .leading, spacing: 3) {
                    Text("A quiet stretch")
                        .font(.headline)
                        .foregroundColor(Theme.text)
                    Text("Nothing played " + range.phrase + ". Try a longer period.")
                        .font(.subheadline)
                        .foregroundColor(Theme.dim)
                }
            }
        }
    }
}

// MARK: - Charts

/// The plays per day (week, month, year) across the range, the busiest bar lit.
private struct GlassStatsActivity: View {
    let report: StatsReport

    var body: some View {
        let bars = report.bars
        let peak = GlassStatsActivity.peak(bars)
        GlassStatsCard {
            VStack(alignment: .leading, spacing: 12) {
                GlassStatsCardTitle(title: report.step.title, symbol: "chart.bar.fill", note: note(peak))
                GlassStatsBarChart(values: bars.map { Double($0.plays) }, highlight: peak?.id)
                    .frame(height: 132)
                GlassStatsAxis(labels: bars.map(\.label))
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(report.step.title)
        .accessibilityValue(note(peak))
    }

    static func peak(_ bars: [StatsBar]) -> StatsBar? {
        guard let top = bars.max(by: { $0.plays < $1.plays }), top.plays > 0 else { return nil }
        return top
    }

    private func note(_ peak: StatsBar?) -> String {
        guard let p = peak else { return "" }
        return "Peak " + p.title + " \u{00B7} " + Fmt.count(p.plays, "play")
    }
}

/// When the listening happens: 24 bars, midnight to midnight.
private struct GlassStatsHours: View {
    let report: StatsReport

    var body: some View {
        GlassStatsCard {
            VStack(alignment: .leading, spacing: 12) {
                GlassStatsCardTitle(title: "Time of Day", symbol: "clock.fill", note: note)
                GlassStatsBarChart(values: report.hours.map { Double($0) }, highlight: report.peakHour)
                    .frame(height: 96)
                HStack(spacing: 0) {
                    ForEach([0, 6, 12, 18], id: \.self) { h in
                        Text(Stats.hourName(h))
                            .font(.system(size: 11))
                            .foregroundColor(Theme.faint)
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Time of day")
        .accessibilityValue(note)
    }

    private var note: String {
        guard let h = report.peakHour else { return "" }
        return "Mostly around " + Stats.hourName(h)
    }
}

/// Bars from rounded rectangles on a faint grid, rising when the numbers change.
private struct GlassStatsBarChart: View {
    let values: [Double]
    let highlight: Int?

    var body: some View {
        GeometryReader { geo in
            chart(geo.size)
        }
    }

    private func chart(_ size: CGSize) -> some View {
        let n = max(values.count, 1)
        let top = max(values.max() ?? 0, 1)
        let gap: CGFloat = n > 40 ? 1.5 : (n > 16 ? 3 : 6)
        let width = max(1, (size.width - gap * CGFloat(n - 1)) / CGFloat(n))
        return ZStack(alignment: .bottomLeading) {
            VStack(spacing: 0) {
                ForEach(0..<3, id: \.self) { _ in
                    Rectangle()
                        .fill(Theme.line)
                        .frame(height: 0.5)
                    Spacer(minLength: 0)
                }
                Rectangle()
                    .fill(Theme.faint.opacity(0.5))
                    .frame(height: 0.5)
            }
            HStack(alignment: .bottom, spacing: gap) {
                ForEach(values.indices, id: \.self) { i in
                    bar(i, width: width, height: size.height, top: top)
                }
            }
            .frame(width: size.width, height: size.height, alignment: .bottomLeading)
        }
        .frame(width: size.width, height: size.height)
        .animation(Theme.spring, value: values)
    }

    private func bar(_ i: Int, width: CGFloat, height: CGFloat, top: Double) -> some View {
        let v = values[i]
        let h = v > 0 ? max(4, height * CGFloat(v / top)) : 2
        let lit = i == highlight
        let fill = lit
            ? LinearGradient(colors: [Theme.accent, Theme.accent.opacity(0.75)], startPoint: .top, endPoint: .bottom)
            : LinearGradient(colors: [Theme.accent.opacity(v > 0 ? 0.55 : 0.16), Theme.accentDeep.opacity(v > 0 ? 0.65 : 0.16)],
                             startPoint: .top, endPoint: .bottom)
        return RoundedRectangle(cornerRadius: min(width / 2, 4), style: .continuous)
            .fill(fill)
            .frame(width: width, height: h)
    }
}

/// Labels under a bar chart: one under each bar when there are few, else the first, the middle and the last.
private struct GlassStatsAxis: View {
    let labels: [String]

    var body: some View {
        Group {
            if labels.count <= 8 {
                HStack(spacing: 0) {
                    ForEach(labels.indices, id: \.self) { i in
                        Text(labels[i])
                            .lineLimit(1)
                            .minimumScaleFactor(0.7)
                            .frame(maxWidth: .infinity)
                    }
                }
            } else {
                HStack(spacing: 4) {
                    Text(labels.first ?? "")
                    Spacer(minLength: 4)
                    Text(labels[labels.count / 2])
                    Spacer(minLength: 4)
                    Text(labels.last ?? "")
                }
            }
        }
        .font(.system(size: 11))
        .foregroundColor(Theme.faint)
        .accessibilityHidden(true)
    }
}

// MARK: - Streaks

private struct GlassStatsStreaks: View {
    let report: StatsReport

    var body: some View {
        HStack(spacing: 12) {
            GlassStatsStreakTile(symbol: "flame.fill", color: Color.orange, days: report.currentStreak,
                                 label: "Current Streak", note: currentNote)
            GlassStatsStreakTile(symbol: "rosette", color: Theme.star, days: report.longestStreak,
                                 label: "Longest Streak", note: longestNote)
        }
    }

    private var currentNote: String {
        report.currentStreak > 0 ? "Days in a row, up to now" : "Play a song to start one"
    }

    private var longestNote: String {
        guard report.longestStreak > 1, let from = report.longestFrom, let to = report.longestTo else {
            return report.range.heading
        }
        return Stats.dayRange(from, to)
    }
}

private struct GlassStatsStreakTile: View {
    let symbol: String
    let color: Color
    let days: Int
    let label: String
    let note: String

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Image(systemName: symbol)
                    .font(.system(size: 14, weight: .semibold))
                    .foregroundColor(color)
                Text(label)
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundColor(Theme.dim)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
            }
            count
                .lineLimit(1)
                .minimumScaleFactor(0.6)
            Text(note)
                .font(.system(size: 11))
                .foregroundColor(Theme.faint)
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .glassSurface(RoundedRectangle(cornerRadius: 18, style: .continuous))
        .accessibilityElement(children: .combine)
    }

    /// "12 days": the number large, the word small (one Text, so it scales down as one).
    private var count: Text {
        let word: String = days == 1 ? " day" : " days"
        let number = Text(String(days))
            .font(.system(size: 30, weight: .bold, design: .rounded))
            .foregroundColor(Theme.text)
        let unit = Text(word)
            .font(.system(size: 15, weight: .semibold, design: .rounded))
            .foregroundColor(Theme.dim)
        return number + unit
    }
}

// MARK: - Top lists

/// "Top Charts", ranked by plays or by time.
private struct GlassStatsTopHeader: View {
    @Binding var byTime: Bool

    var body: some View {
        HStack(spacing: 12) {
            Text("Top Charts")
                .font(.title3.bold())
                .foregroundColor(Theme.text)
            Spacer(minLength: 8)
            Picker("Rank by", selection: $byTime) {
                Text("Plays").tag(false)
                Text("Time").tag(true)
            }
            .pickerStyle(.segmented)
            .frame(width: 140)
        }
        .padding(.top, 8)
        .padding(.horizontal, 4)
    }
}

/// Top songs, artists or albums: five, and the rest of the ten on request. A tap plays the line.
private struct GlassStatsTopCard: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var player: Player
    let kind: StatsKind
    let entries: [StatsEntry]
    let byTime: Bool
    @State private var expanded = false

    var body: some View {
        let shown = expanded ? entries : Array(entries.prefix(5))
        let best = max(byTime ? (entries.first?.seconds ?? 0) : Double(entries.first?.plays ?? 0), 1)
        GlassStatsCard(padding: 14) {
            VStack(alignment: .leading, spacing: 10) {
                GlassStatsCardTitle(title: kind.title, symbol: kind.symbol)
                ForEach(Array(shown.enumerated()), id: \.element.id) { i, entry in
                    Button {
                        play(entry)
                    } label: {
                        GlassStatsTopRow(rank: i + 1, entry: entry, kind: kind, byTime: byTime,
                                         fraction: (byTime ? entry.seconds : Double(entry.plays)) / best)
                    }
                    .buttonStyle(GlassStatsRowStyle())
                    .contextMenu { menu(entry) }
                }
                if entries.count > 5 {
                    Button {
                        withAnimation(Theme.spring) { expanded.toggle() }
                    } label: {
                        Text(expanded ? "Show Less" : "Show All \(entries.count)")
                            .font(.system(size: 14, weight: .semibold))
                            .foregroundColor(Theme.accent)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 6)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }

    private func ids(_ e: StatsEntry) -> [String] {
        Stats.trackIDs(for: e, kind: kind, in: library)
    }

    private func play(_ e: StatsEntry) {
        let list = ids(e)
        guard !list.isEmpty else {
            app.say("That song is no longer in the library")
            return
        }
        if kind != .songs { player.setShuffle(false) }
        app.play(list)
    }

    @ViewBuilder private func menu(_ e: StatsEntry) -> some View {
        let list = ids(e)
        Button { app.play(list) } label: { Label("Play", systemImage: "play") }
        if kind != .songs {
            Button { app.shufflePlay(list) } label: { Label("Shuffle", systemImage: "shuffle") }
        }
        Button { app.playNext(list) } label: { Label("Play Next", systemImage: "text.insert") }
        Button { app.addToQueue(list) } label: { Label("Add to Queue", systemImage: "text.append") }
        Button { app.askPlaylist(for: list) } label: { Label("Add to Playlist\u{2026}", systemImage: "text.badge.plus") }
    }
}

/// A ranked line: the place, the cover (round for an artist), the name with a bar for its share of the top line's
/// count, and the plays and time.
private struct GlassStatsTopRow: View {
    let rank: Int
    let entry: StatsEntry
    let kind: StatsKind
    let byTime: Bool
    let fraction: Double

    var body: some View {
        HStack(spacing: 12) {
            Text(String(rank))
                .font(.system(size: 15, weight: .bold, design: .rounded).monospacedDigit())
                .foregroundColor(rank <= 3 ? Theme.accent : Theme.faint)
                .frame(width: 22)
            CoverView(trackID: entry.coverID, seed: entry.seed, side: 44, corner: kind == .artists ? 22 : 6)
            VStack(alignment: .leading, spacing: 3) {
                Text(entry.title)
                    .font(.system(size: 15, weight: .semibold))
                    .foregroundColor(Theme.text)
                    .lineLimit(1)
                Text(entry.detail)
                    .font(.system(size: 12))
                    .foregroundColor(Theme.dim)
                    .lineLimit(1)
                GeometryReader { g in
                    Capsule()
                        .fill(Theme.accent.opacity(0.55))
                        .frame(width: max(4, g.size.width * CGFloat(min(1, max(0, fraction)))), height: 3)
                }
                .frame(height: 3)
            }
            Spacer(minLength: 8)
            VStack(alignment: .trailing, spacing: 1) {
                Text(byTime ? Stats.duration(entry.seconds) : Fmt.count(entry.plays, "play"))
                    .font(.system(size: 14, weight: .semibold).monospacedDigit())
                    .foregroundColor(Theme.text)
                    .lineLimit(1)
                Text(byTime ? Fmt.count(entry.plays, "play") : Stats.duration(entry.seconds))
                    .font(.system(size: 11))
                    .foregroundColor(Theme.faint)
                    .lineLimit(1)
            }
            .fixedSize()
        }
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}

/// A row's press: a faint wash.
private struct GlassStatsRowStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .background(
                RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .fill(Color.white.opacity(configuration.isPressed ? 0.08 : 0))
                    .padding(-4)
            )
    }
}

// MARK: - History and the empty page

private struct GlassStatsHistory: View {
    let report: StatsReport

    var body: some View {
        GlassStatsCard {
            VStack(alignment: .leading, spacing: 10) {
                GlassStatsCardTitle(title: "History", symbol: "calendar")
                row("First listen", report.firstListen.map { Stats.moment($0) } ?? "\u{2014}")
                row("Most recent", report.lastListen.map { Stats.moment($0) } ?? "\u{2014}")
                if let day = report.busiestDay {
                    row("Busiest day", day.title + " \u{00B7} " + Fmt.count(day.plays, "play"))
                }
                row("Active days", "\(report.activeDays) of \(report.days)")
                row("Albums", Stats.number(report.albums))
            }
        }
    }

    private func row(_ label: String, _ value: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Text(label)
                .font(.system(size: 14))
                .foregroundColor(Theme.dim)
            Spacer(minLength: 8)
            Text(value)
                .font(.system(size: 14, weight: .medium))
                .foregroundColor(Theme.text)
                .multilineTextAlignment(.trailing)
                .lineLimit(2)
        }
        .accessibilityElement(children: .combine)
    }
}

/// Nothing has been played yet.
private struct GlassStatsEmpty: View {
    var body: some View {
        VStack(spacing: 0) {
            ZStack {
                Circle()
                    .fill(Theme.accent.opacity(0.14))
                    .frame(width: 116, height: 116)
                Image(systemName: "chart.bar.xaxis")
                    .font(.system(size: 46, weight: .light))
                    .foregroundColor(Theme.accent)
            }
            .padding(.bottom, 24)
            Text("No listening yet")
                .font(.title2.bold())
                .foregroundColor(Theme.text)
                .multilineTextAlignment(.center)
            Text("Play some songs and this page fills in: your most played songs, artists and albums, when you listen, and your streaks.")
                .font(.subheadline)
                .foregroundColor(Theme.dim)
                .multilineTextAlignment(.center)
                .padding(.top, 8)
        }
        .padding(.horizontal, 24)
        .padding(.vertical, 70)
        .frame(maxWidth: .infinity)
    }
}
