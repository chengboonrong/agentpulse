import SwiftUI
import UIKit

/// The phone design's tokens, light and dark. scripts/check-repo.py keeps them equal to Android's and the Mac's.
enum Theme {
    static let ground = Color(light: 0xF0EEF3, dark: 0x121114)
    static let ink = Color(light: 0x171516, dark: 0xF3F1F5)
    static let muted = Color(light: 0x6B6970, dark: 0x9A979E)
    static let card = Color(light: 0xFAF8FA, dark: 0x1D1B20)
    static let border = Color(light: 0xD7D5D8, dark: 0x34313A)
    static let pill = Color(light: 0xF0F0E7, dark: 0x26242B)
    static let chip = Color(light: 0xFAFAFA, dark: 0x2E2B33)
    static let bubble = Color(light: 0xF1F0E9, dark: 0x26242B)
    static let skyBorder = Color(light: 0xF5F3EC, dark: 0x1D1B20)
    static let removeFill = Color(light: 0xD7B8B5, dark: 0x4A2F2E)
    static let sky = LinearGradient(
        stops: [
            .init(color: Color(light: 0x75A9EF, dark: 0x22305E), location: 0),
            .init(color: Color(light: 0xC7E0F3, dark: 0x3B3F70), location: 0.52),
            .init(color: Color(light: 0xF4F2EC, dark: 0x1D1B20), location: 1),
        ], startPoint: .top, endPoint: .bottom)
    /// Badge labels stay dark: the tints are light in both modes.
    static let badgeInk = Color(light: 0x171516, dark: 0x171516)

    /// A session's or count's dot: needs you, working, idle.
    static func dot(_ status: String) -> Color {
        switch status {
        case "Waiting": Color(light: 0xF0B429, dark: 0xF0B429)
        case "Active": Color(light: 0x2DA67A, dark: 0x3CC08F)
        default: Color(light: 0xA6A5A8, dark: 0x7E7C82)
        }
    }

    /// The project badge's tint from the session's model.
    static func badge(_ model: String) -> Color {
        let m = model.lowercased()
        if m.contains("opus") { return Color(light: 0xB8A8DC, dark: 0xB8A8DC) }
        if m.contains("gpt") || m.contains("codex") { return Color(light: 0xA6D8D0, dark: 0xA6D8D0) }
        if m.contains("sonnet") { return Color(light: 0xF0D8A8, dark: 0xF0D8A8) }
        if m.contains("haiku") { return Color(light: 0xF0B429, dark: 0xF0B429) }
        // Light in both modes, like the tints, so the dark letter stays legible.
        return Color(light: 0xD7D5D8, dark: 0xD7D5D8)
    }
}

extension Color {
    init(light: UInt32, dark: UInt32) {
        func ui(_ hex: UInt32) -> UIColor {
            UIColor(red: CGFloat(hex >> 16 & 0xFF) / 255, green: CGFloat(hex >> 8 & 0xFF) / 255,
                    blue: CGFloat(hex & 0xFF) / 255, alpha: 1)
        }
        self.init(uiColor: UIColor { $0.userInterfaceStyle == .dark ? ui(dark) : ui(light) })
    }
}

extension View {
    /// A card: card fill, 1px border, radius 22.
    func card(padding: Bool = true, border: Color = Theme.border) -> some View {
        self
            .padding(.vertical, padding ? 18 : 0)
            .padding(.horizontal, padding ? 20 : 0)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Theme.card, in: .rect(cornerRadius: 22, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 22, style: .continuous).strokeBorder(border, lineWidth: 1))
    }

    /// Entrance: rises by `offset` and fades in after `delay`; still under Reduce Motion.
    func rise(_ offset: CGFloat = 12, delay: Double = 0, scale: CGFloat = 1) -> some View {
        modifier(Rise(offset: offset, delay: delay, scale: scale))
    }
}

