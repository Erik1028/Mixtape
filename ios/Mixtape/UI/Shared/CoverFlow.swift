import SwiftUI
import UIKit
import Combine

// Cover Flow: turn the phone on its side and the library's albums stand in a row, in title order, starting at the
// playing one. The middle cover faces the listener, flat and large; the others stand turned toward it, overlapping,
// each over a soft reflection. A drag sends the row sliding (it keeps going for a fling, then settles on a cover), a
// tap on a side cover brings it to the middle, a tap on the middle one turns it over to its songs and a Play button.
// The app's interface stays upright (portrait only, and LiveContainer's host has the last word anyway), so the
// phone's own orientation is watched and Cover Flow is laid out at the landscape size and turned a quarter to match.
// Only the covers within seven of the middle are drawn, so a library of 500 albums slides as easily as one of five.
// Modern: black, with a thin scrubber. Retro: the same flow in a Windows 95 window on the teal desktop, a 1995
// scroll bar under it, and nothing else that moves.

// MARK: - Harness

/// The simulator job's launch arguments for Cover Flow (the CI's simulators stay upright).
///   -mixCoverFlow 1       Cover Flow at once, turned as for a phone held on its left side
///   -mixCoverFlowFlip 1   with the middle album turned over to its songs
enum CoverFlowHarness {
    static let forced = UserDefaults.standard.bool(forKey: "mixCoverFlow")
    static let flip = UserDefaults.standard.bool(forKey: "mixCoverFlowFlip")
}

// MARK: - The phone on its side

/// Which way the phone lies on its side.
enum CoverFlowTurn: Equatable {
    /// Turned anticlockwise (its top on the left): the picture turns a quarter clockwise to stand upright.
    case left
    /// Turned clockwise (its top on the right).
    case right

    var degrees: Double { self == .left ? 90 : -90 }
}

/// Watches how the phone is held (the device's orientation, not the interface's, which stays upright).
@MainActor
final class CoverFlowOrientation: ObservableObject {
    @Published private(set) var turn: CoverFlowTurn?
    /// Closed by the listener while the phone is still on its side: it stays closed until the phone is upright.
    @Published private(set) var dismissed = false
    private var bag = Set<AnyCancellable>()
    private var running = false

    /// What to show: the turn while the phone is on its side and Cover Flow was not closed.
    var shown: CoverFlowTurn? {
        if dismissed { return nil }
        if CoverFlowHarness.forced { return .left }
        return turn
    }

    func start() {
        guard !running else { return }
        running = true
        UIDevice.current.beginGeneratingDeviceOrientationNotifications()
        NotificationCenter.default.publisher(for: UIDevice.orientationDidChangeNotification)
            .sink { [weak self] _ in
                Task { @MainActor in self?.read() }
            }
            .store(in: &bag)
        read()
    }

    func stop() {
        guard running else { return }
        running = false
        bag.removeAll()
        UIDevice.current.endGeneratingDeviceOrientationNotifications()
    }

    func dismiss() {
        dismissed = true
    }

    private func read() {
        switch UIDevice.current.orientation {
        case .landscapeLeft:
            turn = .left
        case .landscapeRight:
            turn = .right
        case .portrait, .portraitUpsideDown:
            turn = nil
            dismissed = false
        default:
            // face up, face down, unknown: as it was (a phone laid on the table keeps Cover Flow up)
            break
        }
    }
}

extension View {
    /// Cover Flow over the whole screen while the phone is held on its side, or when picked from a menu. Both
    /// looks' roots carry this; turning the phone stays out of the way while Now Playing, a sheet or the file
    /// importer is up.
    func coverFlowOnRotate() -> some View {
        modifier(CoverFlowOnRotate())
    }
}

struct CoverFlowOnRotate: ViewModifier {
    @EnvironmentObject var app: AppModel
    @StateObject private var device = CoverFlowOrientation()

    func body(content: Content) -> some View {
        content
            .overlay(stage)
            .onAppear { device.start() }
            .onDisappear { device.stop() }
    }

    private var stage: some View {
        ZStack {
            // Picked from a menu (View ▸ Cover Flow): shown from here too, so turning the phone the way it invites
            // does not raise a second Cover Flow underneath. Turned as the phone is held, or for its left side while
            // it is upright. Closed while on its side, the turned one must not come up in its place; closed upright,
            // there is nothing to keep down (dismissing then would stop the next turn from opening Cover Flow).
            if app.showCoverFlow {
                CoverFlowScreen(turn: device.turn ?? .left) {
                    app.showCoverFlow = false
                    if device.turn != nil { device.dismiss() }
                }
                .transition(.opacity)
            } else if let turn = shownTurn {
                CoverFlowScreen(turn: turn) { device.dismiss() }
                    .transition(.opacity)
            }
        }
        .animation(app.look == .retro ? nil : Animation.easeOut(duration: 0.22), value: shownTurn)
    }

    private var shownTurn: CoverFlowTurn? {
        if app.showNowPlaying || app.addToPlaylist != nil || app.infoFor != nil || app.showImporter { return nil }
        return device.shown
    }
}

/// Cover Flow laid out at the landscape size and turned to stand upright for a phone on its side. (When the host
/// has turned the interface itself, the screen is already wide: then it is shown as it is.)
struct CoverFlowScreen: View {
    let turn: CoverFlowTurn
    let close: () -> Void

