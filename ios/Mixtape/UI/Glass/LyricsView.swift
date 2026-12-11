import SwiftUI
import UIKit

// The modern look's lyrics: shown inside Now Playing in place of the cover. Big bold lines; the one being sung is
// bright and the rest are dimmed; the list glides to keep that line about a third from the top. Tap a line to play
// from it. Scrolling by hand stops the following for four seconds. Lyrics without times are plain scrolling text.

extension View {
    /// Marks a view that shows the lyrics' lit line (either look): the store follows the playhead only while one
    /// is on screen.
    func lyricsViewer(_ lyrics: LyricsStore) -> some View {
        self
            .onAppear { lyrics.attachViewer() }
            .onDisappear { lyrics.detachViewer() }
    }
}

/// The lyrics panel. Fills the frame it is given (Now Playing gives it the cover's place); its own ground is
/// clear, so the song's blurred cover shows through.
struct GlassLyricsPanel: View {
    @ObservedObject var lyrics: LyricsStore

    var body: some View {
        VStack(spacing: 4) {
            content
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            if lyrics.state == .found {
                GlassLyricsFooter(lyrics: lyrics)
            }
        }
        .lyricsViewer(lyrics)
    }

    @ViewBuilder
    private var content: some View {
        switch lyrics.state {
        case .idle:
            GlassLyricsMessage(symbol: "music.note", title: "Nothing Playing",
                               detail: "Play a song to see its words here.")
        case .loading:
            VStack(spacing: 12) {
                ProgressView()
                    .tint(Theme.accent)
                Text("Looking for lyrics\u{2026}")
                    .font(.subheadline.weight(.semibold))
                    .foregroundColor(Theme.dim)
            }
        case .none:
            GlassLyricsMessage(symbol: lyrics.instrumental ? "pianokeys" : "text.quote",
                               title: lyrics.instrumental ? "Instrumental" : "No Lyrics",
                               detail: noneDetail,
                               button: "Search Again",
                               action: { lyrics.searchAgain() })
        case .offline:
            GlassLyricsMessage(symbol: "wifi.slash", title: "Can\u{2019}t Reach LRCLIB",
                               detail: "There are no lyrics for this song on the phone, and the lyrics service could not be reached. Check the connection and try again.",
                               button: "Try Again",
                               action: { lyrics.searchAgain() })
        case .found:
            if lyrics.synced {
                GlassSyncedLyrics(lyrics: lyrics)
                    .id(lyrics.trackID ?? "")
            } else {
                GlassPlainLyrics(lines: lyrics.lines)
                    .id(lyrics.trackID ?? "")
            }
        }
    }

    private var noneDetail: String {
        if lyrics.instrumental { return "This song has no words." }
        if !Prefs.shared.lyricsOnline {
            return "None in the song file or in an .lrc beside it. Looking online is off in Settings."
        }
        return "None in the song file, in an .lrc beside it, or on LRCLIB."
    }
}

// MARK: - Timed lyrics

/// The timed lines. Its own view, so a new song (or a fresh find) starts it over: placed at the lit line at once,
/// then gliding from line to line.
private struct GlassSyncedLyrics: View {
    @ObservedObject var lyrics: LyricsStore

    /// The listener scrolled by hand: following waits until this moment.
    @State private var handsOnUntil = Date.distantPast
    /// The first placement (no glide) has happened.
    @State private var placed = false

    var body: some View {
        let lines = lyrics.lines
        let lit = lyrics.currentIndex
        GeometryReader { geo in
            ScrollViewReader { proxy in
                ScrollView(.vertical, showsIndicators: false) {
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(lines.indices, id: \.self) { i in
                            GlassLyricLine(text: lines[i].text, lit: i == lit, passed: lit.map { i < $0 } ?? false)
                                .id(i)
                                .onTapGesture { tap(i) }
                                .accessibilityAddTraits(.isButton)
                                .accessibilityHint("Plays from this line")
                        }
                    }
                    // room above the first line and below the last, so either can sit a third of the way down
                    .padding(.top, geo.size.height * 0.30)
                    .padding(.bottom, geo.size.height * 0.62)
                }
                .simultaneousGesture(DragGesture(minimumDistance: 8).onChanged { _ in
                    handsOnUntil = Date().addingTimeInterval(4)
                })
                .onChange(of: lyrics.currentIndex) { i in
                    guard Date() >= handsOnUntil else { return }
                    withAnimation(.spring(response: 0.6, dampingFraction: 0.92)) { bring(proxy, to: i) }
                }
                .task(id: handsOnUntil) { await settle(proxy) }
            }
        }
        .mask(GlassLyricsFade())
    }

    /// The lit line a third of the way down (the first line while none is lit yet).
    private func bring(_ proxy: ScrollViewProxy, to i: Int?) {
        guard !lyrics.lines.isEmpty else { return }
        proxy.scrollTo(min(i ?? 0, lyrics.lines.count - 1), anchor: UnitPoint(x: 0.5, y: 0.3))
    }

    /// On appearing: straight to the lit line. After a hand scroll: back to it, gently, once the pause is over.
    private func settle(_ proxy: ScrollViewProxy) async {
        let wait = handsOnUntil.timeIntervalSinceNow
        try? await Task.sleep(nanoseconds: UInt64(max(0.05, wait) * 1_000_000_000))
        if Task.isCancelled { return }
        if !placed {
            placed = true
            bring(proxy, to: lyrics.currentIndex)
        } else if wait > 0 {
            withAnimation(.easeInOut(duration: 0.6)) { bring(proxy, to: lyrics.currentIndex) }
        }
    }

    private func tap(_ i: Int) {
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        // a tap is a request to follow again from there (the glide comes from the line change)
        handsOnUntil = Date()
        lyrics.seek(toLine: i)
    }
}

