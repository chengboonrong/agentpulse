// Widget views, shared by the extension and the preview renderer.

import SwiftUI
import WidgetKit

struct AgentPulseWidgetView: View {
    let state: WidgetState
    let family: WidgetFamily
    /// Forces the single-tone cat; nil follows the widget rendering mode.
    var flatten: Bool? = nil

    @Environment(\.widgetRenderingMode) private var renderingMode
    @Environment(\.colorScheme) private var scheme
    @Environment(\.locale) private var locale

    var body: some View {
        let silhouette = flatten ?? (renderingMode != .fullColor)
        let palette = Palette(scheme)
        Group {
            switch state {
            case .notRunning:
                sleeping(Text("AgentPulse isn't running"), "Open the app to resume", silhouette)
            case let .stale(since):
                sleeping(Text("No update since \(Text(since, style: .time))"),
                         "Open AgentPulse to refresh", silhouette)
            case let .live(p, asOf, now) where family == .systemMedium:
                GeometryReader { g in
                    HStack(alignment: .top, spacing: 14) {
                        summary(p, asOf: asOf, silhouette: silhouette)
                            .frame(width: min(132, g.size.width * 0.43))
                        detail(p, now: now, silhouette: silhouette)
                            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    }
                }
            case let .live(p, asOf, _):
                summary(p, asOf: asOf, silhouette: silhouette)
            }
        }
        .fontDesign(.rounded)
        .monospacedDigit()
        .dynamicTypeSize(...DynamicTypeSize.xLarge)
        .environment(\.widgetPalette, palette)
        .containerBackground(palette.ground, for: .widget)
        .widgetURL(URL(string: "agentpulse://open"))
    }

