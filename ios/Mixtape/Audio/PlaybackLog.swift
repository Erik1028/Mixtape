import AVFoundation
import Combine
import UIKit

/// Why the music stopped, started again or went somewhere else: a short diary the listener can read and share
/// (Settings ▸ Playback Log, Help ▸ Playback Log… in the retro look). iOS stops a player for many reasons and tells
/// nobody afterwards, so each one is written down the moment it happens. Kept on the phone only.
@MainActor
final class PlaybackLog: ObservableObject {
    static let shared = PlaybackLog()

    struct Entry: Codable, Identifiable, Equatable {
        var id = UUID()
        let at: Date
        let text: String
        /// The music stopped (or nearly did) without the listener asking for it.
        let problem: Bool
    }

    /// Newest first.
    @Published private(set) var entries: [Entry] = []

    private static let limit = 200
    private static let file = Paths.support.appendingPathComponent("playback-log.json")
    private let queue = DispatchQueue(label: "mixtape.playbacklog", qos: .utility)

    private init() {
        if let data = try? Data(contentsOf: Self.file),
           let old = try? JSONDecoder().decode([Entry].self, from: data) {
            entries = old
        }
        if Harness.screen == "playbackLog" || Harness.screen == "retroPlaybackLog" { entries = Self.demo }
    }

    func add(_ text: String, problem: Bool = false) {
        entries.insert(Entry(at: Date(), text: text, problem: problem), at: 0)
        if entries.count > Self.limit { entries.removeLast(entries.count - Self.limit) }
        write()
    }

    func clear() {
        entries = []
        write()
    }

    private func write() {
        let now = entries
        // one after another, so an older copy never lands last
        queue.async {
            guard let data = try? JSONEncoder().encode(now) else { return }
            try? data.write(to: Self.file, options: .atomic)
        }
    }

    // MARK: Text

    private static let dayAndTime: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "yyyy-MM-dd HH:mm:ss"
        return f
    }()

    static func stamp(_ d: Date) -> String { dayAndTime.string(from: d) }

    /// The whole log as text, oldest first, for the clipboard and the share sheet.
    var text: String {
        let device = UIDevice.current
        let version = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""
        let head = "Mixtape for iPhone \(version), iOS \(device.systemVersion)" + (LiveContainer.isHost ? ", LiveContainer" : "")
        let lines = entries.reversed().map { Self.stamp($0.at) + ($0.problem ? "  ! " : "    ") + $0.text }
        return ([head, ""] + lines).joined(separator: "\n")
    }

    /// The memory iOS counts against the app, MB (what it goes by when it closes apps to make room).
    nonisolated static func memoryMB() -> Int {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let kr = withUnsafeMutablePointer(to: &info) { p in
            p.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { q in
                task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), q, &count)
            }
        }
        return kr == KERN_SUCCESS ? Int(info.phys_footprint / 1_048_576) : 0
    }

    /// For the simulator job's screenshots.
    private static var demo: [Entry] {
        let now = Date()
        func e(_ ago: Double, _ text: String, _ problem: Bool = false) -> Entry {
            Entry(at: now.addingTimeInterval(-ago), text: text, problem: problem)
        }
        return [
            e(40, "Playing on"),
            e(41, "The sound output changed (AirPods Pro)"),
            e(900, "Playing on after the interruption"),
            e(931, "Interrupted by iOS (a call, Siri, an alarm or another app's sound)", true),
            e(4_000, "Paused from the lock screen, headphones or Control Center"),
            e(9_000, "The queue ended"),
        ]
    }
}
