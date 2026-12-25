import AgentPulsePhone
import SwiftUI

/// The paired Macs: name, last update and agents; an empty state with "Pair a Mac".
/// Compact width (iPhone, narrow iPad windows) pushes a Mac's view; regular width (iPad)
/// shows Macs, the selected Mac and the selected session side by side. Both keep the
/// selected Mac in `model.path`, so it survives a size class change.
struct MacsView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.horizontalSizeClass) private var sizeClass
    /// The Mac and its session; the Macs column opens from the toolbar or in landscape.
    @State private var columns = NavigationSplitViewVisibility.doubleColumn

    var body: some View {
        @Bindable var model = model
        Group {
            if sizeClass == .regular, model.loadError == nil, let first = model.pairings.first {
                // Portrait hides the Macs column, so with none chosen the first one shows.
                let selected = model.path.first ?? first.id
                NavigationSplitView(columnVisibility: $columns) {
                    macs(selection: Binding(
                        get: { selected },
                        set: {
                            model.path = $0.map { [$0] } ?? []
                            model.session = nil
                        }))
                } content: {
                    MacView(id: selected, session: $model.session)
                } detail: {
                    if let key = model.session {
                        SessionView(id: selected, key: key)
                    } else {
                        ContentUnavailableView("No Session Selected", systemImage: "terminal")
                    }
                }
            } else {
                NavigationStack(path: $model.path) {
                    macs(selection: nil)
                        .navigationDestination(for: String.self) { MacView(id: $0) }
                }
            }
        }
        .sheet(item: $model.pairRequest) { PairView(request: $0) }
        .sheet(isPresented: $model.settingsShown) { SettingsView() }
    }

    private func macs(selection: Binding<String?>?) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                ScreenHeader(title: String(localized: "Macs")) {
                    EmptyView()
                } trailing: {
                    RoundButton(title: LocalizedStringResource("Settings", table: "Phone"), systemImage: "gearshape") { model.settingsShown = true }
                    if !model.pairings.isEmpty {
                        RoundButton(title: "Pair a Mac", systemImage: "plus") { model.pairRequest = PairRequest() }
                    }
                }
                if model.removalFailed {
                    Label(String(localized: "Could not finish removing a pairing. Reopen the app to retry.", table: "Phone"),
                          systemImage: "exclamationmark.triangle").card()
                } else if model.removalPending {
                    Text(String(localized: "Pairing removed. Waiting for the relay to confirm.", table: "Phone"))
                        .scaledFont(14)
                        .foregroundStyle(Theme.muted)
                        .padding(.horizontal, 20)
                }
                if let error = model.loadError {
                    ContentUnavailableView(
                        "Can't Read Your Macs", systemImage: "exclamationmark.triangle",
                        description: Text(error))
                } else if model.pairings.isEmpty {
                    empty
                } else {
                    VStack(spacing: 14) {
                        ForEach(Array(model.pairings.enumerated()), id: \.element.id) { i, p in
                            macCard(p, selection: selection)
                                .rise(delay: 0.07 * Double(min(i, 8)))
                        }
                    }
                    .padding(.horizontal, 20)
                    .padding(.top, 18)
                }
            }
            .padding(.bottom, 24)
        }
        .background(Theme.ground)
        .navigationTitle("Macs")
        .modifier(HeaderBar(split: selection != nil))
    }

    @ViewBuilder
    private func macCard(_ p: Pairing, selection: Binding<String?>?) -> some View {
        let row = TimelineView(.periodic(from: .now, by: 30)) { context in
            MacRow(pairing: p, direct: model.direct.contains(p.id), problem: model.problems[p.id], failed: model.stateTransportFailed.contains(p.id), removed: model.removedPairings.contains(p.id), now: context.date)
                .card(border: selection?.wrappedValue == p.id ? Theme.ink : Theme.border)
        }
        if let selection {
            Button { selection.wrappedValue = p.id } label: { row }
                .buttonStyle(PressStyle())
                .accessibilityAddTraits(selection.wrappedValue == p.id ? .isSelected : [])
        } else {
            NavigationLink(value: p.id) { row }
                .buttonStyle(PressStyle())
        }
    }

    /// No Macs: the sleeping cat, the pairing steps, Pair a Mac.
    private var empty: some View {
        VStack(spacing: 22) {
            SkyBand {
                if let cat = Theme.sleepingCat {
                    CatView(cat: cat, silhouette: true)
                        .foregroundStyle(Theme.muted)
                        .frame(width: 188, height: 110)
                        .padding(.top, 40)
                }
                Bubble(text: Text("1. Install AgentPulse on your Mac from agentpulse.snitco.com.\n2. Open it, choose Phones in the sidebar, and click Pair a Phone.\n3. Tap Pair a Mac below and scan the code."))
                    .rise(0, delay: 0.1, scale: 0.96)
                    .padding(.horizontal, 18)
                    .padding(.top, 18)
                    .padding(.bottom, 28)
            }
            PrimaryButton(title: "Pair a Mac") { model.pairRequest = PairRequest() }
            .padding(.horizontal, 20)
            .rise(delay: 0.2)
        }
        .padding(.top, 18)
    }
}

private struct MacRow: View {
    let pairing: Pairing
    let direct: Bool
    let problem: String?
    let failed: Bool
    let removed: Bool
    let now: Date

    var body: some View {
        let payload = pairing.lastState.flatMap(WidgetPayload.decode)
        HStack(alignment: .top, spacing: 14) {
            Group {
                if let cat = payload?.cat ?? Theme.sleepingCat {
                    CatView(cat: cat, silhouette: payload == nil)
                        .foregroundStyle(Theme.muted)
                }
            }
            .frame(width: 64, height: 64)
            .background(Theme.sky, in: .rect(cornerRadius: 16, style: .continuous))
            .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 8) {
                Text(pairing.macName)
                    .scaledFont(17, .medium)
                    .foregroundStyle(Theme.ink)
                if let payload {
                    let freshness = SnapshotFreshness.evaluate(generatedAt: payload.generatedAt, now: now, failed: failed, directOpen: direct, removed: removed)
                    if freshness != .fresh {
                        Text("Last known")
                        if !removed {
                            SnapshotNotice(freshness: freshness, name: pairing.macName, generatedAt: payload.generatedAt, now: now)
                        }
                    }
                    // In a row, or stacked when larger text doesn't fit.
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: 6) { pills(payload.agents) }
                        VStack(alignment: .leading, spacing: 6) { pills(payload.agents) }
                    }
                }
                Group {
                    if let problem {
                        Text(problem)
                    } else if payload == nil,
                        let check = pairing.lastState.map(PayloadFormat.check),
                        check == .macTooOld || check == .phoneTooOld
                    {
                        Text("Needs an update")
                    } else if let at = pairing.lastStateAt {
                        if direct {
                            Text("Updated \(at, format: .relative(presentation: .named)) · Direct")
                        } else {
                            Text("Updated \(at, format: .relative(presentation: .named))")
                        }
                    } else {
                        Text("Waiting for your Mac")
                    }
                }
            }
            .scaledFont(13)
            .foregroundStyle(Theme.muted)
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private func pills(_ a: WidgetPayload.Agents) -> some View {
        let pad = EdgeInsets(top: 6, leading: 10, bottom: 6, trailing: 10)
        StatusPill(status: "Waiting", count: a.waiting, compact: true, padding: pad)
        StatusPill(status: "Active", count: a.active, compact: true, padding: pad)
        StatusPill(status: "Idle", count: a.idle, compact: true, padding: pad)
    }
}