    var body: some View {
        GeometryReader { geo in
            let full = geo.size
            let upright = full.height > full.width
            let size = upright ? CGSize(width: full.height, height: full.width) : full
            CoverFlowView(insets: CoverFlowScreen.insets(geo.safeAreaInsets, turn: turn, upright: upright),
                          onClose: close)
                .frame(width: size.width, height: size.height)
                .rotationEffect(.degrees(upright ? turn.degrees : 0))
                .frame(width: full.width, height: full.height)
        }
        .ignoresSafeArea()
        .statusBarHidden(true)
        .modifier(CoverFlowHidesHomeIndicator())
    }

    /// The upright screen's safe edges, turned with the picture. A quarter clockwise (`.left`) puts the picture's
    /// left on the screen's top (the camera) and its right on the home indicator; anticlockwise, the other way.
    static func insets(_ e: EdgeInsets, turn: CoverFlowTurn, upright: Bool) -> EdgeInsets {
        guard upright else {
            return EdgeInsets(top: 0, leading: e.leading, bottom: max(0, e.bottom - 12), trailing: e.trailing)
        }
        switch turn {
        case .left:
            return EdgeInsets(top: e.trailing, leading: e.top, bottom: e.leading, trailing: e.bottom)
        case .right:
            return EdgeInsets(top: e.leading, leading: e.bottom, bottom: e.trailing, trailing: e.top)
        }
    }
}

/// The home indicator fades while Cover Flow is up (iOS 16+).
private struct CoverFlowHidesHomeIndicator: ViewModifier {
    @ViewBuilder
    func body(content: Content) -> some View {
        if #available(iOS 16.0, *) {
            content.persistentSystemOverlays(.hidden)
        } else {
            content
        }
    }
}

// MARK: - The view

enum CoverFlowStyle {
    case glass, retro
}

/// Cover Flow in the look's dress, filling the frame it is given (meant for a wide one). `style` nil: the app's
/// look. `insets`: edges to keep clear (the camera, the home indicator). `onClose`: the close button (none if nil).
struct CoverFlowView: View {
    var style: CoverFlowStyle? = nil
    var insets = EdgeInsets()
    var onClose: (() -> Void)? = nil

    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var player: Player
    @StateObject private var motion = CoverFlowMotion()
    /// The album turned over (or turning back), how far round it is (0 the cover, 180 the songs), and whether its
    /// back is drawn at all.
    @State private var flippedID: String?
    @State private var flipAngle: Double = 0
    @State private var backShown = false
    @State private var started = false

    private var look: CoverFlowStyle { style ?? (app.look == .retro ? .retro : .glass) }

    var body: some View {
        let albums = library.albums
        Group {
            if look == .retro {
                retroBody(albums)
            } else {
                glassBody(albums)
            }
        }
        .onAppear { begin() }
        .onDisappear { motion.stop() }
        .onChange(of: library.albums.count) { n in
            motion.count = n
            if !started { begin() }
        }
    }

    // MARK: Starting, turning over

    /// Starts at the playing album (the harness: the middle one, for a row on both sides).
    private func begin() {
        let albums = library.albums
        motion.count = albums.count
        guard !albums.isEmpty else { return }
        started = true
        var at = 0
        if let key = player.current?.albumKey, let i = albums.firstIndex(where: { $0.id == key }) {
            at = i
        } else if CoverFlowHarness.forced {
            at = albums.count / 2
        }
        motion.jump(to: at)
        if CoverFlowHarness.flip {
            Task { @MainActor in
                try? await Task.sleep(nanoseconds: 900_000_000)
                let list = library.albums
                if list.indices.contains(motion.index) { turnOver(list[motion.index]) }
            }
        }
    }

    private func turnOver(_ album: Album) {
        flippedID = album.id
        backShown = true
        if look == .retro {
            flipAngle = 180
        } else {
            withAnimation(.easeInOut(duration: 0.5)) { flipAngle = 180 }
        }
    }

    private func turnBack() {
        guard flippedID != nil, flipAngle > 0 else { return }
        if look == .retro {
            flipAngle = 0
            backShown = false
            flippedID = nil
            return
        }
        withAnimation(.easeInOut(duration: 0.45)) { flipAngle = 0 }
        let id = flippedID
        Task { @MainActor in
            try? await Task.sleep(nanoseconds: 500_000_000)
            // only if it was not turned over again meanwhile
            if flipAngle == 0 && flippedID == id {
                backShown = false
                flippedID = nil
            }
        }
    }

    private func toggleTurn(_ album: Album?) {
        if flipAngle >= 90 {
            turnBack()
        } else if let a = album {
            motion.settle(to: motion.index)
            turnOver(a)
        }
    }

    private func current(_ albums: [Album]) -> Album? {
        albums.indices.contains(motion.index) ? albums[motion.index] : nil
    }

    private func stage(_ albums: [Album], _ style: CoverFlowStyle) -> some View {
        CoverFlowStage(albums: albums, motion: motion, style: style, flippedID: flippedID, flipAngle: flipAngle,
                       backShown: backShown, turnOver: { a in turnOver(a) }, turnBack: { turnBack() })
    }

    // MARK: Modern

