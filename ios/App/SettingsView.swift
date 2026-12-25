import AgentPulsePhone
import SwiftUI

struct SettingsView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        @Bindable var model = model
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 28) {
                    ScreenHeader(title: String(localized: "Settings", table: "Phone")) {
                        EmptyView()
                    } trailing: {
                        RoundButton(title: LocalizedStringResource("Done", table: "Phone"), systemImage: "xmark") { dismiss() }
                    }
                    .padding(.horizontal, -20)
                    CardSection(title: "Macs") {
                        if model.pairings.isEmpty {
                            ContentUnavailableView("No Macs", systemImage: "laptopcomputer")
                        }
                        ForEach(Array(model.pairings.enumerated()), id: \.element.id) { i, p in
                            if i > 0 { CardDivider() }
                            NavigationLink { MacSettingsView(pairing: p) } label: {
                                ChevronLabel(title: Text(p.macName))
                            }
                            .buttonStyle(PressStyle())
                            .cardRow()
                        }
                    }
                    CardSection {
                        NavigationLink {
                            NotificationsView()
                        } label: {
                            ChevronLabel(title: Text("Notifications"), value: notificationSummary)
                        }
                        .buttonStyle(PressStyle())
                        .cardRow()
                    }
                    CardSection(title: "Connection") {
                        Toggle("Connect directly on the same network", isOn: $model.directEnabled)
                            .tint(nil)
                            .cardRow()
                    }
                    CardSection(title: "About") {
                        LabeledContent("Version", value: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "—")
                            .cardRow()
                        CardDivider()
                        Link(destination: URL(string: "https://agentpulse.snitco.com/privacy.html")!) {
                            HStack {
                                Text("Privacy Policy")
                                Spacer()
                                Image(systemName: "arrow.up.right")
                                    .scaledFont(13, .semibold)
                                    .foregroundStyle(Theme.muted)
                                    .accessibilityHidden(true)
                            }
                        }
                        .cardRow()
                        CardDivider()
                        LabeledContent("Relay", value: relayHosts)
                            .cardRow()
                    }
                }
                .padding(.horizontal, 20)
                .padding(.bottom, 24)
            }
            .background(Theme.ground)
            .navigationTitle(Text("Settings", tableName: "Phone"))
            .modifier(HeaderBar(split: false))
            .navigationDestination(isPresented: $model.notificationsShown) { NotificationsView() }
        }
    }

    private var notificationSummary: String {
        // Show the effective choices sent to the Macs.
        guard model.notificationsAllowed else { return String(localized: "Off") }
        let choices = model.notifyChoices
        let names = [(choices.waiting, String(localized: "Waiting")), (choices.finished, String(localized: "Finished")), (choices.failed, String(localized: "Failed"))]
            .filter { $0.0 }.map { $0.1 }
        return names.isEmpty ? String(localized: "Off") : names.formatted(.list(type: .and))
    }

    private var relayHosts: String {
        let hosts = Set(model.pairings.compactMap { $0.relay.host() }).sorted()
        return hosts.isEmpty ? String(localized: "None") : hosts.formatted(.list(type: .and))
    }
}

private struct MacSettingsView: View {
    let pairing: Pairing
    @Environment(AppModel.self) private var model
    @Environment(\.dismiss) private var dismiss
    @State private var name: String
    @State private var confirmingRemove = false

    init(pairing: Pairing) {
        self.pairing = pairing
        _name = State(initialValue: pairing.macName)
    }

    var body: some View {
        let title = model.pairing(pairing.id)?.macName ?? pairing.macName
        ScrollView {
            VStack(alignment: .leading, spacing: 28) {
                ScreenHeader(title: title, back: (LocalizedStringResource("Settings", table: "Phone"), { dismiss() }))
                    .padding(.horizontal, -20)
                CardSection {
                    TextField("Name", text: $name)
                        .onSubmit { save() }
                        .cardRow()
                }
                Button(role: .destructive) { confirmingRemove = true } label: {
                    Label("Remove", systemImage: "trash")
                        .scaledFont(15, .semibold)
                        .foregroundStyle(Theme.ink)
                        .frame(maxWidth: .infinity, minHeight: 50)
                        .background(Theme.removeFill, in: .capsule)
                }
                .buttonStyle(PressStyle())
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 24)
        }
        .background(Theme.ground)
        .navigationTitle(title)
        .modifier(HeaderBar(split: false))
        .onDisappear { save() }
        .confirmationDialog("Remove \(title)?", isPresented: $confirmingRemove, titleVisibility: .visible) {
            Button("Remove", role: .destructive) {
                Task {
                    await model.remove(pairing)
                    dismiss()
                }
            }
        } message: {
            Text("This \(UIDevice.current.model) stops showing this Mac, and the Mac stops sending to it.")
        }
    }

    private func save() {
        guard let current = model.pairing(pairing.id), name != current.macName else { return }
        model.rename(current, to: name)
    }
}
