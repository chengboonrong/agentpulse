import Foundation
import WatchConnectivity

@MainActor
final class PhoneWatchLink: NSObject, WCSessionDelegate {
    private var snapshot = WatchSnapshot.empty
    private var sent: WatchSnapshot?
    private var refreshing = false
    var refresh: (() async -> Void)?

    static func start() -> PhoneWatchLink? {
        guard WCSession.isSupported() else { return nil }
        let link = PhoneWatchLink()
        WCSession.default.delegate = link
        WCSession.default.activate()
        return link
    }

    func update(_ snapshot: WatchSnapshot) {
        self.snapshot = snapshot
        publish()
    }

    private func publish() {
        let session = WCSession.default
        guard session.activationState == .activated, session.isPaired, session.isWatchAppInstalled,
              snapshot != sent, let bytes = try? JSONEncoder().encode(snapshot) else { return }
        do {
            try session.updateApplicationContext([WatchSnapshot.contextKey: bytes])
            sent = snapshot
        } catch {
            NSLog("AgentPulse Watch sync: %@", error.localizedDescription)
        }
    }

    nonisolated func session(_ session: WCSession, activationDidCompleteWith state: WCSessionActivationState, error: Error?) {
        Task { @MainActor in self.publish() }
    }

    nonisolated func sessionWatchStateDidChange(_ session: WCSession) {
        Task { @MainActor in
            self.sent = nil
            self.publish()
        }
    }

    nonisolated func sessionDidBecomeInactive(_ session: WCSession) {}

    nonisolated func sessionDidDeactivate(_ session: WCSession) {
        Task { @MainActor in
            self.sent = nil
            WCSession.default.activate()
        }
    }

    nonisolated func session(_ session: WCSession, didReceiveMessage message: [String: Any]) {
        guard message[WatchSnapshot.refreshKey] as? Bool == true else { return }
        Task { @MainActor in
            guard !self.refreshing else { return }
            self.refreshing = true
            defer { self.refreshing = false }
            self.publish()
            await self.refresh?()
        }
    }
}
