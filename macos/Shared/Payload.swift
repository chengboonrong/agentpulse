// The widget.json contract (version 1), written by
// crates/agentpulse-app/src/widget_export.rs. Shared by the widget extension
// and the preview renderer. The phone also reads the optional update (a newer Mac release).

import Foundation

struct WidgetPayload: Decodable {
    struct Agents: Decodable {
        let active: Int
        let waiting: Int
        let idle: Int
    }

    struct Today: Decodable {
        let tokens: String
        let cost: String
        let costNote: String
        let unpriced: Int
    }

    struct Cat: Decodable {
        let state: String
        let width: Int
        let height: Int
        let rows: [String]
        /// Sprite char to RGBA 0...255.
        let palette: [String: [Int]]
        let runner: String?
        let frames: [[String]]?
        let frameMs: Int?

        var animationFrameInterval: TimeInterval? {
            guard state == "sprinting", let frameMs, frameMs > 0, let frames, frames.count > 1 else { return nil }
            return Double(frameMs) / 1000
        }

        func animationRows(at date: Date) -> [String] {
            guard let interval = animationFrameInterval, let frames else { return rows }
            let elapsed = max(0, date.timeIntervalSinceReferenceDate)
            let phase = elapsed.truncatingRemainder(dividingBy: interval * Double(frames.count))
            return frames[min(Int(phase / interval), frames.count - 1)]
        }
    }

    /// A plan window. The widget shows the fullest one, the phone shows all of them.
    struct Limit: Decodable {
        let label: String
        let usedPercent: Double
        let resetsAtMs: Int64?
        /// When the agent reported it.
        let asOfMs: Int64

        var resetsAt: Date? { resetsAtMs.map { Date(timeIntervalSince1970: Double($0) / 1000) } }
        var asOf: Date { Date(timeIntervalSince1970: Double(asOfMs) / 1000) }
        /// The share used, 0...100, as a whole number.
        var percent: Int { Int(min(max(usedPercent, 0), 100).rounded()) }

        /// Past its reset time the reading no longer describes the window.
        func outOfDate(at now: Date) -> Bool {
            resetsAt.map { $0 < now } ?? false
        }

        /// Over an hour old: worth saying when it was taken.
        func old(at now: Date) -> Bool {
            now.timeIntervalSince(asOf) > 60 * 60
        }
    }

    struct Session: Decodable {
        let project: String
        let status: String
        let model: String
        let startedAtMs: Int64?
        let tokens: String
        let cost: String
    }

    let version: Int
    let generatedAtMs: Int64
    let stopped: Bool
    let agents: Agents
    let today: Today
    let outputRate: String
    let cat: Cat
    let sessions: [Session]
    let limit: Limit?
    let limits: [Limit]
    let update: String?

    var generatedAt: Date { Date(timeIntervalSince1970: Double(generatedAtMs) / 1000) }

    private enum CodingKeys: String, CodingKey {
        case version, generatedAtMs, stopped, agents, today, outputRate, cat, sessions, limit, limits, update
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = try c.decode(Int.self, forKey: .version)
        generatedAtMs = try c.decode(Int64.self, forKey: .generatedAtMs)
        stopped = try c.decode(Bool.self, forKey: .stopped)
        agents = try c.decode(Agents.self, forKey: .agents)
        today = try c.decode(Today.self, forKey: .today)
        outputRate = try c.decode(String.self, forKey: .outputRate)
        cat = try c.decode(Cat.self, forKey: .cat)
        sessions = try c.decode([Session].self, forKey: .sessions)
        // Optional and lenient: a malformed limit drops the bar, not the whole widget.
        limit = try? c.decodeIfPresent(Limit.self, forKey: .limit)
        limits = (try? c.decode([Limit].self, forKey: .limits)) ?? limit.map { [$0] } ?? []
        update = try? c.decodeIfPresent(String.self, forKey: .update)
    }
}

/// What a widget shows.
enum WidgetState {
    /// Data as of `asOf`, seen at `now`; nil for the gallery's generic preview.
    case live(WidgetPayload, asOf: Date?, now: Date = .now)
    /// The app wrote data but nothing newer than `ageLimit`: it may have
    /// crashed, or be alive and out of reload budget, so claim neither.
    case stale(since: Date)
    /// No file, an unreadable or unknown-version file, or the app marked it stopped.
    case notRunning

