//! A menu bar status item: an animated icon, an optional short title, and a
//! menu of panels and rows (clickable when they carry an action) above an
//! optional update item, "Open AgentPulse" and "Quit AgentPulse".

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{
    AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAccessibility, NSAutoresizingMaskOptions, NSBitmapFormat, NSBitmapImageRep,
    NSCellImagePosition, NSControl, NSDeviceRGBColorSpace, NSFont, NSFontWeightRegular, NSImage,
    NSImageScaling, NSImageView, NSMenu, NSMenuDelegate, NSMenuItem, NSMenuItemBadge, NSResponder,
    NSStatusBar, NSStatusItem, NSVariableStatusItemLength, NSView,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, ns_string};

use crate::menu_panel::{self, MenuPanel, PanelView};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuAction {
    OpenDashboard,
    /// A session row was clicked; the id is the one its [`MenuLine`] carried.
    OpenSession(String),
    OpenUpdate,
    /// Desktop strip: Off, Slim, Full, then Off again.
    CycleDesktopStrip,
    /// Desktop strip: above windows or behind them.
    ToggleStripPin,
    Quit,
    /// The menu opened or closed, so its rows can be kept current while it is open.
    MenuOpened,
    MenuClosed,
}

/// One entry of the menu.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuRow {
    Line(MenuLine),
    Panel(MenuPanel),
    Separator,
}

/// A native menu item: disabled, or clickable when it has an action.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MenuLine {
    pub text: String,
    /// A second, smaller line.
    pub subtitle: Option<String>,
    /// The badge at the right edge: a duration.
    pub trailing: Option<String>,
    /// Image left of the text, in its own colours.
    pub image: Option<MenuImage>,
    pub action: Option<MenuAction>,
}

/// Tightly packed RGBA at two pixels per point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuImage {
    pub rgba: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

/// The title always takes this many digit widths, so the item never changes width.
/// The widest title callers pass: counts cap at "99+". The item's fixed
/// length fits it, and shorter titles are padded to its character count.
pub const WIDEST_TITLE: &str = "99+";
/// Same advance as a digit in a monospaced-digit font, and invisible.
const FIGURE_SPACE: char = '\u{2007}';

struct TargetIvars {
    /// Test-only reason: kept rather than asked of AppKit each time, because the rows test
    /// builds menus off the main thread. The app itself only ever runs this on the main thread.
    mtm: MainThreadMarker,
    on_action: Box<dyn Fn(MenuAction)>,
    /// Latest rows; written into the menu only while it is open.
    lines: RefCell<Vec<MenuRow>>,
    /// The rows currently at the top of the menu, as written by `apply_lines`.
    /// A click reads its action here, by the item's tag.
    shown: RefCell<Vec<MenuRow>>,
    open: Cell<bool>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and Target has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = TargetIvars]
    struct Target;

    unsafe impl NSObjectProtocol for Target {}

    unsafe impl NSMenuDelegate for Target {
        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, menu: &NSMenu) {
            self.ivars().open.set(true);
            // The last menu stretched the panels to its width; start narrow again.
            for panel in menu.itemArray().iter().filter_map(|i| i.view()) {
                panel.setFrameSize(NSSize::new(menu_panel::WIDTH, panel.frame().size.height));
            }
            self.apply_lines(menu);
            (self.ivars().on_action)(MenuAction::MenuOpened);
        }

        #[unsafe(method(menuDidClose:))]
        fn menu_did_close(&self, _menu: &NSMenu) {
            self.ivars().open.set(false);
            (self.ivars().on_action)(MenuAction::MenuClosed);
        }
    }

    impl Target {
        /// A row with an action; its tag is its index in the rows shown.
        #[unsafe(method(menuRow:))]
        fn menu_row(&self, sender: Option<&AnyObject>) {
            let Some(item) = sender.and_then(|s| s.downcast_ref::<NSMenuItem>()) else {
                return;
            };
            let action = usize::try_from(item.tag())
                .ok()
                .and_then(|i| match self.ivars().shown.borrow().get(i)? {
                    MenuRow::Line(line) => line.action.clone(),
                    _ => None,
                });
            if let Some(action) = action {
                (self.ivars().on_action)(action);
            }
        }

        #[unsafe(method(openDashboard:))]
        fn open_dashboard(&self, _sender: Option<&AnyObject>) {
            (self.ivars().on_action)(MenuAction::OpenDashboard);
        }

        #[unsafe(method(openUpdate:))]
        fn open_update(&self, _sender: Option<&AnyObject>) {
            (self.ivars().on_action)(MenuAction::OpenUpdate);
        }

        #[unsafe(method(quit:))]
        fn quit(&self, _sender: Option<&AnyObject>) {
            (self.ivars().on_action)(MenuAction::Quit);
        }
    }
);

