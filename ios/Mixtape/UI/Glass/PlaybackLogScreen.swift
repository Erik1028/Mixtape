import SwiftUI

/// Settings ▸ Playback Log: what stopped or interrupted the music, newest first, to read or send on.
struct PlaybackLogScreen: View {
    @ObservedObject private var log = PlaybackLog.shared
    @State private var sharing = false

    var body: some View {
        List {
            Section {
                if log.entries.isEmpty {
                    Text("Nothing yet. The next time the music pauses or stops, the reason is written here.")
                        .foregroundColor(Theme.dim)
                }
                ForEach(log.entries) { e in
                    PlaybackLogRow(entry: e)
                }
            } footer: {
                Text("Why the music paused, stopped or started again. The log stays on this iPhone unless you share it.")
            }
            .listRowBackground(Theme.surface)
        }
        .listStyle(.insetGrouped)
        .clearListBackground()
        .background(GlassBackdrop())
        .navigationTitle("Playback Log")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .navigationBarTrailing) {
                Menu {
                    Button { sharing = true } label: { Label("Share\u{2026}", systemImage: "square.and.arrow.up") }
                    Button { UIPasteboard.general.string = log.text } label: { Label("Copy", systemImage: "doc.on.doc") }
                    Divider()
                    Button(role: .destructive) { log.clear() } label: { Label("Clear", systemImage: "trash") }
                } label: {
                    Image(systemName: "ellipsis.circle")
                }
                .accessibilityLabel("Log actions")
                .disabled(log.entries.isEmpty)
            }
        }
        .sheet(isPresented: $sharing) {
            ShareSheet(items: [log.text])
                .ignoresSafeArea()
        }
    }
}

private struct PlaybackLogRow: View {
    let entry: PlaybackLog.Entry

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Circle()
                .fill(entry.problem ? Theme.danger : Theme.accent.opacity(0.55))
                .frame(width: 7, height: 7)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text(entry.text)
                    .foregroundColor(Theme.text)
                    .fixedSize(horizontal: false, vertical: true)
                Text(PlaybackLog.stamp(entry.at))
                    .font(.footnote)
                    .foregroundColor(Theme.dim)
                    .monospacedDigit()
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }
}