private struct Rise: ViewModifier {
    let offset: CGFloat
    let delay: Double
    let scale: CGFloat
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var shown = false

    func body(content: Content) -> some View {
        let hidden = !shown && !reduceMotion
        content
            .opacity(hidden ? 0 : 1)
            .offset(y: hidden ? offset : 0)
            .scaleEffect(hidden ? scale : 1, anchor: .bottomLeading)
            .onAppear {
                guard !shown, !reduceMotion else { return }
                withAnimation(.timingCurve(0.22, 1, 0.36, 1, duration: 0.4).delay(delay)) { shown = true }
            }
    }
}

/// Press feedback: scale 0.98.
struct PressStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .contentShape(.rect)
            .scaleEffect(configuration.isPressed ? 0.98 : 1)
            .animation(.easeOut(duration: 0.12), value: configuration.isPressed)
    }
}

/// A 46pt round header button: card fill, 1px border, muted icon. It grows with Dynamic
/// Type up to xxxLarge, as system bar buttons do; beyond that the Large Content Viewer.
struct RoundButton: View {
    let title: LocalizedStringResource
    let systemImage: String
    let action: () -> Void
    @ScaledMetric(relativeTo: .body) private var side = 46.0

    var body: some View {
        Button(action: action) {
            Label { Text(title) } icon: { Image(systemName: systemImage) }
                .labelStyle(.iconOnly)
                .scaledFont(16, .semibold)
                .foregroundStyle(Theme.muted)
                .frame(width: side, height: side)
                .background(Theme.card, in: .circle)
                .overlay(Circle().strokeBorder(Theme.border, lineWidth: 1))
        }
        .buttonStyle(PressStyle())
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityShowsLargeContentViewer()
    }
}

/// A screen's header: an optional round back button, the title and subtitle, round
/// buttons at the right.
struct ScreenHeader<Subtitle: View, Trailing: View>: View {
    let title: String
    var back: (title: LocalizedStringResource, action: () -> Void)? = nil
    @ViewBuilder var subtitle: Subtitle
    @ViewBuilder var trailing: Trailing

    var body: some View {
        HStack(alignment: .top, spacing: 4) {
            if let back {
                RoundButton(title: back.title, systemImage: "chevron.left", action: back.action)
                    .padding(.top, -12)
            }
            VStack(alignment: .leading, spacing: 4) {
                Text(title)
                    .scaledFont(30, .semibold)
                    .tracking(-0.6)
                    .foregroundStyle(Theme.ink)
                    .lineLimit(2)
                    .accessibilityAddTraits(.isHeader)
                subtitle
                    .scaledFont(15)
                    .foregroundStyle(Theme.muted)
                    .monospacedDigit()
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: 10) { trailing }
                .padding(.top, -6)
        }
        .padding(.horizontal, 20)
        .padding(.top, 14)
    }
}

extension ScreenHeader where Trailing == EmptyView {
    init(title: String, back: (title: LocalizedStringResource, action: () -> Void)? = nil, @ViewBuilder subtitle: () -> Subtitle) {
        self.init(title: title, back: back, subtitle: subtitle, trailing: { EmptyView() })
    }
}

extension ScreenHeader where Subtitle == EmptyView, Trailing == EmptyView {
    init(title: String, back: (title: LocalizedStringResource, action: () -> Void)? = nil) {
        self.init(title: title, back: back, subtitle: { EmptyView() }, trailing: { EmptyView() })
    }
}

/// A status pill: dot, word, and a count chip when there is a count.
struct StatusPill: View {
    let status: String
    var count: Int? = nil
    var compact = false
    var padding = EdgeInsets(top: 12, leading: 14, bottom: 12, trailing: 14)

