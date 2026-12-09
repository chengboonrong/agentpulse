//! Registers a Control Strip item on the main thread, as the app does. AppKit
//! throws if this runs off the main thread, and libtest runs `#[test]`s on
//! worker threads, so this test has its own `main` (`harness = false`).
//! It runs on Macs with no Touch Bar too, where registering must be harmless.

use agentpulse_platform_macos::{MainThreadMarker, TouchBarItem};

fn main() {
    let mtm = MainThreadMarker::new().expect("harness = false runs main on the main thread");
    let Some(item) = TouchBarItem::new(mtm, Box::new(|| {})) else {
        println!("touch_bar: no private Control Strip API on this macOS; skipped");
        return;
    };
    let frame = vec![255u8; 64 * 32 * 4];
    item.set_icon(&frame, 64, 32);
    item.set_icon(&frame, 64, 32);
    item.set_shown(false);
    item.set_shown(true);
    item.set_accessibility_label("2 running");
    drop(item);
    println!("touch_bar: registered, took frames, hid, showed and removed");
}
