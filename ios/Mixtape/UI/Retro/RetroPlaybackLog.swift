import SwiftUI

/// The retro look's Playback Log window (Help ▸ Playback Log…): the same diary as the modern look's, as a list box
/// with push buttons under it.
struct RetroPlaybackLogPanel: View {
    let onClose: () -> Void
    @ObservedObject private var log = PlaybackLog.shared

    var body: some View {
        ZStack {
            // modal, like the Options dialog
            Color.clear
                .contentShape(Rectangle())
                .ignoresSafeArea()
                .onTapGesture {}
                .accessibilityHidden(true)
            window
                .frame(maxWidth: 360)
                .frame(maxHeight: 460)
                .padding(.horizontal, 8)
        }
        .transaction { t in t.animation = nil }
    }

    private var window: some View {
        VStack(spacing: 0) {
            RetroDialogCaption(title: "Playback Log", close: onClose)
            VStack(alignment: .leading, spacing: 8) {
                RetroListBox {
                    if log.entries.isEmpty {
                        RetroListNote(text: "Nothing yet. The next time the music pauses or stops, the reason is written here.")
                    } else {
                        rows
                    }
                }
                HStack(spacing: 6) {
                    RetroTextButton(title: "Copy", minWidth: 72) { UIPasteboard.general.string = log.text }
                        .disabled(log.entries.isEmpty)
                    RetroTextButton(title: "Clear", minWidth: 72) { log.clear() }
                        .disabled(log.entries.isEmpty)
                    Spacer(minLength: 0)
                    RetroTextButton(title: "Close", minWidth: 72, action: onClose)
                }
            }
            .padding(8)
        }
        .padding(3)
        .background(Retro.face)
        .overlay(RetroBevel(.raised))
    }

    private var rows: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(log.entries) { e in
                    VStack(alignment: .leading, spacing: 1) {
                        Text(PlaybackLog.stamp(e.at))
                            .font(Retro.font(11))
                            .foregroundColor(Retro.text.opacity(0.65))
                        Text((e.problem ? "! " : "") + e.text)
                            .font(Retro.font(13))
                            .foregroundColor(Retro.text)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .padding(.horizontal, 5)
                    .padding(.vertical, 4)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .accessibilityElement(children: .combine)
                }
            }
        }
    }
}
