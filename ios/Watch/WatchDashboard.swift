import SwiftUI

struct WatchDashboard: View {
    let snapshot: WatchSnapshot
    @Environment(\.locale) private var locale

    var body: some View {
        NavigationStack {
            ScrollView {
                TimelineView(.periodic(from: .now, by: 30)) { context in
                    VStack(alignment: .leading, spacing: 10) {
                        if let name = snapshot.macName {
                            Text(name).font(.headline)
                            if let payload = snapshot.payload {
                                if payload.stopped {
                                    Text("AgentPulse isn't running").foregroundStyle(.secondary)
                                } else {
                                    let fresh = context.date.timeIntervalSince(payload.generatedAt) <= WidgetState.ageLimit
                                    summary(payload, fresh: fresh)
                                }
                            } else {
                                Text("Waiting for \(name)").foregroundStyle(.secondary)
                            }
                        } else {
                            Text("Pair a Mac in AgentPulse").font(.headline)
                            Text("Open AgentPulse on your iPhone to pair a Mac.")
                                .foregroundStyle(.secondary)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(.horizontal)
            }
            .navigationTitle("AgentPulse")
        }
    }

    private func summary(_ payload: WidgetPayload, fresh: Bool) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            CatView(cat: payload.cat, silhouette: false, animates: fresh)
                .frame(height: 54)
                .frame(maxWidth: .infinity)
            if !fresh { Text("Last known").font(.caption).foregroundStyle(.secondary) }
            if payload.agents.waiting > 0 {
                let waitingText = payload.agents.waiting == 1
                    ? String(localized: "\(payload.agents.waiting) needs you")
                    : String(localized: "\(payload.agents.waiting) need you")
                Label(waitingText, systemImage: "exclamationmark.circle")
                    .foregroundStyle(fresh ? Color.orange : Color.secondary)
            }
            Text("\(payload.agents.active) working")
            Text("\(payload.agents.idle) idle")
            Text("\(LocaleFormat.cost(payload.today.cost, locale: locale)) today").font(.caption).foregroundStyle(.secondary)
            Text("Updated \(Text(payload.generatedAt, style: .relative)) ago")
                .font(.caption2)
                .foregroundStyle(.secondary)
        }
        .monospacedDigit()
    }
}
