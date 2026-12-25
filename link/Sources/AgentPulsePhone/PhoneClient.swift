import AgentPulseLink
import CryptoKit
import Foundation
import Network

/// What the phone tells the user when the relay says no (relay/src/index.ts's codes).
public enum PhoneError: Error, Equatable, LocalizedError, Sendable {
    /// 401 or 404 for a pairing: the Mac removed it (or the relay dropped it).
    case removed
    /// 409 on the hello.
    case taken
    /// 401 on the hello: the code expired or was never valid.
    case expired
    /// Still 429 after waiting.
    case busy
    case badResponse(Int)

    public var errorDescription: String? {
        switch self {
        case .removed: String(localized: "This Mac removed the pairing.", bundle: .module)
        case .taken: String(localized: "Someone else answered this code.", bundle: .module)
        case .expired: String(localized: "This code expired. Show a new one on your Mac.", bundle: .module)
        case .busy: String(localized: "The relay is busy. Try again in a moment.", bundle: .module)
        case .badResponse(let status): String(localized: "The relay answered HTTP \(status).", bundle: .module)
        }
    }
}

/// What a direct connection delivers.
public enum DirectMessage: Equatable, Sendable {
    /// A state newer than the last accepted one, now stored.
    case state(Pairing)
    /// A heartbeat, or the state already shown sent again: the connection is alive.
    case alive(type: String, seq: UInt64)
    /// Not accepted: older than the last accepted state, or of an unknown type.
    case dropped(type: String, seq: UInt64)
}

/// A live direct connection to a paired Mac.
public struct DirectConnection: Identifiable, Sendable {
    public var id: ObjectIdentifier { ObjectIdentifier(client) }
    /// Accepted messages; finishes when the connection closes.
    public let messages: AsyncThrowingStream<DirectMessage, Error>
    let client: LinkClient
    public func close() { client.close() }
}

/// The phone's side of the link (docs/mobile.md): pairing, the relay and the direct
/// connection, persisting through a `PhoneStore`.
public struct PhoneClient: Sendable {
    public let store: PhoneStore
    let session: URLSession

    public init(store: PhoneStore, session: URLSession = URLSession(configuration: .ephemeral)) {
        self.store = store
        self.session = session
    }

    /// Says hello for a scanned or pasted link and stores the pairing. Returns the six-digit
    /// code the Mac shows too.
    public func pair(link string: String, phoneName: String) async throws -> (code: String, pairing: Pairing) {
        let link = try PairingLink(string)
        let key = Curve25519.KeyAgreement.PrivateKey()
        let token = Data((0..<32).map { _ in UInt8.random(in: 0...255) })
        let hello = try Hello(
            secret: link.secret, phoneKey: key.publicKey, phoneName: phoneName, sentAtMs: Self.nowMs())
        let pairing = Pairing(
            id: link.id.base64URLEncodedString(), relay: link.relay, macName: link.macName,
            macKey: link.macKey.rawRepresentation)
        let (status, _) = try await request(
            "POST", pairing, "hello", token: nil,
            body: [
                "secret": link.secret.base64URLEncodedString(),
                "phoneTokenHash": Data(SHA256.hash(data: token)).base64URLEncodedString(),
                "message": try RelayMessage.sealHello(hello, to: link.macKey, pairingId: link.id),
            ])
        switch status {
        case 204: break
        case 409: throw PhoneError.taken
        case 401, 404: throw PhoneError.expired
        default: throw PhoneError.badResponse(status)
        }
        try store.add(pairing, key: key, token: token)
        return (verificationCode(pairingId: link.id, macKey: link.macKey, phoneKey: key.publicKey), pairing)
    }