define_class!(
    /// Shows the animated icon over the button. Changing its image redraws only
    /// this view: the button keeps its length, layout and title untouched. It
    /// ignores the mouse, so clicks still reach the button and open the menu.
    // SAFETY: NSImageView has no subclassing requirements and CatView has no Drop.
    #[unsafe(super(NSImageView, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    struct CatView;

    impl CatView {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> *mut NSView {
            std::ptr::null_mut()
        }

        // Its frame is set explicitly, so a new image never changes its size.
        // Without this, every frame re-runs the status bar's layout pass.
        #[unsafe(method(invalidateIntrinsicContentSize))]
        fn invalidate_intrinsic_content_size(&self) {}
    }
);

impl Target {
    fn new(mtm: MainThreadMarker, on_action: Box<dyn Fn(MenuAction)>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TargetIvars {
            mtm,
            on_action,
            lines: RefCell::new(Vec::new()),
            shown: RefCell::new(Vec::new()),
            open: Cell::new(false),
        });
        // SAFETY: NSObject's designated initialiser.
        unsafe { msg_send![super(this), init] }
    }

    /// Brings the rows above the separator up to date with the latest ones.
    /// A row about the same thing keeps its item, also when rows above it come
    /// or go, and is written only where it changed: the row under the pointer
    /// stays highlighted and unchanged images are not rebuilt each second while
    /// the menu is open.
    fn apply_lines(&self, menu: &NSMenu) {
        let ivars = self.ivars();
        let lines = ivars.lines.borrow();
        let mut shown = ivars.shown.borrow_mut();
        for (i, row) in lines.iter().enumerate() {
            let at = i as isize;
            let kept = shown[i..].iter().position(|old| same_subject(old, row));
            for _ in 0..kept.unwrap_or(0) {
                menu.removeItemAtIndex(at);
                shown.remove(i);
            }
            if let Some(item) = kept.and_then(|_| menu.itemAtIndex(at)) {
                // It may have moved, and a click finds its row by the tag.
                item.setTag(at);
                if shown[i] != *row {
                    self.write(&item, row, Some(&shown[i]));
                    shown[i] = row.clone();
                }
                continue;
            }
            // Complete before it goes in: an open menu drops the subtitle and
            // badge of an item that gets them later.
            let item = match row {
                MenuRow::Separator => NSMenuItem::separatorItem(ivars.mtm),
                _ => menu_item(ivars.mtm, "", None, ""),
            };
            item.setTag(at);
            self.write(&item, row, None);
            menu.insertItem_atIndex(&item, at);
            shown.insert(i, row.clone());
        }
        for _ in lines.len()..shown.len() {
            menu.removeItemAtIndex(lines.len() as isize);
        }
        shown.truncate(lines.len());
    }

    /// Writes the row into its item, which shows `old`.
    fn write(&self, item: &NSMenuItem, row: &MenuRow, old: Option<&MenuRow>) {
        match row {
            MenuRow::Line(line) => {
                let old = match old {
                    Some(MenuRow::Line(old)) => Some(old),
                    _ => None,
                };
                self.fill(item, line, old);
            }
            MenuRow::Panel(panel) => fill_panel(self.ivars().mtm, item, panel),
            MenuRow::Separator => {}
        }
    }

    fn fill(&self, row: &NSMenuItem, line: &MenuLine, old: Option<&MenuLine>) {
        let subtitle = line.subtitle.as_deref();
        // Subtitles came with macOS 14.4; before it the title says it all.
        let native = row.respondsToSelector(sel!(setSubtitle:));
        let title = match subtitle.filter(|_| !native) {
            Some(s) => format!("{} · {s}", line.text),
            None => line.text.clone(),
        };
        // Never left empty: macOS 26 and later paint an empty item's fallback
        // title "NSMenuItem" (noted by CodexBar, MIT).
        row.setTitle(&NSString::from_str(&title));
        if native {
            row.setSubtitle(subtitle.map(NSString::from_str).as_deref());
        }
        let badge = line.trailing.as_deref().map(|t| {
            NSMenuItemBadge::initWithString(NSMenuItemBadge::alloc(), &NSString::from_str(t))
        });
        row.setBadge(badge.as_deref());
        // Rebuilt only when it changes, not with every tick of the duration.
        if old.and_then(|o| o.image.as_ref()) != line.image.as_ref() {
            let image = line.image.as_ref().and_then(|m| {
                let size = NSSize::new(m.width as f64 / 2.0, m.height as f64 / 2.0);
                template_image(&m.rgba, m.width, m.height, size)
            });
            if let Some(image) = &image {
                image.setTemplate(false);
                // macOS 27 hides menu images unless told otherwise.
                // ponytail: raw selector, use the binding once objc2-app-kit has it.
                if row.respondsToSelector(sel!(setPreferredImageVisibility:)) {
                    const VISIBLE: isize = 1;
                    // SAFETY: the property is an NSInteger enum, and it exists here.
                    let () = unsafe { msg_send![row, setPreferredImageVisibility: VISIBLE] };
                }
            }
            row.setImage(image.as_deref());
        }
        let clickable = line.action.is_some();
        // SAFETY: Target implements menuRow:, and the menu holds its target weakly
        // while StatusItem keeps it alive.
        unsafe {
            row.setAction(clickable.then_some(sel!(menuRow:)));
            row.setTarget(clickable.then_some(&**self as &AnyObject));
        }
        row.setEnabled(clickable);
    }
}

