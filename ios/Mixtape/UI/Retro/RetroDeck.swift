import SwiftUI

// The deck: a sunken black LCD (status mark, the big time, the analyzer, a stepped scroller that shows the sung
// line of timed lyrics, the format cells and the sleep timer's mark), the seek and volume trackbars, and a row of
// square push buttons.

/// The top half of the retro window.
struct RetroDeck: View {
    var body: some View {
        VStack(spacing: 5) {
            RetroLCD()
            RetroSeekRow()
            RetroTransport()
        }
    }
}

/// What the LCD's status mark shows.
enum RetroPlayState {
    case playing, paused, stopped
}

// MARK: - LCD

struct RetroLCD: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var player: Player
    @EnvironmentObject var nav: RetroNav

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(alignment: .center, spacing: 6) {
                RetroStatusMark(state: state)
                    .frame(width: 12, height: 14)
                RetroLCDTime()
                RetroSpectrumView()
                    .frame(maxWidth: .infinity)
                    .frame(height: 32)
            }
            .frame(height: 38)
            RetroLCDScroller(lyrics: app.lyrics, songText: scrollText, songKey: player.currentID ?? "",
                             dim: !player.isPlaying)
                .frame(height: 17)
            RetroLCDInfo()
                .frame(height: 15)
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 6)
        .background(Retro.lcd)
        .overlay(RetroBevel(.sunken))
    }

    private var state: RetroPlayState {
        if player.isPlaying { return .playing }
        if player.current == nil || nav.stopped { return .stopped }
        return .paused
    }

    private var scrollText: String {
        guard let t = player.current else { return "Mixtape - no song loaded" }
        return "\(t.displayArtist) - \(t.displayTitle) (\(Fmt.time(t.duration)))"
    }
}

/// Play triangle, pause bars or stop square, lit green.
struct RetroStatusMark: View {
    let state: RetroPlayState

    var body: some View {
        RetroGlyph(kind: kind)
            .fill(Retro.lcdText)
            .accessibilityLabel(label)
    }

    private var kind: RetroGlyphKind {
        switch state {
        case .playing: return .lcdPlay
        case .paused: return .lcdPause
        case .stopped: return .lcdStop
        }
    }

    private var label: String {
        switch state {
        case .playing: return "Playing"
        case .paused: return "Paused"
        case .stopped: return "Stopped"
        }
    }
}

/// The big time. A tap switches between elapsed and remaining ("-2:13").
struct RetroLCDTime: View {
    @EnvironmentObject var clock: PlaybackClock
    @EnvironmentObject var player: Player
    @AppStorage("mix.retro.remaining") private var remaining = false

    var body: some View {
        Text(label)
            .font(Retro.lcdFont(30))
            .foregroundColor(player.isPlaying ? Retro.lcdText : RetroLCDTone.paused)
            .lineLimit(1)
            .minimumScaleFactor(0.6)
            .frame(width: RetroMetrics.lcdTimeChar * 6 + 2, alignment: .trailing)
            .contentShape(Rectangle())
            .onTapGesture { remaining.toggle() }
            .accessibilityElement()
            .accessibilityLabel(remaining ? "Time remaining" : "Time elapsed")
            .accessibilityValue(label)
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { remaining.toggle() }
    }

    private var label: String {
        guard player.current != nil else { return "--:--" }
        if remaining { return "-" + Fmt.time(max(0, clock.duration - clock.position)) }
        return Fmt.time(clock.position)
    }
}

/// The analyzer: twenty bars made from the 32 bands, flat while nothing plays.
struct RetroSpectrumView: View {
    @EnvironmentObject var player: Player
    @EnvironmentObject var spectrum: SpectrumModel

    static let bars = 20

    var body: some View {
        let live = player.isPlaying || spectrum.demo
        let count = RetroSpectrumView.bars
        TimelineView(.animation(minimumInterval: 1.0 / 30, paused: !live)) { ctx in
            let t = ctx.date.timeIntervalSinceReferenceDate
            let levels = live ? RetroDraw.resample(spectrum.levels(at: t), into: count) : [Float](repeating: 0, count: count)
            let peaks = live ? RetroDraw.resample(spectrum.peaks(at: t), into: count) : [Float](repeating: 0, count: count)
            Canvas { g, size in
                RetroDraw.spectrum(g, size, levels: levels, peaks: peaks)
            }
        }
        .spectrumViewer(spectrum)
        .accessibilityHidden(true)
    }
}

/// The one-line scroller. When the text is wider than the LCD it steps a whole character four times a second,
/// as LCD scrollers did (after a short hold at the start of each song); no smooth motion.
struct RetroMarquee: View {
    let text: String
    let restartKey: String
    let dim: Bool
    @State private var start = Date()

