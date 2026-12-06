//! A Touch Bar Control Strip item that shows the menu bar icon's frames.
//!
//! Apple's public NSTouchBar API only shows while the app is frontmost, and
//! AgentPulse lives in the menu bar. The Control Strip, which stays up whatever
//! app is in front, takes items only through the private DFRFoundation API that
//! Pock and MTMR use. If that API is missing, [`TouchBarItem::new`] returns None.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void};

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSCellImagePosition, NSCustomTouchBarItem, NSImage, NSImageScaling,
    NSTouchBarItem,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSSize, NSString, ns_string};

use crate::status_item::template_image;

const FRAMEWORK: &std::ffi::CStr =
    c"/System/Library/PrivateFrameworks/DFRFoundation.framework/DFRFoundation";
const RTLD_LAZY: c_int = 1;

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

/// `DFRElementSetControlStripPresenceForIdentifier(NSTouchBarItemIdentifier, BOOL)`.
type SetPresence = unsafe extern "C" fn(*const NSString, bool);

/// Shows or hides the Control Strip item with this identifier.
fn presence_function() -> Option<SetPresence> {
    // SAFETY: dlopen and dlsym take NUL-terminated paths and names; a null
    // result means not found. The symbol has this signature on every macOS
    // that ships it (Pock and MTMR declare it the same way).
    unsafe {
        let handle = dlopen(FRAMEWORK.as_ptr(), RTLD_LAZY);
        if handle.is_null() {
            return None;
        }
        let symbol = dlsym(
            handle,
            c"DFRElementSetControlStripPresenceForIdentifier".as_ptr(),
        );
        (!symbol.is_null()).then(|| std::mem::transmute::<*mut c_void, SetPresence>(symbol))
    }
}

struct TapIvars {
    on_tap: Box<dyn Fn()>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and Tap has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = TapIvars]
    struct Tap;

    unsafe impl NSObjectProtocol for Tap {}

    impl Tap {
        #[unsafe(method(tapped:))]
        fn tapped(&self, _sender: Option<&AnyObject>) {
            (self.ivars().on_tap)();
        }
    }
);

impl Tap {
    fn new(mtm: MainThreadMarker, on_tap: Box<dyn Fn()>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TapIvars { on_tap });
        // SAFETY: NSObject's designated initialiser.
        unsafe { msg_send![super(this), init] }
    }
}

pub struct TouchBarItem {
    item: Retained<NSCustomTouchBarItem>,
    button: Retained<NSButton>,
    /// The button holds its target weakly, so it is kept alive here.
    _tap: Retained<Tap>,
    presence: SetPresence,
    /// One image per distinct bitmap, built once.
    // ponytail: unbounded, like StatusItem's cache; fine for the fixed sprite and palette library.
    images: RefCell<HashMap<Vec<u8>, Retained<NSImage>>>,
}

impl TouchBarItem {
    /// Puts an empty item in the Control Strip; `on_tap` runs when it is tapped.
    /// None when this macOS lacks the private API.
    pub fn new(mtm: MainThreadMarker, on_tap: Box<dyn Fn()>) -> Option<TouchBarItem> {
        let Some(presence) = presence_function() else {
            tracing::debug!("no DFRFoundation Control Strip API");
            return None;
        };
        let class: &AnyClass = NSTouchBarItem::class();
        // SAFETY: respondsToSelector: is NSObject's, on a class object.
        let tray: bool = unsafe { msg_send![class, respondsToSelector: sel!(addSystemTrayItem:)] };
        if !tray {
            tracing::debug!("no +[NSTouchBarItem addSystemTrayItem:]");
            return None;
        }
        let tap = Tap::new(mtm, on_tap);
        let button = NSButton::new(mtm);
        button.setBordered(false);
        button.setTitle(ns_string!(""));
        button.setImagePosition(NSCellImagePosition::ImageOnly);
        button.setImageScaling(NSImageScaling::ScaleNone);
        // SAFETY: Tap implements tapped:.
        unsafe {
            button.setTarget(Some(&tap));
            button.setAction(Some(sel!(tapped:)));
        }
        let identifier = ns_string!("io.github.chengboonrong.agentpulse.runner");
        let item =
            NSCustomTouchBarItem::initWithIdentifier(NSCustomTouchBarItem::alloc(mtm), identifier);
        item.setView(&button);
        // SAFETY: checked above that the class answers addSystemTrayItem:,
        // which takes one NSTouchBarItem and returns nothing.
        let () = unsafe { msg_send![class, addSystemTrayItem: &*item] };
        let this = TouchBarItem {
            item,
            button,
            _tap: tap,
            presence,
            images: RefCell::default(),
        };
        this.set_shown(true);
        Some(this)
    }

    /// Tightly packed RGBA at two pixels per point, shown in colour.
    pub fn set_icon(&self, rgba: &[u8], width: usize, height: usize) {
        assert_eq!(rgba.len(), width * height * 4, "icon size");
        let image = {
            let mut images = self.images.borrow_mut();
            images.get(rgba).cloned().or_else(|| {
                let image = frame_image(rgba, width, height)?;
                images.insert(rgba.to_vec(), image.clone());
                Some(image)
            })
        };
        let Some(image) = image else { return };
        if self
            .button
            .image()
            .is_some_and(|i| std::ptr::eq(&*i, &*image))
        {
            return;
        }
        self.button.setImage(Some(&image));
    }

    /// Adds the item to the Control Strip, or takes it out.
    pub fn set_shown(&self, shown: bool) {
        // SAFETY: the identifier is a live NSString (toll-free bridged to CFString).
        unsafe { (self.presence)(&*self.item.identifier(), shown) };
    }

    /// What VoiceOver says for the item.
    pub fn set_accessibility_label(&self, label: &str) {
        self.button
            .setAccessibilityLabel(Some(&NSString::from_str(label)));
    }
}

/// A colour image of RGBA at two pixels per point.
fn frame_image(rgba: &[u8], width: usize, height: usize) -> Option<Retained<NSImage>> {
    let size = NSSize::new(width as f64 / 2.0, height as f64 / 2.0);
    let image = template_image(rgba, width, height, size)?;
    image.setTemplate(false);
    Some(image)
}

impl Drop for TouchBarItem {
    fn drop(&mut self) {
        self.set_shown(false);
    }
}

#[cfg(test)]
mod tests {
    use objc2_foundation::NSSize;

    use super::frame_image;

    #[test]
    fn frames_show_at_two_pixels_per_point_in_colour() {
        let image = frame_image(&[255u8; 64 * 32 * 4], 64, 32).unwrap();
        assert_eq!(image.size(), NSSize::new(32.0, 16.0));
        assert!(!image.isTemplate());
    }
}