/// Lines with the same action, panels with the same symbol, or separators.
fn same_subject(a: &MenuRow, b: &MenuRow) -> bool {
    match (a, b) {
        (MenuRow::Line(a), MenuRow::Line(b)) => a.action == b.action,
        (MenuRow::Panel(a), MenuRow::Panel(b)) => a.symbol == b.symbol,
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

/// Puts the panel in the item, in its existing view when it has one.
fn fill_panel(mtm: MainThreadMarker, item: &NSMenuItem, panel: &MenuPanel) {
    // Not shown, but the menu is made wide enough for it: keep it short.
    item.setTitle(&NSString::from_str(&panel.title));
    item.setEnabled(false);
    match item.view().and_then(|v| v.downcast::<PanelView>().ok()) {
        Some(view) => view.set(panel),
        None => item.setView(Some(&PanelView::new(mtm, panel))),
    }
}

pub struct StatusItem {
    mtm: MainThreadMarker,
    item: Retained<NSStatusItem>,
    menu: Retained<NSMenu>,
    /// Menu items and the menu hold their target weakly, so it is kept alive here.
    target: Retained<Target>,
    cat: Retained<CatView>,
    /// "Update Available: …", hidden while there is none.
    update: Retained<NSMenuItem>,
    update_version: RefCell<Option<Option<String>>>,
    /// One image per distinct bitmap, built once.
    // ponytail: unbounded for the fixed sprite and palette library; add eviction for arbitrary colours.
    images: RefCell<[HashMap<Vec<u8>, Retained<NSImage>>; 2]>,
    icon: RefCell<Option<Retained<NSImage>>>,
    /// Icon size in points the item length was fitted to.
    fitted: Cell<Option<(f64, f64)>>,
    title: RefCell<Option<String>>,
}

impl StatusItem {
    pub fn new(
        mtm: MainThreadMarker,
        on_action: Box<dyn Fn(MenuAction)>,
        open_label: &str,
        quit_label: &str,
    ) -> Self {
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let target = Target::new(mtm, on_action);
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        menu.setDelegate(Some(ProtocolObject::from_ref(&*target)));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let entries = [
            ("", sel!(openUpdate:), ""),
            (open_label, sel!(openDashboard:), ""),
            (quit_label, sel!(quit:), "q"),
        ]
        .map(|(title, action, key)| {
            let entry = menu_item(mtm, title, Some(action), key);
            // SAFETY: Target implements the action selector.
            unsafe { entry.setTarget(Some(&target)) };
            menu.addItem(&entry);
            entry
        });
        let [update, ..] = entries;
        update.setHidden(true);
        item.setMenu(Some(&menu));
        if let Some(button) = item.button(mtm) {
            // Monospaced digits, so a count takes the same width as the padding.
            let size = NSFont::menuBarFontOfSize(0.0).pointSize();
            // SAFETY: an immutable AppKit constant.
            let weight = unsafe { NSFontWeightRegular };
            button.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                size, weight,
            )));
            button.setImagePosition(NSCellImagePosition::ImageLeft);
            button.setTitle(&NSString::from_str(&padded("")));
            button.setToolTip(Some(ns_string!("AgentPulse")));
        }
        let cat: Retained<CatView> =
            unsafe { msg_send![CatView::alloc(mtm), initWithFrame: NSRect::ZERO] };
        cat.setImageScaling(NSImageScaling::ScaleNone);
        // Stays vertically centred if the menu bar's height changes.
        cat.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewMinYMargin | NSAutoresizingMaskOptions::ViewMaxYMargin,
        );
        if let Some(button) = item.button(mtm) {
            button.addSubview(&cat);
        }
        StatusItem {
            mtm,
            item,
            menu,
            target,
            cat,
            update,
            update_version: RefCell::new(None),
            images: RefCell::default(),
            icon: RefCell::new(None),
            fitted: Cell::new(None),
            title: RefCell::new(None),
        }
    }

    /// Tightly packed RGBA pixels (`width * height * 4`), shown `points_high`
    /// points tall. Template images follow the menu bar's appearance.
    pub fn set_icon(
        &self,
        rgba: &[u8],
        width: usize,
        height: usize,
        points_high: f64,
        template: bool,
    ) {
        assert_eq!(rgba.len(), width * height * 4, "icon size");
        let size = NSSize::new(points_high * width as f64 / height as f64, points_high);
        let image = {
            let mut images = self.images.borrow_mut();
            let cache = &mut images[usize::from(template)];
            cache.get(rgba).cloned().or_else(|| {
                let image = template_image(rgba, width, height, size)?;
                image.setTemplate(template);
                cache.insert(rgba.to_vec(), image.clone());
                Some(image)
            })
        };
        let Some(image) = image else { return };
        if self
            .icon
            .borrow()
            .as_ref()
            .is_some_and(|i| std::ptr::eq(&**i, &*image))
        {
            return;
        }
        let key = (size.width, size.height);
        if self.fitted.get() != Some(key)
            && let Some(button) = self.item.button(self.mtm)
            && let Some(blank) = template_image(&vec![0; rgba.len()], width, height, size)
        {
            // The button holds a blank image of the icon's size, which places
            // the title, and the cat view sits on it. The fixed length fits the
            // icon and the widest title, so neither poses nor counts move other
            // menu bar items, and the cat view keeps its place.
            button.setImage(Some(&blank));
            button.setTitle(&NSString::from_str(WIDEST_TITLE));
            button.sizeToFit();
            self.item.setLength(button.frame().size.width);
            if let Some(cell) = button.cell() {
                self.cat.setFrame(cell.imageRectForBounds(button.bounds()));
            }
            let title = padded(self.title.borrow().as_deref().unwrap_or(""));
            button.setTitle(&NSString::from_str(&title));
            self.fitted.set(Some(key));
        }
        self.cat.setImage(Some(&image));
        *self.icon.borrow_mut() = Some(image);
    }

    /// Text next to the icon, such as "2"; an empty string hides it. Up to
    /// [`WIDEST_TITLE`] fits; the space is reserved even when hidden.
    pub fn set_title(&self, title: &str) {
        if !replace_if_changed(&self.title, title.to_owned()) {
            return;
        }
        if let Some(button) = self.item.button(self.mtm) {
            button.setTitle(&NSString::from_str(&padded(title)));
        }
    }

    /// Replaces the rows above the separator. They are written into the menu
    /// when it opens, and live while it stays open.
    pub fn set_lines(&self, lines: &[MenuRow]) {
        let target = &self.target;
        if *target.ivars().lines.borrow() == lines {
            return;
        }
        *target.ivars().lines.borrow_mut() = lines.to_vec();
        if target.ivars().open.get() {
            target.apply_lines(&self.menu);
        }
    }

    /// What VoiceOver says for the item, such as "AgentPulse, 1 waiting".
    pub fn set_accessibility_label(&self, label: &str) {
        if let Some(button) = self.item.button(self.mtm) {
            button.setAccessibilityLabel(Some(&NSString::from_str(label)));
        }
    }

    /// Shows "Update Available: AgentPulse <version>…", or hides it with None.
    pub fn set_update(&self, title: Option<&str>) {
        if !replace_if_changed(&self.update_version, title.map(str::to_owned)) {
            return;
        }
        if let Some(title) = title {
            self.update.setTitle(&NSString::from_str(title));
        }
        self.update.setHidden(title.is_none());
    }
}

