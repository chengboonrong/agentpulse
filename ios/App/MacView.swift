import AgentPulsePhone
import SwiftUI

/// One Mac: the cat and counts, live sessions, today; "as of"; Remove.
struct MacView: View {
    let id: String
    /// Regular width: the sessions are selectable and open in the next column.
    var session: Binding<String?>? = nil
    @Environment(AppModel.self) private var model
    @Environment(\.colorScheme) private var scheme
    @State private var confirmingRemove = false

    var body: some View {
        if let pairing = model.pairing(id) {
            TimelineView(.periodic(from: .now, by: 30)) { context in
                content(pairing, now: context.date)
            }
        } else {
            ContentUnavailableView("Removed", systemImage: "laptopcomputer.slash")
        }
    }

    private func content(_ pairing: Pairing, now: Date) -> some View {
        let payload = pairing.lastState.flatMap(WidgetPayload.decode)
        let palette = Palette(scheme)
        return List(selection: session) {
            if let problem = model.problems[id] {
                Section {
                    Label(problem, systemImage: "exclamationmark.triangle")
                        .foregroundStyle(.red)
                }
            }
            if let p = payload {
                if let update = p.update {
                    Section {
                        Label("AgentPulse \(update) is available for \(pairing.macName).", systemImage: "arrow.down.circle")
                            .foregroundStyle(.secondary)
                    }
                }
                let freshness = SnapshotFreshness.evaluate(generatedAt: p.generatedAt, now: now, failed: model.stateTransportFailed.contains(id), directOpen: model.direct.contains(id), removed: model.removedPairings.contains(id))
                Section {
                    if freshness != .fresh && !model.removedPairings.contains(id) {
                        SnapshotNotice(freshness: freshness, name: pairing.macName, generatedAt: p.generatedAt, now: now)
                    }
                    CatView(cat: p.cat, silhouette: false, animates: freshness == .fresh && !p.stopped)
                        .frame(height: 120)
                        .frame(maxWidth: .infinity)
                        .padding(8)
                        .background(palette.stage, in: .rect(cornerRadius: 12))
                        .listRowInsets(EdgeInsets(top: 8, leading: 8, bottom: 8, trailing: 8))
                    LabeledContent("Needs you", value: p.agents.waiting, format: .number)
                    LabeledContent("Working", value: p.agents.active, format: .number)
                    LabeledContent("Idle", value: p.agents.idle, format: .number)
                } header: {
                    Text(freshness == .fresh ? AgentPulseWidgetView.headline(p.agents) :
                        String(format: String(localized: "last_known_counts"), AgentPulseWidgetView.headline(p.agents)))
                } footer: {
                    if model.direct.contains(id) {
                        Text("As of \(p.generatedAt, format: .dateTime.hour().minute()) · Connected directly")
                    } else {
                        Text("As of \(p.generatedAt, format: .dateTime.hour().minute()) · Through the relay")
                    }
                }
                Section("Sessions") {
                    if p.sessions.isEmpty {
                        Text("No live sessions")
                            .foregroundStyle(.secondary)
                    }
                    ForEach(Array(p.sessions.enumerated()), id: \.offset) { _, s in
                        SessionRow(session: s, palette: palette)
                            .tag(s.key)
                    }
                }
                Section {
                    LabeledContent("Tokens", value: p.today.tokens)
                    LabeledContent("Cost", value: p.today.cost)
                        .accessibilityLabel(p.today.cost == "—" ? String(localized: "Cost unavailable") : String(localized: "Cost \(p.today.cost), estimate"))
                    LabeledContent("Output rate", value: p.localizedOutputRate)
                } header: {
                    Text("Today")
                } footer: {
                    if !p.today.costNote.isEmpty { Text(p.today.localizedCostNote) }
                }
            } else {
                Section {
                    switch pairing.lastState.map(PayloadFormat.check) {
                    case .macTooOld:
                        Label("Update AgentPulse on \(pairing.macName) to see its sessions.", systemImage: "arrow.down.circle")
                            .foregroundStyle(.secondary)
                    case .phoneTooOld:
                        Label("Update this app to see \(pairing.macName)'s sessions.", systemImage: "arrow.down.circle")
                            .foregroundStyle(.secondary)
                    default:
                        Text("Waiting for your Mac to send its first update.")
                            .foregroundStyle(.secondary)
                    }
                }
            }
            Section {
                Button("Remove", role: .destructive) { confirmingRemove = true }
            }
        }
        .navigationTitle(pairing.macName)
        .confirmationDialog("Remove \(pairing.macName)?", isPresented: $confirmingRemove, titleVisibility: .visible) {
            Button("Remove", role: .destructive) {
                Task { await model.remove(pairing) }
            }
        } message: {
            Text("This \(UIDevice.current.model) stops showing this Mac, and the Mac stops sending to it.")
        }
    }
}

