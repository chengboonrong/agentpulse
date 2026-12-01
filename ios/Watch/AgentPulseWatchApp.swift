import SwiftUI

@main
struct AgentPulseWatchApp: App {
    @State private var link = WatchLink()
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        WindowGroup {
            WatchDashboard(snapshot: link.snapshot)
                .refreshable { link.refresh() }
        }
        .onChange(of: scenePhase, initial: true) { _, phase in
            link.setForeground(phase == .active)
        }
        .backgroundTask(.watchConnectivity) { await link.receiveBackgroundUpdates() }
    }
}