    var body: some View {
        HStack(spacing: 6) {
            Circle().fill(Theme.dot(status)).frame(width: 10, height: 10)
            if compact, let count {
                Text(count, format: .number)
                    .scaledFont(13, .semibold)
                    .monospacedDigit()
            } else {
                Text(Palette(.light).ribbon(status).1)
                    .scaledFont(13, .medium)
                if let count {
                    Text(count, format: .number)
                        .scaledFont(12, .semibold)
                        .monospacedDigit()
                        .padding(.vertical, 3)
                        .padding(.horizontal, 8)
                        .background(Theme.chip, in: .rect(cornerRadius: 10, style: .continuous))
                        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(Theme.border, lineWidth: 1))
                }
            }
        }
        .foregroundStyle(Theme.ink)
        .lineLimit(1)
        .fixedSize()
        .padding(padding)
        .background(Theme.pill, in: .capsule)
        .overlay(Capsule().strokeBorder(Theme.border, lineWidth: 1))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(count.map { n in
            switch status {
            case "Waiting": n == 1 ? String(localized: "\(n) needs you") : String(localized: "\(n) need you")
            case "Active": String(localized: "\(n) working")
            default: String(localized: "\(n) idle")
            }
        } ?? Palette(.light).ribbon(status).1)
    }
}

/// The sky band's speech bubble, its tail on the lower left; a 1px border so the tail
/// reads where the sky fades to the bubble's colour.
struct Bubble: View {
    let text: Text
    /// An old snapshot: "Last known" above the text.
    var lastKnown = false

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if lastKnown {
                Text("Last known")
                    .scaledFont(13)
                    .foregroundStyle(Theme.muted)
            }
            text
                .scaledFont(16, .medium)
                .lineSpacing(3)
                .foregroundStyle(Theme.ink)
        }
            .fixedSize(horizontal: false, vertical: true)
            .padding(.vertical, 18)
            .padding(.horizontal, 22)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Theme.bubble, in: .rect(cornerRadius: 22, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 22, style: .continuous).strokeBorder(Theme.border, lineWidth: 1))
            .overlay(alignment: .bottomLeading) {
                // The lower half of the HTML's rotated square, covering the border where it joins.
                ZStack {
                    Tail(closed: true).fill(Theme.bubble)
                    Tail(closed: false).stroke(Theme.border, style: StrokeStyle(lineWidth: 1, lineJoin: .round))
                }
                .frame(width: 20, height: 10)
                .offset(x: 21, y: 9)
                .accessibilityHidden(true)
            }
    }

    private struct Tail: Shape {
        let closed: Bool

        func path(in r: CGRect) -> Path {
            var p = Path()
            p.move(to: CGPoint(x: r.minX, y: r.minY))
            p.addLine(to: CGPoint(x: r.midX, y: r.maxY))
            p.addLine(to: CGPoint(x: r.maxX, y: r.minY))
            if closed { p.closeSubpath() }
            return p
        }
    }
}

/// The sky band: 10pt frame, radius 44, the sky gradient.
struct SkyBand<Content: View>: View {
    @ViewBuilder var content: Content

    var body: some View {
        VStack(spacing: 0) { content }
            .frame(maxWidth: .infinity)
            .background(Theme.sky, in: .rect(cornerRadius: 34, style: .continuous))
            .padding(10)
            .background(Theme.skyBorder, in: .rect(cornerRadius: 44, style: .continuous))
            .padding(.horizontal, 12)
    }
}

/// Phone screens hide the system bar and draw their own header; in the split view (regular
/// width) the bar stays for the sidebar button, without a title. Columns can report a
/// compact size class, so the caller says which it is.
struct HeaderBar: ViewModifier {
    let split: Bool

    func body(content: Content) -> some View {
        if split {
            content
                .navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .principal) { Text(verbatim: "") } }
        } else {
            content
                .toolbar(.hidden, for: .navigationBar)
                // The status bar keeps the ground behind it when content scrolls under.
                .safeAreaInset(edge: .top, spacing: 0) {
                    Color.clear.frame(height: 0).background(Theme.ground)
                }
                .background(SwipeBack())
        }
    }
}