    private func glassBody(_ albums: [Album]) -> some View {
        let album = current(albums)
        return ZStack {
            Color.black
            RadialGradient(colors: [Color.white.opacity(0.07), Color.clear], center: UnitPoint(x: 0.5, y: 0.72),
                           startRadius: 0, endRadius: 440)
            VStack(spacing: 0) {
                if albums.isEmpty {
                    CoverFlowGlassEmpty()
                } else {
                    stage(albums, .glass)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                    CoverFlowGlassCaption(album: album)
                        .padding(.horizontal, 70)
                        .modifier(CoverFlowAdjustable(motion: motion, flip: { toggleTurn(album) }))
                    HStack(spacing: 14) {
                        CoverFlowGlassScrubber(motion: motion, moved: { turnBack() })
                        Text("\(motion.index + 1) of \(albums.count)")
                            .font(.system(size: 12).monospacedDigit())
                            .foregroundColor(Theme.faint)
                            .fixedSize()
                    }
                    .frame(height: 30)
                    .padding(.horizontal, 80)
                    .padding(.bottom, 6)
                }
            }
            .padding(insets)
        }
        .overlay(alignment: .topTrailing) {
            if let close = onClose {
                GlassIconButton(systemName: "xmark", size: 36, label: "Close") { close() }
                    .padding(.top, insets.top + 12)
                    .padding(.trailing, insets.trailing + 12)
            }
        }
    }

    // MARK: Retro

    private func retroBody(_ albums: [Album]) -> some View {
        let album = current(albums)
        return ZStack {
            Retro.desk
            VStack(spacing: 0) {
                CoverFlowRetroCaption(onClose: onClose)
                VStack(spacing: 6) {
                    ZStack {
                        Color.black
                        if albums.isEmpty {
                            Text("No albums yet. Add songs with File \u{25B8} Add Files\u{2026}")
                                .font(Retro.font(13))
                                .foregroundColor(Retro.lcdText)
                                .multilineTextAlignment(.center)
                                .padding(12)
                        } else {
                            stage(albums, .retro)
                        }
                    }
                    .padding(2)
                    .background(Color.black)
                    .overlay(RetroBevel(.sunken))
                    .frame(maxHeight: .infinity)
                    CoverFlowRetroInfo(album: album, turned: flipAngle >= 90, turn: { toggleTurn(album) },
                                       play: { if let a = album { app.play(a.trackIDs) } })
                        .modifier(CoverFlowAdjustable(motion: motion, flip: { toggleTurn(album) }))
                    CoverFlowRetroScrollBar(motion: motion, moved: { turnBack() })
                        .disabled(albums.count < 2)
                }
                .padding(6)
                HStack(spacing: 2) {
                    RetroStatusCell(text: albums.isEmpty ? "No albums" : "Album \(motion.index + 1) of \(albums.count)",
                                    flexible: true)
                    if let a = album {
                        RetroStatusCell(text: Fmt.count(a.trackIDs.count, "song"), flexible: false)
                        RetroStatusCell(text: Fmt.length(a.duration), flexible: false)
                    }
                    RetroSizeGrip()
                        .frame(width: 12, height: 12)
                        .frame(maxHeight: .infinity, alignment: .bottom)
                }
                .frame(height: 20)
                .padding(.top, 2)
            }
            .padding(3)
            .background(Retro.face)
            .overlay(RetroBevel(.raised))
            .padding(EdgeInsets(top: insets.top + 3, leading: insets.leading + 3, bottom: insets.bottom + 3,
                                trailing: insets.trailing + 3))
        }
        .transaction { t in t.animation = nil }
    }
}

/// VoiceOver: swipe up or down for the next or previous album; a double tap turns the middle one over.
private struct CoverFlowAdjustable: ViewModifier {
    @ObservedObject var motion: CoverFlowMotion
    let flip: () -> Void

    func body(content: Content) -> some View {
        content
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isButton)
            .accessibilityHint("Swipe up or down to change album. Double-tap to show its songs.")
            .accessibilityAdjustableAction { direction in
                switch direction {
                case .increment: motion.step(1)
                case .decrement: motion.step(-1)
                @unknown default: break
                }
            }
            .accessibilityAction { flip() }
    }
}

// MARK: - Motion

/// Where the row is (a fractional album index: 12.4 is between the 13th and the 14th) and how it moves: it follows
/// the finger, then a critically damped spring carries it to a whole album, keeping the fling's speed. A display
/// link drives it, so a fling across a hundred albums passes every cover on the way.
@MainActor
final class CoverFlowMotion: NSObject, ObservableObject {
    @Published private(set) var position: Double = 0
    /// How many albums there are (the row stops at the ends, with a little give).
    var count = 0 {
        didSet {
            if count > 0, position > Double(count - 1) { jump(to: count - 1) }
        }
    }
    private var target: Double = 0
    private var velocity: Double = 0
    private var link: CADisplayLink?
    private var lastTick: CFTimeInterval = 0

    /// The album nearest the middle.
    var index: Int {
        guard count > 0 else { return 0 }
        return min(max(Int(position.rounded()), 0), count - 1)
    }

    /// Straight to an album, no motion.
    func jump(to i: Int) {
        stop()
        let t = Double(clamp(i))
        position = t
        target = t
        velocity = 0
    }

    /// A finger came down: the row stops where it is.
    func hold() {
        guard link != nil else { return }
        stop()
        velocity = 0
    }

