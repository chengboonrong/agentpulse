//! The desktop strip's `NSWindow`: level, Spaces behaviour, anchoring above the
//! Dock, and click-through over its transparent sky. GPUI opens the window; this
//! configures it through the content view GPUI hands out as its raw window handle.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_app_kit::{
    NSApplicationDidChangeScreenParametersNotification, NSEvent, NSEventMask,
    NSFloatingWindowLevel, NSScreen, NSView, NSWindow, NSWindowCollectionBehavior,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSObjectProtocol, NSOperationQueue, NSPoint, NSRect,
    NSSize,
};

use crate::MainThreadMarker;

/// `(x, y, width, height)` in AppKit's global coordinates: origin at the
/// primary display's bottom-left, y up.
pub type CocoaRect = (f64, f64, f64, f64);

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowLevelForKey(key: i32) -> i32;
}
/// `kCGDesktopWindowLevelKey`.
const DESKTOP_LEVEL_KEY: i32 = 2;

/// The screen with the key window, as `(frame, visibleFrame)`. The visible frame
/// leaves out the menu bar and the Dock, wherever the Dock sits.
pub fn main_screen(mtm: MainThreadMarker) -> Option<(CocoaRect, CocoaRect)> {
    let screen = NSScreen::mainScreen(mtm)?;
    Some((tuple(screen.frame()), tuple(screen.visibleFrame())))
}

fn tuple(r: NSRect) -> CocoaRect {
    (r.origin.x, r.origin.y, r.size.width, r.size.height)
}

/// The strip's `NSWindow`, retained, so a deferred call never reaches a freed window.
pub struct StripNsWindow(Retained<NSWindow>);

impl StripNsWindow {
    /// The window that holds GPUI's content view `view` (an `AppKitWindowHandle`'s `ns_view`).
    ///
    /// # Safety
    /// `view` must be a live `NSView`, on the main thread.
    pub unsafe fn from_view(view: NonNull<c_void>) -> Option<Self> {
        // SAFETY: the caller guarantees a live NSView.
        unsafe { view.cast::<NSView>().as_ref() }
            .window()
            .map(StripNsWindow)
    }

    /// Level, Spaces behaviour, no shadow, and never hidden when another app is active.
    /// `above`: floating above windows; otherwise just above the desktop picture.
    pub fn configure(&self, above: bool) {
        let window = &self.0;
        let level = if above {
            NSFloatingWindowLevel
        } else {
            // SAFETY: a plain CoreGraphics lookup.
            (unsafe { CGWindowLevelForKey(DESKTOP_LEVEL_KEY) } + 1) as isize
        };
        window.setLevel(level);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        window.setHasShadow(false);
        window.setOpaque(false);
        // An NSPanel hides when its app deactivates by default; the strip stays.
        window.setHidesOnDeactivate(false);
    }

    /// Moves the window onto the main screen's visible frame's bottom edge,
    /// across its full width, `height` points tall. AppKit tells GPUI of the
    /// resize from inside this call, so call it outside any GPUI update.
    pub fn anchor(&self, height: f64, mtm: MainThreadMarker) {
        let Some((_, (x, y, w, _))) = main_screen(mtm) else {
            return;
        };
        let frame = NSRect::new(NSPoint::new(x, y), NSSize::new(w, height));
        if tuple(self.0.frame()) != tuple(frame) {
            self.0.setFrame_display(frame, true);
        }
    }
}

/// Watches for display and Dock changes, and lets clicks through the strip
/// where `hit` says there is nothing. Removes its observers when dropped.
pub struct StripWatch {
    observer: Retained<ProtocolObject<dyn NSObjectProtocol>>,
    monitors: Vec<Retained<AnyObject>>,
}

impl StripWatch {
    /// `on_screen_change` runs on the main thread from inside AppKit's event
    /// handling, so it should only post a message. `hit` gets a point in the
    /// window's own coordinates, top-left origin, in points.
    pub fn new(
        window: &StripNsWindow,
        on_screen_change: Box<dyn Fn()>,
        hit: Box<dyn Fn(f64, f64) -> bool>,
    ) -> Self {
        let center = NSNotificationCenter::defaultCenter();
        let changed = RcBlock::new(move |_: NonNull<NSNotification>| on_screen_change());
        // SAFETY: the main queue runs the block on the main thread, where it was made.
        let observer = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(NSApplicationDidChangeScreenParametersNotification),
                None,
                Some(&NSOperationQueue::mainQueue()),
                &changed,
            )
        };
        // Last state set, so a mouse move does not message the window every time.
        let ignoring = Rc::new(RefCell::new(None::<bool>));
        let window = window.0.clone();
        let follow = Rc::new(move || {
            let (wx, wy, _, wh) = tuple(window.frame());
            let p = NSEvent::mouseLocation();
            let ignore = !hit(p.x - wx, wy + wh - p.y);
            if *ignoring.borrow() != Some(ignore) {
                window.setIgnoresMouseEvents(ignore);
                *ignoring.borrow_mut() = Some(ignore);
            }
        });
        follow();
        let mask = NSEventMask::MouseMoved | NSEventMask::LeftMouseDragged;
        // Over other apps' windows, the strip ignoring the mouse: a global monitor.
        let global = follow.clone();
        let global = RcBlock::new(move |_: NonNull<NSEvent>| global());
        // Over the strip while it takes the mouse: a local monitor.
        let local = RcBlock::new(move |e: NonNull<NSEvent>| {
            follow();
            e.as_ptr()
        });
        let monitors = [
            NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &global),
            // SAFETY: the block returns the event it was given.
            unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &local) },
        ]
        .into_iter()
        .flatten()
        .collect();
        StripWatch { observer, monitors }
    }
}

impl Drop for StripWatch {
    fn drop(&mut self) {
        // SAFETY: each was returned by the matching add call above.
        unsafe {
            NSNotificationCenter::defaultCenter().removeObserver(self.observer.as_ref());
            for m in &self.monitors {
                NSEvent::removeMonitor(m);
            }
        }
    }
}
