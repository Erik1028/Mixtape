import SwiftUI
import AVKit
import AVFoundation
import Combine

/// The system's AirPlay / Bluetooth output picker (AVRoutePickerView). A tap opens the route menu. Sized by the
/// caller; its glyph is drawn in `tint`, and in `activeTint` while the sound goes somewhere other than the phone.
struct RoutePicker: UIViewRepresentable {
    var tint: UIColor = .white
    var activeTint: UIColor = UIColor(Theme.accent)

    func makeUIView(context: Context) -> AVRoutePickerView {
        let view = AVRoutePickerView(frame: .zero)
        view.backgroundColor = .clear
        view.prioritizesVideoDevices = false
        view.tintColor = tint
        view.activeTintColor = activeTint
        return view
    }

    func updateUIView(_ view: AVRoutePickerView, context: Context) {
        view.tintColor = tint
        view.activeTintColor = activeTint
    }
}

/// The route picker as a round glass button that matches GlassIconButton: the app's own AirPlay symbol (accent
/// while the sound plays on AirPlay, Bluetooth or in the car), with the system picker over it taking the tap.
struct GlassRouteButton: View {
    var size: CGFloat = 46

    @State private var external = false

    var body: some View {
        ZStack {
            Image(systemName: "airplayaudio")
                .font(.system(size: size * 0.38, weight: .semibold))
                .foregroundColor(external ? Theme.accent : Color.white)
                .accessibilityHidden(true)
            RoutePicker(tint: .clear, activeTint: .clear)
                .frame(width: size, height: size)
                .accessibilityLabel("AirPlay")
        }
        .frame(width: size, height: size)
        .contentShape(Circle())
        .glassSurface(Circle(), interactive: true)
        .onAppear { external = RoutePickerState.isExternal() }
        .onReceive(RoutePickerState.changes) { _ in
            external = RoutePickerState.isExternal()
        }
    }
}

/// Where the sound goes right now.
private enum RoutePickerState {
    static let changes: AnyPublisher<Notification, Never> = NotificationCenter.default
        .publisher(for: AVAudioSession.routeChangeNotification)
        .receive(on: DispatchQueue.main)
        .eraseToAnyPublisher()

    private static let externalPorts: Set<AVAudioSession.Port> = [
        .airPlay, .bluetoothA2DP, .bluetoothLE, .bluetoothHFP, .carAudio,
    ]

    static func isExternal() -> Bool {
        AVAudioSession.sharedInstance().currentRoute.outputs.contains { externalPorts.contains($0.portType) }
    }
}