    /// Under the finger (past either end it gives a little, as a scroll view does).
    func follow(_ p: Double) {
        stop()
        velocity = 0
        let last = Double(max(count - 1, 0))
        if p < 0 {
            position = -CoverFlowMotion.give(-p)
        } else if p > last {
            position = last + CoverFlowMotion.give(p - last)
        } else {
            position = p
        }
    }

    /// The finger let go; `extra` is how many albums further the fling would carry on.
    func release(extra: Double) {
        velocity = max(-60, min(60, extra * 2))
        run(to: clamp(Int((position + extra).rounded())))
    }

    func settle(to i: Int) {
        run(to: clamp(i))
    }

    func settleNearest() {
        run(to: clamp(Int(position.rounded())))
    }

    /// `k` albums along from where the row is heading.
    func step(_ k: Int) {
        let base = link != nil ? Int(target.rounded()) : index
        run(to: clamp(base + k))
    }

    func stop() {
        link?.invalidate()
        link = nil
    }

    private func run(to i: Int) {
        target = Double(i)
        guard link == nil else { return }
        lastTick = 0
        let l = CADisplayLink(target: self, selector: #selector(tick(_:)))
        l.add(to: .main, forMode: .common)
        link = l
    }

    @objc private func tick(_ l: CADisplayLink) {
        let now = l.timestamp
        let dt = lastTick == 0 ? 1.0 / 60 : min(1.0 / 20, max(0, now - lastTick))
        lastTick = now
        // a critically damped spring (no overshoot), in small steps so a long frame stays steady
        let w = 11.0
        var x = position
        var v = velocity
        let steps = 4
        let h = dt / Double(steps)
        for _ in 0..<steps {
            let a = w * w * (target - x) - 2 * w * v
            v += a * h
            x += v * h
        }
        velocity = v
        if abs(target - x) < 0.0008 && abs(v) < 0.02 {
            position = target
            velocity = 0
            stop()
        } else {
            position = x
        }
    }

    private func clamp(_ i: Int) -> Int {
        count == 0 ? 0 : min(max(i, 0), count - 1)
    }

    /// How far past an end the row goes for `over` albums of finger travel (never more than half an album).
    private static func give(_ over: Double) -> Double {
        0.5 * over / (over + 1)
    }
}

// MARK: - Layout

/// Where everything sits for a stage of a given size.
struct CoverFlowMetrics {
    /// Albums drawn on each side of the middle one.
    static let reach = 7
    /// How far the side covers are turned, degrees.
    static let turn: Double = 60
    static let perspective: CGFloat = 0.45

    let size: CGSize
    /// The middle cover's side.
    let side: CGFloat
    /// The covers' centre line.
    let centerY: CGFloat
    /// From the middle to the first cover on either side.
    let gap: CGFloat
    /// Between side covers (they overlap).
    let spacing: CGFloat
    /// Finger travel per album.
    let dragStep: CGFloat
    /// The turned-over card.
    let backSize: CGSize

    init(size: CGSize) {
        self.size = size
        let s = floor(max(48, min(size.height * 0.64, size.width * 0.30)))
        side = s
        // a little above the middle, so the reflection fits under the cover
        centerY = floor(max(s / 2 + 6, size.height / 2 - s * 0.13))
        gap = s * 0.70
        spacing = s * 0.24
        dragStep = max(30, s * 0.42)
        backSize = CGSize(width: floor(min(s * 1.7, size.width * 0.62)),
                          height: floor(min(s * 1.12, size.height - 10)))
    }

    /// Across from the middle for an album `d` places from it (fractional while the row moves).
    func x(_ d: Double) -> CGFloat {
        let a = abs(d)
        if a <= 1 { return CGFloat(d) * gap }
        let sign: CGFloat = d < 0 ? -1 : 1
        return sign * (gap + CGFloat(a - 1) * spacing)
    }

    /// The turn about the upright axis: the covers on the left face right, toward the middle, and the other way.
    /// (Positive turns the right-hand edge away from the viewer.)
    func angle(_ d: Double) -> Double {
        -max(-1, min(1, d)) * CoverFlowMetrics.turn
    }

    func scale(_ d: Double) -> CGFloat {
        1 - 0.16 * CGFloat(min(1, abs(d)))
    }
}

// MARK: - The stage

/// The row of covers, the gestures that move it, and the turned-over card.
struct CoverFlowStage: View {
    let albums: [Album]
    @ObservedObject var motion: CoverFlowMotion
    let style: CoverFlowStyle
    let flippedID: String?
    let flipAngle: Double
    let backShown: Bool
    let turnOver: (Album) -> Void
    let turnBack: () -> Void
    @State private var from: Double?
    @State private var sliding = false

    private var turned: Bool { flipAngle >= 90 }

    var body: some View {
        GeometryReader { geo in
            content(CoverFlowMetrics(size: geo.size))
        }
    }

    private func content(_ m: CoverFlowMetrics) -> some View {
        let pos = motion.position
        let window = visible(pos)
        return ZStack(alignment: .topLeading) {
            if turned {
                // a tap beside the turned card turns it back
                Color.clear
                    .contentShape(Rectangle())
                    .onTapGesture { turnBack() }
            }
            ForEach(window, id: \.self) { i in
                item(i, pos: pos, m: m)
            }
        }
        .frame(width: m.size.width, height: m.size.height)
        .clipped()
        .contentShape(Rectangle())
        .gesture(drag(m), including: turned ? .subviews : .all)
    }