impl Drop for StatusItem {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}

pub(crate) fn template_image(
    rgba: &[u8],
    width: usize,
    height: usize,
    size: NSSize,
) -> Option<Retained<NSImage>> {
    let (w, h) = (width as isize, height as isize);
    // SAFETY: null planes make the rep allocate its own buffer of
    // `bytesPerRow * height` bytes in the layout described.
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bitmapFormat_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            w,
            h,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            NSBitmapFormat::AlphaNonpremultiplied,
            w * 4,
            32,
        )
    }?;
    // SAFETY: the buffer is exactly `rgba.len()` bytes (rows are not padded
    // because bytesPerRow was given) and does not overlap `rgba`.
    unsafe { std::ptr::copy_nonoverlapping(rgba.as_ptr(), rep.bitmapData(), rgba.len()) };
    rep.setSize(size);
    let image = NSImage::initWithSize(NSImage::alloc(), size);
    image.addRepresentation(&rep);
    image.setTemplate(true);
    Some(image)
}

/// Pads with figure spaces to the character count of [`WIDEST_TITLE`].
fn padded(title: &str) -> String {
    let pad = WIDEST_TITLE
        .chars()
        .count()
        .saturating_sub(title.chars().count());
    title
        .chars()
        .chain(std::iter::repeat_n(FIGURE_SPACE, pad))
        .collect()
}

