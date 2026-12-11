import SwiftUI

// The retro look's Statistics: a 1995 property sheet in its own window on the teal desktop. A Period drop-down over
// five tabs - General (group boxes of "Label: value" lines), Top Songs, Top Artists and Top Albums (report-style
// list views with column headings; Plays and Time sort), and Activity (navy bar graphs on white with a grey grid) -
// and an OK button. Square, grey, and nothing moves.

/// The sheet's tabs.
enum RetroStatsTab: Int, CaseIterable, Identifiable {
    case general, songs, artists, albums, activity

    var id: Int { rawValue }

    var title: String {
        switch self {
        case .general: return "General"
        case .songs: return "Top Songs"
        case .artists: return "Top Artists"
        case .albums: return "Top Albums"
        case .activity: return "Activity"
        }
    }

    /// For a narrow phone, where the full captions do not fit in one row.
    var shortTitle: String {
        switch self {
        case .general: return "General"
        case .songs: return "Songs"
        case .artists: return "Artists"
        case .albums: return "Albums"
        case .activity: return "Activity"
        }
    }

    var kind: StatsKind? {
        switch self {
        case .songs: return .songs
        case .artists: return .artists
        case .albums: return .albums
        case .general, .activity: return nil
        }
    }

    /// The tab the window opens on: `-mixStatsTab general|songs|artists|albums|activity` for a screenshot.
    static var initial: RetroStatsTab {
        switch UserDefaults.standard.string(forKey: "mixStatsTab") ?? "" {
        case "songs": return .songs
        case "artists": return .artists
        case "albums": return .albums
        case "activity": return .activity
        default: return .general
        }
    }
}

// MARK: - The window

/// The Statistics window, filling the desktop (the retro root lays it over its own window). `onClose`: OK or the
/// caption's close box.
struct RetroStatsPanel: View {
    let onClose: () -> Void
    @EnvironmentObject var library: LibraryStore
    @StateObject private var stats = StatsModel()
    @State private var tab: RetroStatsTab = .initial

    var body: some View {
        ZStack {
            Retro.desk.ignoresSafeArea()
            window
                .padding(3)
        }
        .transaction { t in t.animation = nil }
        .onAppear { stats.attach(library) }
        .onChange(of: library.plays.count) { _ in stats.refresh() }
        .onChange(of: library.tracks.count) { _ in stats.refresh() }
    }

    private var window: some View {
        VStack(spacing: 0) {
            RetroStatsCaption(onClose: onClose)
            VStack(alignment: .leading, spacing: 8) {
                RetroStatsPeriod(stats: stats)
                VStack(spacing: 0) {
                    RetroStatsTabStrip(selected: tab) { t in tab = t }
                    RetroStatsPage(tab: tab, report: stats.report)
                        .padding(.horizontal, 8)
                        .padding(.top, 8)
                        .padding(.bottom, 8)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(Retro.face)
                        .overlay(RetroPageFrame())
                }
                HStack(spacing: 6) {
                    Spacer(minLength: 0)
                    RetroTextButton(title: "OK", minWidth: 75, action: onClose)
                }
            }
            .padding(8)
        }
        .padding(3)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Retro.face)
        .overlay(RetroBevel(.raised))
    }
}

/// The navy caption: a small bar-graph icon, "Statistics", and the close box.
private struct RetroStatsCaption: View {
    let onClose: () -> Void

    var body: some View {
        HStack(spacing: 5) {
            RetroStatsIcon()
                .frame(width: 16, height: 16)
            Text("Statistics")
                .font(Retro.font(13, bold: true))
                .foregroundColor(.white)
                .lineLimit(1)
            Spacer(minLength: 6)
            Button(action: onClose) {
                RetroCaptionButton(kind: .close)
                    .contentShape(Rectangle())
            }
            .buttonStyle(RetroPlainStyle())
            .accessibilityLabel("Close")
        }
        .padding(.horizontal, 3)
        .frame(height: 20)
        .background(Retro.navy)
    }
}

/// "Period: [Last 30 days v]"
private struct RetroStatsPeriod: View {
    @ObservedObject var stats: StatsModel