    private func item(_ i: Int, pos: Double, m: CoverFlowMetrics) -> some View {
        let album = albums[i]
        let d = Double(i) - pos
        let a = abs(d)
        let mine = album.id == flippedID
        return CoverFlowItem(album: album, side: m.side, style: style, dim: min(1, a) * 0.32,
                             flipAngle: mine ? flipAngle : 0, backSize: mine && backShown ? m.backSize : nil,
                             turnBack: turnBack)
            .scaleEffect(m.scale(d))
            .rotation3DEffect(.degrees(m.angle(d)), axis: (x: 0, y: 1, z: 0), anchor: .center, anchorZ: 0,
                              perspective: CoverFlowMetrics.perspective)
            .opacity(a > 6 ? max(0, 7.5 - a) / 1.5 : 1)
            // while a card is turned, a tap on another cover goes through to the catcher behind and turns it back
            .allowsHitTesting(!turned || mine)
            .position(x: m.size.width / 2 + m.x(d), y: m.centerY)
            .zIndex(-a)
    }

    /// The albums within reach of the middle.
    private func visible(_ pos: Double) -> [Int] {
        guard !albums.isEmpty else { return [] }
        let c = min(max(Int(pos.rounded()), 0), albums.count - 1)
        let lo = max(0, c - CoverFlowMetrics.reach)
        let hi = min(albums.count - 1, c + CoverFlowMetrics.reach)
        return Array(lo...hi)
    }

    /// One gesture for everything while no card is turned: a slide moves the row, a touch that does not move is a
    /// tap on whatever cover is under it.
    private func drag(_ m: CoverFlowMetrics) -> some Gesture {
        DragGesture(minimumDistance: 0)
            .onChanged { v in
                if from == nil || v.translation == .zero {
                    motion.hold()
                    from = motion.position
                    sliding = false
                }
                if !sliding && abs(v.translation.width) < 6 { return }
                sliding = true
                let start = from ?? motion.position
                motion.follow(start - Double(v.translation.width / m.dragStep))
            }
            .onEnded { v in
                let slid = sliding
                from = nil
                sliding = false
                if slid {
                    let extra = -Double((v.predictedEndTranslation.width - v.translation.width) / m.dragStep)
                    motion.release(extra: extra)
                } else {
                    tap(at: v.location, m)
                }
            }
    }

    /// The cover under a tap, nearest the middle first (it is drawn over the ones behind it).
    private func tap(at p: CGPoint, _ m: CoverFlowMetrics) {
        let pos = motion.position
        let order = visible(pos).sorted { abs(Double($0) - pos) < abs(Double($1) - pos) }
        for i in order {
            let d = Double(i) - pos
            let s = m.side * m.scale(d)
            let cx = m.size.width / 2 + m.x(d)
            let half = abs(d) < 0.5 ? s / 2 : s * 0.3
            guard abs(p.x - cx) <= half, abs(p.y - m.centerY) <= s * 0.58 else { continue }
            motion.settle(to: i)
            if abs(d) < 0.5 { turnOver(albums[i]) }
            return
        }
        motion.settleNearest()
    }
}

/// One album in the row: its cover (and, while it is turned over, its songs on the back) over its reflection.
struct CoverFlowItem: View {
    let album: Album
    let side: CGFloat
    let style: CoverFlowStyle
    let dim: Double
    let flipAngle: Double
    let backSize: CGSize?
    let turnBack: () -> Void

    var body: some View {
        ZStack {
            CoverFlowCover(album: album, side: side, style: style, dim: dim)
                .modifier(CoverFlowFace(angle: flipAngle, back: false))
            if let size = backSize {
                CoverFlowBack(album: album, style: style, close: turnBack)
                    .frame(width: size.width, height: size.height)
                    .modifier(CoverFlowFace(angle: flipAngle, back: true))
            }
        }
        .frame(width: side, height: side)
        .overlay(alignment: .top) {
            CoverFlowReflection(album: album, side: side, style: style)
                .offset(y: side + 2)
                .opacity(flipAngle > 0 ? 0 : 1)
                .allowsHitTesting(false)
        }
    }
}

/// A cover, square, darker the further it stands from the middle.
struct CoverFlowCover: View {
    let album: Album
    let side: CGFloat
    let style: CoverFlowStyle
    let dim: Double

    var body: some View {
        CoverImage(trackID: album.artworkTrackID, seed: album.title, pixels: Int(side * UIScreen.main.scale))
            .frame(width: side, height: side)
            .overlay(Color.black.opacity(dim))
            .overlay(edge)
            .accessibilityHidden(true)
    }

    @ViewBuilder private var edge: some View {
        if style == .retro {
            Rectangle().stroke(Color.black, lineWidth: 1)
        } else {
            Rectangle().stroke(Color.white.opacity(0.12), lineWidth: 0.5)
        }
    }
}

/// The cover upside down under itself, fading out toward the floor.
struct CoverFlowReflection: View {
    let album: Album
    let side: CGFloat
    let style: CoverFlowStyle

