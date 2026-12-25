import AgentPulsePhone
import SwiftUI

/// One Mac: the cat and counts, live sessions, today; "as of"; Remove.
struct MacView: View {
    let id: String
    /// Regular width: the sessions are selectable and open in the next column.
    var session: Binding<String?>? = nil
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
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
        let freshness = payload.map {
            SnapshotFreshness.evaluate(generatedAt: $0.generatedAt, now: now, failed: model.stateTransportFailed.contains(id), directOpen: model.direct.contains(id), removed: model.removedPairings.contains(id))
        } ?? .fresh
        return ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                ScreenHeader(title: pairing.macName, back: session == nil ? ("Macs", { dismiss() }) : nil) {
                    if let p = payload {
                        let time = p.generatedAt.formatted(.dateTime.hour().minute())
                        let asOf = model.direct.contains(id)
                            ? String(localized: "As of \(time) · Connected directly")
                            : String(localized: "As of \(time) · Through the relay")
                        Text(verbatim: "\(AgentPulseWidgetView.headline(p.agents)) · \(asOf)")
                    }
                }
                notices(pairing, payload, freshness, now: now)
                if let p = payload {
                    sky(p, freshness: freshness)
                        .padding(.top, 18)
                    VStack(alignment: .leading, spacing: 0) {
                        today(p)
                            .rise(delay: 0.2)
                            .padding(.top, 22)
                        usageBalance(p.limits, now: now)
                            .padding(.top, 18)
                        HStack(alignment: .firstTextBaseline) {
                            Text("Sessions")
                                .scaledFont(17, .medium)
                                .foregroundStyle(Theme.ink)
                                .accessibilityAddTraits(.isHeader)
                            Spacer()
                            // The Mac sends at most a few sessions; the counts cover all of them.
                            Text("\(p.agents.waiting + p.agents.active) of \(p.agents.waiting + p.agents.active + p.agents.idle) active", tableName: "Phone")
                                .scaledFont(13)
                                .foregroundStyle(Theme.muted)
                                .monospacedDigit()
                        }
                        .padding(.top, 22)
                        VStack(spacing: 14) {
                            ForEach(Array(p.sessions.enumerated()), id: \.offset) { i, s in
                                sessionCard(s)
                                    .rise(delay: 0.27 + 0.07 * Double(min(i, 8)))
                            }
                        }
                        .padding(.top, 16)
                        if !p.today.costNote.isEmpty {
                            Text(p.today.localizedCostNote)
                                .scaledFont(13)
                                .foregroundStyle(Theme.muted)
                                .multilineTextAlignment(.center)
                                .frame(maxWidth: .infinity)
                                .padding(.top, 36)
                        }
                    }
                    .padding(.horizontal, 20)
                }
                Button(role: .destructive) { confirmingRemove = true } label: {
                    Label("Remove", systemImage: "trash")
                        .scaledFont(15, .semibold)
                        .foregroundStyle(Theme.ink)
                        .frame(maxWidth: .infinity, minHeight: 50)
                        .background(Theme.removeFill, in: .capsule)
                }
                .buttonStyle(PressStyle())
                .padding(.horizontal, 20)
                .padding(.top, 22)
            }
            .padding(.bottom, 24)
        }
        .background(Theme.ground)
        .navigationTitle(pairing.macName)
        .modifier(HeaderBar(split: session != nil))
        .confirmationDialog("Remove \(pairing.macName)?", isPresented: $confirmingRemove, titleVisibility: .visible) {
            Button("Remove", role: .destructive) {
                Task { await model.remove(pairing) }
            }
        } message: {
            Text("This \(UIDevice.current.model) stops showing this Mac, and the Mac stops sending to it.")
        }
    }

    /// Problems, updates, an old snapshot or a payload this app can't read, under the header.
    @ViewBuilder
    private func notices(_ pairing: Pairing, _ payload: WidgetPayload?, _ freshness: SnapshotFreshness, now: Date) -> some View {
        VStack(spacing: 12) {
            if let problem = model.problems[id] {
                Label(problem, systemImage: "exclamationmark.triangle")
                    .card()
            }
            if let p = payload {
                if let update = p.update {
                    Label("AgentPulse \(update) is available for \(pairing.macName).", systemImage: "arrow.down.circle")
                        .card()
                }
                if freshness != .fresh && !model.removedPairings.contains(id) {
                    SnapshotNotice(freshness: freshness, name: pairing.macName, generatedAt: p.generatedAt, now: now)
                        .card()
                }
            } else {
                Group {
                    switch pairing.lastState.map(PayloadFormat.check) {
                    case .macTooOld:
                        Label("Update AgentPulse on \(pairing.macName) to see its sessions.", systemImage: "arrow.down.circle")
                    case .phoneTooOld:
                        Label("Update this app to see \(pairing.macName)'s sessions.", systemImage: "arrow.down.circle")
                    default:
                        Text("Waiting for your Mac to send its first update.")
                    }
                }
                .card()
            }
        }
        .scaledFont(15)
        .foregroundStyle(Theme.muted)
        .padding(.horizontal, 20)
        .padding(.top, 16)
    }

    /// Keep room for the plan windows and sessions below the cat.
    private func sky(_ p: WidgetPayload, freshness: SnapshotFreshness) -> some View {
        SkyBand {
            CatView(cat: p.cat, silhouette: false, animates: freshness == .fresh && !p.stopped)
                .frame(width: 188, height: 96)
                .rise(6, delay: 0.05)
                .padding(.top, 16)
            Bubble(text: Text(bubble(p)), lastKnown: freshness != .fresh)
                .rise(0, delay: 0.1, scale: 0.96)
                .padding(.horizontal, 18)
                .padding(.top, 18)
            let a = p.agents
            ViewThatFits {
                HStack(spacing: 9) {
                    pill("Waiting", a.waiting, 0)
                    pill("Active", a.active, 1)
                    pill("Idle", a.idle, 2)
                }
                VStack(spacing: 9) {
                    HStack(spacing: 9) {
                        pill("Waiting", a.waiting, 0)
                        pill("Active", a.active, 1)
                    }
                    pill("Idle", a.idle, 2)
                }
                VStack(spacing: 9) {
                    pill("Waiting", a.waiting, 0)
                    pill("Active", a.active, 1)
                    pill("Idle", a.idle, 2)
                }
            }
            .padding(.horizontal, 10)
            .padding(.top, 22)
            .padding(.bottom, 20)
        }
    }

    private func pill(_ status: String, _ count: Int, _ i: Int) -> some View {
        StatusPill(status: status, count: count, padding: EdgeInsets(top: 8, leading: 8, bottom: 8, trailing: 8))
            .rise(6, delay: 0.15 + 0.06 * Double(i))
    }

    /// First match wins: who needs you, then how many work, then quiet.
    private func bubble(_ p: WidgetPayload) -> String {
        let a = p.agents
        if a.waiting > 0 {
            guard let project = p.sessions.first(where: { $0.status == "Waiting" })?.project else {
                return a.waiting == 1 ? String(localized: "\(a.waiting) needs you") : String(localized: "\(a.waiting) need you")
            }
            return a.waiting == 1
                ? String(localized: "\(project) is waiting for you.", table: "Phone")
                : String(localized: "\(project) and \(a.waiting - 1) more are waiting for you.", table: "Phone")
        }
        if a.active > 0 { return String(localized: "\(a.active) agents working.", table: "Phone") }
        if a.idle > 0 { return String(localized: "All quiet.", table: "Phone") }
        return String(localized: "No live sessions")
    }

    private func today(_ p: WidgetPayload) -> some View {
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .top, spacing: 20) { metrics(p) }
            VStack(alignment: .leading, spacing: 14) { metrics(p) }
        }
        .card()
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text("Today"))
    }

    private func usageBalance(_ limits: [WidgetPayload.Limit], now: Date) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Usage balance", tableName: "Phone")
                .scaledFont(17, .medium)
                .accessibilityAddTraits(.isHeader)
            if limits.isEmpty {
                Text("No plan limits reported by this Mac.", tableName: "Phone")
                    .scaledFont(13)
                    .foregroundStyle(Theme.muted)
            }
            ForEach(Array(limits.enumerated()), id: \.offset) { _, limit in
                VStack(alignment: .leading, spacing: 4) {
                    if limit.outOfDate(at: now) {
                        Text("\(limit.localizedLabel) limit out of date")
                            .foregroundStyle(Theme.muted)
                    } else {
                        HStack(alignment: .firstTextBaseline) {
                            Text(verbatim: limit.localizedLabel)
                            Spacer()
                            Text("\(100 - limit.percent)% remaining", tableName: "Phone")
                                .scaledFont(15, .semibold)
                                .monospacedDigit()
                        }
                        if let reset = limit.resetsAt {
                            Text("Resets \(reset.formatted(date: .abbreviated, time: .shortened))", tableName: "Phone")
                                .scaledFont(13)
                                .foregroundStyle(Theme.muted)
                        }
                        if limit.old(at: now) {
                            Text("As of \(limit.asOf.formatted(date: .abbreviated, time: .shortened))")
                                .scaledFont(13)
                                .foregroundStyle(Theme.muted)
                        }
                    }
                }
                .scaledFont(15)
                .accessibilityElement(children: .combine)
            }
        }
        .foregroundStyle(Theme.ink)
        .card()
    }

    @ViewBuilder
    private func metrics(_ p: WidgetPayload) -> some View {
        let formattedCost = LocaleFormat.cost(p.today.cost)
        metric("Tokens", LocaleFormat.tokens(p.today.tokens))
        metric(LocalizedStringKey("Est. cost"), formattedCost, table: "Phone")
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(p.today.cost == "—" ? String(localized: "Cost unavailable") : String(localized: "Cost \(formattedCost), estimate"))
        metric(LocalizedStringKey("Output"), LocaleFormat.outputRate(p.outputRate), table: "Phone")
    }

    private func metric(_ label: LocalizedStringKey, _ value: String, table: String? = nil) -> some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(label, tableName: table)
                .scaledFont(12)
                .foregroundStyle(Theme.muted)
                .lineLimit(1)
            Text(value)
                .scaledFont(25, .semibold)
                .tracking(-0.5)
                .monospacedDigit()
                .foregroundStyle(Theme.ink)
                .lineLimit(1)
                .minimumScaleFactor(0.6)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private func sessionCard(_ s: WidgetPayload.Session) -> some View {
        if let session {
            let selected = session.wrappedValue == s.key
            Button { session.wrappedValue = s.key } label: {
                SessionRow(session: s, selected: selected)
            }
            .buttonStyle(PressStyle())
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(s.project)
            .accessibilityValue(s.accessibilitySummary)
            .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
        } else {
            SessionRow(session: s, selected: false)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(s.project)
                .accessibilityValue(s.accessibilitySummary)
        }
    }
}

