import SwiftUI
import UIKit
import CoreImage

/// Full-screen Now Playing (shown in a fullScreenCover). The screen takes on the song's colours: its cover,
/// blurred and saturated, under a dark gradient (or the generated cover's hue when the song has none), as
/// Mixtape's adaptive cover tint does on the PC. The cover (or the lyrics in its place), the spectrum, the song and
/// its rating, the scrubber, the transport, the volume, and a row of glass buttons: shuffle, repeat, AirPlay, the
/// equalizer, lyrics and Up Next. The "..." menu holds the sleep timer. Pull down (or the chevron) closes it.
struct NowPlayingView: View {
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var player: Player

    /// Up Next or the equalizer (Add to Playlist and Get Info go through AppModel; the host presents those).
    @State private var sheet: NowPlayingSheet?
    /// How far the screen has been pulled down.
    @State private var drag: CGFloat = 0
    /// The lyrics stand in the cover's place.
    @State private var showLyrics = Harness.screen == "lyrics"

    var body: some View {
        ZStack {
            NowPlayingBackdrop(coverID: track?.coverID, seed: seed)
                .ignoresSafeArea()
                .gesture(dismissDrag)
            GeometryReader { geo in
                content(geo.size)
            }
            .offset(y: drag)
            .opacity(pullFade)
        }
        .preferredColorScheme(.dark)
        .sheet(item: $sheet) { s in
            sheetContent(s)
                .environmentObject(app)
                .environmentObject(app.library)
                .environmentObject(app.player)
                .environmentObject(app.player.clock)
                .environmentObject(app.eq)
                .environmentObject(app.spectrum)
                .preferredColorScheme(.dark)
                .tint(Theme.accent)
        }
        .task { await openHarnessSheet() }
        .onDisappear { drag = 0 }
    }

    // MARK: - What plays

    /// The song as the library has it now (a rating or a Get Info edit shows at once), else as the player loaded it.
    private var track: Track? {
        guard let c = player.current else { return nil }
        return library.track(c.id) ?? c
    }

    private var seed: String {
        guard let t = track else { return "Mixtape" }
        return t.album.isEmpty ? t.title : t.album
    }

    /// The screen fades a little as it is pulled down.
    private var pullFade: Double {
        let pulled = Double(min(drag, 300))
        return 1 - pulled / 700
    }

    // MARK: - Layout

    private func content(_ size: CGSize) -> some View {
        let spectrumHeight: CGFloat = size.height < 700 ? 32 : 44
        let side = coverSide(size, spectrumHeight: spectrumHeight)
        return VStack(spacing: 0) {
            header
                .padding(.top, 6)
            Spacer(minLength: 8)
            if showLyrics {
                // no pull-to-close here: the lyrics scroll vertically
                GlassLyricsPanel(lyrics: app.lyrics)
                    .frame(maxWidth: .infinity)
                    .frame(height: side)
                    .transition(.opacity)
            } else {
                cover(side)
                    .transition(.opacity)
            }
            Spacer(minLength: 12)
            songBlock(spectrumHeight)
            Spacer(minLength: 10)
            NowPlayingScrubber()
            Spacer(minLength: 8)
            controls
                .padding(.bottom, 6)
        }
        .padding(.horizontal, 28)
        .frame(width: size.width, height: size.height)
    }

    /// As wide as the screen allows (28 pt margins, at most 360), and short enough for everything under it.
    private func coverSide(_ size: CGSize, spectrumHeight: CGFloat) -> CGFloat {
        let byWidth = min(size.width - 56, 360)
        let byHeight = size.height - 412 - spectrumHeight
        return max(120, min(byWidth, byHeight))
    }

    private var header: some View {
        HStack(spacing: 12) {
            GlassIconButton(systemName: "chevron.down", size: 40, label: "Close") { close() }
            Spacer(minLength: 0)
            VStack(spacing: 1) {
                Text("PLAYING FROM")
                    .font(.system(size: 10, weight: .semibold))
                    .kerning(0.6)
                    .foregroundColor(Theme.dim)
                Text(track?.displayAlbum ?? "")
                    .font(.footnote.weight(.semibold))
                    .foregroundColor(Theme.text)
                    .lineLimit(1)
            }
            .opacity(track == nil ? 0 : 1)
            Spacer(minLength: 0)
            moreMenu
        }
        .frame(height: 44)
        .contentShape(Rectangle())
        .gesture(dismissDrag)
    }