extension Theme {
    /// The sleeping sprite (crates/agentpulse-animation SLEEPING), drawn as a silhouette
    /// where there is no payload yet: the empty state and a Mac that hasn't sent one.
    static let sleepingCat: WidgetPayload.Cat? = {
        let json = """
            {"state":"sleeping","width":32,"height":16,"rows":[
            "................................","................................","................................",
            "................................","................................","......................o....o....",
            ".............o..oooooobo..obo...","............osoosbbsbbbboobbo...","...........oobsbbsbbsbbbbbbbbo..",
            "..........obbbbbbbbbbbbbbeebbo..","..........obbbbbbbbbbbbbbbwwpo..","..........obbbbbbbbbbbbbbbboo...",
            "..........obbbwwwbbbbwwwbbbo....","...........osssbbwwwwbsssoo.....","............ooosssssssooo.......",
            "...............ooooooo.........."],
            "palette":{"b":[0,0,0,255],"e":[0,0,0,255],"o":[0,0,0,255],"p":[0,0,0,255],"s":[0,0,0,255],"w":[0,0,0,255]}}
            """
        return try? JSONDecoder().decode(WidgetPayload.Cat.self, from: Data(json.utf8))
    }()
}

/// A grouped section as a card: a 17pt title, `CardRow`s split by `CardDivider`, a muted footer.
struct CardSection<Content: View, Footer: View>: View {
    var title: LocalizedStringKey? = nil
    @ViewBuilder var content: Content
    @ViewBuilder var footer: Footer

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let title {
                Text(title)
                    .scaledFont(17, .medium)
                    .foregroundStyle(Theme.ink)
                    .accessibilityAddTraits(.isHeader)
                    .padding(.horizontal, 4)
            }
            VStack(alignment: .leading, spacing: 0) { content }
                .scaledFont(17)
                .foregroundStyle(Theme.ink)
                .tint(Theme.ink)
            .padding(.vertical, 4)
            .card(padding: false)
            footer
                .scaledFont(13)
                .foregroundStyle(Theme.muted)
                .padding(.horizontal, 4)
        }
    }
}

extension CardSection where Footer == EmptyView {
    init(title: LocalizedStringKey? = nil, @ViewBuilder content: () -> Content) {
        self.init(title: title, content: content, footer: { EmptyView() })
    }
}

/// A row that pushes: its label, a muted value and chevron.
struct ChevronLabel: View {
    let title: Text
    var value: String? = nil