    var body: some View {
        GeometryReader { geo in
            content(fits: max(1, Int((geo.size.width - 1) / RetroMetrics.lcdTextChar)))
        }
        .onChange(of: restartKey) { _ in start = Date() }
        .accessibilityElement()
        .accessibilityLabel(text)
    }

    @ViewBuilder
    private func content(fits: Int) -> some View {
        if text.count > fits {
            TimelineView(.periodic(from: start, by: 0.25)) { ctx in
                line(RetroDraw.marquee(text, fits: fits, step: step(at: ctx.date)))
            }
        } else {
            line(text)
        }
    }

    private func step(at date: Date) -> Int {
        let n = Int((date.timeIntervalSince(start) * 4).rounded())
        return max(0, n - 8)
    }

    private func line(_ s: String) -> some View {
        Text(s)
            .font(Retro.lcdFont(13))
            .foregroundColor(dim ? RetroLCDTone.paused : Retro.lcdText)
            .lineLimit(1)
            .fixedSize()
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            .clipped()
    }
}

/// "128 kbps  44 kHz  STEREO" and the song's place in the queue.
struct RetroLCDInfo: View {
    @EnvironmentObject var player: Player

    var body: some View {
        HStack(spacing: 6) {
            RetroLCDCell(value: kbps, unit: "kbps", lit: player.current != nil)
            RetroLCDCell(value: khz, unit: "kHz", lit: player.current != nil)
            Text("STEREO")
                .font(Retro.lcdFont(10))
                .foregroundColor(player.current != nil ? Retro.lcdText : RetroLCDTone.unlit)
            // lit while the sleep timer runs, like a clock radio's
            Text("SLEEP")
                .font(Retro.lcdFont(10))
                .foregroundColor(sleeping ? Retro.lcdText : RetroLCDTone.unlit)
                .accessibilityLabel(sleeping ? "Sleep timer on" : "Sleep timer off")
            Spacer(minLength: 2)
            Text(place)
                .font(Retro.lcdFont(10))
                .foregroundColor(RetroLCDTone.label)
        }
        .lineLimit(1)
    }

    private var kbps: String {
        guard let t = player.current, t.bitrate > 0 else { return "---" }
        return String(t.bitrate)
    }

    private var khz: String {
        guard let t = player.current, t.sampleRate > 0 else { return "--" }
        return String(Int(t.sampleRate / 1000))
    }

    private var place: String {
        guard player.hasQueue, player.current != nil else { return "" }
        return "\(player.index + 1)/\(player.queue.count)"
    }

    private var sleeping: Bool { player.sleepEndsAt != nil || player.sleepAfterSong }
}

/// A value in a thin green frame, with its unit after it.
struct RetroLCDCell: View {
    let value: String
    let unit: String
    let lit: Bool

    var body: some View {
        HStack(spacing: 3) {
            Text(value)
                .font(Retro.lcdFont(11))
                .foregroundColor(lit ? Retro.lcdText : RetroLCDTone.unlit)
                .padding(.horizontal, 3)
                .frame(height: 14)
                .overlay(Rectangle().strokeBorder(RetroLCDTone.frame, lineWidth: 1))
            Text(unit)
                .font(Retro.lcdFont(10))
                .foregroundColor(RetroLCDTone.label)
        }
    }
}

// MARK: - Trackbars

/// The seek bar, then "Vol" and the volume bar.
struct RetroSeekRow: View {
    var body: some View {
        HStack(spacing: 6) {
            RetroSeekBar()
            Text("Vol")
                .font(Retro.font(12))
                .foregroundColor(Retro.text)
                .accessibilityHidden(true)
            RetroVolumeBar()
                .frame(width: 78)
        }
        .frame(height: 22)
    }
}

/// The seek bar: the thumb follows the finger and the song jumps there on release.
struct RetroSeekBar: View {
    @EnvironmentObject var clock: PlaybackClock
    @EnvironmentObject var player: Player
    @State private var held: Double?

    private static let thumb = CGSize(width: 11, height: 20)

    var body: some View {
        GeometryReader { geo in
            RetroHTrack(frac: shown, thumb: RetroSeekBar.thumb, groove: 6, enabled: player.current != nil)
                .contentShape(Rectangle())
                .gesture(drag(width: geo.size.width))
        }
        .accessibilityElement()
        .accessibilityLabel("Position")
        .accessibilityValue("\(Fmt.time(clock.position)) of \(Fmt.time(clock.duration))")
        .accessibilityAdjustableAction { direction in
            switch direction {
            case .increment: player.seek(to: min(clock.duration, clock.position + 10))
            case .decrement: player.seek(to: max(0, clock.position - 10))
            @unknown default: break
            }
        }
    }

    private var shown: Double {
        if let h = held { return h }
        guard clock.duration > 0 else { return 0 }
        return min(1, max(0, clock.position / clock.duration))
    }

