//! The desktop strip: a borderless window docked above the macOS Dock where each
//! live session's cat works at a CRT desk, sprints on a treadmill, waits for
//! the user or sleeps on its keyboard.

mod macos_window;
pub(crate) mod sprites;
mod view;

use std::time::Duration;

use agentpulse_animation::{CPU_SPRINT_ON, SPRINT_ON};
use agentpulse_core::{AgentSession, SessionStatus};
use agentpulse_platform_macos::{MenuAction, MenuLine};
use gpui::{App, Entity, Global, WindowHandle};
use serde::Serialize;

use crate::hub::Hub;
pub use view::StripView;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StripMode {
    #[default]
    Off,
    /// A 24 pt ledge under 52 pt of transparent sky.
    Slim,
    /// A studio backdrop and the full HUD box.
    Full,
}

impl StripMode {
    pub const ALL: [Self; 3] = [Self::Off, Self::Slim, Self::Full];

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.id() == id)
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Slim => "slim",
            Self::Full => "full",
        }
    }

    /// Window height in points.
    pub fn height(self) -> f32 {
        match self {
            Self::Off => 0.,
            Self::Slim => 76.,
            Self::Full => 176.,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Slim,
            Self::Slim => Self::Full,
            Self::Full => Self::Off,
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Off => rust_i18n::t!("strip.off"),
            Self::Slim => rust_i18n::t!("strip.slim"),
            Self::Full => rust_i18n::t!("strip.full"),
        }
        .to_string()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum PinLayer {
    /// `NSFloatingWindowLevel`.
    #[default]
    #[serde(rename = "above")]
    AlwaysOnTop,
    /// `kCGDesktopWindowLevel + 1`: under every window, over the desktop picture.
    #[serde(rename = "behind")]
    BehindWindows,
}

impl PinLayer {
    pub const ALL: [Self; 2] = [Self::AlwaysOnTop, Self::BehindWindows];

    pub fn parse(id: &str) -> Option<Self> {
        match id {
            "above" => Some(Self::AlwaysOnTop),
            "behind" => Some(Self::BehindWindows),
            _ => None,
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::AlwaysOnTop => rust_i18n::t!("strip.pin_above"),
            Self::BehindWindows => rust_i18n::t!("strip.pin_behind"),
        }
        .to_string()
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::AlwaysOnTop => Self::BehindWindows,
            Self::BehindWindows => Self::AlwaysOnTop,
        }
    }
}

/// The `strip` section of `settings.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Strip {
    pub mode: StripMode,
    pub pin: PinLayer,
    /// Full mode's HUD box is open; collapsed it is the Slim pill.
    pub hud_expanded: bool,
}

impl Default for Strip {
    fn default() -> Self {
        Strip {
            mode: StripMode::Off,
            pin: PinLayer::AlwaysOnTop,
            hud_expanded: true,
        }
    }
}

/// What a session's cat is doing on the strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pose {
    /// Active: typing at the CRT desk.
    Type,
    /// Active with heavy output: running on the treadmill.
    Sprint,
    /// Waiting on the user: stopped at the keyboard under a `!` badge.
    Wait,
    /// Idle: asleep on the keyboard.
    Sleep,
}

impl Pose {
    #[cfg(test)]
    pub const ALL: [Self; 4] = [Self::Type, Self::Sprint, Self::Wait, Self::Sleep];

    /// None for ended sessions, which have no cat on the strip. Sprinting uses
    /// the menu bar cat's thresholds: fast output, or a build keeping a core busy.
    pub fn of(s: &AgentSession) -> Option<Self> {
        let cpu = s.resources.value().and_then(|r| r.cpu_percent);
        let heavy = s.output_rate > SPRINT_ON || cpu.is_some_and(|c| c > CPU_SPRINT_ON);
        Some(match s.status {
            SessionStatus::Active if heavy => Self::Sprint,
            SessionStatus::Active => Self::Type,
            SessionStatus::Waiting => Self::Wait,
            SessionStatus::Idle => Self::Sleep,
            SessionStatus::Completed | SessionStatus::Failed | SessionStatus::History => {
                return None;
            }
        })
    }

