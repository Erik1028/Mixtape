import SwiftUI

// The sleep timer's pieces both looks share: the choices and their names, and a live countdown.

/// The sleep timer's choices (minutes), as both looks offer them, plus "End of Song".
enum SleepTimerChoices {
    static let minutes = [15, 30, 45, 60, 90]

    /// "15 Minutes", "1 Hour", "1 Hour 30 Minutes".
    static func title(_ m: Int) -> String {
        if m < 60 { return "\(m) Minutes" }
        let h = m / 60, r = m % 60
        let hours = h == 1 ? "1 Hour" : "\(h) Hours"
        return r == 0 ? hours : hours + " \(r) Minutes"
    }

    /// The menu's own title: when the music stops, as a clock time (a menu built a while ago still has that
    /// right; a countdown in it would not be).
    @MainActor
    static func menuTitle(_ player: Player) -> String {
        if player.sleepAfterSong { return "Sleep Timer: End of Song" }
        if let end = player.sleepEndsAt {
            return "Sleep Timer: Stops at " + end.formatted(date: .omitted, time: .shortened)
        }
        return "Sleep Timer"
    }
}

/// What is left of the sleep timer, counting down each second ("23:41"), "End of Song", or "Off". Takes the font
/// and colour of where it sits.
struct SleepTimerCountdown: View {
    @EnvironmentObject var player: Player

    var body: some View {
        if let end = player.sleepEndsAt {
            TimelineView(.periodic(from: Date(), by: 1)) { ctx in
                Text(Fmt.time(max(0, end.timeIntervalSince(ctx.date))))
                    .monospacedDigit()
            }
        } else if player.sleepAfterSong {
            Text("End of Song")
        } else {
            Text("Off")
        }
    }
}