    private var moreMenu: some View {
        Menu {
            Button {
                if let t = track { app.askPlaylist(for: [t.id]) }
            } label: {
                Label("Add to Playlist\u{2026}", systemImage: "text.badge.plus")
            }
            Button {
                if let t = track { app.infoFor = t }
            } label: {
                Label("Get Info", systemImage: "info.circle")
            }
            Divider()
            sleepMenu
        } label: {
            Image(systemName: "ellipsis")
                .font(.system(size: 16, weight: .semibold))
                .foregroundColor(Color.white)
                .frame(width: 40, height: 40)
                .contentShape(Circle())
                .glassSurface(Circle(), interactive: true)
                .overlay(alignment: .topTrailing) {
                    if sleeping { sleepBadge }
                }
        }
        .disabled(track == nil)
        .opacity(track == nil ? 0.5 : 1)
        .accessibilityLabel("More")
        .accessibilityValue(sleeping ? "Sleep timer on" : "")
    }

    // MARK: - Sleep timer

    private var sleeping: Bool { player.sleepEndsAt != nil || player.sleepAfterSong }

    /// The sleep timer's choices. The title says when the music stops (a clock time, which a menu built a while
    /// ago still has right; a countdown would not be).
    private var sleepMenu: some View {
        Menu {
            ForEach(SleepTimerChoices.minutes, id: \.self) { m in
                Button(SleepTimerChoices.title(m)) { player.setSleepTimer(minutes: m) }
            }
            Button("End of Song") { player.sleepAfterCurrentSong() }
            if sleeping {
                Divider()
                Button(role: .destructive) { player.setSleepTimer(minutes: nil) } label: {
                    Label("Turn Off Sleep Timer", systemImage: "moon.zzz")
                }
            }
        } label: {
            Label(SleepTimerChoices.menuTitle(player), systemImage: sleeping ? "moon.zzz.fill" : "moon.zzz")
        }
    }

    /// A small moon on the "..." button while a sleep timer runs.
    private var sleepBadge: some View {
        Image(systemName: "moon.fill")
            .font(.system(size: 8, weight: .bold))
            .foregroundColor(Theme.onAccent)
            .frame(width: 16, height: 16)
            .background(Circle().fill(Theme.accent))
            .offset(x: 3, y: -3)
            .accessibilityHidden(true)
    }

    private func cover(_ side: CGFloat) -> some View {
        CoverView(trackID: track?.coverID, seed: seed, side: side, corner: 18)
            .shadow(color: Color.black.opacity(0.5), radius: 30, x: 0, y: 18)
            .scaleEffect(player.isPlaying ? 1 : 0.88)
            .animation(Theme.spring, value: player.isPlaying)
            .gesture(dismissDrag)
            .accessibilityHidden(true)
    }

    private func songBlock(_ spectrumHeight: CGFloat) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            SpectrumBars(bars: 32)
                .frame(height: spectrumHeight)
                .contentShape(Rectangle())
                .gesture(dismissDrag)
            titles
                .padding(.top, 12)
            NowPlayingStars(trackID: track?.id)
                .padding(.top, 6)
                .padding(.leading, -7)
        }
    }

    private var titles: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(track?.displayTitle ?? "Not Playing")
                .font(.title2.weight(.bold))
                .foregroundColor(Theme.text)
                .lineLimit(1)
                .truncationMode(.tail)
            Text(track?.displayArtist ?? " ")
                .font(.title3)
                .foregroundColor(Theme.accent)
                .lineLimit(1)
                .truncationMode(.tail)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())
        .gesture(dismissDrag)
    }

    private var controls: some View {
        VStack(spacing: 0) {
            NowPlayingTransport()
            NowPlayingVolume()
                .padding(.top, 18)
            NowPlayingActions(openEqualizer: { openSheet(.equalizer) },
                              openQueue: { openSheet(.queue) },
                              lyricsOn: showLyrics,
                              toggleLyrics: { withAnimation(Theme.spring) { showLyrics.toggle() } })
                .padding(.top, 18)
        }
    }

    // MARK: - Closing

    private var dismissDrag: some Gesture {
        DragGesture(minimumDistance: 14, coordinateSpace: .global)
            .onChanged { v in
                let dy = v.translation.height
                // a sideways swipe is not a pull
                if drag == 0, abs(v.translation.width) > dy { return }
                drag = max(0, dy)
            }
            .onEnded { v in
                if drag > 130 || (drag > 24 && v.predictedEndTranslation.height > 420) {
                    close()
                } else {
                    withAnimation(Theme.spring) { drag = 0 }
                }
            }
    }

    private func close() {
        withAnimation(Theme.spring) { app.showNowPlaying = false }
    }

    // MARK: - Sheets

    private func openSheet(_ s: NowPlayingSheet) {
        sheet = s
    }

    @ViewBuilder
    private func sheetContent(_ s: NowPlayingSheet) -> some View {
        switch s {
        case .queue:
            QueueView()
                .halfSheet()
        case .equalizer:
            NavStack {
                EqualizerView()
                    .toolbar {
                        ToolbarItem(placement: .confirmationAction) {
                            Button("Done") { sheet = nil }
                        }
                    }
            }
        }
    }

    /// The simulator job's screenshots: Now Playing with Up Next or the equalizer open (once per launch).
    private func openHarnessSheet() async {
        guard !NowPlayingHarness.done else { return }
        let target: NowPlayingSheet?
        switch Harness.screen {
        case "queue": target = .queue
        case "eq": target = .equalizer
        default: target = nil
        }
        guard let wanted = target else { return }
        NowPlayingHarness.done = true
        try? await Task.sleep(nanoseconds: 600_000_000)
        sheet = wanted
    }
}