    fn frame_ms(self) -> u64 {
        match self {
            Self::Sprint => 83,
            Self::Type => 140,
            Self::Wait => 250,
            Self::Sleep => 600,
        }
    }

    /// The HUD row's tag.
    pub fn tag(self) -> String {
        match self {
            Self::Type => rust_i18n::t!("strip.tag_type"),
            Self::Sprint => rust_i18n::t!("strip.tag_sprint"),
            Self::Wait => rust_i18n::t!("strip.tag_wait"),
            Self::Sleep => rust_i18n::t!("strip.tag_sleep"),
        }
        .to_string()
    }
}

/// One frame timer for the whole strip, at the busiest cat's pace. None when
/// there is no cat, so nothing wakes the app.
pub fn tick_interval(poses: impl IntoIterator<Item = Pose>) -> Option<Duration> {
    poses
        .into_iter()
        .map(Pose::frame_ms)
        .min()
        .map(Duration::from_millis)
}

/// The menu bar menu's two strip rows: each click moves to the next choice.
pub fn menu_lines(strip: Strip) -> [MenuLine; 2] {
    [
        MenuLine {
            text: rust_i18n::t!("strip.menu_mode", mode = strip.mode.label()).to_string(),
            action: Some(MenuAction::CycleDesktopStrip),
            ..MenuLine::default()
        },
        MenuLine {
            text: rust_i18n::t!("strip.menu_pin", pin = strip.pin.label()).to_string(),
            action: Some(MenuAction::ToggleStripPin),
            ..MenuLine::default()
        },
    ]
}

/// The open strip window, if any.
#[derive(Default)]
struct StripWindow(Option<WindowHandle<StripView>>);

impl Global for StripWindow {}

/// Opens, closes, resizes or re-pins the strip window to match the settings.
/// Call it outside any entity update: opening the window reads the hub.
pub fn sync(hub: Entity<Hub>, cx: &mut App) {
    let strip = hub.read(cx).settings.strip();
    let open = cx.default_global::<StripWindow>().0;
    let reused = open.is_some_and(|w| {
        w.update(cx, |v, window, cx| {
            if strip.mode == StripMode::Off {
                window.remove_window();
            } else {
                v.place(cx);
            }
        })
        .is_ok()
    });
    let handle = match strip.mode {
        StripMode::Off => None,
        _ if reused => open,
        _ => macos_window::open(hub, None, cx),
    };
    cx.set_global(StripWindow(handle));
}

/// Opens a strip window in `mode` regardless of the settings, for screenshots.
#[cfg(feature = "screenshot")]
pub fn open_for_screenshot(
    hub: Entity<Hub>,
    mode: StripMode,
    cx: &mut App,
) -> Option<WindowHandle<StripView>> {
    macos_window::open(hub, Some(mode), cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_follows_the_busiest_cat() {
        let ms = |p: &[Pose]| tick_interval(p.iter().copied()).map(|d| d.as_millis());
        assert_eq!(ms(&[]), None);
        assert_eq!(ms(&[Pose::Sleep, Pose::Sleep]), Some(600));
        assert_eq!(ms(&[Pose::Wait, Pose::Sleep]), Some(250));
        assert_eq!(ms(&[Pose::Sleep, Pose::Type, Pose::Wait]), Some(140));
        assert_eq!(ms(&[Pose::Type, Pose::Sprint, Pose::Sleep]), Some(83));
    }

    #[test]
    fn ids_round_trip() {
        for m in StripMode::ALL {
            assert_eq!(StripMode::parse(m.id()), Some(m));
            assert_eq!(serde_json::to_value(m).unwrap(), m.id());
        }
        for p in PinLayer::ALL {
            let id = serde_json::to_value(p).unwrap();
            assert_eq!(PinLayer::parse(id.as_str().unwrap()), Some(p));
        }
        assert_eq!(StripMode::Off.next().next().next(), StripMode::Off);
    }
}