private struct SessionRow: View {
    let session: WidgetPayload.Session
    let palette: Palette

    var body: some View {
        let (color, status) = palette.ribbon(session.status)
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(session.project)
                    .font(.headline)
                    .lineLimit(1)
                Spacer()
                if let ms = session.startedAtMs {
                    Text(Date(timeIntervalSince1970: Double(ms) / 1000), style: .timer)
                        .font(.subheadline.monospacedDigit())
                        .foregroundStyle(.secondary)
                }
            }
            HStack(spacing: 6) {
                Text(status)
                    .font(.caption.weight(.bold))
                    .foregroundStyle(.white)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 1)
                    .background(color, in: .capsule)
                Text("\(session.model) · \(session.tokens) tokens · \(session.cost)")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

extension WidgetPayload.Session {
    /// Payloads carry no session id; a session keeps its project and start between updates.
    var key: String { "\(project) \(startedAtMs ?? 0)" }
}

/// One session of a Mac, beside the Mac's view at regular width (iPad).
struct SessionView: View {
    let id: String
    let key: String
    @Environment(AppModel.self) private var model
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let payload = model.pairing(id)?.lastState.flatMap(WidgetPayload.decode)
        if let s = payload?.sessions.first(where: { $0.key == key }) {
            let (color, status) = Palette(scheme).ribbon(s.status)
            List {
                Section {
                    LabeledContent("Status") {
                        Text(status)
                            .font(.callout.weight(.bold))
                            .foregroundStyle(.white)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 2)
                            .background(color, in: .capsule)
                    }
                    LabeledContent("Model", value: s.model)
                    if let ms = s.startedAtMs {
                        LabeledContent("Running for") {
                            Text(Date(timeIntervalSince1970: Double(ms) / 1000), style: .timer)
                                .monospacedDigit()
                        }
                    }
                    LabeledContent("Tokens", value: s.tokens)
                    LabeledContent("Cost", value: s.cost)
                        .accessibilityLabel(s.cost == "—" ? String(localized: "Cost unavailable") : String(localized: "Cost \(s.cost), estimate"))
                } footer: {
                    if let p = payload {
                        Text("As of \(p.generatedAt, format: .dateTime.hour().minute())")
                    }
                }
            }
            .navigationTitle(s.project)
        } else {
            ContentUnavailableView("Session Ended", systemImage: "terminal")
        }
    }
}

/// Beside the cached counts, using the snapshot time rather than the last relay fetch.
@MainActor
struct SnapshotNotice: View {
    let freshness: SnapshotFreshness
    let name: String
    let generatedAt: Date
    let now: Date

    private static let relativeFormatter = RelativeDateTimeFormatter()

    var body: some View {
        let relative = Self.relativeFormatter.localizedString(for: generatedAt, relativeTo: now)
        switch freshness {
        case .fresh:
            EmptyView()
        case .macQuiet:
            Text("\(name) last updated \(relative). It may be asleep or offline.")
                .foregroundStyle(.secondary)
        case .unreachable:
            Text("Can't reach \(name). Showing its last known status from \(relative).")
                .foregroundStyle(.secondary)
        }
    }
}