    var body: some View {
        HStack(spacing: 6) {
            Text("Period:")
                .font(Retro.font(13))
                .foregroundColor(Retro.text)
            Menu {
                ForEach(StatsRange.allCases) { r in
                    RetroMenus.check(r.heading, r == stats.range) { stats.range = r }
                }
            } label: {
                RetroMenuButtonLabel(title: stats.range.heading)
            }
            .accessibilityLabel("Period")
            .accessibilityValue(stats.range.heading)
            Spacer(minLength: 0)
            if stats.working {
                Text("Counting\u{2026}")
                    .font(Retro.font(12))
                    .foregroundColor(Retro.disabled)
            }
        }
    }
}

/// A 16 x 16 bar graph in the VGA palette (drawn twice as large on the General page).
struct RetroStatsIcon: View {
    static let rows = [
        "................",
        "k..........bbn..",
        "k..........bbn..",
        "k......bbn.bbn..",
        "k......bbn.bbn..",
        "k......bbn.bbn..",
        "k..bbn.bbn.bbn..",
        "k..bbn.bbn.bbn..",
        "k..bbn.bbn.bbn..",
        "k..bbn.bbn.bbn..",
        "k..bbn.bbn.bbn..",
        "k..bbn.bbn.bbn..",
        "k..bbn.bbn.bbn..",
        "k..bbn.bbn.bbn..",
        "kkkkkkkkkkkkkkkk",
        "................",
    ]

    var body: some View {
        let rows = RetroStatsIcon.rows
        Canvas { g, size in
            RetroDraw.icon(g, size, rows)
        }
        .accessibilityHidden(true)
    }
}

// MARK: - Tabs

/// The tab row, the full captions when they fit in one row, the short ones when they do not.
private struct RetroStatsTabStrip: View {
    let selected: RetroStatsTab
    let select: (RetroStatsTab) -> Void

    var body: some View {
        GeometryReader { geo in
            strip(geo.size.width)
        }
        .frame(height: RetroMetrics.tabH + 2)
    }

    private func strip(_ width: CGFloat) -> some View {
        let layout = RetroStatsTabStrip.layout(width)
        let rects = layout.rects
        let titles = layout.titles
        let index = selected.rawValue
        let tabH = RetroMetrics.tabH
        return ZStack(alignment: .topLeading) {
            Canvas { g, size in
                RetroDraw.tabStrip(g, size, rects: rects, selected: index, tabH: tabH)
            }
            ForEach(RetroStatsTab.allCases) { tab in
                RetroTabLabel(title: titles[tab.rawValue], rect: rects[tab.rawValue], on: tab == selected) {
                    select(tab)
                }
            }
        }
        .frame(width: width, height: tabH + 2, alignment: .topLeading)
    }

    /// Where each tab sits: the first of these that fits the width (the last one regardless).
    @MainActor
    static func layout(_ width: CGFloat) -> (titles: [String], rects: [CGRect]) {
        let tries: [(pad: CGFloat, short: Bool)] = [(18, false), (12, false), (18, true), (10, true)]
        var result: (titles: [String], rects: [CGRect]) = ([], [])
        for t in tries {
            let titles = RetroStatsTab.allCases.map { t.short ? $0.shortTitle : $0.title }
            var x: CGFloat = 2
            var rects: [CGRect] = []
            for title in titles {
                let w = RetroMetrics.textWidth(title) + t.pad
                rects.append(CGRect(x: x, y: 2, width: w, height: RetroMetrics.tabH - 2))
                x += w
            }
            result = (titles, rects)
            if x + 4 <= width { break }
        }
        return result
    }
}

/// The page under the tabs.
private struct RetroStatsPage: View {
    let tab: RetroStatsTab
    let report: StatsReport?

    var body: some View {
        if let r = report {
            switch tab {
            case .general:
                RetroStatsGeneral(report: r)
            case .songs:
                RetroStatsTopPage(kind: .songs, report: r)
            case .artists:
                RetroStatsTopPage(kind: .artists, report: r)
            case .albums:
                RetroStatsTopPage(kind: .albums, report: r)
            case .activity:
                RetroStatsActivity(report: r)
            }
        } else {
            RetroListNote(text: "Counting\u{2026}")
        }
    }
}

// MARK: - General

private struct RetroStatsGeneral: View {
    let report: StatsReport