private enum NowPlayingSheet: String, Identifiable {
    case queue, equalizer
    var id: String { rawValue }
}

/// Touched only from the view's own task (the main thread).
private enum NowPlayingHarness {
    static var done = false
}

// MARK: - The backdrop

/// The song's cover, blurred and saturated, filling the screen under a dark gradient; the generated cover's hue
/// while there is no picture. Cross-fades from song to song.
private struct NowPlayingBackdrop: View {
    let coverID: String?
    let seed: String

    @State private var image: UIImage?
    @State private var imageKey = ""

    var body: some View {
        ZStack {
            hueGround
            if let image {
                Color.clear
                    .overlay(Image(uiImage: image).resizable().scaledToFill())
                    .clipped()
                    .id(imageKey)
                    .transition(.opacity)
            }
            shade
        }
        .contentShape(Rectangle())
        .task(id: coverID) { await load() }
    }

    private var hueGround: some View {
        let h = Fmt.hue(seed)
        let first = Color(hue: h, saturation: 0.60, brightness: 0.55)
        let second = Color(hue: (h + 0.09).truncatingRemainder(dividingBy: 1), saturation: 0.72, brightness: 0.22)
        return LinearGradient(colors: [first, second], startPoint: .topLeading, endPoint: .bottomTrailing)
            .animation(.easeInOut(duration: 0.5), value: seed)
    }

    private var shade: some View {
        LinearGradient(colors: [Color.black.opacity(0.20), Color.black.opacity(0.42), Color.black.opacity(0.82)],
                       startPoint: .top, endPoint: .bottom)
    }

    private func load() async {
        guard let id = coverID else {
            withAnimation(.easeInOut(duration: 0.45)) { image = nil }
            return
        }
        let made = await NowPlayingBlur.image(for: id)
        if Task.isCancelled { return }
        withAnimation(.easeInOut(duration: 0.45)) {
            image = made
            imageKey = id
        }
    }
}

/// Blurred, saturated copies of covers for the backdrop: made once per song from a small decode, off the main
/// thread, so the screen draws a plain picture rather than blurring live every frame.
private enum NowPlayingBlur {
    static let cache = NSCache<NSString, UIImage>()
    static let context = CIContext(options: nil)

    static func image(for trackID: String) async -> UIImage? {
        let key = trackID as NSString
        if let hit = cache.object(forKey: key) { return hit }
        guard let source = await ArtworkStore.shared.image(trackID, pixels: 200) else { return nil }
        let made: UIImage? = await Task.detached(priority: .userInitiated) { () -> UIImage? in
            NowPlayingBlur.blurred(source)
        }.value
        if let made { cache.setObject(made, forKey: key) }
        return made
    }

    static func blurred(_ image: UIImage) -> UIImage? {
        let input: CIImage
        if let cg = image.cgImage {
            input = CIImage(cgImage: cg)
        } else if let ci = CIImage(image: image) {
            input = ci
        } else {
            return nil
        }
        let extent = input.extent
        guard extent.width > 0, extent.height > 0 else { return nil }
        let sigma = Double(max(extent.width, extent.height)) * 0.075
        let soft = input.clampedToExtent().applyingGaussianBlur(sigma: sigma)
        let rich = soft.applyingFilter("CIColorControls", parameters: [
            kCIInputSaturationKey: 1.7,
            kCIInputContrastKey: 1.05,
            kCIInputBrightnessKey: -0.02,
        ])
        guard let out = context.createCGImage(rich, from: extent) else { return nil }
        return UIImage(cgImage: out)
    }
}