/// One timed line: the lit one full white and full size, the rest dimmed and a touch smaller (lines already sung
/// a little dimmer than those to come). A blank line is a pause in the singing and shows a note.
private struct GlassLyricLine: View {
    let text: String
    let lit: Bool
    let passed: Bool

    var body: some View {
        Text(text.isEmpty ? "\u{266A}" : text)
            .font(.system(size: 26, weight: .bold))
            .foregroundColor(lit ? Theme.text : Color.white.opacity(passed ? 0.26 : 0.36))
            .multilineTextAlignment(.leading)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            .scaleEffect(lit ? 1 : 0.95, anchor: .leading)
            .padding(.vertical, 8)
            .contentShape(Rectangle())
            .animation(.easeOut(duration: 0.3), value: lit)
    }
}

// MARK: - Plain lyrics

/// Lyrics without times: the words as one calm scrolling text, nothing lit.
private struct GlassPlainLyrics: View {
    let lines: [LyricLine]

    var body: some View {
        ScrollView(.vertical, showsIndicators: false) {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(lines.indices, id: \.self) { i in
                    Text(lines[i].text.isEmpty ? " " : lines[i].text)
                        .font(.system(size: 20, weight: .semibold))
                        .foregroundColor(Theme.text.opacity(0.88))
                        .fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .padding(.vertical, 28)
        }
        .mask(GlassLyricsFade())
    }
}

/// The top and bottom edges fade out, so lines slide in and out of view rather than being cut.
private struct GlassLyricsFade: View {
    var body: some View {
        LinearGradient(gradient: Gradient(stops: [
            Gradient.Stop(color: Color.clear, location: 0),
            Gradient.Stop(color: Color.black, location: 0.12),
            Gradient.Stop(color: Color.black, location: 0.84),
            Gradient.Stop(color: Color.clear, location: 1),
        ]), startPoint: .top, endPoint: .bottom)
    }
}

// MARK: - Footer and menu

/// Where the words came from, the sync nudge when there is one, and the small menu.
private struct GlassLyricsFooter: View {
    @ObservedObject var lyrics: LyricsStore

    var body: some View {
        HStack(spacing: 8) {
            Text(lyrics.sourceLabel)
                .font(.caption.weight(.semibold))
                .foregroundColor(Theme.dim)
                .lineLimit(1)
            if lyrics.canNudge && lyrics.offsetMs != 0 {
                Text(LyricsStore.offsetText(lyrics.offsetMs))
                    .font(Font.caption.monospacedDigit().weight(.semibold))
                    .foregroundColor(Theme.accent)
                    .accessibilityLabel("Sync offset " + LyricsStore.offsetText(lyrics.offsetMs))
            }
            Spacer(minLength: 0)
            optionsMenu
        }
        .frame(height: 34)
    }

    private var optionsMenu: some View {
        Menu {
            Section(lyrics.sourceLabel) {
                if lyrics.canNudge {
                    Button {
                        nudge(-250)
                    } label: {
                        Label("Sync Earlier (\u{2212}0.25 s)", systemImage: "minus.circle")
                    }
                    .modifier(GlassMenuStaysOpen())
                    Button {
                        nudge(250)
                    } label: {
                        Label("Sync Later (+0.25 s)", systemImage: "plus.circle")
                    }
                    .modifier(GlassMenuStaysOpen())
                    if lyrics.offsetMs != 0 {
                        Button {
                            lyrics.resetOffset()
                        } label: {
                            Label("Reset Sync", systemImage: "arrow.counterclockwise")
                        }
                    }
                }
            }
            Divider()
            Button {
                lyrics.searchAgain()
            } label: {
                Label("Search Again", systemImage: "arrow.clockwise")
            }
        } label: {
            Image(systemName: "ellipsis")
                .font(.system(size: 14, weight: .semibold))
                .foregroundColor(Color.white)
                .frame(width: 32, height: 32)
                .contentShape(Circle())
                .glassSurface(Circle(), interactive: true)
        }
        .accessibilityLabel("Lyrics options")
    }

    private func nudge(_ ms: Int) {
        UISelectionFeedbackGenerator().selectionChanged()
        lyrics.nudge(ms: ms)
    }
}

/// The sync items keep the menu open, so a few taps in a row nudge further (iOS 17; before, it closes each time).
private struct GlassMenuStaysOpen: ViewModifier {
    @ViewBuilder
    func body(content: Content) -> some View {
        if #available(iOS 17.0, *) {
            content.menuActionDismissBehavior(.disabled)
        } else {
            content
        }
    }
}

// MARK: - Messages

/// Loading aside, every state without words: a symbol, a title, a line of detail and, where it helps, a button.
private struct GlassLyricsMessage: View {
    let symbol: String
    let title: String
    let detail: String
    var button: String? = nil
    var action: () -> Void = {}

    var body: some View {
        VStack(spacing: 10) {
            Image(systemName: symbol)
                .font(.system(size: 34, weight: .semibold))
                .foregroundColor(Theme.dim)
                .accessibilityHidden(true)
            Text(title)
                .font(.title3.weight(.bold))
                .foregroundColor(Theme.text)
            Text(detail)
                .font(.subheadline)
                .foregroundColor(Theme.dim)
                .multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
            if let button {
                Button(action: action) {
                    Label(button, systemImage: "arrow.clockwise")
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(Theme.text)
                        .padding(.horizontal, 18)
                        .frame(height: 40)
                        .contentShape(Capsule())
                        .glassSurface(Capsule(), interactive: true)
                }
                .buttonStyle(PressStyle())
                .padding(.top, 6)
            }
        }
        .padding(.horizontal, 20)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}