    /// `GET down`: stores a newer state and returns the pairing as stored (unchanged on
    /// 204, 304 or an old seq).
    public func fetchDown(_ pairing: Pairing) async throws -> Pairing {
        let current = try store.pairing(pairing.id) ?? pairing
        let (_, token) = try store.keys(pairing.id)
        let (status, data) = try await request(
            "GET", pairing, "down", token: token, etag: current.downSeq.map { "\"\($0)\"" })
        switch status {
        case 200: break
        case 204, 304: return current
        case 401, 404: throw PhoneError.removed
        default: throw PhoneError.badResponse(status)
        }
        guard let sealed = (try? JSONSerialization.jsonObject(with: data) as? [String: Any])?["message"] as? String
        else { throw PhoneError.badResponse(status) }
        let plaintext = try RelayMessage.open(
            sealed, with: store.keys(pairing.id).key, from: macKey(pairing), direction: .down,
            pairingId: rawId(pairing))
        return try take(plaintext, pairing.id).1 ?? current
    }

    public enum Up: String, Sendable { case seen, unpair, notify }

    /// `POST up` through the relay.
    public func post(_ type: Up, _ pairing: Pairing) async throws {
        try await post(type, pairing, fields: [:])
    }

    private func post(_ type: Up, _ pairing: Pairing, fields: [String: Bool]) async throws {
        if type == .notify {
            guard let current = try store.pairing(pairing.id), current.removed != true else { throw PhoneError.removed }
            guard current.canRegisterPush else { return }
        }
        let (key, token) = try store.keys(pairing.id)
        let sealed = try RelayMessage.seal(
            nextUp(type, pairing.id, fields: fields), to: macKey(pairing), from: key, direction: .up, pairingId: rawId(pairing))
        let (status, _) = try await request(
            "POST", pairing, "up", token: token, body: ["message": sealed], registration: type == .notify)
        switch status {
        case 204: return
        case 401, 404: throw PhoneError.removed
        default: throw PhoneError.badResponse(status)
        }
    }

    public func notify(_ choices: NotifyChoices, _ pairing: Pairing) async throws {
        try await post(.notify, pairing, fields: [
            "waiting": choices.waiting, "finished": choices.finished, "failed": choices.failed,
        ])
    }

    public enum PushEnvironment: String, Sendable { case development, production }

    // This PUT replaces all tokens; the Live Activity must send activity and start here too.
    public func putPushToken(_ token: Data, environment: PushEnvironment, _ pairing: Pairing) async throws {
        guard let current = try store.pairing(pairing.id), current.canRegisterPush else { return }
        let (status, _) = try await request(
            "PUT", current, "push-tokens", token: store.keys(pairing.id).token,
            body: ["alert": token.map { String(format: "%02x", $0) }.joined(), "environment": environment.rawValue],
            registration: true)
        switch status {
        case 204: return
        case 401, 404: throw PhoneError.removed
        default: throw PhoneError.badResponse(status)
        }
    }

    struct AlertEvent: Decodable, Sendable {
        let kind: String
        let agent: String
        let project: String
    }

    private struct Alert: Decodable {
        let seq: UInt64
        let type: String
        let events: [AlertEvent]
        let more: Int?
    }

    public func openAlert(_ message: String) -> AlertContent? {
        do {
            let pairings = try store.pairings()
            for p in pairings {
                guard let plaintext = try? RelayMessage.open(
                    message, with: store.keys(p.id).key, from: macKey(p),
                    direction: .alert, pairingId: rawId(p)) else { continue }
                let alert = try JSONDecoder().decode(Alert.self, from: plaintext)
                guard alert.type == "alert",
                    let content = Self.alertText(events: alert.events, more: alert.more,
                        macName: p.macName, pairingCount: pairings.count, thread: p.id)
                else { return nil }
                return try store.update(p.id) { p -> AlertContent? in
                    var guardSeq = SeqGuard(last: p.alertSeq)
                    guard guardSeq.accept(alert.seq) else { return nil }
                    p.alertSeq = alert.seq
                    return content
                }?.1
            }
        } catch {}
        return nil
    }

