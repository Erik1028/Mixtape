import SwiftUI

// The retro look's Lyrics page: a 1995 property-sheet page with Earlier / Later / Search Again push buttons, the
// words in a white sunken list box with the sung line in the navy selection (it jumps from line to line, no glide),
// and a status bar saying what kind of lyrics they are and where they came from ("Synced - LRCLIB"). A tap on a
// timed line plays from it. Also the LCD's scroller, which shows the sung line while there is one.

/// The Lyrics tab's page.
struct RetroLyricsPanel: View {
    @ObservedObject var lyrics: LyricsStore

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            buttonRow
            RetroListBox {
                page
            }
            statusRow
        }
        .lyricsViewer(lyrics)
    }

    private var buttonRow: some View {
        HStack(spacing: 6) {
            RetroTextButton(title: "Earlier", minWidth: 64) { lyrics.nudge(ms: -250) }
                .disabled(!lyrics.canNudge)
                .accessibilityHint("Shows the words a quarter of a second sooner")
            RetroTextButton(title: "Later", minWidth: 64) { lyrics.nudge(ms: 250) }
                .disabled(!lyrics.canNudge)
                .accessibilityHint("Shows the words a quarter of a second later")
            Spacer(minLength: 4)
            RetroTextButton(title: "Search Again", minWidth: 100) { lyrics.searchAgain() }
                .disabled(lyrics.trackID == nil || lyrics.state == .loading)
        }
    }

    @ViewBuilder
    private var page: some View {
        switch lyrics.state {
        case .idle:
            RetroListNote(text: "No song is loaded.")
        case .loading:
            RetroListNote(text: "Searching for lyrics\u{2026}")
        case .none:
            RetroListNote(text: noneText)
        case .offline:
            RetroListNote(text: "The lyrics service could not be reached. Check the connection, then press Search Again.")
        case .found:
            RetroLyricsList(lyrics: lyrics)
                .id(lyrics.trackID ?? "")
        }
    }

    private var noneText: String {
        if lyrics.instrumental { return "This song is an instrumental." }
        if !Prefs.shared.lyricsOnline {
            return "No lyrics in the song file or in an .lrc file beside it. Looking online is turned off in Settings."
        }
        return "No lyrics were found for this song."
    }

    private var statusRow: some View {
        HStack(spacing: 2) {
            RetroStatusCell(text: statusText, flexible: true)
            RetroStatusCell(text: offsetText, flexible: false)
        }
        .frame(height: 20)
    }

    private var statusText: String {
        switch lyrics.state {
        case .idle: return "No song"
        case .loading: return "Searching\u{2026}"
        case .none: return lyrics.instrumental ? "Instrumental" : "No lyrics"
        case .offline: return "Offline"
        case .found:
            let kind = lyrics.synced ? "Synced" : "Not synced"
            guard let source = lyrics.source else { return kind }
            return "\(kind) - \(source.short)"
        }
    }

    private var offsetText: String {
        lyrics.canNudge ? "Sync " + LyricsStore.offsetText(lyrics.offsetMs) : "Sync --"
    }
}

/// The lines in the list box. Its own view, so a new song (or a fresh find) starts it over.
private struct RetroLyricsList: View {
    @ObservedObject var lyrics: LyricsStore

    /// The listener scrolled by hand: the list stays put until this moment.
    @State private var handsOnUntil = Date.distantPast
    /// The first placement has happened.
    @State private var placed = false

    var body: some View {
        let lines = lyrics.lines
        let lit = lyrics.currentIndex
        let synced = lyrics.synced
        ScrollViewReader { proxy in
            ScrollView {
                VStack(spacing: 0) {
                    ForEach(lines.indices, id: \.self) { i in
                        RetroLyricRow(text: shown(lines[i].text, synced: synced), lit: i == lit)
                            .id(i)
                            .onTapGesture { tap(i) }
                            .accessibilityAddTraits(synced ? AccessibilityTraits.isButton : [])
                    }
                }
            }
            .simultaneousGesture(DragGesture(minimumDistance: 6).onChanged { _ in
                handsOnUntil = Date().addingTimeInterval(4)
            })
            .onChange(of: lyrics.currentIndex) { i in
                guard Date() >= handsOnUntil, let i else { return }
                proxy.scrollTo(i, anchor: .center)
            }
            .task(id: handsOnUntil) { await settle(proxy) }
        }
    }

    /// A blank timed line is a pause in the singing (a note); a blank plain line is a gap between verses.
    private func shown(_ text: String, synced: Bool) -> String {
        if !text.isEmpty { return text }
        return synced ? "\u{266A}" : " "
    }

    /// On appearing: to the lit line. After a hand scroll: back to it once the pause is over. Always a jump.
    private func settle(_ proxy: ScrollViewProxy) async {
        let wait = handsOnUntil.timeIntervalSinceNow
        try? await Task.sleep(nanoseconds: UInt64(max(0.05, wait) * 1_000_000_000))
        if Task.isCancelled { return }
        guard !placed || wait > 0 else { return }
        placed = true
        if let i = lyrics.currentIndex {
            proxy.scrollTo(i, anchor: .center)
        }
    }

    private func tap(_ i: Int) {
        guard lyrics.canNudge else { return }
        handsOnUntil = Date()
        lyrics.seek(toLine: i)
    }
}

/// One line of words; the sung one in the navy selection with white text.
struct RetroLyricRow: View {
    let text: String
    let lit: Bool

    var body: some View {
        Text(text)
            .font(Retro.font(13))
            .foregroundColor(lit ? Color.white : Retro.text)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 5)
            .padding(.vertical, 3)
            .frame(maxWidth: .infinity, minHeight: 22, alignment: .leading)
            .background(lit ? Retro.navy : Retro.list)
            .contentShape(Rectangle())
    }
}

/// The LCD's one-line scroller with the lyrics in it: while timed lyrics have a line lit, the LCD shows that line
/// (stepping along like any long LCD text); before the first line, in pauses, and for songs without timed words,
/// it shows the song as before. Drop-in for the deck's RetroMarquee.
struct RetroLCDScroller: View {
    @ObservedObject var lyrics: LyricsStore
    /// What the LCD shows without lyrics ("Artist - Title (3:05)").
    let songText: String
    /// Restarts the song text's scroll (the song's id).
    let songKey: String
    let dim: Bool

    var body: some View {
        Group {
            if showsLine {
                RetroMarquee(text: lyrics.currentLineText, restartKey: lineKey, dim: dim)
            } else {
                RetroMarquee(text: songText, restartKey: songKey, dim: dim)
            }
        }
        .lyricsViewer(lyrics)
    }

    private var showsLine: Bool {
        lyrics.canNudge && !lyrics.currentLineText.trimmingCharacters(in: .whitespaces).isEmpty
    }

    private var lineKey: String {
        "\(lyrics.trackID ?? "")#\(lyrics.currentIndex ?? -1)"
    }
}
