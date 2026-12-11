import SwiftUI

// The retro look's Options dialog (View ▸ Options…): a 1995 property sheet with two pages. Playback holds gapless
// playback, the crossfade trackbar and volume levelling (radio buttons, and the loudness measuring behind them);
// Online holds the lyrics and cover look-ups and "Find Missing Covers Now". OK, Cancel and Apply work the way they
// did then: nothing changes until OK or Apply. Square, grey, and nothing moves.

/// The Options dialog's pages.
enum RetroOptionsTab: Int, CaseIterable, Identifiable {
    case playback, online

    var id: Int { rawValue }

    var title: String {
        switch self {
        case .playback: return "Playback"
        case .online: return "Online"
        }
    }

    /// The page the dialog opens on: the first, or the one the simulator job asks for (-mixOptionsTab online).
    static var initial: RetroOptionsTab {
        UserDefaults.standard.string(forKey: "mixOptionsTab") == "online" ? .online : .playback
    }
}

/// The settings the dialog edits, kept apart from Prefs until OK or Apply.
struct RetroOptionsDraft: Equatable {
    var gapless: Bool
    var crossfade: Double
    var levelling: Levelling
    var measureLoudness: Bool
    var lyricsOnline: Bool
    var coversOnline: Bool

    @MainActor
    init(_ p: Prefs) {
        gapless = p.gapless
        crossfade = p.crossfade
        levelling = p.levelling
        measureLoudness = p.measureLoudness
        lyricsOnline = p.lyricsOnline
        coversOnline = p.coversOnline
    }

    /// Writes what changed (only that, so nothing that stayed the same is saved or reacted to again).
    @MainActor
    func apply(to p: Prefs) {
        if p.gapless != gapless { p.gapless = gapless }
        if p.crossfade != crossfade { p.crossfade = crossfade }
        if p.levelling != levelling { p.levelling = levelling }
        if p.measureLoudness != measureLoudness { p.measureLoudness = measureLoudness }
        if p.lyricsOnline != lyricsOnline { p.lyricsOnline = lyricsOnline }
        if p.coversOnline != coversOnline { p.coversOnline = coversOnline }
    }
}

// MARK: - The dialog

/// The Options dialog, over the main window (which takes no taps while it is up). `onClose`: OK, Cancel or the
/// caption's close box.
struct RetroOptionsPanel: View {
    let onClose: () -> Void
    @EnvironmentObject var prefs: Prefs
    @State private var tab: RetroOptionsTab = .initial
    /// The edited settings (nil until the dialog first appears: then a copy of Prefs).
    @State private var draft: RetroOptionsDraft?

    var body: some View {
        ZStack {
            // modal: a tap beside the dialog does nothing, as it did on the desktop
            Color.clear
                .contentShape(Rectangle())
                .ignoresSafeArea()
                .onTapGesture {}
                .accessibilityHidden(true)
            dialog
                .frame(maxWidth: 360)
                .padding(.horizontal, 8)
        }
        .transaction { t in t.animation = nil }
        .onAppear {
            if draft == nil { draft = RetroOptionsDraft(prefs) }
        }
    }

    private var current: RetroOptionsDraft { draft ?? RetroOptionsDraft(prefs) }
    private var changed: Bool { current != RetroOptionsDraft(prefs) }

    private func edit(_ change: (inout RetroOptionsDraft) -> Void) {
        var d = current
        change(&d)
        draft = d
    }

    private func apply() {
        current.apply(to: prefs)
    }

    private var dialog: some View {
        VStack(spacing: 0) {
            RetroDialogCaption(title: "Options", close: onClose)
            VStack(alignment: .leading, spacing: 8) {
                VStack(spacing: 0) {
                    RetroOptionsTabStrip(selected: tab) { t in tab = t }
                    page
                        .padding(.horizontal, 8)
                        .padding(.top, 8)
                        .padding(.bottom, 10)
                        .frame(maxWidth: .infinity, alignment: .topLeading)
                        .background(Retro.face)
                        .overlay(RetroPageFrame())
                }
                buttons
            }
            .padding(8)
        }
        .padding(3)
        .background(Retro.face)
        .overlay(RetroBevel(.raised))
    }

    @ViewBuilder
    private var page: some View {
        switch tab {
        case .playback: playbackPage
        case .online: onlinePage
        }
    }

    private var buttons: some View {
        HStack(spacing: 6) {
            Spacer(minLength: 0)
            RetroTextButton(title: "OK", minWidth: 72) {
                apply()
                onClose()
            }
            RetroTextButton(title: "Cancel", minWidth: 72, action: onClose)
            RetroTextButton(title: "Apply", minWidth: 72) { apply() }
                .disabled(!changed)
        }
    }

