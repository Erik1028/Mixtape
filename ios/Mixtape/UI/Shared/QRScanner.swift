import SwiftUI
import AVFoundation
import UIKit

// The camera QR scanner for pairing with the PC (the code in Mixtape ▸ Settings ▸ Phone on the PC). The capture
// session lives in its own small object off the main thread; the view controller shows the picture; QRScannerPane
// adds the camera permission and says, in either look, when the camera is not allowed or not there.

// MARK: - Capture

/// The capture session and its metadata output. Started and stopped on its own queue (startRunning blocks).
final class QRCaptureEngine: NSObject, AVCaptureMetadataOutputObjectsDelegate, @unchecked Sendable {
    let session = AVCaptureSession()
    private let queue = DispatchQueue(label: "mixtape.qr")
    private let lock = NSLock()
    private var handler: (@Sendable (String) -> Void)?
    private var configured = false

    /// Starts the camera; `found` gets every QR code's text (on the capture queue), `failed` is called when there
    /// is no camera to use.
    func start(found: @escaping @Sendable (String) -> Void, failed: @escaping @Sendable () -> Void) {
        lock.lock()
        handler = found
        lock.unlock()
        queue.async { [weak self] in
            guard let self else { return }
            if !self.configured {
                guard self.configure() else {
                    failed()
                    return
                }
                self.configured = true
            }
            if !self.session.isRunning { self.session.startRunning() }
        }
    }

    func stop() {
        lock.lock()
        handler = nil
        lock.unlock()
        queue.async { [weak self] in
            guard let self, self.session.isRunning else { return }
            self.session.stopRunning()
        }
    }

    private func configure() -> Bool {
        session.beginConfiguration()
        defer { session.commitConfiguration() }
        guard let device = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back)
                ?? AVCaptureDevice.default(for: .video),
              let input = try? AVCaptureDeviceInput(device: device),
              session.canAddInput(input) else { return false }
        session.addInput(input)
        let output = AVCaptureMetadataOutput()
        guard session.canAddOutput(output) else { return false }
        session.addOutput(output)
        output.setMetadataObjectsDelegate(self, queue: queue)
        guard output.availableMetadataObjectTypes.contains(.qr) else { return false }
        output.metadataObjectTypes = [.qr]
        return true
    }

    func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput metadataObjects: [AVMetadataObject],
                        from connection: AVCaptureConnection) {
        for case let code as AVMetadataMachineReadableCodeObject in metadataObjects {
            guard let text = code.stringValue, !text.isEmpty else { continue }
            lock.lock()
            let h = handler
            lock.unlock()
            h?(text)
            return
        }
    }
}

/// The camera picture, filling its view. Hands on the first code it sees, then waits until `rearm()` (a code that
/// was not a Mixtape link: look again).
final class QRScannerController: UIViewController {
    var onCode: ((String) -> Void)?
    var onFailure: (() -> Void)?
    private let engine = QRCaptureEngine()
    private var preview: AVCaptureVideoPreviewLayer?
    private var armed = true

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .black
        let layer = AVCaptureVideoPreviewLayer(session: engine.session)
        layer.videoGravity = .resizeAspectFill
        view.layer.addSublayer(layer)
        preview = layer
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        preview?.frame = view.bounds
    }

    override func viewWillAppear(_ animated: Bool) {
        super.viewWillAppear(animated)
        engine.start(found: { [weak self] text in
            Task { @MainActor in self?.deliver(text) }
        }, failed: { [weak self] in
            Task { @MainActor in self?.onFailure?() }
        })
    }

    override func viewWillDisappear(_ animated: Bool) {
        super.viewWillDisappear(animated)
        engine.stop()
    }

    private func deliver(_ text: String) {
        guard armed else { return }
        armed = false
        onCode?(text)
    }

    func rearm() { armed = true }
}

/// The scanner for SwiftUI. Bump `rearm` to make it look for another code.
struct QRScannerView: UIViewControllerRepresentable {
    var onCode: (String) -> Void
    var onFailure: () -> Void = {}
    var rearm: Int = 0

    func makeUIViewController(context: Context) -> QRScannerController {
        let vc = QRScannerController()
        vc.onCode = onCode
        vc.onFailure = onFailure
        context.coordinator.rearm = rearm
        return vc
    }

