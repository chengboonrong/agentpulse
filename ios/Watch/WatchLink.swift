import Foundation
import Observation
import WatchConnectivity
import WidgetKit

@MainActor @Observable
final class WatchLink: NSObject, WCSessionDelegate {
    private(set) var snapshot = WatchSnapshot.load()
    @ObservationIgnored private var foreground = false

    override init() {
        super.init()
        guard WCSession.isSupported() else { return }
        WCSession.default.delegate = self
        WCSession.default.activate()
    }

    func refresh() {
        guard WCSession.isSupported(), WCSession.default.isReachable else { return }
        WCSession.default.sendMessage([WatchSnapshot.refreshKey: true], replyHandler: nil)
    }

    func setForeground(_ active: Bool) {
        foreground = active
        if active { refresh() }
    }

    func receiveBackgroundUpdates() async {
        guard WCSession.isSupported() else { return }
        let session = WCSession.default
        let deadline = ContinuousClock.now + .seconds(5)
        while !Task.isCancelled && ContinuousClock.now < deadline {
            if session.activationState == .activated, !session.hasContentPending {
                acceptContext()
                return
            }
            try? await Task.sleep(for: .milliseconds(100))
        }
    }

    private func acceptContext() {
        guard let bytes = WCSession.default.receivedApplicationContext[WatchSnapshot.contextKey] as? Data,
              let next = try? JSONDecoder().decode(WatchSnapshot.self, from: bytes), next != snapshot else { return }
        let previous = snapshot
        do {
            try next.save(bytes)
            snapshot = next
            if next.widgetChanged(from: previous, at: .now) {
                WidgetCenter.shared.reloadTimelines(ofKind: WatchSnapshot.widgetKind)
            }
        } catch {
            NSLog("AgentPulse Watch cache: %@", error.localizedDescription)
        }
    }

    nonisolated func session(_ session: WCSession, activationDidCompleteWith state: WCSessionActivationState, error: Error?) {
        guard state == .activated else { return }
        Task { @MainActor in
            self.acceptContext()
            if self.foreground { self.refresh() }
        }
    }

    nonisolated func session(_ session: WCSession, didReceiveApplicationContext applicationContext: [String: Any]) {
        Task { @MainActor in self.acceptContext() }
    }

    nonisolated func sessionReachabilityDidChange(_ session: WCSession) {
        Task { @MainActor in
            if self.foreground { self.refresh() }
        }
    }
}