    // MARK: Pages

    private var playbackPage: some View {
        let d = current
        return VStack(alignment: .leading, spacing: 10) {
            RetroGroupBox(title: "Between songs") {
                VStack(alignment: .leading, spacing: 2) {
                    RetroCheckBox(title: "Gapless playback", on: d.gapless) { edit { $0.gapless.toggle() } }
                    RetroOptionsCrossfade(seconds: d.crossfade) { s in edit { $0.crossfade = s } }
                    RetroOptionsNote(text: "Songs of one album played in order are never crossfaded.")
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            RetroGroupBox(title: "Volume levelling") {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(Levelling.allCases) { l in
                        RetroRadioButton(title: RetroOptionsPanel.levellingTitle(l), on: d.levelling == l) {
                            edit { $0.levelling = l }
                        }
                    }
                    RetroCheckBox(title: "Measure songs without levelling tags", on: d.measureLoudness) {
                        edit { $0.measureLoudness.toggle() }
                    }
                    RetroOptionsLoudnessStatus()
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }

    private var onlinePage: some View {
        let d = current
        return VStack(alignment: .leading, spacing: 10) {
            RetroGroupBox(title: "Lyrics") {
                VStack(alignment: .leading, spacing: 2) {
                    RetroCheckBox(title: "Look up lyrics online", on: d.lyricsOnline) {
                        edit { $0.lyricsOnline.toggle() }
                    }
                    RetroOptionsNote(text: "From LRCLIB (lrclib.net), for songs with no words of their own.")
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            RetroGroupBox(title: "Covers") {
                VStack(alignment: .leading, spacing: 4) {
                    RetroCheckBox(title: "Look up missing covers online", on: d.coversOnline) {
                        edit { $0.coversOnline.toggle() }
                    }
                    RetroOptionsNote(text: "Album and artist names are sent to Apple's music search and MusicBrainz.")
                    RetroOptionsCovers()
                        .padding(.top, 4)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }

    static func levellingTitle(_ l: Levelling) -> String {
        switch l {
        case .off: return "Off"
        case .track: return "By song"
        case .album: return "By album"
        }
    }
}

// MARK: - Pieces

/// The dialog's two tabs.
private struct RetroOptionsTabStrip: View {
    let selected: RetroOptionsTab
    let select: (RetroOptionsTab) -> Void

    var body: some View {
        let rects = RetroOptionsTabStrip.rects()
        let index = selected.rawValue
        let tabH = RetroMetrics.tabH
        ZStack(alignment: .topLeading) {
            Canvas { g, size in
                RetroDraw.tabStrip(g, size, rects: rects, selected: index, tabH: tabH)
            }
            ForEach(RetroOptionsTab.allCases) { tab in
                RetroTabLabel(title: tab.title, rect: rects[tab.rawValue], on: tab == selected) {
                    select(tab)
                }
            }
        }
        .frame(maxWidth: .infinity)
        .frame(height: tabH + 2)
    }

    static func rects() -> [CGRect] {
        var x: CGFloat = 2
        var out: [CGRect] = []
        for tab in RetroOptionsTab.allCases {
            let w = RetroMetrics.textWidth(tab.title) + 18
            out.append(CGRect(x: x, y: 2, width: w, height: RetroMetrics.tabH - 2))
            x += w
        }
        return out
    }
}

/// "Crossfade: [----|------] 6 s": whole seconds, 0 (Off) to 12.
private struct RetroOptionsCrossfade: View {
    let seconds: Double
    let setSeconds: (Double) -> Void

    private static let thumb = CGSize(width: 11, height: 20)

    var body: some View {
        let thumb = RetroOptionsCrossfade.thumb
        HStack(spacing: 6) {
            Text("Crossfade:")
                .font(Retro.font(13))
                .foregroundColor(Retro.text)
            GeometryReader { geo in
                RetroHTrack(frac: min(1, max(0, seconds / 12)), thumb: thumb, groove: 4, enabled: true)
                    .contentShape(Rectangle())
                    .gesture(DragGesture(minimumDistance: 0).onChanged { value in
                        let f = RetroDraw.fraction(at: value.location.x, width: geo.size.width, thumb: thumb.width)
                        setSeconds((f * 12).rounded())
                    })
            }
            .frame(height: 24)
            Text(label)
                .font(Retro.font(13))
                .foregroundColor(Retro.text)
                .lineLimit(1)
                .frame(width: 34, alignment: .trailing)
        }
        .frame(height: 28)
        .accessibilityElement()
        .accessibilityLabel("Crossfade")
        .accessibilityValue(seconds < 0.5 ? "Off" : "\(Int(seconds.rounded())) seconds")
        .accessibilityAdjustableAction { direction in
            switch direction {
            case .increment: setSeconds(min(12, seconds.rounded() + 1))
            case .decrement: setSeconds(max(0, seconds.rounded() - 1))
            @unknown default: break
            }
        }
    }

    private var label: String {
        seconds < 0.5 ? "Off" : "\(Int(seconds.rounded())) s"
    }
}

/// A 1995 option button (a round one: one of a group is chosen).
private struct RetroRadioButton: View {
    let title: String
    let on: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                RetroRadioMark(on: on)
                    .frame(width: 12, height: 12)
                Text(title)
                    .font(Retro.font(13))
                    .foregroundColor(Retro.text)
            }
            .padding(.vertical, 5)
            .contentShape(Rectangle())
        }
        .buttonStyle(RetroPlainStyle())
        .accessibilityAddTraits(traits)
    }

    private var traits: AccessibilityTraits {
        on ? [.isSelected] : []
    }
}

private struct RetroRadioMark: View {
    let on: Bool

    var body: some View {
        let lit = on
        Canvas { g, _ in
            RetroRadioDraw.draw(g, on: lit)
        }
    }
}

/// The option button's 12 x 12 picture, a point a pixel: a sunken ring (grey and black on the top left, white and
/// light grey on the bottom right) around a white well, and the black dot when chosen.
enum RetroRadioDraw {
    private static let ring = [
        "....gggg....",
        "..ggkkkkgg..",
        ".gkkwwwwklw.",
        ".gkwwwwwwlw.",
        "gkwwwwwwwwlw",
        "gkwwwwwwwwlw",
        "gkwwwwwwwwlw",
        "gkwwwwwwwwlw",
        ".gkwwwwwwlw.",
        ".gllwwwwllw.",
        "..wwllllww..",
        "....wwww....",
    ]

    private static let dot = [
        ".kk.",
        "kkkk",
        "kkkk",
        ".kk.",
    ]

    static func draw(_ g: GraphicsContext, on: Bool) {
        paint(g, ring, x: 0, y: 0)
        if on { paint(g, dot, x: 4, y: 4) }
    }

    private static func paint(_ g: GraphicsContext, _ rows: [String], x ox: CGFloat, y oy: CGFloat) {
        var paths: [Character: Path] = [:]
        for (y, row) in rows.enumerated() {
            for (x, ch) in row.enumerated() where ch != "." {
                paths[ch, default: Path()].addRect(CGRect(x: ox + CGFloat(x), y: oy + CGFloat(y), width: 1, height: 1))
            }
        }
        for (ch, path) in paths {
            g.fill(path, with: .color(color(ch)))
        }
    }

    private static func color(_ ch: Character) -> Color {
        switch ch {
        case "g": return Retro.shadow
        case "k": return Retro.dark
        case "l": return Retro.faceLight
        default: return Retro.hi
        }
    }
}

/// A line of small print under a setting.
private struct RetroOptionsNote: View {
    let text: String

    var body: some View {
        Text(text)
            .font(Retro.font(12))
            .foregroundColor(Retro.text)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.leading, 19)
    }
}

/// How far the loudness measuring has got, or how many songs it still has to do.
private struct RetroOptionsLoudnessStatus: View {
    @EnvironmentObject var loud: LoudnessScanner
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        Text(text)
            .font(Retro.font(12))
            .foregroundColor(Retro.text)
            .lineLimit(2)
            .padding(.leading, 19)
            .padding(.top, 2)
    }

    private var text: String {
        if loud.isRunning { return loud.status.isEmpty ? "Measuring loudness\u{2026}" : loud.status }
        let waiting = loud.waiting(in: library)
        return waiting == 0 ? "Every song has a level." : Fmt.count(waiting, "song") + " not measured yet."
    }
}

/// "Find Missing Covers Now" and what the cover finder is doing.
private struct RetroOptionsCovers: View {
    @EnvironmentObject var covers: CoverFetcher
    @EnvironmentObject var library: LibraryStore

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            RetroTextButton(title: "Find Missing Covers Now") { covers.findNow(library) }
                .disabled(covers.isRunning)
            if !status.isEmpty {
                Text(status)
                    .font(Retro.font(12))
                    .foregroundColor(Retro.text)
                    .lineLimit(2)
            }
        }
    }

    private var status: String {
        if covers.isRunning { return covers.status.isEmpty ? "Looking for covers\u{2026}" : covers.status }
        return covers.status
    }
}