    var body: some View {
        let height = floor(side * 0.34)
        let strength = style == .retro ? 0.28 : 0.34
        CoverImage(trackID: album.artworkTrackID, seed: album.title, pixels: Int(side * UIScreen.main.scale))
            .frame(width: side, height: side)
            .scaleEffect(x: 1, y: -1)
            .frame(width: side, height: height, alignment: .top)
            .clipped()
            .mask(alignment: .top) {
                LinearGradient(colors: [Color.black.opacity(strength), Color.black.opacity(0)],
                               startPoint: .top, endPoint: .bottom)
            }
            .accessibilityHidden(true)
    }
}

/// One face of the card being turned over: the front shows until it is edge-on at 90 degrees, then the back.
struct CoverFlowFace: AnimatableModifier {
    var angle: Double
    let back: Bool

    var animatableData: Double {
        get { angle }
        set { angle = newValue }
    }

    func body(content: Content) -> some View {
        let showing = back ? angle >= 90 : angle < 90
        return content
            .rotation3DEffect(.degrees(back ? angle - 180 : angle), axis: (x: 0, y: 1, z: 0), perspective: 0.4)
            .opacity(showing ? 1 : 0)
            .allowsHitTesting(showing)
    }
}

// MARK: - The back of the card

struct CoverFlowBack: View {
    let album: Album
    let style: CoverFlowStyle
    let close: () -> Void

    var body: some View {
        if style == .retro {
            CoverFlowRetroBack(album: album, close: close)
        } else {
            CoverFlowGlassBack(album: album, close: close)
        }
    }
}

/// "Artist · 1994 · 12 songs"
enum CoverFlowText {
    static func detail(_ a: Album) -> String {
        var parts = [a.artist]
        if a.year > 0 { parts.append(String(a.year)) }
        parts.append(Fmt.count(a.trackIDs.count, "song"))
        return parts.joined(separator: " \u{00B7} ")
    }
}

/// The modern back: the album with a Play button (a tap on the header turns the card back), and its songs.
struct CoverFlowGlassBack: View {
    let album: Album
    let close: () -> Void
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var player: Player

    var body: some View {
        let songs = library.tracks(album.trackIDs)
        let ids = songs.map(\.id)
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                CoverView(trackID: album.artworkTrackID, seed: album.title, side: 44, corner: 6)
                VStack(alignment: .leading, spacing: 2) {
                    Text(album.title)
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundColor(Theme.text)
                        .lineLimit(1)
                    Text(CoverFlowText.detail(album))
                        .font(.system(size: 12))
                        .foregroundColor(Theme.dim)
                        .lineLimit(1)
                }
                Spacer(minLength: 6)
                Button {
                    player.setShuffle(false)
                    app.play(ids)
                } label: {
                    Image(systemName: "play.fill")
                        .font(.system(size: 15, weight: .bold))
                        .foregroundColor(Theme.onAccent)
                        .frame(width: 38, height: 38)
                        .background(Circle().fill(Theme.accent))
                        .contentShape(Circle())
                }
                .buttonStyle(PressStyle())
                .disabled(ids.isEmpty)
                .accessibilityLabel("Play Album")
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 11)
            .contentShape(Rectangle())
            .onTapGesture { close() }
            Rectangle()
                .fill(Theme.line)
                .frame(height: 0.5)
            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(Array(songs.enumerated()), id: \.element.id) { i, t in
                        Button {
                            app.play(ids, startAt: i)
                        } label: {
                            CoverFlowGlassSongRow(track: t, number: t.trackNumber > 0 ? t.trackNumber : i + 1,
                                                  current: player.currentID == t.id)
                        }
                        .buttonStyle(CoverFlowRowStyle())
                    }
                }
                .padding(.vertical, 4)
            }
        }
        .background(LinearGradient(colors: [Color(white: 0.16), Color(white: 0.07)], startPoint: .top,
                                   endPoint: .bottom))
        .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 8, style: .continuous).stroke(Color.white.opacity(0.14), lineWidth: 0.5))
    }
}

private struct CoverFlowGlassSongRow: View {
    let track: Track
    let number: Int
    let current: Bool

    var body: some View {
        HStack(spacing: 10) {
            Group {
                if current {
                    Image(systemName: "speaker.wave.2.fill")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundColor(Theme.accent)
                } else {
                    Text(String(number))
                        .font(.system(size: 13).monospacedDigit())
                        .foregroundColor(Theme.faint)
                }
            }
            .frame(width: 22)
            Text(track.displayTitle)
                .font(.system(size: 14, weight: current ? .semibold : .regular))
                .foregroundColor(current ? Theme.accent : Theme.text)
                .lineLimit(1)
            Spacer(minLength: 6)
            Text(Fmt.time(track.duration))
                .font(.system(size: 12).monospacedDigit())
                .foregroundColor(Theme.faint)
        }
        .padding(.horizontal, 14)
        .frame(height: 34)
        .contentShape(Rectangle())
    }
}

/// A song line's press: a faint wash.
private struct CoverFlowRowStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .background(Color.white.opacity(configuration.isPressed ? 0.08 : 0))
    }
}

/// The retro back: a grey panel with the album and its songs in a list view (a tap selects a song, a tap on the
/// selected one plays the album from it). The small close box turns the card back.
struct CoverFlowRetroBack: View {
    let album: Album
    let close: () -> Void
    @EnvironmentObject var app: AppModel
    @EnvironmentObject var library: LibraryStore
    @EnvironmentObject var player: Player
    @State private var selected: String?