    var body: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 10) {
                    RetroStatsIcon()
                        .frame(width: 32, height: 32)
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Listening statistics")
                            .font(Retro.font(13, bold: true))
                        Text(period)
                            .font(Retro.font(12))
                            .lineLimit(2)
                    }
                    .foregroundColor(Retro.text)
                }
                RetroStatsRule()
                RetroGroupBox(title: "Listening") {
                    VStack(alignment: .leading, spacing: 3) {
                        RetroStatsRow(label: "Plays:", value: Stats.number(report.plays))
                        RetroStatsRow(label: "Listening time:", value: Stats.duration(report.seconds))
                        RetroStatsRow(label: "Songs:", value: Stats.number(report.songs))
                        RetroStatsRow(label: "Artists:", value: Stats.number(report.artists))
                        RetroStatsRow(label: "Albums:", value: Stats.number(report.albums))
                        RetroStatsRow(label: "Active days:", value: "\(report.activeDays) of \(report.days)")
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                RetroGroupBox(title: "Streaks") {
                    VStack(alignment: .leading, spacing: 3) {
                        RetroStatsRow(label: "Current streak:", value: days(report.currentStreak))
                        RetroStatsRow(label: "Longest streak:", value: longest)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                RetroGroupBox(title: "History") {
                    VStack(alignment: .leading, spacing: 3) {
                        RetroStatsRow(label: "First listen:", value: report.firstListen.map { Stats.moment($0) } ?? "Never")
                        RetroStatsRow(label: "Most recent:", value: report.lastListen.map { Stats.moment($0) } ?? "Never")
                        RetroStatsRow(label: "Busiest day:", value: busiest)
                        RetroStatsRow(label: "Favorite hour:", value: report.peakHour.map { Stats.hourName($0) } ?? "None")
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .padding(.bottom, 2)
        }
    }

    private var period: String {
        guard let first = report.firstDay else { return report.range.heading }
        return report.range.heading + " (" + Stats.dayRange(first, report.now) + ")"
    }

    private func days(_ n: Int) -> String {
        Fmt.count(n, "day")
    }

    private var longest: String {
        guard report.longestStreak > 1, let from = report.longestFrom, let to = report.longestTo else {
            return days(report.longestStreak)
        }
        return days(report.longestStreak) + " (" + Stats.dayRange(from, to) + ")"
    }

    private var busiest: String {
        guard let d = report.busiestDay else { return "None" }
        return d.title + " (" + Fmt.count(d.plays, "play") + ")"
    }
}

/// "Label:   value", the label in a fixed column.
struct RetroStatsRow: View {
    let label: String
    let value: String

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Text(label)
                .font(Retro.font(12))
                .frame(width: 104, alignment: .leading)
            Text(value)
                .font(Retro.font(12))
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .foregroundColor(Retro.text)
        .accessibilityElement(children: .combine)
    }
}

/// An etched line across the page.
private struct RetroStatsRule: View {
    var body: some View {
        VStack(spacing: 0) {
            Retro.shadow.frame(height: 1)
            Retro.hi.frame(height: 1)
        }
        .accessibilityHidden(true)
    }
}

// MARK: - Top lists

/// A list view in report style. A tap selects a line; a tap on the selected one plays it. The Plays and Time
/// headings sort.
private struct RetroStatsTopPage: View {
    let kind: StatsKind
    let report: StatsReport
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @State private var byTime = false
    @State private var selected: String?

    var body: some View {
        let entries = report.top(kind, byTime: byTime)
        VStack(alignment: .leading, spacing: 6) {
            Text(kind.sentence + " " + report.range.phrase + ". Tap Plays or Time to sort.")
                .font(Retro.font(12))
                .foregroundColor(Retro.text)
                .fixedSize(horizontal: false, vertical: true)
            GeometryReader { geo in
                list(entries, width: geo.size.width - 4)
                    .padding(2)
                    .frame(width: geo.size.width, height: geo.size.height, alignment: .topLeading)
                    .background(Retro.list)
                    .overlay(RetroBevel(.sunken))
            }
        }
    }

    private func list(_ entries: [StatsEntry], width: CGFloat) -> some View {
        let cols = RetroStatsColumns(width: width)
        return VStack(spacing: 0) {
            HStack(spacing: 0) {
                RetroStatsHeaderCell(title: "#", width: cols.rank, trailing: true)
                RetroStatsHeaderCell(title: kind.nameColumn, width: cols.name)
                RetroStatsHeaderCell(title: kind.detailColumn, width: cols.detail)
                RetroStatsHeaderCell(title: "Plays", width: cols.plays, trailing: true) { byTime = false }
                RetroStatsHeaderCell(title: "Time", width: cols.time, trailing: true) { byTime = true }
            }
            if entries.isEmpty {
                RetroListNote(text: "Nothing played " + report.range.phrase + ".")
            } else {
                ScrollView {
                    LazyVStack(spacing: 0) {
                        ForEach(Array(entries.enumerated()), id: \.element.id) { i, e in
                            row(i, e, cols)
                        }
                    }
                }
            }
        }
    }

    private func row(_ i: Int, _ e: StatsEntry, _ cols: RetroStatsColumns) -> some View {
        let on = selected == e.id
        return HStack(spacing: 0) {
            Text(String(i + 1))
                .padding(.trailing, 4)
                .frame(width: cols.rank, alignment: .trailing)
            HStack(spacing: 4) {
                CoverView(trackID: e.coverID, seed: e.seed, side: 16, corner: 0)
                Text(e.title)
                    .lineLimit(1)
            }
            .padding(.leading, 4)
            .frame(width: cols.name, alignment: .leading)
            Text(e.detail)
                .lineLimit(1)
                .padding(.leading, 4)
                .frame(width: cols.detail, alignment: .leading)
            Text(Stats.number(e.plays))
                .lineLimit(1)
                .padding(.trailing, 4)
                .frame(width: cols.plays, alignment: .trailing)
            Text(Fmt.time(e.seconds))
                .lineLimit(1)
                .padding(.trailing, 4)
                .frame(width: cols.time, alignment: .trailing)
        }
        .font(Retro.font(12).monospacedDigit())
        .foregroundColor(on ? Color.white : Retro.text)
        .frame(height: 20)
        .background(on ? Retro.navy : Retro.list)
        .contentShape(Rectangle())
        .onTapGesture { tap(e) }
        .contextMenu { RetroMenus.songs(Stats.trackIDs(for: e, kind: kind, in: library), app) }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
        .accessibilityHint("Tap again to play")
    }

    private func tap(_ e: StatsEntry) {
        guard selected == e.id else {
            selected = e.id
            return
        }
        let ids = Stats.trackIDs(for: e, kind: kind, in: library)
        if ids.isEmpty {
            app.say("That song is no longer in the library")
        } else {
            app.play(ids)
        }
    }
}

/// The list view's column widths for a given inner width: rank, name, detail, plays, time.
struct RetroStatsColumns {
    let rank: CGFloat = 26
    let plays: CGFloat = 42
    let time: CGFloat = 58
    let name: CGFloat
    let detail: CGFloat

    init(width: CGFloat) {
        let flex = max(80, floor(width) - 26 - 42 - 58)
        name = floor(flex * 0.58)
        detail = flex - floor(flex * 0.58)
    }
}

/// A list view's column heading: a raised button face; one that sorts sinks while pressed.
struct RetroStatsHeaderCell: View {
    let title: String
    let width: CGFloat
    var trailing = false
    var action: (() -> Void)? = nil

    var body: some View {
        if let action = action {
            Button(action: action) { label }
                .buttonStyle(RetroButtonStyle())
                .accessibilityHint("Sorts the list")
        } else {
            label
                .background(Retro.face)
                .overlay(RetroBevel(.raised))
                .accessibilityAddTraits(.isHeader)
        }
    }

    private var label: some View {
        Text(title)
            .font(Retro.font(12))
            .foregroundColor(Retro.text)
            .lineLimit(1)
            .padding(.horizontal, 4)
            .frame(width: max(1, width), height: 20, alignment: trailing ? .trailing : .leading)
    }
}

// MARK: - Activity

private struct RetroStatsActivity: View {
    let report: StatsReport

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            RetroGroupBox(title: report.step.title) {
                VStack(alignment: .leading, spacing: 4) {
                    RetroStatsGraph(values: report.bars.map { $0.plays }, labels: report.bars.map(\.label))
                        .frame(maxHeight: .infinity)
                    Text(busiest)
                        .font(Retro.font(12))
                        .foregroundColor(Retro.text)
                        .lineLimit(1)
                }
            }
            RetroGroupBox(title: "Time of day") {
                VStack(alignment: .leading, spacing: 4) {
                    RetroStatsGraph(values: report.hours, labels: Stats.hourNames, marks: [0, 6, 12, 18])
                        .frame(height: 112)
                    Text(report.peakHour.map { "Most plays around " + Stats.hourName($0) + "." } ?? "No plays yet.")
                        .font(Retro.font(12))
                        .foregroundColor(Retro.text)
                        .lineLimit(1)
                }
            }
        }
    }

    private var busiest: String {
        let peak = report.bars.max(by: { $0.plays < $1.plays })
        guard let p = peak, p.plays > 0 else { return "Nothing played " + report.range.phrase + "." }
        return "Busiest: " + p.title + " (" + Fmt.count(p.plays, "play") + ")"
    }
}