    /// Must exceed the timeline's 60-minute refresh period.
    static let ageLimit: TimeInterval = 75 * 60

    static func from(data: Data?, now: Date) -> WidgetState {
        guard let p = data.flatMap(WidgetPayload.decode), !p.stopped else { return .notRunning }
        if now.timeIntervalSince(p.generatedAt) > ageLimit { return .stale(since: p.generatedAt) }
        return .live(p, asOf: p.generatedAt, now: now)
    }

    /// The gallery's generic preview; text-only "isn't running" without the resource.
    static var preview: WidgetState {
        WidgetPayload.placeholder.map { .live($0, asOf: nil) } ?? .notRunning
    }
}

extension WidgetPayload {
    /// Version 1 only; nil for anything else or anything undecodable.
    /// Keep in step with `PayloadFormat.supported` (link/Sources/AgentPulsePhone), which
    /// the phone uses to explain a payload this rejects.
    static func decode(_ data: Data) -> WidgetPayload? {
        struct Version: Decodable { let version: Int }
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        guard (try? decoder.decode(Version.self, from: data))?.version == 1 else { return nil }
        return try? decoder.decode(WidgetPayload.self, from: data)
    }

    /// `placeholder.json`, generated at build time by `agentpulse --widget-placeholder`
    /// (zero agents, the real sleeping cat) and shipped as a resource. Looked up in
    /// the bundle's resources, then next to the executable (the preview tool).
    static let placeholder: WidgetPayload? = {
        let url = Bundle.main.url(forResource: "placeholder", withExtension: "json")
            ?? Bundle.main.executableURL?.deletingLastPathComponent()
                .appendingPathComponent("placeholder.json")
        return url.flatMap { try? Data(contentsOf: $0) }.flatMap(decode)
    }()
}

// Wire values stay stable; translate only when presenting them.
extension WidgetPayload.Today {
    var localizedCostNote: String {
        switch costNote {
        case "no price for today's models": String(localized: "no price for today's models")
        case "estimate, API list prices": String(localized: "estimate, API list prices")
        case "Estimated from list prices.": String(localized: "Estimated from list prices.")
        default: costNote
        }
    }
}

extension WidgetPayload {
    var localizedOutputRate: String {
        guard outputRate.hasSuffix(" tok/s") else { return outputRate }
        let rate = String(outputRate.dropLast(6))
        return String(localized: "\(rate) tok/s")
    }
}

extension WidgetPayload.Cat {
    var localizedDescription: String {
        switch runner {
        case "dog": String(localized: "Dog sprinting")
        case "rabbit": String(localized: "Rabbit sprinting")
        case "bicycle": String(localized: "Bicycle racing")
        case "motorbike": String(localized: "Motorbike racing")
        default: String(localized: "Cat, \(localizedState)")
        }
    }

    var localizedState: String {
        switch state {
        case "sleeping": String(localized: "sleeping")
        case "sitting": String(localized: "sitting")
        case "looking_around": String(localized: "looking around")
        case "running": String(localized: "running")
        case "sprinting": String(localized: "sprinting")
        case "happy": String(localized: "happy")
        case "surprised": String(localized: "surprised")
        default: state.replacingOccurrences(of: "_", with: " ")
        }
    }
}

extension WidgetPayload.Limit {
    var localizedLabel: String {
        guard let separator = label.lastIndex(of: " ") else { return label }
        let provider = String(label[..<separator])
        let window = String(label[label.index(after: separator)...])
        switch window {
        case "weekly": return String(localized: "\(provider) weekly")
        case "daily": return String(localized: "\(provider) daily")
        case "plan": return String(localized: "\(provider) plan")
        default:
            guard let unit = window.last, let count = Int(window.dropLast()) else { return label }
            switch unit {
            case "d": return String(localized: "\(provider) \(count)d")
            case "h": return String(localized: "\(provider) \(count)h")
            case "m": return String(localized: "\(provider) \(count)m")
            default: return label
            }
        }
    }
}