    var body: some View {
        let songs = library.tracks(album.trackIDs)
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 6) {
                CoverView(trackID: album.artworkTrackID, seed: album.title, side: 28, corner: 0)
                    .padding(1)
                    .overlay(RetroBevel(.sunkenThin))
                VStack(alignment: .leading, spacing: 0) {
                    Text(album.title)
                        .font(Retro.font(12, bold: true))
                        .lineLimit(1)
                    Text(CoverFlowText.detail(album))
                        .font(Retro.font(11))
                        .lineLimit(1)
                }
                .foregroundColor(Retro.text)
                Spacer(minLength: 4)
                Button(action: close) {
                    RetroCaptionButton(kind: .close)
                        .contentShape(Rectangle())
                }
                .buttonStyle(RetroPlainStyle())
                .accessibilityLabel("Show Cover")
            }
            GeometryReader { geo in
                list(songs, width: geo.size.width - 4)
                    .padding(2)
                    .frame(width: geo.size.width, height: geo.size.height, alignment: .topLeading)
                    .background(Retro.list)
                    .overlay(RetroBevel(.sunken))
            }
        }
        .padding(5)
        .background(Retro.face)
        .overlay(RetroBevel(.raised))
    }

    private func list(_ songs: [Track], width: CGFloat) -> some View {
        let numberW: CGFloat = 26
        let timeW: CGFloat = 50
        let titleW = max(40, floor(width) - numberW - timeW)
        let ids = songs.map(\.id)
        let playing = player.currentID
        return VStack(spacing: 0) {
            HStack(spacing: 0) {
                RetroStatsHeaderCell(title: "#", width: numberW, trailing: true)
                RetroStatsHeaderCell(title: "Song", width: titleW)
                RetroStatsHeaderCell(title: "Time", width: timeW, trailing: true)
            }
            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(Array(songs.enumerated()), id: \.element.id) { i, t in
                        let on = selected == t.id
                        HStack(spacing: 0) {
                            Text(String(t.trackNumber > 0 ? t.trackNumber : i + 1))
                                .padding(.trailing, 4)
                                .frame(width: numberW, alignment: .trailing)
                            Text(t.displayTitle)
                                .lineLimit(1)
                                .padding(.leading, 4)
                                .frame(width: titleW, alignment: .leading)
                            Text(Fmt.time(t.duration))
                                .padding(.trailing, 4)
                                .frame(width: timeW, alignment: .trailing)
                        }
                        .font(Retro.font(12, bold: t.id == playing).monospacedDigit())
                        .foregroundColor(on ? Color.white : Retro.text)
                        .frame(height: 19)
                        .background(on ? Retro.navy : Retro.list)
                        .contentShape(Rectangle())
                        .onTapGesture {
                            if on {
                                app.play(ids, startAt: i)
                            } else {
                                selected = t.id
                            }
                        }
                        .accessibilityElement(children: .combine)
                        .accessibilityAddTraits(.isButton)
                        .accessibilityHint("Tap again to play")
                    }
                }
            }
        }
    }
}

// MARK: - Modern pieces

/// The middle album's title and artist.
private struct CoverFlowGlassCaption: View {
    let album: Album?

    var body: some View {
        VStack(spacing: 2) {
            Text(album?.title ?? " ")
                .font(.system(size: 17, weight: .semibold))
                .foregroundColor(Color.white)
                .lineLimit(1)
            Text(album.map { CoverFlowText.detail($0) } ?? " ")
                .font(.system(size: 13))
                .foregroundColor(Theme.dim)
                .lineLimit(1)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 4)
    }
}

/// A thin track with a pill that shows where in the row the middle album is; dragging it runs through the albums.
private struct CoverFlowGlassScrubber: View {
    @ObservedObject var motion: CoverFlowMotion
    let moved: () -> Void

    var body: some View {
        GeometryReader { geo in
            bar(geo.size)
        }
        .opacity(motion.count > 1 ? 1 : 0)
        .allowsHitTesting(motion.count > 1)
        .accessibilityHidden(true)
    }

    private func bar(_ size: CGSize) -> some View {
        let last = max(1, motion.count - 1)
        let w = size.width
        let thumb = max(28, min(w * 0.3, w * 15 / CGFloat(max(motion.count, 1))))
        let travel = max(1, w - thumb)
        let frac = CGFloat(min(max(motion.position / Double(last), 0), 1))
        return ZStack(alignment: .leading) {
            Capsule()
                .fill(Color.white.opacity(0.14))
                .frame(height: 4)
            Capsule()
                .fill(Color.white.opacity(0.78))
                .frame(width: thumb, height: 6)
                .offset(x: travel * frac)
        }
        .frame(width: w, height: size.height)
        .contentShape(Rectangle())
        .gesture(
            DragGesture(minimumDistance: 0)
                .onChanged { v in
                    moved()
                    let f = Double(min(max((v.location.x - thumb / 2) / travel, 0), 1))
                    motion.follow(f * Double(last))
                }
                .onEnded { _ in motion.settleNearest() }
        )
    }
}