private struct SessionRow: View {
    let session: WidgetPayload.Session
    let selected: Bool
    @ScaledMetric(relativeTo: .caption2) private var badge = 18.0

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            // Side by side, or stacked when larger text doesn't fit.
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 20) { top }
                VStack(alignment: .leading, spacing: 10) { top }
            }
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 18) { meta }
                VStack(alignment: .leading, spacing: 4) { meta }
            }
            .scaledFont(13)
            .monospacedDigit()
            .foregroundStyle(Theme.muted)
        }
        .card(border: selected ? Theme.ink : Theme.border)
    }

    @ViewBuilder private var top: some View {
        StatusPill(status: session.status, padding: EdgeInsets(top: 8, leading: 12, bottom: 8, trailing: 12))
        HStack(spacing: 7) {
            Text(session.project.prefix(1).uppercased())
                .scaledFont(11, .semibold)
                .foregroundStyle(Theme.badgeInk)
                .frame(width: badge, height: badge)
                .background(Theme.badge(session.model), in: .rect(cornerRadius: 5, style: .continuous))
            Text(session.project)
                .scaledFont(17, .medium)
                .foregroundStyle(Theme.ink)
                .lineLimit(1)
        }
    }

    @ViewBuilder private var meta: some View {
        Text("\(LocaleFormat.tokens(session.tokens)) tokens", tableName: "Phone")
        if session.cost == "—" {
            Text(session.cost)
        } else {
            Text("\(LocaleFormat.cost(session.cost)) est.", tableName: "Phone")
        }
        if let ms = session.startedAtMs {
            Text(Date(timeIntervalSince1970: Double(ms) / 1000), style: .timer)
        }
    }
}