/// A 1995 bar graph: the scale on the left, a sunken white plot with a light grey grid and navy bars on a black
/// base line, and labels under it (`marks`: which ones; nil: all of eight or fewer, else first, middle and last).
struct RetroStatsGraph: View {
    let values: [Int]
    let labels: [String]
    var marks: [Int]? = nil

    var body: some View {
        let top = RetroStatsGraph.scaleTop(values.max() ?? 0)
        let v = values
        VStack(alignment: .leading, spacing: 2) {
            HStack(alignment: .top, spacing: 3) {
                VStack(alignment: .trailing, spacing: 0) {
                    Text(String(top))
                    Spacer(minLength: 0)
                    Text(String(top / 2))
                    Spacer(minLength: 0)
                    Text("0")
                }
                .font(Retro.font(10))
                .foregroundColor(Retro.text)
                .lineLimit(1)
                .frame(width: RetroStatsGraph.scaleWidth, alignment: .trailing)
                .padding(.vertical, -3)
                Canvas { g, size in
                    RetroStatsDraw.graph(g, size, values: v, top: top)
                }
                .padding(2)
                .background(Retro.list)
                .overlay(RetroBevel(.sunken))
            }
            axis
                .padding(.leading, RetroStatsGraph.scaleWidth + 5)
                .padding(.trailing, 2)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Bar graph")
        .accessibilityValue("Highest \(values.max() ?? 0)")
    }

    static let scaleWidth: CGFloat = 26

    @ViewBuilder private var axis: some View {
        Group {
            if let marks = marks {
                HStack(spacing: 0) {
                    ForEach(marks, id: \.self) { i in
                        Text(labels.indices.contains(i) ? labels[i] : "")
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
            } else if labels.count <= 8 {
                HStack(spacing: 0) {
                    ForEach(labels.indices, id: \.self) { i in
                        Text(labels[i])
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
        .font(Retro.font(10))
        .foregroundColor(Retro.text)
        .lineLimit(1)
        .minimumScaleFactor(0.7)
    }

    /// A round, even top for the scale (so its middle mark is a whole number): 4, 6, 8, 10, 20, 30, 40, 50, 60, 80…
    static func scaleTop(_ highest: Int) -> Int {
        guard highest > 4 else { return 4 }
        var p = 1
        while p * 10 <= highest { p *= 10 }
        for m in [1, 2, 3, 4, 5, 6, 8, 10] {
            let c = m * p
            if c >= highest && c % 2 == 0 { return c }
        }
        return 10 * p
    }
}

/// The graph's drawing, in whole points (a Canvas calls it).
enum RetroStatsDraw {
    static func graph(_ g: GraphicsContext, _ size: CGSize, values: [Int], top: Int) {
        let w = floor(size.width), h = floor(size.height)
        guard w > 8, h > 8, top > 0 else { return }
        // the grid: quarters both ways, light grey on the white
        for k in 1..<4 {
            RetroDraw.rect(g, 0, floor(h * CGFloat(k) / 4), w, 1, Retro.face)
            RetroDraw.rect(g, floor(w * CGFloat(k) / 4), 0, 1, h, Retro.face)
        }
        let n = values.count
        if n > 0 {
            let slot = w / CGFloat(n)
            let gap: CGFloat = slot >= 6 ? max(1, floor(slot * 0.25)) : (slot >= 3 ? 1 : 0)
            var bars = Path()
            for (i, v) in values.enumerated() where v > 0 {
                let x0 = floor(CGFloat(i) * slot)
                let x1 = floor(CGFloat(i + 1) * slot)
                let bw = max(1, x1 - x0 - gap)
                let bh = max(1, floor((h - 1) * CGFloat(min(v, top)) / CGFloat(top)))
                bars.addRect(CGRect(x: x0 + floor(gap / 2), y: h - 1 - bh, width: bw, height: bh))
            }
            g.fill(bars, with: .color(Retro.navy))
        }
        // the base line
        RetroDraw.rect(g, 0, h - 1, w, 1, Retro.text)
    }
}
