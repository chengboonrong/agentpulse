//! A section of the status item's menu drawn as one view: a symbol, a bold
//! headline with its figure, detail rows with optional meters, and a chart.
//! Informational only; clickable rows stay native menu items.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityStaticTextRole, NSAppearanceCustomization,
    NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSAutoresizingMaskOptions, NSBezierPath,
    NSColor, NSFont, NSFontAttributeName, NSFontWeight, NSFontWeightRegular, NSFontWeightSemibold,
    NSForegroundColorAttributeName, NSImage, NSImageSymbolConfiguration, NSImageView,
    NSLineBreakMode, NSMutableParagraphStyle, NSParagraphStyleAttributeName, NSResponder,
    NSStringDrawing, NSTextAlignment, NSView,
};
use objc2_foundation::{NSArray, NSDictionary, NSObject, NSPoint, NSRect, NSSize, NSString};

/// 0xRRGGBB for a light and a dark menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuColor {
    pub light: u32,
    pub dark: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuPanel {
    /// An SF Symbol's name.
    pub symbol: &'static str,
    pub title: String,
    /// The headline's figure, right-aligned.
    pub value: String,
    pub rows: Vec<PanelRow>,
    pub chart: Option<PanelChart>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PanelRow {
    pub label: String,
    pub value: String,
    /// A bar under the row, filled to this share (0 to 1).
    pub meter: Option<(f64, MenuColor)>,
}

/// One bar per point, 0 to 1; None leaves a gap.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelChart {
    pub points: Vec<Option<f32>>,
    pub color: MenuColor,
}

/// At its narrowest; it stretches with the menu. Wide enough for Malay and CJK
/// plan-limit rows (window + reset duration + percent used) without truncation.
pub(crate) const WIDTH: f64 = 388.0;
/// The symbol is centred in this column, as wide as the session rows' images.
const ICON_X: f64 = 14.0;
const ICON_W: f64 = 40.0;
const TEXT_X: f64 = 62.0;
const RIGHT: f64 = 16.0;
const PAD_Y: f64 = 5.0;
const TITLE_H: f64 = 18.0;
const ROW_H: f64 = 16.0;
const METER_H: f64 = 5.0;
/// The meter and the space under it.
const METER_ROW: f64 = 11.0;
const CHART_TOP: f64 = 5.0;
const CHART_H: f64 = 30.0;

impl MenuPanel {
    fn height(&self) -> f64 {
        let rows: f64 = self
            .rows
            .iter()
            .map(|r| ROW_H + if r.meter.is_some() { METER_ROW } else { 0.0 })
            .sum();
        let chart = self.chart.as_ref().map_or(0.0, |_| CHART_TOP + CHART_H);
        2.0 * PAD_Y + TITLE_H + rows + chart
    }

    /// Everything the panel says, for VoiceOver.
    pub fn spoken(&self) -> String {
        std::iter::once((&self.title, &self.value))
            .chain(self.rows.iter().map(|r| (&r.label, &r.value)))
            .map(|(label, value)| format!("{label} {value}").trim().to_owned())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

pub(crate) struct Ivars {
    panel: RefCell<MenuPanel>,
    icon: Retained<NSImageView>,
}

define_class!(
    // SAFETY: NSView has no subclassing requirements and PanelView has no Drop.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    pub(crate) struct PanelView;

    impl PanelView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            self.draw();
        }
    }
);

impl PanelView {
    pub(crate) fn new(mtm: MainThreadMarker, panel: &MenuPanel) -> Retained<Self> {
        let icon = NSImageView::new(mtm);
        let this = Self::alloc(mtm).set_ivars(Ivars {
            panel: RefCell::new(panel.clone()),
            icon,
        });
        let frame = NSRect::new(NSPoint::ZERO, NSSize::new(WIDTH, panel.height()));
        // SAFETY: NSView's designated initialiser.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        // The menu may be wider than the panel; its figures keep to the right edge.
        this.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
        let icon = &this.ivars().icon;
        icon.setContentTintColor(Some(&NSColor::labelColor()));
        icon.setAccessibilityElement(false);
        this.addSubview(icon);
        this.setAccessibilityElement(true);
        // SAFETY: an immutable AppKit constant.
        this.setAccessibilityRole(Some(unsafe { NSAccessibilityStaticTextRole }));
        this.set_symbol(panel.symbol);
        this.apply(panel);
        this
    }

    pub(crate) fn set(&self, panel: &MenuPanel) {
        let old = self.ivars().panel.replace(panel.clone());
        if old.symbol != panel.symbol {
            self.set_symbol(panel.symbol);
        }
        self.apply(panel);
    }

