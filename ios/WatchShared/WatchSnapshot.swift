import Foundation

struct WatchSnapshot: Codable, Equatable {
    static let contextKey = "agentpulseSnapshot"
    static let refreshKey = "refreshAgentPulse"
    static let widgetKind = "AgentPulseWatch"
    static let empty = Self(macName: nil, data: nil)

    let macName: String?
    let data: Data?

    var payload: WidgetPayload? { data.flatMap(WidgetPayload.decode) }

    func state(at date: Date) -> WidgetState? {
        guard let data else { return nil }
        return WidgetState.from(data: data, now: date)
    }

    func widgetChanged(from previous: Self, at date: Date) -> Bool {
        guard macName == previous.macName else { return true }
        switch (state(at: date), previous.state(at: date)) {
        case let (.live(a, _, _), .live(b, _, _)):
            return a.agents.waiting != b.agents.waiting || a.agents.active != b.agents.active
                || a.cat.rows != b.cat.rows || a.cat.palette != b.cat.palette
        case (.stale, .stale), (.notRunning, .notRunning), (nil, nil): return false
        default: return true
        }
    }

    #if os(watchOS)
    private static var cache: URL? {
        FileManager.default.containerURL(
            forSecurityApplicationGroupIdentifier: "group.io.github.chengboonrong.AgentPulse"
        )?.appending(path: "watch-snapshot.json")
    }

    static func load() -> Self {
        guard let cache, let bytes = try? Data(contentsOf: cache),
              let snapshot = try? JSONDecoder().decode(Self.self, from: bytes) else { return .empty }
        return snapshot
    }

    func save(_ bytes: Data) throws {
        guard let cache = Self.cache else { throw CocoaError(.fileNoSuchFile) }
        try bytes.write(to: cache, options: .atomic)
    }
    #endif
}