    func updateUIViewController(_ vc: QRScannerController, context: Context) {
        vc.onCode = onCode
        vc.onFailure = onFailure
        if context.coordinator.rearm != rearm {
            context.coordinator.rearm = rearm
            vc.rearm()
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator() }

    final class Coordinator {
        var rearm = 0
    }
}

// MARK: - Permission

enum QRCameraState: Equatable {
    case checking
    case ready
    /// The listener said no (or the device's restrictions do).
    case denied
    /// No camera here (the simulator), or it could not be started.
    case unavailable
}

/// Asks for the camera the first time; remembers what iOS said.
@MainActor
final class QRCamera: ObservableObject {
    @Published private(set) var state: QRCameraState = .checking

    func check() {
        guard AVCaptureDevice.default(for: .video) != nil else {
            state = .unavailable
            return
        }
        switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized:
            state = .ready
        case .notDetermined:
            state = .checking
            // iOS answers on a queue of its own: an explicitly Sendable closure (never taken for main-actor code),
            // which then hops to the main actor itself.
            AVCaptureDevice.requestAccess(for: .video) { @Sendable granted in
                Task { @MainActor in self.state = granted ? .ready : .denied }
            }
        case .denied, .restricted:
            state = .denied
        @unknown default:
            state = .denied
        }
    }

    func failed() { state = .unavailable }

    static func openSettings() {
        guard let url = URL(string: UIApplication.openSettingsURLString) else { return }
        UIApplication.shared.open(url)
    }
}

// MARK: - The pane

/// The camera with its permission handled: the picture when it may be used, otherwise a few words (and a way to
/// the Settings app) in the look's own style. `retro`: black on the 1995 grey; else white on the dark ground.
struct QRScannerPane: View {
    var retro = false
    var rearm = 0
    let onCode: (String) -> Void
    @StateObject private var camera = QRCamera()

    var body: some View {
        ZStack {
            switch camera.state {
            case .ready:
                QRScannerView(onCode: onCode, onFailure: { camera.failed() }, rearm: rearm)
                if !retro {
                    // where to hold the code
                    RoundedRectangle(cornerRadius: 30, style: .continuous)
                        .strokeBorder(Color.white.opacity(0.85), lineWidth: 3)
                        .frame(width: 240, height: 240)
                        .shadow(color: Color.black.opacity(0.4), radius: 12)
                        .allowsHitTesting(false)
                }
            case .checking:
                Color.black
            case .denied:
                message(title: "Mixtape can't use the camera",
                        text: "Allow it in Settings \u{25B8} Privacy & Security \u{25B8} Camera \u{25B8} Mixtape, or pair with the PC's address and 6-digit code instead.",
                        settings: true)
            case .unavailable:
                message(title: "No camera to scan with",
                        text: "Pair with the PC's address and 6-digit code instead (they are under the QR code on the PC).",
                        settings: false)
            }
        }
        .onAppear { camera.check() }
    }

    @ViewBuilder
    private func message(title: String, text: String, settings: Bool) -> some View {
        if retro {
            VStack(alignment: .leading, spacing: 8) {
                Text(title)
                    .font(Retro.font(13, bold: true))
                    .foregroundColor(Retro.text)
                Text(text)
                    .font(Retro.font(12))
                    .foregroundColor(Retro.text)
                    .fixedSize(horizontal: false, vertical: true)
                if settings {
                    RetroTextButton(title: "Open Settings", minWidth: 110) { QRCamera.openSettings() }
                }
            }
            .padding(10)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .background(Retro.face)
        } else {
            VStack(spacing: 10) {
                Image(systemName: "camera.fill")
                    .font(.system(size: 34, weight: .light))
                    .foregroundColor(Theme.faint)
                Text(title)
                    .font(.headline)
                    .foregroundColor(Theme.text)
                    .multilineTextAlignment(.center)
                Text(text)
                    .font(.subheadline)
                    .foregroundColor(Theme.dim)
                    .multilineTextAlignment(.center)
                if settings {
                    GlassPillButton(title: "Open Settings", systemName: "gearshape") { QRCamera.openSettings() }
                        .frame(maxWidth: 240)
                        .padding(.top, 6)
                }
            }
            .padding(28)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Color.black)
        }
    }
}
