//! Opens the strip as a borderless, transparent, non-activating GPUI window and
//! hands its `NSWindow` to `agentpulse_platform_macos::strip_window`.

use agentpulse_platform_macos::MainThreadMarker;
use agentpulse_platform_macos::strip_window::{self, CocoaRect, StripNsWindow};
use gpui::{
    App, AppContext, Bounds, Entity, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, point, px, size,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::{PinLayer, StripMode, StripView};
use crate::hub::Hub;

/// The strip's bounds as GPUI takes them: top-left origin relative to the
/// screen, from AppKit's bottom-left global `screen` frame and its
/// `visible` frame (which leaves out the menu bar and the Dock). The strip
/// sits on the visible frame's bottom edge, across its width: above a bottom
/// Dock, beside a left or right one, near the screen edge when the Dock hides.
pub fn gpui_bounds(screen: CocoaRect, visible: CocoaRect, height: f64) -> CocoaRect {
    let (sx, sy, _, sh) = screen;
    let (vx, vy, vw, _) = visible;
    let above_bottom = vy - sy;
    (vx - sx, sh - above_bottom - height, vw, height)
}

/// Opens the strip window; `forced` sets its mode instead of the settings (screenshots).
pub fn open(
    hub: Entity<Hub>,
    forced: Option<StripMode>,
    cx: &mut App,
) -> Option<WindowHandle<StripView>> {
    let mtm = MainThreadMarker::new()?;
    let mode = forced.unwrap_or(hub.read(cx).settings.strip().mode);
    let (screen, visible) = strip_window::main_screen(mtm)?;
    let (x, y, w, h) = gpui_bounds(screen, visible, mode.height().into());
    let bounds = Bounds::new(
        point(px(x as f32), px(y as f32)),
        size(px(w as f32), px(h as f32)),
    );
    let opened = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            focus: false,
            show: true,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            ..Default::default()
        },
        |window, cx| cx.new(|cx| StripView::new(hub, forced, window, cx)),
    );
    opened
        .inspect_err(
            |e| tracing::error!(error = %format!("{e:#}"), "cannot open the desktop strip"),
        )
        .ok()
}

/// The strip's `NSWindow`, found through GPUI's content view.
pub fn ns_window(window: &Window) -> Option<StripNsWindow> {
    // GPUI's own `Window::window_handle` is its handle type, not the raw one.
    let RawWindowHandle::AppKit(h) = HasWindowHandle::window_handle(window).ok()?.as_raw() else {
        return None;
    };
    // SAFETY: GPUI's live content view, on the main thread.
    unsafe { StripNsWindow::from_view(h.ns_view) }
}

/// Level, Spaces behaviour and shadow, then flush above the Dock at `mode`'s height.
/// Must run outside any GPUI update: AppKit reports the resize synchronously.
pub fn place(ns: &StripNsWindow, mode: StripMode, pin: PinLayer) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    ns.configure(pin == PinLayer::AlwaysOnTop);
    ns.anchor(mode.height().into(), mtm);
}

#[cfg(test)]
mod tests {
    use super::gpui_bounds;

    /// A 1512×982 laptop screen with a 33 pt menu bar.
    const SCREEN: (f64, f64, f64, f64) = (0., 0., 1512., 982.);

    #[test]
    fn dock_at_the_bottom() {
        // Dock 70 pt tall.
        let visible = (0., 70., 1512., 982. - 33. - 70.);
        assert_eq!(
            gpui_bounds(SCREEN, visible, 76.),
            (0., 982. - 70. - 76., 1512., 76.)
        );
    }

    #[test]
    fn dock_on_the_left_or_right() {
        let left = (64., 0., 1512. - 64., 949.);
        assert_eq!(
            gpui_bounds(SCREEN, left, 176.),
            (64., 982. - 176., 1448., 176.)
        );
        let right = (0., 0., 1512. - 64., 949.);
        assert_eq!(gpui_bounds(SCREEN, right, 76.), (0., 906., 1448., 76.));
    }

    #[test]
    fn hidden_dock_leaves_its_sliver() {
        // An auto-hidden Dock keeps a 4 pt strip of the visible frame.
        let visible = (0., 4., 1512., 945.);
        assert_eq!(gpui_bounds(SCREEN, visible, 76.), (0., 902., 1512., 76.));
    }

    #[test]
    fn secondary_screen_is_relative_to_its_own_frame() {
        // Above and right of the primary display, in global coordinates.
        let screen = (1512., 982., 1920., 1080.);
        let visible = (1512., 982. + 80., 1920., 1080. - 25. - 80.);
        assert_eq!(
            gpui_bounds(screen, visible, 76.),
            (0., 1080. - 80. - 76., 1920., 76.)
        );
    }
}