extension WidgetPayload.Session {
    /// Payloads carry no session id; a session keeps its project and start between updates.
    var key: String { "\(project) \(startedAtMs ?? 0)" }

    /// A session card for VoiceOver after its project name: status, model, tokens, cost
    /// and how long it has run.
    var accessibilitySummary: String {
        let formattedTokens = LocaleFormat.tokens(tokens)
        let formattedCost = LocaleFormat.cost(cost)
        var parts = [
            Palette(.light).ribbon(status).1, model, String(localized: "\(formattedTokens) tokens", table: "Phone"),
            cost == "—" ? String(localized: "Cost unavailable") : String(localized: "Cost \(formattedCost), estimate"),
        ]
        if let ms = startedAtMs {
            let running = Duration.seconds(max(0, Date.now.timeIntervalSince1970 - Double(ms) / 1000))
            let formattedDuration = running.formatted(.units(allowed: [.hours, .minutes], width: .wide))
            parts.append(String(localized: "Running for \(formattedDuration)", table: "Phone"))
        }
        return parts.joined(separator: ", ")
    }
}

/// One session of a Mac, beside the Mac's view at regular width (iPad).
struct SessionView: View {
    let id: String
    let key: String
    @Environment(AppModel.self) private var model

    var body: some View {
        let payload = model.pairing(id)?.lastState.flatMap(WidgetPayload.decode)
        if let s = payload?.sessions.first(where: { $0.key == key }) {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    ScreenHeader(title: s.project)
                    VStack(spacing: 16) {
                        row("Status") { StatusPill(status: s.status, padding: EdgeInsets(top: 8, leading: 12, bottom: 8, trailing: 12)) }
                        row("Model") { Text(s.model) }
                        if let ms = s.startedAtMs {
                            row("Running for") {
                                Text(Date(timeIntervalSince1970: Double(ms) / 1000), style: .timer)
                            }
                        }
                        let formattedCost = LocaleFormat.cost(s.cost)
                        row("Tokens") { Text(LocaleFormat.tokens(s.tokens)) }
                        row("Cost") { s.cost == "—" ? Text(s.cost) : Text("\(formattedCost) est.", tableName: "Phone") }
                            .accessibilityLabel(s.cost == "—" ? String(localized: "Cost unavailable") : String(localized: "Cost \(formattedCost), estimate"))
                    }
                    .card()
                    .rise()
                    .padding(.horizontal, 20)
                    .padding(.top, 18)
                    if let p = payload {
                        Text("As of \(p.generatedAt, format: .dateTime.hour().minute())")
                            .scaledFont(13)
                            .foregroundStyle(Theme.muted)
                            .padding(.horizontal, 40)
                            .padding(.top, 10)
                    }
                }
                .padding(.bottom, 24)
            }
            .background(Theme.ground)
            .navigationTitle(s.project)
            .modifier(HeaderBar(split: true))
        } else {
            ContentUnavailableView("Session Ended", systemImage: "terminal")
        }
    }

    private func row(_ label: LocalizedStringKey, @ViewBuilder value: () -> some View) -> some View {
        HStack {
            Text(label)
                .scaledFont(15)
                .foregroundStyle(Theme.muted)
            Spacer()
            value()
                .scaledFont(17)
                .monospacedDigit()
                .foregroundStyle(Theme.ink)
        }
        .accessibilityElement(children: .combine)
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
                .foregroundStyle(Theme.muted)
        case .unreachable:
            Text("Can't reach \(name). Showing its last known status from \(relative).")
                .foregroundStyle(Theme.muted)
        }
    }
}