private struct CoverFlowGlassEmpty: View {
    var body: some View {
        VStack(spacing: 10) {
            Image(systemName: "square.stack")
                .font(.system(size: 44, weight: .light))
                .foregroundColor(Theme.faint)
            Text("No albums yet")
                .font(.headline)
                .foregroundColor(Theme.text)
            Text("Import some songs and their albums line up here.")
                .font(.subheadline)
                .foregroundColor(Theme.dim)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

// MARK: - Retro pieces

/// The window's navy caption: the cassette, "Cover Flow", and the caption buttons (the close box closes it).
private struct CoverFlowRetroCaption: View {
    let onClose: (() -> Void)?

    var body: some View {
        HStack(spacing: 5) {
            RetroCassetteIcon()
            Text("Cover Flow")
                .font(Retro.font(13, bold: true))
                .foregroundColor(.white)
                .lineLimit(1)
            Spacer(minLength: 6)
            RetroCaptionButton(kind: .minimize)
                .accessibilityHidden(true)
            RetroCaptionButton(kind: .maximize)
                .accessibilityHidden(true)
            if let close = onClose {
                Button(action: close) {
                    RetroCaptionButton(kind: .close)
                        .contentShape(Rectangle())
                }
                .buttonStyle(RetroPlainStyle())
                .padding(.leading, 2)
                .accessibilityLabel("Close")
            }
        }
        .padding(.horizontal, 3)
        .frame(height: 20)
        .background(Retro.navy)
    }
}

/// The middle album's name and artist, with Songs / Cover and Play buttons.
private struct CoverFlowRetroInfo: View {
    let album: Album?
    let turned: Bool
    let turn: () -> Void
    let play: () -> Void

    var body: some View {
        HStack(spacing: 6) {
            VStack(alignment: .leading, spacing: 1) {
                Text(album?.title ?? "No albums")
                    .font(Retro.font(13, bold: true))
                    .lineLimit(1)
                Text(album.map { CoverFlowText.detail($0) } ?? " ")
                    .font(Retro.font(12))
                    .lineLimit(1)
            }
            .foregroundColor(Retro.text)
            Spacer(minLength: 4)
            RetroTextButton(title: turned ? "Cover" : "Songs", minWidth: 68, action: turn)
                .disabled(album == nil)
            RetroTextButton(title: "Play", minWidth: 68, action: play)
                .disabled(album == nil)
        }
    }
}

/// A 1995 horizontal scroll bar: arrow buttons at the ends, a dithered track, a raised thumb. The arrows step an
/// album; a press on the track pages seven toward it; the thumb drags through the row.
private struct CoverFlowRetroScrollBar: View {
    @ObservedObject var motion: CoverFlowMotion
    let moved: () -> Void
    /// Where on the thumb the finger took it (nil: not dragging the thumb; negative: the press was on the track).
    @State private var grab: CGFloat?

    static let thickness: CGFloat = 17

    var body: some View {
        HStack(spacing: 0) {
            arrow(left: true) {
                moved()
                motion.step(-1)
            }
            GeometryReader { geo in
                track(geo.size.width)
            }
            arrow(left: false) {
                moved()
                motion.step(1)
            }
        }
        .frame(height: CoverFlowRetroScrollBar.thickness)
        .accessibilityHidden(true)
    }

    private func arrow(left: Bool, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            CoverFlowRetroArrow(left: left)
                .frame(width: CoverFlowRetroScrollBar.thickness, height: CoverFlowRetroScrollBar.thickness)
        }
        .buttonStyle(RetroButtonStyle())
    }

    private func track(_ width: CGFloat) -> some View {
        let n = motion.count
        let h = CoverFlowRetroScrollBar.thickness
        let thumbW = n > 1 ? max(10, floor(width * min(1, 15 / CGFloat(n)))) : width
        let travel = max(0, width - thumbW)
        let frac = n > 1 ? CGFloat(min(max(motion.position / Double(n - 1), 0), 1)) : 0
        let x = floor(travel * frac)
        return ZStack(alignment: .topLeading) {
            RetroDither()
            Retro.face
                .frame(width: thumbW, height: h)
                .overlay(RetroBevel(.raised))
                .offset(x: x)
        }
        .frame(width: width, height: h, alignment: .topLeading)
        .clipped()
        .contentShape(Rectangle())
        .gesture(
            DragGesture(minimumDistance: 0)
                .onChanged { v in
                    if grab == nil {
                        let onThumb = v.startLocation.x >= x && v.startLocation.x <= x + thumbW
                        grab = onThumb ? v.startLocation.x - x : -1
                        moved()
                    }
                    if let g = grab, g >= 0, travel > 0, n > 1 {
                        let f = Double(min(max((v.location.x - g) / travel, 0), 1))
                        motion.follow(f * Double(n - 1))
                    }
                }
                .onEnded { v in
                    if let g = grab, g < 0 {
                        motion.step(v.startLocation.x < x ? -7 : 7)
                    } else {
                        motion.settleNearest()
                    }
                    grab = nil
                }
        )
    }
}

/// A scroll bar arrow: a small black triangle, four columns wide.
private struct CoverFlowRetroArrow: View {
    let left: Bool

    var body: some View {
        let l = left
        Canvas { g, size in
            let cx = floor(size.width / 2)
            let cy = floor(size.height / 2)
            for c in 0..<4 {
                let x = l ? cx - 2 + CGFloat(c) : cx + 1 - CGFloat(c)
                RetroDraw.rect(g, x, cy - CGFloat(c), 1, CGFloat(2 * c + 1), Retro.text)
            }
        }
    }
}