    fn set_symbol(&self, symbol: &str) {
        let icon = &self.ivars().icon;
        // SAFETY: an immutable AppKit constant.
        let weight = unsafe { NSFontWeightRegular };
        let config = NSImageSymbolConfiguration::configurationWithPointSize_weight(20.0, weight);
        let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str(symbol),
            None,
        );
        icon.setImage(
            image
                .and_then(|i| i.imageWithSymbolConfiguration(&config))
                .as_deref(),
        );
    }

    fn apply(&self, panel: &MenuPanel) {
        let height = panel.height();
        let size = self.frame().size;
        if size.height != height {
            self.setFrameSize(NSSize::new(size.width, height));
        }
        let icon = &self.ivars().icon;
        icon.setFrame(NSRect::new(
            NSPoint::new(ICON_X, 0.0),
            NSSize::new(ICON_W, height),
        ));
        let spoken = NSString::from_str(&panel.spoken());
        self.setAccessibilityLabel(Some(&spoken));
        self.setNeedsDisplay(true);
    }

    fn draw(&self) {
        let panel = self.ivars().panel.borrow();
        let width = self.bounds().size.width - TEXT_X - RIGHT;
        // SAFETY: immutable AppKit constants.
        let (regular, semibold) = unsafe { (NSFontWeightRegular, NSFontWeightSemibold) };
        let (ink, muted) = (NSColor::labelColor(), NSColor::secondaryLabelColor());
        let mut y = PAD_Y;
        pair(
            (&panel.title, &panel.value),
            (13.0, semibold),
            (&ink, &ink),
            NSRect::new(NSPoint::new(TEXT_X, y), NSSize::new(width, TITLE_H)),
        );
        y += TITLE_H;
        for row in &panel.rows {
            pair(
                (&row.label, &row.value),
                (11.0, regular),
                (&muted, &ink),
                NSRect::new(NSPoint::new(TEXT_X, y), NSSize::new(width, ROW_H)),
            );
            y += ROW_H;
            if let Some((share, color)) = row.meter {
                NSColor::quaternaryLabelColor().setFill();
                bar(TEXT_X, y, width, METER_H);
                let filled = width * share.clamp(0.0, 1.0);
                if filled > 0.0 {
                    self.color(color).setFill();
                    // Never narrower than its round ends.
                    bar(TEXT_X, y, filled.max(METER_H), METER_H);
                }
                y += METER_ROW;
            }
        }
        if let Some(chart) = &panel.chart {
            let floor = y + CHART_TOP + CHART_H;
            self.color(chart.color).setFill();
            let step = width / chart.points.len().max(1) as f64;
            for (i, v) in chart.points.iter().enumerate() {
                let Some(v) = v else { continue };
                // A measured zero is a 1 pt baseline, unlike a gap.
                let h = (f64::from(*v).clamp(0.0, 1.0) * CHART_H).max(1.0);
                bar(TEXT_X + i as f64 * step, floor - h, step - 1.0, h);
            }
        }
    }

    fn color(&self, c: MenuColor) -> Retained<NSColor> {
        // SAFETY: immutable AppKit constants.
        let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
        let is_dark = self
            .effectiveAppearance()
            .bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[light, dark]))
            .is_some_and(|name| *name == *dark);
        let rgb = if is_dark { c.dark } else { c.light };
        let channel = |shift: u32| f64::from((rgb >> shift) & 0xFF) / 255.0;
        NSColor::colorWithSRGBRed_green_blue_alpha(channel(16), channel(8), channel(0), 1.0)
    }
}

/// A filled bar with round ends, at most 2.5 pt.
fn bar(x: f64, y: f64, w: f64, h: f64) {
    let r = (w.min(h) / 2.0).min(METER_H / 2.0);
    let rect = NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect, r, r).fill();
}

/// A label on the left and a figure on the right of one line. The figure keeps
/// its width; a label too long for the rest ends in "…".
fn pair(
    (label, value): (&str, &str),
    (size, weight): (f64, NSFontWeight),
    (label_color, value_color): (&NSColor, &NSColor),
    line: NSRect,
) {
    let font = NSFont::monospacedDigitSystemFontOfSize_weight(size, weight);
    let attributes = |color: &NSColor, align| {
        let style = NSMutableParagraphStyle::new();
        style.setAlignment(align);
        style.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        // SAFETY: immutable AppKit constants, each with a value of the type it names.
        unsafe {
            NSDictionary::<NSString, AnyObject>::from_slices(
                &[
                    NSFontAttributeName,
                    NSForegroundColorAttributeName,
                    NSParagraphStyleAttributeName,
                ],
                &[
                    &*font as &AnyObject,
                    color as &AnyObject,
                    &*style as &AnyObject,
                ],
            )
        }
    };
    let (label, value) = (NSString::from_str(label), NSString::from_str(value));
    let right = attributes(value_color, NSTextAlignment::Right);
    let left = attributes(label_color, NSTextAlignment::Left);
    // SAFETY: the attributes are of the types their keys require.
    unsafe {
        let used = value.sizeWithAttributes(Some(&right)).width.ceil();
        value.drawInRect_withAttributes(line, Some(&right));
        let gap = if used > 0.0 { used + 8.0 } else { 0.0 };
        let rest = NSSize::new((line.size.width - gap).max(0.0), line.size.height);
        label.drawInRect_withAttributes(NSRect::new(line.origin, rest), Some(&left));
    }
}
