import SwiftUI

/// The payload's ASCII sprite at the largest whole-number scale that fits.
/// `silhouette` draws one tone with the eye cut out, for rendering modes
/// that flatten colours.
struct CatView: View {
    let cat: WidgetPayload.Cat
    let silhouette: Bool
    var animates = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.scenePhase) private var scenePhase

    var body: some View {
        Group {
            if animates, !reduceMotion, scenePhase == .active, let interval = cat.animationFrameInterval {
                TimelineView(.animation(minimumInterval: interval)) { context in
                    sprite(cat.animationRows(at: context.date))
                }
            } else {
                sprite(cat.rows)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(cat.localizedDescription)
    }

    private func sprite(_ rows: [String]) -> some View {
        Canvas { ctx, size in
            let w = CGFloat(max(cat.width, 1)), h = CGFloat(max(cat.height, 1))
            let scale = max(1, floor(min(size.width / w, size.height / h)))
            let ox = floor((size.width - w * scale) / 2)
            let oy = floor((size.height - h * scale) / 2)
            var paths: [Character: Path] = [:]
            for (y, row) in rows.enumerated() {
                for (x, ch) in row.enumerated() where cat.palette[String(ch)] != nil {
                    paths[ch, default: Path()].addRect(CGRect(
                        x: ox + CGFloat(x) * scale, y: oy + CGFloat(y) * scale,
                        width: scale, height: scale))
                }
            }
            if silhouette {
                var all = Path()
                for (ch, p) in paths where ch != "e" { all.addPath(p) }
                ctx.fill(all, with: .foreground)
            } else {
                for (ch, p) in paths {
                    guard let c = cat.palette[String(ch)], c.count == 4 else { continue }
                    let v = c.map { Double($0) / 255 }
                    ctx.fill(p, with: .color(Color(.sRGB, red: v[0], green: v[1], blue: v[2], opacity: v[3])))
                }
            }
        }
    }
}