    var body: some View {
        HStack(spacing: 8) {
            if let value {
                ViewThatFits(in: .horizontal) {
                    HStack {
                        title.foregroundStyle(Theme.ink).fixedSize(horizontal: true, vertical: false)
                        Spacer(minLength: 12)
                        Text(value).foregroundStyle(Theme.muted).lineLimit(1).fixedSize(horizontal: true, vertical: false)
                    }
                    VStack(alignment: .leading, spacing: 2) {
                        title.foregroundStyle(Theme.ink)
                        Text(value).foregroundStyle(Theme.muted)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            } else {
                title.foregroundStyle(Theme.ink)
                Spacer()
            }
            Image(systemName: "chevron.right")
                .scaledFont(13, .semibold)
                .foregroundStyle(Theme.muted)
                .accessibilityHidden(true)
        }
        .contentShape(.rect)
    }
}

extension View {
    /// One row of a `CardSection`.
    func cardRow() -> some View {
        frame(maxWidth: .infinity, minHeight: 50, alignment: .leading)
            .padding(.horizontal, 20)
            .padding(.vertical, 4)
    }
}

/// The hairline between two rows of a card.
struct CardDivider: View {
    var body: some View {
        Rectangle().fill(Theme.border).frame(height: 1).padding(.leading, 20)
    }
}

/// The primary action: ink fill, card text, pill radius.
struct PrimaryButton: View {
    let title: LocalizedStringKey
    let action: () -> Void
    @Environment(\.isEnabled) private var isEnabled

    var body: some View {
        Button(action: action) {
            Text(title)
                .scaledFont(15, .semibold)
                .foregroundStyle(Theme.card)
                .frame(maxWidth: .infinity, minHeight: 50)
                .background(Theme.ink, in: .capsule)
                .opacity(isEnabled ? 1 : 0.4)
        }
        .buttonStyle(PressStyle())
    }
}

/// Spec sizes that follow Dynamic Type, each scaled with the text style nearest its size.
private struct ScaledFont: ViewModifier {
    @ScaledMetric private var size: CGFloat
    private let weight: Font.Weight

    init(size: CGFloat, weight: Font.Weight) {
        let style: Font.TextStyle = switch size {
        case 28...: .title
        case 22..<28: .title2
        case 17..<22: .body
        case 16..<17: .callout
        case 15..<16: .subheadline
        case 13..<15: .footnote
        case 12..<13: .caption
        default: .caption2
        }
        _size = ScaledMetric(wrappedValue: size, relativeTo: style)
        self.weight = weight
    }

    func body(content: Content) -> some View {
        content.font(.system(size: size, weight: weight))
    }
}

extension View {
    func scaledFont(_ size: CGFloat, _ weight: Font.Weight = .regular) -> some View {
        modifier(ScaledFont(size: size, weight: weight))
    }
}

/// A hidden navigation bar turns off the edge swipe back. This puts it back on the
/// navigation controller hosting the screen, and only there: a delegate that lets the
/// swipe begin when there is a screen to go back to and no transition is running, and
/// forwards everything else to the system's own delegate.
private struct SwipeBack: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> Probe { Probe() }
    func updateUIViewController(_ probe: Probe, context: Context) {}

    final class Probe: UIViewController {
        override func viewDidLoad() {
            super.viewDidLoad()
            view.isUserInteractionEnabled = false
        }

        override func viewDidAppear(_ animated: Bool) {
            super.viewDidAppear(animated)
            guard let nav = navigationController, let pop = nav.interactivePopGestureRecognizer,
                !(pop.delegate is PopDelegate)
            else { return }
            let delegate = PopDelegate(nav: nav, original: pop.delegate)
            // The gesture's delegate is weak; the navigation controller keeps this one.
            objc_setAssociatedObject(nav, &PopDelegate.key, delegate, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
            pop.delegate = delegate
        }
    }

    final class PopDelegate: NSObject, UIGestureRecognizerDelegate {
        nonisolated(unsafe) static var key: UInt8 = 0
        weak var nav: UINavigationController?
        /// Strong: UIKit caches which selectors this delegate answers, so the target of a
        /// forwarded one must outlive it. The navigation controller already owns it; no cycle.
        nonisolated(unsafe) let original: (any UIGestureRecognizerDelegate)?

        init(nav: UINavigationController, original: (any UIGestureRecognizerDelegate)?) {
            self.nav = nav
            self.original = original
        }

        func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
            guard let nav else { return false }
            return nav.viewControllers.count > 1 && nav.transitionCoordinator == nil
        }

        nonisolated override func responds(to selector: Selector!) -> Bool {
            super.responds(to: selector) || Self.forwards(selector, to: original)
        }

        nonisolated override func forwardingTarget(for selector: Selector!) -> Any? {
            Self.forwards(selector, to: original) ? original : super.forwardingTarget(for: selector)
        }

        /// Everything but the system's "should receive" checks, which refuse every touch
        /// while the bar is hidden (gestureRecognizerShouldBegin above decides instead).
        nonisolated private static func forwards(_ selector: Selector, to original: (any UIGestureRecognizerDelegate)?) -> Bool {
            !NSStringFromSelector(selector).contains("shouldReceive") && original?.responds(to: selector) == true
        }
    }
}