    static func alertText(
        events: [AlertEvent], more: Int?, macName: String, pairingCount: Int, thread: String
    ) -> AlertContent? {
        guard !events.isEmpty, events.allSatisfy({ ["waiting", "finished", "failed"].contains($0.kind) }),
            more.map({ $0 >= 0 }) ?? true else { return nil }
        let title: String
        var body: String
        if events.count == 1, let event = events.first {
            switch event.kind {
            case "waiting":
                title = String(localized: "\(event.agent) is waiting", bundle: .module)
                body = String(localized: "\(event.project) needs your answer.", bundle: .module)
            case "finished":
                title = String(localized: "\(event.agent) finished", bundle: .module)
                body = String(localized: "\(event.project) is ready for your next prompt.", bundle: .module)
            default:
                title = String(localized: "\(event.agent) failed", bundle: .module)
                body = String(localized: "\(event.project) stopped with an error.", bundle: .module)
            }
        } else {
            let count = events.count + (more ?? 0)
            title = events.contains { $0.kind == "waiting" }
                ? String(localized: "\(count) agents need you", bundle: .module)
                : String(localized: "\(count) agents updated", bundle: .module)
            body = events.map { event in
                switch event.kind {
                case "waiting": String(localized: "\(event.project): waiting", bundle: .module)
                case "finished": String(localized: "\(event.project): finished", bundle: .module)
                default: String(localized: "\(event.project): failed", bundle: .module)
                }
            }.joined(separator: "\n")
            if let more { body += "\n" + String(localized: "and \(more) more", bundle: .module) }
        }
        return AlertContent(title: title, subtitle: pairingCount > 1 ? macName : "", body: body, thread: thread)
    }

    /// Delete the mailbox itself so a lost GET up response cannot lose the removal.
    public func remove(_ pairing: Pairing) async throws {
        try store.delete(pairing.id)
        try await retryDeletions()
    }

    /// A missing mailbox and an invalidated bearer both return 401. A 404
    /// means an unknown route, so retain the job just as for transport errors.
    public func retryDeletions(now: Date = .now) async throws {
        let cleanup = Result { try store.retryDeletions() }
        for job in try store.dueRemovals(now) {
            guard let relay = job.relay, let token = job.token else { continue }
            var request = URLRequest(url: relay.appending(path: "v1/pairings/\(job.id)"), timeoutInterval: 20)
            request.httpMethod = "DELETE"
            request.setValue("Bearer \(token.base64URLEncodedString())", forHTTPHeaderField: "Authorization")
            guard let (_, response) = try? await session.data(for: request),
                let http = response as? HTTPURLResponse, [204, 401].contains(http.statusCode) else { continue }
            try store.finishRemoval(job.id)
        }
        try cleanup.get()
    }

    /// Connects directly to a Mac found over Bonjour, `seen` as the first frame. Throws when
    /// that Mac doesn't know the pairing or doesn't answer within 5 s.
    public func connect(_ pairing: Pairing, to endpoint: NWEndpoint) async throws -> DirectConnection {
        let client = try LinkClient(
            endpoint: endpoint, pairingId: rawId(pairing), phoneKey: store.keys(pairing.id).key,
            macKey: macKey(pairing))
        try await client.connect(firstMessage: nextUp(.seen, pairing.id))
        let messages = AsyncThrowingStream<DirectMessage, Error> { out in
            let task = Task {
                do {
                    for try await frame in client.messages {
                        if let m = try take(frame, pairing.id).0 { out.yield(m) }
                    }
                    out.finish()
                } catch {
                    out.finish(throwing: error)
                }
            }
            out.onTermination = { _ in
                task.cancel()
                client.close()
            }
        }
        return DirectConnection(messages: messages, client: client)
    }

    // MARK: -