    private func drag(width: CGFloat) -> some Gesture {
        DragGesture(minimumDistance: 0)
            .onChanged { value in
                guard player.current != nil else { return }
                held = RetroDraw.fraction(at: value.location.x, width: width, thumb: RetroSeekBar.thumb.width)
            }
            .onEnded { value in
                defer { held = nil }
                guard player.current != nil, clock.duration > 0 else { return }
                let f = RetroDraw.fraction(at: value.location.x, width: width, thumb: RetroSeekBar.thumb.width)
                player.seek(to: f * clock.duration)
            }
    }
}

/// The volume bar (live while dragging).
struct RetroVolumeBar: View {
    @EnvironmentObject var player: Player

    private static let thumb = CGSize(width: 9, height: 16)

    var body: some View {
        GeometryReader { geo in
            RetroHTrack(frac: Double(player.volume), thumb: RetroVolumeBar.thumb, groove: 6, enabled: true)
                .contentShape(Rectangle())
                .gesture(DragGesture(minimumDistance: 0).onChanged { value in
                    let f = RetroDraw.fraction(at: value.location.x, width: geo.size.width, thumb: RetroVolumeBar.thumb.width)
                    player.volume = Float(f)
                })
        }
        .accessibilityElement()
        .accessibilityLabel("Volume")
        .accessibilityValue(String(Int((player.volume * 100).rounded())) + " percent")
        .accessibilityAdjustableAction { direction in
            switch direction {
            case .increment: player.volume = min(1, player.volume + 0.1)
            case .decrement: player.volume = max(0, player.volume - 0.1)
            @unknown default: break
            }
        }
    }
}

/// A horizontal 1995 trackbar.
struct RetroHTrack: View {
    let frac: Double
    let thumb: CGSize
    let groove: CGFloat
    let enabled: Bool

    var body: some View {
        let f = frac
        let t = thumb
        let gr = groove
        let on = enabled
        Canvas { g, size in
            RetroDraw.hTrack(g, size, frac: f, thumb: t, groove: gr, enabled: on)
        }
    }
}

// MARK: - Transport

/// Previous, Play, Pause, Stop, Next, then the SHUF / REP / EQ keys that stay pushed in while on.
struct RetroTransport: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var player: Player
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var nav: RetroNav

    var body: some View {
        HStack(spacing: 0) {
            keys
            Spacer(minLength: 6)
            modes
        }
        .frame(height: 30)
    }

    private var keys: some View {
        HStack(spacing: 2) {
            key(.previous, "Previous") { player.previous() }
            key(.play, "Play") { RetroCommands.play(app: app, player: player, library: library, nav: nav) }
            key(.pause, "Pause") { RetroCommands.pause(player: player, nav: nav) }
            key(.stop, "Stop") { RetroCommands.stop(player: player, nav: nav) }
            key(.next, "Next") { player.next() }
        }
    }

    private var modes: some View {
        HStack(spacing: 2) {
            toggle("SHUF", "Shuffle", on: player.shuffle, width: 44) { player.setShuffle(!player.shuffle) }
            toggle(repeatTitle, "Repeat", on: player.repeatMode != .off, width: 44) { player.cycleRepeat() }
            toggle("EQ", "Equalizer", on: nav.tab == .eq, width: 34) { nav.toggleEQ() }
        }
    }

    private var repeatTitle: String {
        player.repeatMode == .one ? "REP1" : "REP"
    }

    private func key(_ kind: RetroGlyphKind, _ label: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            RetroGlyph(kind: kind)
                .frame(minWidth: 26, maxWidth: 38)
                .frame(height: 28)
        }
        .buttonStyle(RetroButtonStyle())
        .accessibilityLabel(label)
    }

    private func toggle(_ title: String, _ label: String, on: Bool, width: CGFloat,
                        _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(Retro.font(11, bold: true))
                .lineLimit(1)
                .minimumScaleFactor(0.7)
                .frame(width: width, height: 28)
        }
        .buttonStyle(RetroButtonStyle(latched: on))
        .accessibilityLabel(label)
        .accessibilityValue(on ? "On" : "Off")
    }
}

/// What the transport keys (and the Play menu) do, CD-player style: Stop goes back to the top of the song and
/// waits there (the queue stays), Play starts from wherever the player is, or the whole library when nothing
/// is loaded.
@MainActor
enum RetroCommands {
    static func play(app: AppModel, player: Player, library: LibraryStore, nav: RetroNav) {
        nav.stopped = false
        if player.current != nil || player.hasQueue {
            if !player.isPlaying { player.resume() }
        } else if !library.tracks.isEmpty {
            app.play(library.tracks.map { $0.id })
        }
    }

    static func pause(player: Player, nav: RetroNav) {
        guard player.current != nil, !nav.stopped else { return }
        player.togglePlayPause()
    }

    static func stop(player: Player, nav: RetroNav) {
        guard player.current != nil else { return }
        player.pause()
        player.seek(to: 0)
        nav.stopped = true
    }
}