// MARK: - Rating

private struct NowPlayingStars: View {
    let trackID: String?
    @EnvironmentObject var library: LibraryStore

    private var rating: Int {
        guard let id = trackID else { return 0 }
        return library.track(id)?.rating ?? 0
    }

    var body: some View {
        HStack(spacing: 2) {
            ForEach(1..<6, id: \.self) { n in
                star(n)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .opacity(trackID == nil ? 0 : 1)
        .disabled(trackID == nil)
    }

    private func star(_ n: Int) -> some View {
        let on = n <= rating
        return Button {
            rate(n)
        } label: {
            Image(systemName: on ? "star.fill" : "star")
                .font(.system(size: 16, weight: .semibold))
                .foregroundColor(on ? Theme.star : Theme.faint)
                .frame(width: 30, height: 26)
                .contentShape(Rectangle())
        }
        .buttonStyle(PressStyle())
        .accessibilityLabel(Fmt.count(n, "star"))
        .accessibilityAddTraits(n == rating ? .isSelected : [])
    }

    /// Tapping the rating the song already has clears it.
    private func rate(_ n: Int) {
        guard let id = trackID else { return }
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
        let stars = n == rating ? 0 : n
        withAnimation(Theme.snappy) { library.setRating(id, stars) }
    }
}

// MARK: - Scrubber and volume

/// The position: a thin line that thickens under the finger. Dragging moves a preview; the seek happens on release.
private struct NowPlayingScrubber: View {
    @EnvironmentObject var player: Player
    @EnvironmentObject var clock: PlaybackClock

    /// Where the finger has the playhead, 0...1, while dragging.
    @State private var scrub: Double?

    private var duration: Double { clock.duration }

    private var fraction: Double {
        if let s = scrub { return s }
        return duration > 0 ? clock.position / duration : 0
    }

    private var shownTime: Double {
        if let s = scrub { return s * duration }
        return clock.position
    }

    var body: some View {
        VStack(spacing: 2) {
            NowPlayingLine(fraction: fraction,
                           enabled: duration > 0,
                           label: "Position",
                           valueText: Fmt.time(shownTime) + " of " + Fmt.time(duration),
                           step: duration > 0 ? min(1, 10 / duration) : 0.05,
                           onDrag: { scrub = $0 },
                           onEnd: commit)
            HStack {
                Text(Fmt.time(shownTime))
                Spacer()
                Text("-" + Fmt.time(max(0, duration - shownTime)))
            }
            .font(Font.caption.monospacedDigit().weight(.medium))
            .foregroundColor(scrub == nil ? Theme.dim : Theme.text)
            .accessibilityHidden(true)
        }
    }

    private func commit() {
        if let s = scrub, duration > 0 {
            player.seek(to: s * duration)
        }
        scrub = nil
    }
}

private struct NowPlayingVolume: View {
    @EnvironmentObject var player: Player

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "speaker.fill")
                .accessibilityHidden(true)
            NowPlayingLine(fraction: Double(player.volume),
                           enabled: true,
                           label: "Volume",
                           valueText: "\(Int((player.volume * 100).rounded())) percent",
                           step: 0.1,
                           onDrag: { player.volume = Float($0) },
                           onEnd: {})
            Image(systemName: "speaker.wave.3.fill")
                .accessibilityHidden(true)
        }
        .font(.system(size: 12, weight: .semibold))
        .foregroundColor(Theme.dim)
    }
}

/// A thin capsule track with a white fill, thicker while a finger is on it. Drags are relative (the fill moves by
/// as much as the finger does), so touching it never jumps.
private struct NowPlayingLine: View {
    let fraction: Double
    let enabled: Bool
    let label: String
    let valueText: String
    let step: Double
    let onDrag: (Double) -> Void
    let onEnd: () -> Void

    /// The fraction when the finger came down; nil when no finger is on the line.
    @State private var start: Double?