fn menu_item(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<Sel>,
    key: &str,
) -> Retained<NSMenuItem> {
    // SAFETY: the action, if any, is implemented by the target set by the caller.
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        )
    }
}

/// Stores `value` and returns true when it differs from the stored value.
fn replace_if_changed<T: PartialEq>(last: &RefCell<Option<T>>, value: T) -> bool {
    let mut last = last.borrow_mut();
    if last.as_ref() == Some(&value) {
        return false;
    }
    *last = Some(value);
    true
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::menu_panel::PanelRow;

    /// Title, subtitle, badge, enabled, clickable, image size in points, tag.
    fn dump(item: &NSMenuItem) -> String {
        let image = item
            .image()
            .map(|m| format!("{}x{} pt", m.size().width, m.size().height));
        format!(
            "{} | {:?} | {:?} | enabled {} | action {} | image {} | tag {}",
            item.title(),
            item.subtitle().map(|s| s.to_string()),
            item.badge()
                .and_then(|b| b.stringValue())
                .map(|s| s.to_string()),
            item.isEnabled(),
            item.action().is_some(),
            image.as_deref().unwrap_or("none"),
            item.tag()
        )
    }

    fn panel(value: &str, rows: usize) -> MenuPanel {
        let row = PanelRow {
            label: "5h".into(),
            value: "62%".into(),
            meter: None,
        };
        MenuPanel {
            symbol: "cpu",
            title: "Output".into(),
            value: value.into(),
            rows: vec![row; rows],
            chart: None,
        }
    }

    #[test]
    fn rows_become_menu_items_and_update_in_place() {
        // Test only: libtest runs tests off the main thread. AppKit's menu
        // objects work there as long as nothing else touches them and no menu
        // is shown; the app itself always has the real marker.
        // SAFETY: as above.
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let clicked = Rc::new(RefCell::new(Vec::new()));
        let sink = clicked.clone();
        let target = Target::new(mtm, Box::new(move |a| sink.borrow_mut().push(a)));
        let menu = NSMenu::new(mtm);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let session = |id: &str, trailing: &str| {
            MenuRow::Line(MenuLine {
                text: "api".into(),
                subtitle: Some("Codex · Waiting".into()),
                trailing: Some(trailing.into()),
                image: Some(MenuImage {
                    rgba: vec![0; 80 * 48 * 4],
                    width: 80,
                    height: 48,
                }),
                action: Some(MenuAction::OpenSession(id.into())),
            })
        };
        let show = |rows: Vec<MenuRow>| {
            *target.ivars().lines.borrow_mut() = rows;
            target.apply_lines(&menu);
        };
        let at = |i| menu.itemAtIndex(i).unwrap();
        show(vec![
            MenuRow::Panel(panel("1", 1)),
            MenuRow::Separator,
            session("codex/s1", "46m 00s"),
        ]);
        assert_eq!(menu.numberOfItems(), 4, "three rows above the separator");
        assert_eq!(at(0).title().to_string(), "Output");
        assert!(!at(0).isEnabled());
        assert!(at(1).isSeparatorItem());
        assert_eq!(
            dump(&at(2)),
            r#"api | Some("Codex · Waiting") | Some("46m 00s") | enabled true | action true | image 40x24 pt | tag 2"#
        );
        let item = at(2);
        // SAFETY: Target implements menuRow:, which takes the clicked item.
        let () = unsafe { msg_send![&*target, menuRow: &*item] };
        let opened = |id: &str| MenuAction::OpenSession(id.into());
        assert_eq!(*clicked.borrow(), [opened("codex/s1")]);
        // New rows not yet written: a click still opens what the item shows.
        target.ivars().lines.borrow_mut()[2] = session("codex/s2", "46m 00s");
        let () = unsafe { msg_send![&*target, menuRow: &*item] };
        assert_eq!(clicked.borrow()[1], opened("codex/s1"));

        // A tick: same items, same view (grown by a row) and same image object.
        let (view, image) = (at(0).view().unwrap(), at(2).image().unwrap());
        let height = view.frame().size.height;
        show(vec![
            MenuRow::Panel(panel("2", 2)),
            MenuRow::Separator,
            session("codex/s1", "46m 01s"),
        ]);
        assert!(std::ptr::eq(&*view, &*at(0).view().unwrap()));
        assert!(view.frame().size.height > height);
        assert!(std::ptr::eq(&*image, &*at(2).image().unwrap()));
        assert_eq!(
            at(2).badge().unwrap().stringValue().unwrap().to_string(),
            "46m 01s"
        );

        // Another session gets a new item rather than the old one's.
        let item = at(2);
        show(vec![
            MenuRow::Panel(panel("2", 2)),
            MenuRow::Separator,
            session("codex/s2", "1m 00s"),
        ]);
        assert_eq!(menu.numberOfItems(), 4);
        assert!(!std::ptr::eq(&*item, &*at(2)));

        // A session above it comes and goes: its item stays, and clicks still find it.
        let item = at(2);
        let one = |id| vec![MenuRow::Separator, session(id, "1m 00s")];
        let two = [session("codex/new", "1s"), session("codex/s2", "1m 00s")];
        show([vec![MenuRow::Separator], two.to_vec()].concat());
        assert_eq!(menu.numberOfItems(), 4);
        assert!(std::ptr::eq(&*item, &*at(2)));
        show(one("codex/s2"));
        assert_eq!(menu.numberOfItems(), 3);
        assert!(std::ptr::eq(&*item, &*at(1)));
        let () = unsafe { msg_send![&*target, menuRow: &*item] };
        assert_eq!(clicked.borrow()[2], opened("codex/s2"));

        // A row of another kind replaces the item; extra ones are removed.
        show(vec![session("codex/s1", "1h 00m")]);
        assert_eq!(menu.numberOfItems(), 2);
        assert!(at(0).view().is_none());
        assert!(at(0).isEnabled());
        assert!(at(1).isSeparatorItem(), "the menu's own separator stays");
    }

    #[test]
    fn unchanged_values_are_not_reapplied() {
        let last = RefCell::new(None);
        assert!(replace_if_changed(&last, "2".to_string()));
        assert!(!replace_if_changed(&last, "2".to_string()));
        assert!(replace_if_changed(&last, String::new()));
        assert!(!replace_if_changed(&last, String::new()));
    }

    #[test]
    fn titles_keep_a_constant_width() {
        assert_eq!(padded(""), "\u{2007}\u{2007}\u{2007}");
        assert_eq!(padded("2"), "2\u{2007}\u{2007}");
        assert_eq!(padded("12"), "12\u{2007}");
        assert_eq!(padded(WIDEST_TITLE), WIDEST_TITLE);
    }
}
