import AgentPulsePhone
import SwiftUI
import UserNotifications

struct NotificationsView: View {
    @Environment(AppModel.self) private var model

    @Environment(\.dismiss) private var dismiss

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 28) {
                ScreenHeader(title: String(localized: "Notifications"), back: (LocalizedStringResource("Settings", table: "Phone"), { dismiss() }))
                    .padding(.horizontal, -20)
                if model.notificationStatus == .notDetermined {
                    CardSection {
                        Text("Allow notifications to get alerts from your Macs.")
                            .padding(.vertical, 8)
                            .cardRow()
                        CardDivider()
                        Button("Allow Notifications") {
                            Task { await model.requestNotifications() }
                        }
                        .fontWeight(.medium)
                        .cardRow()
                    }
                }
                if let error = model.notificationError {
                    CardSection {
                        Text(error)
                            .padding(.vertical, 8)
                            .cardRow()
                    }
                }
                if model.notificationStatus == .denied {
                    CardSection {
                        Text("Notifications are off for AgentPulse in Settings.")
                            .padding(.vertical, 8)
                            .cardRow()
                        CardDivider()
                        Button("Open Settings") {
                            if let url = URL(string: UIApplication.openNotificationSettingsURLString) {
                                UIApplication.shared.open(url)
                            }
                        }
                        .fontWeight(.medium)
                        .cardRow()
                    }
                }
                CardSection {
                    Toggle("Agent waiting for you", isOn: choice(\.waiting))
                        .tint(nil)
                        .cardRow()
                    CardDivider()
                    Toggle("Agent finished its turn", isOn: choice(\.finished))
                        .tint(nil)
                        .cardRow()
                    CardDivider()
                    Toggle("Agent failed", isOn: choice(\.failed))
                        .tint(nil)
                        .cardRow()
                } footer: {
                    Text("Your Macs send only what's on. Alert text is end-to-end encrypted; the relay and Apple see only that an alert was sent.")
                }
                .disabled(!model.notificationsAllowed)
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 24)
        }
        .background(Theme.ground)
        .navigationTitle("Notifications")
        .modifier(HeaderBar(split: false))
    }

    private func choice(_ key: WritableKeyPath<NotifyChoices, Bool>) -> Binding<Bool> {
        Binding(get: { model.notificationsAllowed && model.notifyChoices[keyPath: key] }, set: { model.setChoice(key, $0) })
    }
}