    var body: some View {
        GeometryReader { g in
            line(g.size.width)
        }
        .frame(height: 22)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityValue(valueText)
        .accessibilityAdjustableAction { direction in
            guard enabled else { return }
            switch direction {
            case .increment:
                onDrag(min(1, fraction + step))
                onEnd()
            case .decrement:
                onDrag(max(0, fraction - step))
                onEnd()
            @unknown default:
                break
            }
        }
    }

    private func line(_ width: CGFloat) -> some View {
        let f = CGFloat(min(1, max(0, fraction)))
        let active = start != nil
        let thickness: CGFloat = active ? 10 : 5
        return ZStack(alignment: .leading) {
            Capsule()
                .fill(Color.white.opacity(0.2))
            Capsule()
                .fill(Color.white.opacity(active ? 1 : 0.8))
                .frame(width: width * f)
        }
        .frame(width: width, height: thickness)
        .frame(width: width, height: 22)
        .contentShape(Rectangle())
        .gesture(drag(width))
        .animation(Theme.snappy, value: active)
    }

    private func drag(_ width: CGFloat) -> some Gesture {
        DragGesture(minimumDistance: 0)
            .onChanged { v in
                guard enabled, width > 0 else { return }
                let origin = start ?? fraction
                if start == nil { start = origin }
                let moved = origin + Double(v.translation.width / width)
                onDrag(min(1, max(0, moved)))
            }
            .onEnded { _ in
                guard start != nil else { return }
                start = nil
                onEnd()
            }
    }
}

// MARK: - Transport and the button row

private struct NowPlayingTransport: View {
    @EnvironmentObject var player: Player

    var body: some View {
        GlassGroup(spacing: 24) {
            HStack(spacing: 30) {
                GlassIconButton(systemName: "backward.fill", size: 56, label: "Previous") {
                    tap()
                    player.previous()
                }
                playButton
                GlassIconButton(systemName: "forward.fill", size: 56, label: "Next") {
                    tap()
                    player.next()
                }
            }
        }
        .frame(maxWidth: .infinity)
        .disabled(!player.hasQueue)
        .opacity(player.hasQueue ? 1 : 0.45)
    }

    private var playButton: some View {
        Button {
            tap()
            player.togglePlayPause()
        } label: {
            ZStack {
                Image(systemName: player.isPlaying ? "pause.fill" : "play.fill")
                    .font(.system(size: 30, weight: .bold))
                    .foregroundColor(Theme.onAccent)
                    .offset(x: player.isPlaying ? 0 : 2)
                    .id(player.isPlaying)
                    .transition(.scale(scale: 0.6).combined(with: .opacity))
            }
            .frame(width: 72, height: 72)
            .contentShape(Circle())
            .glassSurface(Circle(), tint: Theme.accent, interactive: true)
        }
        .buttonStyle(PressStyle())
        .animation(Theme.snappy, value: player.isPlaying)
        .accessibilityLabel(playLabel)
    }

    private var playLabel: String { player.isPlaying ? "Pause" : "Play" }

    private func tap() {
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
    }
}

private struct NowPlayingActions: View {
    let openEqualizer: () -> Void
    let openQueue: () -> Void
    let lyricsOn: Bool
    let toggleLyrics: () -> Void

    @EnvironmentObject var player: Player
    @EnvironmentObject var eq: Equalizer

    var body: some View {
        GlassGroup(spacing: 12) {
            HStack(spacing: 0) {
                GlassIconButton(systemName: "shuffle", active: player.shuffle, label: "Shuffle") {
                    player.setShuffle(!player.shuffle)
                }
                Spacer(minLength: 0)
                GlassIconButton(systemName: repeatSymbol, active: player.repeatMode != .off, label: repeatLabel) {
                    player.cycleRepeat()
                }
                Spacer(minLength: 0)
                GlassRouteButton()
                Spacer(minLength: 0)
                GlassIconButton(systemName: "slider.vertical.3", active: eq.enabled, label: "Equalizer",
                                action: openEqualizer)
                Spacer(minLength: 0)
                GlassIconButton(systemName: "quote.bubble", active: lyricsOn, label: "Lyrics", action: toggleLyrics)
                Spacer(minLength: 0)
                GlassIconButton(systemName: "list.bullet", label: "Up Next", action: openQueue)
            }
        }
    }

    private var repeatSymbol: String { player.repeatMode == .one ? "repeat.1" : "repeat" }

    private var repeatLabel: String {
        switch player.repeatMode {
        case .off: return "Repeat Off"
        case .all: return "Repeat All"
        case .one: return "Repeat One"
        }
    }
}