    /// No live data: the sleeping cat (when the placeholder resource exists),
    /// the title, and in the medium size the subtitle.
    @ViewBuilder
    private func sleeping(_ title: Text, _ subtitle: LocalizedStringKey, _ silhouette: Bool) -> some View {
        let cat = WidgetPayload.placeholder?.cat
        if family == .systemMedium {
            HStack(spacing: 14) {
                if let cat {
                    Stage(cat: cat, silhouette: silhouette)
                        .frame(width: 132)
                }
                VStack(alignment: .leading, spacing: 2) {
                    title
                        .font(.headline)
                    Text(subtitle)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        } else {
            VStack(alignment: .leading, spacing: 2) {
                if let cat {
                    Stage(cat: cat, silhouette: silhouette)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else {
                    Spacer(minLength: 0)
                }
                title
                    .font(.headline)
                    .lineLimit(3)
                    .minimumScaleFactor(0.75)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        }
    }

    static func todayCost(_ today: WidgetPayload.Today, locale: Locale) -> (amount: String, label: String) {
        let amount = LocaleFormat.cost(today.cost, locale: locale)
        guard today.cost != "—" else {
            return (amount, String(localized: "Cost today unavailable"))
        }
        let label = String(localized: "Cost today \(amount), estimate")
        #if os(macOS)
        let count = today.unpriced
        if count > 0 {
            let note = String(localized: "\(count) unpriced records excluded")
            return (amount + " +?", label + ". " + note)
        }
        #endif
        return (amount, label)
    }

    private func summary(_ p: WidgetPayload, asOf: Date?, silhouette: Bool) -> some View {
        let cost = Self.todayCost(p.today, locale: locale)
        let headline = Text(Self.headline(p.agents))
            .font(.headline.weight(.heavy))
            .lineLimit(1)
            .minimumScaleFactor(0.75)
        return VStack(alignment: .leading, spacing: 2) {
            Stage(cat: p.cat, silhouette: silhouette)
                .frame(maxWidth: .infinity, minHeight: 28, maxHeight: .infinity)
                .padding(.bottom, 4)
            if let (status, n) = Self.lead(p.agents) {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 6) {
                        headline.fixedSize(horizontal: true, vertical: false)
                        Ribbon(status: status, count: n, silhouette: silhouette)
                            .fixedSize()
                    }
                    VStack(alignment: .leading, spacing: 2) {
                        headline
                        Ribbon(status: status, count: n, silhouette: silhouette)
                    }
                }
            } else {
                headline
            }
            Text("\(cost.amount) today")
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .minimumScaleFactor(0.65)
                .accessibilityLabel(cost.label)
            if let asOf {
                // Advances on its own between reloads.
                Text("Updated \(Text(asOf, style: .relative)) ago")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
                    .minimumScaleFactor(0.75)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
    }

    private func detail(_ p: WidgetPayload, now: Date, silhouette: Bool) -> some View {
        Group {
            if p.sessions.count > 1 {
                ViewThatFits(in: .vertical) {
                    detailColumn(p, maxSessions: 3, now: now, silhouette: silhouette)
                    detailColumn(p, maxSessions: 2, now: now, silhouette: silhouette)
                    detailColumn(p, maxSessions: 1, now: now, silhouette: silhouette)
                }
            } else {
                detailColumn(p, maxSessions: 1, now: now, silhouette: silhouette)
            }
        }
        .padding(.top, 2)
    }

    private func detailColumn(_ p: WidgetPayload, maxSessions: Int, now: Date, silhouette: Bool) -> some View {
        let formattedTokens = LocaleFormat.tokens(p.today.tokens, locale: locale)
        return VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 6) {
                if p.sessions.isEmpty {
                    Text("No live sessions")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                } else {
                    ForEach(Array(p.sessions.prefix(maxSessions).enumerated()), id: \.offset) { _, s in
                        SessionRow(session: s, silhouette: silhouette)
                    }
                }
            }
            Spacer(minLength: 4)
            VStack(alignment: .leading, spacing: 4) {
                if let limit = p.limit {
                    LimitBar(limit: limit, outOfDate: limit.outOfDate(at: now), old: limit.old(at: now))
                }
                Text("Today \(formattedTokens) tokens")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
            }
        }
    }

    static func headline(_ a: WidgetPayload.Agents) -> String {
        let count = a.active + a.waiting + a.idle
        return count == 0 ? String(localized: "No agents") : String(localized: "\(count) agents")
    }

    /// The ribbon beside the headline: who needs you leads, as in the app's roster.
    static func lead(_ a: WidgetPayload.Agents) -> (String, Int)? {
        if a.waiting > 0 { return ("Waiting", a.waiting) }
        if a.active > 0 { return ("Active", a.active) }
        if a.idle > 0 { return ("Idle", a.idle) }
        return nil
    }
}

/// The app's colours: cream ground, lilac stage, one ribbon colour per state.
struct Palette {
    let ground, stage, need, work, idle, codex, warn, full: Color

    init(_ scheme: ColorScheme) {
        let dark = scheme == .dark
        ground = Color(hex: dark ? 0x1F1823 : 0xFFF6E8)
        stage = Color(hex: dark ? 0x30263A : 0xF1EAF3)
        need = Color(hex: 0xD92D6A)
        work = Color(hex: 0x2F6FE0)
        idle = Color(hex: 0x6E737B)
        // The app's Codex series, waiting and failed colours.
        codex = Color(hex: dark ? 0xA3AEF0 : 0x5F6FCB)
        warn = Color(hex: dark ? 0xE59A55 : 0xB9520A)
        full = Color(hex: dark ? 0xF0857C : 0xB4423E)
    }

    /// A limit bar's fill, warning as the window fills, as in the app.
    func limit(_ percent: Double) -> Color {
        percent >= 90 ? full : percent >= 75 ? warn : codex
    }

    func ribbon(_ status: String) -> (Color, String) {
        switch status {
        case "Waiting": (need, String(localized: "needs you"))
        case "Active": (work, String(localized: "working"))
        case "Idle": (idle, String(localized: "idle"))
        default: (idle, status.lowercased())
        }
    }
}

private struct PaletteKey: EnvironmentKey {
    static let defaultValue = Palette(.light)
}

extension EnvironmentValues {
    var widgetPalette: Palette {
        get { self[PaletteKey.self] }
        set { self[PaletteKey.self] = newValue }
    }
}

private extension Color {
    init(hex: UInt32) {
        self.init(.sRGB, red: Double(hex >> 16 & 0xFF) / 255,
                  green: Double(hex >> 8 & 0xFF) / 255, blue: Double(hex & 0xFF) / 255)
    }
}

/// The cat on its rounded stage. Flattened modes drop the stage so the
/// silhouette keeps its shape.
private struct Stage: View {
    let cat: WidgetPayload.Cat
    let silhouette: Bool
    @Environment(\.widgetPalette) private var palette

    var body: some View {
        CatView(cat: cat, silhouette: silhouette)
            .padding(6)
            .background {
                if !silhouette {
                    RoundedRectangle(cornerRadius: 12, style: .continuous).fill(palette.stage)
                }
            }
    }
}

/// A state's ribbon: white on the state colour, or an outline when flattened.
private struct Ribbon: View {
    let status: String
    var count: Int? = nil
    let silhouette: Bool
    @Environment(\.widgetPalette) private var palette

    var body: some View {
        let (fill, label) = palette.ribbon(status)
        Text(count.map { n in
            switch status {
            case "Waiting": n > 1 ? String(localized: "\(n) need you") : String(localized: "\(n) needs you")
            case "Active": String(localized: "\(n) working")
            default: String(localized: "\(n) idle")
            }
        } ?? label)
            .font(.caption2.weight(.bold))
            .lineLimit(1)
            .minimumScaleFactor(0.65)
            .padding(.horizontal, 6)
            .padding(.vertical, 1)
            .foregroundStyle(silhouette ? AnyShapeStyle(.primary) : AnyShapeStyle(Color.white))
            .background {
                if silhouette {
                    Capsule().strokeBorder(.primary, lineWidth: 1)
                } else {
                    Capsule().fill(fill)
                }
            }
    }
}

/// A plan limit: its name, a thin bar and the share used; text alone once out of date.
private struct LimitBar: View {
    let limit: WidgetPayload.Limit
    let outOfDate: Bool
    /// The reading is over an hour old.
    let old: Bool
    @Environment(\.widgetPalette) private var palette

    var body: some View {
        VStack(alignment: .leading, spacing: 1) {
            HStack(spacing: 5) {
                Text(outOfDate ? String(localized: "\(limit.localizedLabel) limit out of date") : limit.localizedLabel)
                    .font(.caption2.weight(.bold))
                    .lineLimit(1)
                    .minimumScaleFactor(0.8)
                    .layoutPriority(1)
                if !outOfDate {
                    let used = Double(limit.percent) / 100
                    Capsule()
                        .fill(.secondary.opacity(0.35))
                        .overlay(alignment: .leading) {
                            GeometryReader { g in
                                Capsule().fill(palette.limit(limit.usedPercent))
                                    .frame(width: g.size.width * used)
                            }
                        }
                        .frame(minWidth: 24)
                        .frame(height: 4)
                    Text(limit.percent, format: .percent)
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: true, vertical: false)
                }
            }
            if old {
                Text("as of \(Text(limit.asOf, style: .time))")
                    .font(.caption2)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .minimumScaleFactor(0.75)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(outOfDate ? String(localized: "\(limit.localizedLabel) limit out of date")
            : String(localized: "\(limit.localizedLabel) limit \(limit.percent) percent used"))
    }
}

private struct SessionRow: View {
    let session: WidgetPayload.Session
    let silhouette: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 1) {
            HStack(spacing: 5) {
                Ribbon(status: session.status, silhouette: silhouette)
                    .layoutPriority(1)
                Spacer(minLength: 4)
                if let ms = session.startedAtMs {
                    Text(Date(timeIntervalSince1970: Double(ms) / 1000), style: .timer)
                        .font(.caption2.monospacedDigit())
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .multilineTextAlignment(.trailing)
                        .fixedSize(horizontal: true, vertical: false)
                }
            }
            Text(session.project)
                .font(.caption.weight(.heavy))
                .lineLimit(1)
                .truncationMode(.tail)
        }
    }
}