    /// A `down` plaintext: a newer `state` is stored (`seq` > last); a `heartbeat`, or a
    /// repeated state, only counts with the last accepted seq. Anything else is dropped;
    /// nil when it isn't a message at all.
    func take(_ plaintext: Data, _ id: String) throws -> (DirectMessage?, Pairing?) {
        guard let m = try? JSONSerialization.jsonObject(with: plaintext) as? [String: Any],
            let seq = (m["seq"] as? NSNumber)?.uint64Value, let type = m["type"] as? String
        else { return (nil, nil) }
        let payload = (m["payload"] as? [String: Any]).flatMap { try? JSONSerialization.data(withJSONObject: $0) }
        let updated = try store.update(id) { p -> DirectMessage? in
            if type == "state", let payload {
                var seqGuard = SeqGuard(last: p.downSeq)
                if seqGuard.accept(seq) {
                    p.downSeq = seq
                    p.lastState = payload
                    p.lastStateAt = .now
                    return .state(p)
                }
            }
            guard ["state", "heartbeat"].contains(type), seq == p.downSeq else { return .dropped(type: type, seq: seq) }
            return .alive(type: type, seq: seq)
        }
        guard let (p, message) = updated else { throw PhoneError.removed }
        return (message, p)
    }

    /// The next `up` message, its seq taken from the shared record.
    private func nextUp(_ type: Up, _ id: String, fields: [String: Bool] = [:]) throws -> Data {
        guard let (_, seq) = try store.update(id, { p -> UInt64 in
            p.upSeq += 1
            return p.upSeq
        }) else { throw PhoneError.removed }
        var m: [String: Any] = fields
        m["seq"] = seq
        m["type"] = type.rawValue
        if type == .seen { m["sentAtMs"] = Self.nowMs() }
        return try JSONSerialization.data(withJSONObject: m)
    }

    private func rawId(_ p: Pairing) throws -> Data {
        guard let d = Data(base64URLEncoded: p.id) else { throw LinkError.invalidPairingId }
        return d
    }

    private func macKey(_ p: Pairing) throws -> Curve25519.KeyAgreement.PublicKey {
        try .init(rawRepresentation: p.macKey)
    }

    static func nowMs() -> Int64 { Int64(Date().timeIntervalSince1970 * 1000) }

    /// One relay request; waits out a 429 (Retry-After) up to five times.
    private func request(
        _ method: String, _ pairing: Pairing, _ route: String?, token: Data?, body: [String: Any]? = nil,
        etag: String? = nil, registration: Bool = false
    ) async throws -> (Int, Data) {
        let path = "v1/pairings/\(pairing.id)" + (route.map { "/\($0)" } ?? "")
        var r = URLRequest(url: pairing.relay.appending(path: path), timeoutInterval: 20)
        r.httpMethod = method
        r.cachePolicy = .reloadIgnoringLocalCacheData
        if let token { r.setValue("Bearer \(token.base64URLEncodedString())", forHTTPHeaderField: "Authorization") }
        if let etag { r.setValue(etag, forHTTPHeaderField: "If-None-Match") }
        if let body {
            r.httpBody = try JSONSerialization.data(withJSONObject: body)
            r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }
        for _ in 0..<5 {
            // A removal may have finished while a rate-limited request slept.
            if route != "hello" {
                guard let current = try store.pairing(pairing.id),
                    !registration || current.canRegisterPush else { throw PhoneError.removed }
            }
            let (data, response) = try await session.data(for: r)
            guard let http = response as? HTTPURLResponse else { throw PhoneError.badResponse(0) }
            if route != nil, route != "hello", [401, 404].contains(http.statusCode) {
                _ = try store.update(pairing.id) { $0.removed = true }
            }
            guard http.statusCode == 429 else { return (http.statusCode, data) }
            let wait = Double(http.value(forHTTPHeaderField: "Retry-After") ?? "1") ?? 1
            try await Task.sleep(for: .seconds(min(max(wait, 1), 10)))
        }
        throw PhoneError.busy
    }
}

public struct NotifyChoices: Codable, Equatable, Sendable {
    public var waiting: Bool
    public var finished: Bool
    public var failed: Bool

    public init(waiting: Bool, finished: Bool, failed: Bool) {
        self.waiting = waiting
        self.finished = finished
        self.failed = failed
    }

    public static let defaults = Self(waiting: true, finished: false, failed: true)
    public static let off = Self(waiting: false, finished: false, failed: false)
    public var any: Bool { waiting || finished || failed }
}

public struct AlertContent: Equatable, Sendable {
    public let title: String
    public let subtitle: String
    public let body: String
    public let thread: String
}
