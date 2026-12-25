import SwiftUI
import WidgetKit

private struct WatchEntry: TimelineEntry {
    let date: Date
    let snapshot: WatchSnapshot
}

private struct WatchTimeline: TimelineProvider {
    func placeholder(in context: Context) -> WatchEntry {
        WatchEntry(date: .now, snapshot: .empty)
    }

    func getSnapshot(in context: Context, completion: @escaping (WatchEntry) -> Void) {
        completion(WatchEntry(date: .now, snapshot: .load()))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<WatchEntry>) -> Void) {
        let now = Date.now
        let snapshot = WatchSnapshot.load()
        let current = WatchEntry(date: now, snapshot: snapshot)
        if case .live(_, let asOf?, _) = snapshot.state(at: now) {
            let cutoff = asOf.addingTimeInterval(WidgetState.ageLimit + 1)
            let stale = WatchEntry(date: cutoff, snapshot: snapshot)
            completion(Timeline(entries: [current, stale], policy: .after(now.addingTimeInterval(15 * 60))))
        } else {
            completion(Timeline(entries: [current], policy: .never))
        }
    }
}

@main
struct AgentPulseWatchWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: WatchSnapshot.widgetKind, provider: WatchTimeline()) { entry in
            WatchComplication(entry: entry)
                .containerBackground(.background, for: .widget)
        }
        .configurationDisplayName("AgentPulse")
        .description("Your Mac's AI coding agents at a glance.")
        .supportedFamilies([.accessoryRectangular])
    }
}

private struct WatchComplication: View {
    let entry: WatchEntry
    @Environment(\.widgetRenderingMode) private var renderingMode

    var body: some View {
        HStack(spacing: 4) {
            if case .live(let payload, _, _) = entry.snapshot.state(at: entry.date) {
                CatView(cat: payload.cat, silhouette: renderingMode != .fullColor)
                    .frame(width: 44, height: 28)
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(entry.snapshot.macName ?? "AgentPulse")
                    .font(.caption2)
                    .lineLimit(1)
                status.font(.caption.weight(.semibold)).lineLimit(2)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private var status: Text {
        switch entry.snapshot.state(at: entry.date) {
        case .live(let p, _, _) where p.agents.waiting > 0:
            Text(p.agents.waiting == 1
                ? String(localized: "\(p.agents.waiting) needs you")
                : String(localized: "\(p.agents.waiting) need you"))
        case .live(let p, _, _): Text("\(p.agents.active) working")
        case .stale: Text("Last known")
        case .notRunning: Text("AgentPulse isn't running")
        case nil:
            if let name = entry.snapshot.macName { Text("Waiting for \(name)") }
            else { Text("Pair a Mac in AgentPulse") }
        }
    }
}
