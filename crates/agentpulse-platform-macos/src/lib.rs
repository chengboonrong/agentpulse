//! macOS system APIs (AppKit, IOKit, Foundation's URL loading) that GPUI does not expose. No GPUI dependency.

mod fetch;
mod gpu;
mod locale_format;
mod menu_panel;
mod notify;
mod status_item;
pub mod strip_window;
mod touch_bar;

pub use fetch::{Response, fetch, request};
pub use gpu::gpu_utilization;
pub use locale_format::{
    format_date_template, format_decimal, format_medium_date, format_percent, format_usd,
};
pub use menu_panel::{MenuColor, MenuPanel, PanelChart, PanelRow};
pub use notify::notify;
pub use objc2::MainThreadMarker;
pub use status_item::{MenuAction, MenuImage, MenuLine, MenuRow, StatusItem, WIDEST_TITLE};
pub use touch_bar::TouchBarItem;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn EnableSecureEventInput() -> i32;
    fn DisableSecureEventInput() -> i32;
}

/// Turns on or off Secure Event Input, so no other process can read the keys
/// typed into a secure field. Calls must be balanced: each `true` with one `false`.
pub fn secure_event_input(on: bool) {
    // SAFETY: public Carbon calls with no arguments; the system counts them.
    unsafe {
        if on {
            EnableSecureEventInput();
        } else {
            DisableSecureEventInput();
        }
    }
}

/// The Accessibility "Reduce motion" setting. GPUI does not read it on macOS.
pub fn reduce_motion() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Best supported language according to macOS, including per-app preferences.
pub fn preferred_locale() -> String {
    use objc2_foundation::{NSArray, NSBundle, NSString};
    let supported = NSArray::from_retained_slice(
        &["en", "zh-Hans", "zh-Hant", "ja", "ms"].map(NSString::from_str),
    );
    NSBundle::preferredLocalizationsFromArray_forPreferences(&supported, None)
        .firstObject()
        .map(|locale| locale.to_string())
        .unwrap_or_else(|| "en".into())
}

/// The store opens before GPUI has a window or an event loop.
pub fn startup_alert(message: &str, quit: &str) {
    use objc2_app_kit::{NSAlert, NSApplication, NSApplicationActivationPolicy};
    use objc2_foundation::NSString;
    let main = MainThreadMarker::new().expect("startup is on the main thread");
    let app = NSApplication::sharedApplication(main);
    // GPUI normally finishes AppKit launch. This early exit needs its own
    // accessible application and event routing for the modal Quit button.
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    app.finishLaunching();
    let alert = NSAlert::new(main);
    alert.setMessageText(&NSString::from_str("AgentPulse"));
    alert.setInformativeText(&NSString::from_str(message));
    alert.addButtonWithTitle(&NSString::from_str(quit));
    app.activate();
    alert.window().makeKeyAndOrderFront(None);
    alert.runModal();
}
