//! The window: Overview, Sessions (with a session's detail) and Usage screens
//! over the hub's latest snapshot, and the Appearance and Settings screens. Closing
//! it does not quit; the menu bar item and the Dock icon reopen it.

pub(crate) mod charts;
pub(crate) mod timeseries;

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use agentpulse_animation::{CatAnimator, CatState, Ink, Look, Motion, SPRINT_ON, Sprite, frames};
use agentpulse_core::{AgentSession, ProcessIdentity, Provider, SessionStatus};
use agentpulse_platform_macos::{
    MainThreadMarker, MenuAction, MenuColor, StatusItem, TouchBarItem,
};
#[cfg(feature = "screenshot")]
use anyhow::Context as _;
use gpui::{
    Animation, AnimationExt, App, Bounds, Context, Div, ElementId, Entity, FocusHandle,
    FontFeatures, FontWeight, Global, KeyBinding, Menu, MenuItem, QuitMode, Rgba, Role,
    SharedString, Stateful, Task, TitlebarOptions, WeakEntity, Window, WindowAppearance,
    WindowBounds, WindowHandle, WindowOptions, actions, canvas, div, fill, linear_color_stop,
    linear_gradient, point, prelude::*, px, relative, rgb, size, transparent_black,
};

use crate::collector::{Command, Key, Snapshot};
use crate::format::{self, DASH};
use crate::hub::Hub;
use crate::phones::PhoneLink;
use crate::settings::Settings;
use crate::updates;

mod cats;
mod cleanup;
mod manual;
mod settings;
mod text_field;

use text_field::{Submitted, TextField};

actions!(agentpulse, [Quit, CloseWindow, FocusNext, FocusPrev]);

#[derive(Default)]
pub struct Options {
    /// Forces dark (`Some(true)`) or light instead of following the system.
    pub appearance: Option<bool>,
    #[cfg(feature = "screenshot")]
    pub screenshot_dir: Option<std::path::PathBuf>,
    /// Window content size in points, instead of the default.
    #[cfg(feature = "screenshot")]
    pub window_size: Option<(f32, f32)>,
    /// A saved GitHub releases reply, shown as if a check just finished.
    #[cfg(feature = "screenshot")]
    pub update_feed: Option<std::path::PathBuf>,
}

#[cfg(feature = "screenshot")]
impl Options {
    /// `--screenshot <dir> [--appearance light|dark] [--size <width>x<height>] [--update-feed <file.json>]`
    pub fn screenshot(dir: &str, mut rest: &[&str]) -> anyhow::Result<Self> {
        const USAGE: &str = "usage: agentpulse --screenshot <dir> [--appearance light|dark] [--size <width>x<height>] [--update-feed <file.json>]";
        let mut o = Options {
            screenshot_dir: Some(dir.into()),
            ..Options::default()
        };
        while let [flag, value, tail @ ..] = rest {
            match (*flag, *value) {
                ("--appearance", "light") => o.appearance = Some(false),
                ("--appearance", "dark") => o.appearance = Some(true),
                ("--size", v) => {
                    let (w, h) = v.split_once('x').context(USAGE)?;
                    o.window_size = Some((w.parse()?, h.parse()?));
                }
                ("--update-feed", v) => o.update_feed = Some(v.into()),
                _ => anyhow::bail!(USAGE),
            }
            rest = tail;
        }
        anyhow::ensure!(rest.is_empty(), USAGE);
        Ok(o)
    }
}

/// What a reopened window needs.
struct Shared {
    backup: Option<String>,
    hub: Entity<Hub>,
    appearance: Option<bool>,
    /// Sends the collector commands, such as which session's requests to carry.
    details: Sender<Command>,
    settings: Settings,
}

impl Global for Shared {}

pub fn run(
    rx: async_channel::Receiver<Snapshot>,
    details: Sender<Command>,
    options: Options,
    settings: Settings,
    phones: PhoneLink,
    backup: Option<String>,
) {
    let app = gpui_platform::application().with_quit_mode(QuitMode::Explicit);
    // Clicking the Dock icon.
    app.on_reopen(show);
    // AppKit calls back from inside its event handling, so menu actions and
    // opened URLs are handled on the next turn of GPUI's loop instead of
    // re-entering it.
    let (tx, actions) = async_channel::unbounded();
    let urls = tx.clone();
    // A widget click opens agentpulse://open; other URLs are ignored.
    app.on_open_urls(move |list| {
        for url in list {
            let ours = url.starts_with("agentpulse://");
            tracing::debug!(ours, "open URL");
            if ours {
                urls.try_send(MenuAction::OpenDashboard).ok();
            }
        }
    });
    app.run(move |cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-w", CloseWindow, None),
            KeyBinding::new("tab", FocusNext, None),
            KeyBinding::new("shift-tab", FocusPrev, None),
        ]);
        cx.bind_keys(text_field::bindings());
        cx.set_menus([Menu::new("AgentPulse").items([
            MenuItem::action(
                rust_i18n::t!("common.close_window").to_string(),
                CloseWindow,
            ),
            MenuItem::action(rust_i18n::t!("common.quit").to_string(), Quit),
        ])]);
        let mtm = MainThreadMarker::new().expect("GPUI runs this on the main thread");
        let tap = tx.clone();
        let touch_bar = TouchBarItem::new(
            mtm,
            Box::new(move || {
                tap.try_send(MenuAction::OpenDashboard).ok();
            }),
        );
        if let Some(bar) = &touch_bar {
            bar.set_shown(settings.animation().touch_bar);
        }
        let item = StatusItem::new(
            mtm,
            Box::new(move |action| {
                tx.try_send(action).ok();
            }),
            &rust_i18n::t!("menubar.open"),
            &rust_i18n::t!("menubar.quit"),
        );
        let hub = cx.new(|cx| Hub::new(rx, item, touch_bar, settings.clone(), phones, cx));
        #[cfg(feature = "screenshot")]
        let screenshot = options.screenshot_dir.is_some();
        #[cfg(not(feature = "screenshot"))]
        let screenshot = false;
        #[cfg(feature = "screenshot")]
        if let Some(path) = &options.update_feed {
            // Read from disk, never fetched: screenshot mode makes no network request.
            let result = std::fs::read(path)
                .map_err(|e| e.to_string())
                .and_then(|body| updates::parse(&body, updates::CURRENT));
            hub.update(cx, |hub, cx| hub.show_check(result, cx));
        }
        if !screenshot {
            hub.update(cx, |hub, cx| hub.start_update_checks(cx));
        }
        cx.set_global(Shared {
            hub: hub.clone(),
            appearance: options.appearance,
            backup,
            details,
            settings,
        });
        cx.spawn(async move |cx| {
            while let Ok(action) = actions.recv().await {
                cx.update(|cx| match action {
                    MenuAction::OpenDashboard => show(cx),
                    MenuAction::OpenSession(id) => open_session(&hub, &id, cx),
                    MenuAction::CycleDesktopStrip => {
                        hub.update(cx, |h, cx| h.update_strip(|s| s.mode = s.mode.next(), cx))
                    }
                    MenuAction::ToggleStripPin => {
                        hub.update(cx, |h, cx| h.update_strip(|s| s.pin = s.pin.toggled(), cx))
                    }
                    MenuAction::OpenUpdate => {
                        if let Some(r) = hub.read(cx).available().cloned() {
                            updates::install(&r, cx);
                        }
                    }
                    MenuAction::Quit => cx.quit(),
                    MenuAction::MenuOpened => hub.update(cx, |h, cx| h.menu_open(true, cx)),
                    MenuAction::MenuClosed => hub.update(cx, |h, cx| h.menu_open(false, cx)),
                });
            }
        })
        .detach();
        if !screenshot {
            crate::desktop_strip::sync(cx.global::<Shared>().hub.clone(), cx);
        }
        open_window(options, cx);
        if !screenshot {
            cx.activate(true);
        }
    });
}

/// Plain system font (SF Pro), matching the phone design system (`design/phone/SPEC.md`).
pub(super) const FONT_FAMILY: &str = ".AppleSystemUIFont";

/// Brings the window forward, or opens a new one if it was closed.
fn show(cx: &mut App) {
    let main = main_window(cx);
    tracing::debug!(existing = main.is_some(), "show window");
    cx.activate(true);
    match main {
        Some(w) => {
            w.update(cx, |_, window, _| window.activate_window()).ok();
        }
        None => open_window(
            Options {
                appearance: cx.global::<Shared>().appearance,
                #[cfg(feature = "screenshot")]
                screenshot_dir: None,
                #[cfg(feature = "screenshot")]
                window_size: None,
                #[cfg(feature = "screenshot")]
                update_feed: None,
            },
            cx,
        ),
    }
}

/// The dashboard window, not the desktop strip.
fn main_window(cx: &App) -> Option<WindowHandle<AppView>> {
    cx.windows().iter().find_map(|w| w.downcast::<AppView>())
}

/// Shows the window on a session's detail, from its menu row; on Sessions if it has gone.
pub(crate) fn open_session(hub: &Entity<Hub>, id: &str, cx: &mut App) {
    let key = hub.read(cx).snapshot.as_ref().and_then(|s| {
        s.sessions
            .iter()
            .find(|x| crate::menubar::session_id(x) == id)
            .map(|x| (x.provider, x.session_id.clone()))
    });
    show(cx);
    if let Some(view) = main_window(cx) {
        view.update(cx, |v, _, cx| {
            v.screen = Screen::Sessions;
            v.show_detail(key, cx);
            v.schedule_animation(cx);
        })
        .ok();
    }
}

fn open_window(options: Options, cx: &mut App) {
    let hub = cx.global::<Shared>().hub.clone();
    let settings = cx.global::<Shared>().settings.clone();
    #[cfg(feature = "screenshot")]
    let (w, h) = options.window_size.unwrap_or((1120., 720.));
    #[cfg(not(feature = "screenshot"))]
    let (w, h) = (1120., 720.);
    let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
    #[cfg(feature = "screenshot")]
    let focus = options.screenshot_dir.is_none();
    #[cfg(not(feature = "screenshot"))]
    let focus = true;
    let opened = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("AgentPulse".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(12.), px(13.))),
            }),
            window_min_size: Some(size(px(880.), px(560.))),
            focus,
            ..Default::default()
        },
        |window, cx| cx.new(|cx| AppView::new(hub, settings, options, window, cx)),
    );
    if let Err(e) = opened {
        tracing::error!(error = %format!("{e:#}"), "cannot open window");
    }
}

// ------------------------------------------------------------------- theme

/// Colours as 0xRRGGBB so the contrast test can check them.
/// Aligned with the phone design system (`design/phone/SPEC.md`).
#[derive(Clone, Copy)]
pub(crate) struct Theme {
    /// The ground behind every screen (`#F0EEF3` / `#121114`).
    window: u32,
    /// The sidebar.
    chrome: u32,
    /// Hover and quiet fills on the ground.
    surface: u32,
    border: u32,
    selected: u32,
    text: u32,
    muted: u32,
    /// Warnings in charts (long-context line, a limit nearly used).
    waiting: u32,
    failed: u32,
    banner: u32,
    banner_border: u32,
    /// Roster cells and chart cards, and their 1px hairline border.
    card: u32,
    keyline: u32,
    /// Phone-aligned pill, count chip, speech bubble, and sky band tokens.
    pill: u32,
    chip: u32,
    bubble: u32,
    sky_border: u32,
    sky_top: u32,
    sky_mid: u32,
    sky_bot: u32,
    /// A cat's stage fallback fill; ended sessions stand on a neutral one.
    stage_claude: u32,
    stage_codex: u32,
    stage_ended: u32,
    /// Subtle warm halo around the cell that needs you.
    ring: u32,
    /// State accents for the roster border, switches, legend and actions.
    need: u32,
    work: u32,
    idle: u32,
    ended_text: u32,
    remove_bg: u32,
    /// Status dots inside pills (`#F0B429`, `#2DA67A`, `#A6A5A8`, ...).
    dot_need: u32,
    dot_sprint: u32,
    dot_work: u32,
    dot_idle: u32,
    dot_fail: u32,
    dot_ended: u32,
    /// Chart series per agent.
    series_claude: u32,
    series_codex: u32,
}

/// Model badge text stays dark in both modes (`design/phone/SPEC.md`).
pub(crate) const BADGE_INK: u32 = 0x171516;

const LIGHT: Theme = Theme {
    window: 0xF0EEF3,
    chrome: 0xEAE7EF,
    surface: 0xE6E3EC,
    border: 0xD7D5D8,
    selected: 0xFAF8FA,
    text: 0x171516,
    muted: 0x5E5C63,
    waiting: 0xB4690E,
    failed: 0xB83B3B,
    banner: 0xF5F3EC,
    banner_border: 0xD7D5D8,
    card: 0xFAF8FA,
    keyline: 0xD7D5D8,
    pill: 0xF0F0E7,
    chip: 0xFAFAFA,
    bubble: 0xF1F0E9,
    sky_border: 0xF5F3EC,
    sky_top: 0x75A9EF,
    sky_mid: 0xC7E0F3,
    sky_bot: 0xF4F2EC,
    stage_claude: 0xE8EFFA,
    stage_codex: 0xE4ECF7,
    stage_ended: 0xECEAEF,
    ring: 0xF6E5BD,
    need: 0x9A6500,
    work: 0x1F7A59,
    idle: 0x6B6970,
    ended_text: 0x525057,
    remove_bg: 0xD7B8B5,
    dot_need: 0xF0B429,
    dot_sprint: 0xD97706,
    dot_work: 0x2DA67A,
    dot_idle: 0xA6A5A8,
    dot_fail: 0xC94A4A,
    dot_ended: 0xC6C4CA,
    series_claude: 0xC86428,
    series_codex: 0x4E65C4,
};

const DARK: Theme = Theme {
    window: 0x121114,
    chrome: 0x17161A,
    surface: 0x222027,
    border: 0x34313A,
    selected: 0x26242B,
    text: 0xF3F1F5,
    muted: 0xA4A1AA,
    waiting: 0xF0B429,
    failed: 0xF07B78,
    banner: 0x26242B,
    banner_border: 0x34313A,
    card: 0x1D1B20,
    keyline: 0x34313A,
    pill: 0x26242B,
    chip: 0x2E2B33,
    bubble: 0x26242B,
    sky_border: 0x1D1B20,
    sky_top: 0x22305E,
    sky_mid: 0x3B3F70,
    sky_bot: 0x1D1B20,
    stage_claude: 0x262B45,
    stage_codex: 0x232C42,
    stage_ended: 0x242228,
    ring: 0x3D3014,
    need: 0xF0B429,
    work: 0x3CC08F,
    idle: 0x9A979E,
    ended_text: 0xD7D5DC,
    remove_bg: 0x4A2F2E,
    dot_need: 0xF0B429,
    dot_sprint: 0xF59E0B,
    dot_work: 0x3CC08F,
    dot_idle: 0x7E7C82,
    dot_fail: 0xEF6C6C,
    dot_ended: 0x524F59,
    series_claude: 0xF0A070,
    series_codex: 0x95A4F0,
};

/// Working, for the menu bar's menu.
pub(crate) const MENU_WORK: MenuColor = MenuColor {
    light: LIGHT.dot_work,
    dark: DARK.dot_work,
};

impl Theme {
    fn stage(&self, p: Provider) -> u32 {
        match p {
            Provider::ClaudeCode => self.stage_claude,
            _ => self.stage_codex,
        }
    }

    /// Status dot colour for a ribbon/pill.
    fn dot(&self, r: Ribbon) -> u32 {
        match r {
            Ribbon::NeedsYou => self.dot_need,
            Ribbon::Sprinting => self.dot_sprint,
            Ribbon::Working => self.dot_work,
            Ribbon::Idle => self.dot_idle,
            Ribbon::Failed => self.dot_fail,
            Ribbon::Ended | Ribbon::History => self.dot_ended,
        }
    }

    /// Model badge tint (light in both modes, matching `design/phone/SPEC.md`).
    pub(crate) fn model_badge(model: Option<&str>) -> u32 {
        let m = model.unwrap_or_default().to_ascii_lowercase();
        if m.contains("opus") {
            0xB8A8DC
        } else if m.contains("gpt") || m.contains("codex") {
            0xA6D8D0
        } else if m.contains("sonnet") {
            0xF0D8A8
        } else if m.contains("haiku") {
            0xF0B429
        } else {
            0xD7D5D8
        }
    }
}

/// A session's state as its ribbon shows it. The order is the roster's rank.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Ribbon {
    NeedsYou,
    Sprinting,
    Working,
    Idle,
    Failed,
    Ended,
    History,
}

impl Ribbon {
    fn of(status: SessionStatus, sprinting: bool) -> Self {
        match status {
            SessionStatus::Waiting => Self::NeedsYou,
            SessionStatus::Active if sprinting => Self::Sprinting,
            SessionStatus::Active => Self::Working,
            SessionStatus::Idle => Self::Idle,
            SessionStatus::Failed => Self::Failed,
            SessionStatus::Completed => Self::Ended,
            SessionStatus::History => Self::History,
        }
    }

    fn label(self) -> String {
        match self {
            Self::NeedsYou => rust_i18n::t!("overview.needs_you").to_string(),
            Self::Sprinting => rust_i18n::t!("overview.sprinting").to_string(),
            Self::Working => rust_i18n::t!("overview.working").to_string(),
            Self::Idle => rust_i18n::t!("overview.idle").to_string(),
            Self::Failed => rust_i18n::t!("overview.failed").to_string(),
            Self::History => rust_i18n::t!("usage.usage").to_string(),
            Self::Ended => rust_i18n::t!("overview.ended").to_string(),
        }
    }
}

fn is_dark(a: WindowAppearance) -> bool {
    matches!(a, WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

fn tabular() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

// -------------------------------------------------------------------- view

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Overview,
    Sessions,
    Usage,
    Cleanup,
    Appearance,
    Phones,
    Settings,
}

/// A row cat's session. Keyed by provider too: session ids are unique per agent only.
type CatKey = (Provider, String);

/// View state only; the data and motion settings live in the [`Hub`].
struct AppView {
    hub: Entity<Hub>,
    screen: Screen,
    /// The session whose detail replaces the Sessions table.
    detail: Option<Key>,
    /// Scroll position of the Usage and session detail pages.
    page_scroll: gpui::ScrollHandle,
    dark: bool,
    forced_dark: Option<bool>,
    cats: HashMap<CatKey, CatAnimator>,
    /// Each roster cell's ribbon at the last render, to spot a change of rank.
    ranks: HashMap<CatKey, Ribbon>,
    /// Cats bouncing after their cell changed rank: when, and a fresh id.
    bounced: HashMap<CatKey, (Instant, u64)>,
    bounce_seq: u64,
    /// Shown when no agent is live.
    empty_cat: CatAnimator,
    settings: Settings,
    /// Pointer over the Output rate chart, in window coordinates.
    rate_hover: Option<gpui::Point<gpui::Pixels>>,
    /// Whose cat the Appearance screen edits.
    cats_agent: Provider,
    /// The Appearance previews: sitting, running and sprinting.
    preview: [CatAnimator; 3],
    /// Holds keyboard focus when no control does, so Tab reaches the controls.
    focus: FocusHandle,
    /// The Phones screen's relay address and (secure) relay key.
    relay_field: Entity<TextField>,
    key_field: Entity<TextField>,
    /// The Forget Key button, which takes focus once a typed key is saved.
    forget_focus: FocusHandle,
    focus_forget: bool,
    /// The Clean-up row whose End was clicked once, and when.
    armed: Option<(ProcessIdentity, Instant)>,
    /// The Clean-up screen's Disk caches, Worktrees and This Mac cards.
    manual: manual::Manual,
    last_tick: Instant,
    active: bool,
    visible: bool,
    animation: Option<Task<()>>,
    #[cfg(feature = "screenshot")]
    screenshot_dir: Option<std::path::PathBuf>,
    _subscriptions: Vec<gpui::Subscription>,
}

impl AppView {
    fn new(
        hub: Entity<Hub>,
        settings: Settings,
        options: Options,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.observe_window_appearance(window, |this, window, cx| {
                this.dark = this.forced_dark.unwrap_or(is_dark(window.appearance()));
                cx.notify();
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                this.active = window.is_window_active();
                this.schedule_animation(cx);
            }),
            cx.observe_window_visibility(window, |this, visibility, _, cx| {
                this.visible = visibility.is_visible();
                this.schedule_animation(cx);
            }),
            cx.observe_in(&hub, window, |this, _, window, cx| this.sync(window, cx)),
        ];
        let preview = [
            (SessionStatus::Idle, 0.0),
            (SessionStatus::Active, 0.0),
            (SessionStatus::Active, SPRINT_ON * 2.0),
        ]
        .map(|(status, rate)| {
            let mut animator = CatAnimator::new();
            animator.set_input(Some(status), rate, None);
            animator.tick(
                Duration::from_secs(2),
                Motion {
                    enabled: false,
                    speed: 1.0,
                },
            );
            animator
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let relay_field = cx.new(|cx| {
            TextField::new(
                rust_i18n::t!("phones.relay_address").to_string(),
                rust_i18n::t!("phones.own_relay").to_string(),
                false,
                window,
                cx,
            )
        });
        let key_field = cx.new(|cx| {
            TextField::new(
                rust_i18n::t!("phones.relay_key").to_string(),
                rust_i18n::t!("phones.relay_key").to_string(),
                true,
                window,
                cx,
            )
        });
        let mut subscriptions = subscriptions;
        subscriptions.push(
            cx.subscribe(&relay_field, |this, field, _: &Submitted, cx| {
                settings::save_relay(&this.hub, &field, cx)
            }),
        );
        subscriptions
            .push(cx.subscribe(&key_field, |this, _, _: &Submitted, cx| this.save_key(cx)));
        let mut view = Self {
            hub,
            screen: Screen::Overview,
            detail: None,
            page_scroll: gpui::ScrollHandle::new(),
            dark: options.appearance.unwrap_or(is_dark(window.appearance())),
            forced_dark: options.appearance,
            cats: HashMap::new(),
            ranks: HashMap::new(),
            bounced: HashMap::new(),
            bounce_seq: 0,
            empty_cat: CatAnimator::new(),
            settings,
            rate_hover: None,
            cats_agent: Provider::ClaudeCode,
            preview,
            focus,
            relay_field,
            key_field,
            forget_focus: cx.focus_handle().tab_stop(true),
            focus_forget: false,
            armed: None,
            manual: manual::Manual::default(),
            last_tick: Instant::now(),
            active: window.is_window_active(),
            visible: window.visibility().is_visible(),
            animation: None,
            #[cfg(feature = "screenshot")]
            screenshot_dir: options.screenshot_dir,
            _subscriptions: subscriptions,
        };
        // A reopened window starts from the hub's current snapshot.
        view.sync(window, cx);
        view
    }

    /// Follows the hub's latest snapshot: one row cat per live session. Once
    /// collection stops, the rows are stale and their cats settle and sleep.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (phones, p) = self.hub.read(cx).phone_state();
        self.relay_field
            .update(cx, |f, cx| f.set_saved(&p.relay.unwrap_or_default(), cx));
        // The key reaches the Keychain through the phone link, so Forget Key appears a moment later.
        if self.focus_forget && phones.relay_key == Some(true) {
            self.focus_forget = false;
            window.focus(&self.forget_focus, cx);
        }
        let hub = self.hub.read(cx);
        let stopped = hub.stopped;
        let Some(snap) = &hub.snapshot else {
            // Settings and update changes still show before the first snapshot.
            cx.notify();
            return;
        };
        let now = snap.taken_at_ms;
        let live: Vec<(CatKey, SessionStatus, f32, Option<f32>, bool)> = snap
            .sessions
            .iter()
            .filter(|s| s.status.is_live())
            .map(|s| {
                let cpu = s.resources.value().and_then(|r| r.cpu_percent);
                (
                    (s.provider, s.session_id.clone()),
                    s.status,
                    s.output_rate,
                    cpu,
                    dozes(s, now),
                )
            })
            .collect();
        #[cfg(feature = "screenshot")]
        let indexing = snap.indexing;
        self.cats
            .retain(|id, _| live.iter().any(|(live_id, ..)| live_id == id));
        for (id, status, rate, cpu, dozing) in &live {
            let cat = self.cats.entry(id.clone()).or_default();
            cat.set_dozing(*dozing);
            cat.set_input(
                (!stopped).then_some(*status),
                if stopped { 0.0 } else { *rate },
                cpu.filter(|_| !stopped),
            );
        }
        if live.is_empty() {
            self.empty_cat.set_input(None, 0.0, None);
        }
        #[cfg(feature = "screenshot")]
        if !indexing && let Some(dir) = self.screenshot_dir.take() {
            cx.spawn_in(window, async move |this, cx| {
                if let Err(e) = screenshot(&this, &dir, cx).await {
                    tracing::error!(error = %format!("{e:#}"), "screenshot failed");
                }
                cx.update(|_, cx| cx.quit()).ok();
            })
            .detach();
        }
        #[cfg(not(feature = "screenshot"))]
        let _ = window;
        self.schedule_animation(cx);
        cx.notify();
    }

    /// Cats currently on screen.
    fn visible_cats(&self) -> Vec<&CatAnimator> {
        if self.screen == Screen::Appearance {
            return self.preview.iter().collect();
        }
        // The Sessions table and a session's profile show live cats too.
        if self.screen == Screen::Sessions {
            return self.cats.values().collect();
        }
        if self.screen != Screen::Overview {
            return vec![];
        }
        if self.cats.is_empty() {
            vec![&self.empty_cat]
        } else {
            self.cats.values().collect()
        }
    }

    /// One timer for all row cats, set to the soonest frame change. No timer while
    /// nothing will change, the window is inactive or hidden, or no cat is shown.
    fn schedule_animation(&mut self, cx: &mut Context<Self>) {
        self.animation = None;
        if !(self.active && self.visible) {
            return;
        }
        let motion = self.hub.read(cx).motion;
        let Some(next) = self
            .visible_cats()
            .iter()
            .filter_map(|c| c.next_frame_in(motion))
            .min()
        else {
            return;
        };
        let wait = next.saturating_sub(self.last_tick.elapsed());
        self.animation = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| {
                let dt = this.last_tick.elapsed();
                this.last_tick = Instant::now();
                let motion = this.hub.read(cx).motion;
                let mut repaint = false;
                let all = this.cats.values_mut().chain([&mut this.empty_cat]);
                // The preview only moves while it is on screen.
                let preview = (this.screen == Screen::Appearance).then_some(&mut this.preview);
                for cat in all.chain(preview.into_iter().flatten()) {
                    repaint |= cat.tick(dt, motion);
                }
                if repaint {
                    cx.notify();
                }
                this.schedule_animation(cx);
            })
            .ok();
        }));
    }

    fn theme(&self) -> Theme {
        if self.dark { DARK } else { LIGHT }
    }

    /// Saves the typed relay key; Forget Key takes focus once it shows.
    fn save_key(&mut self, cx: &mut Context<Self>) {
        if settings::save_key(&self.hub, &self.key_field, cx) {
            self.focus_forget = true;
        }
    }

    /// Opens a session's detail, or closes it with None.
    fn show_detail(&mut self, key: Option<Key>, cx: &mut Context<Self>) {
        if key != self.detail {
            cx.global::<Shared>()
                .details
                .send(Command::Detail(key.clone()))
                .ok();
            self.detail = key;
        }
        // Each page opens at its top.
        self.page_scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }
}

#[cfg(feature = "screenshot")]
async fn screenshot(
    this: &gpui::WeakEntity<AppView>,
    dir: &std::path::Path,
    cx: &mut gpui::AsyncWindowContext,
) -> anyhow::Result<()> {
    use std::time::Duration;
    std::fs::create_dir_all(dir)?;
    cx.background_executor().timer(Duration::from_secs(3)).await;
    cx.update(|window, cx| capture(window, cx, &dir.join("overview.png")))??;
    this.update(cx, |this, cx| {
        this.page_scroll.scroll_to_bottom();
        cx.notify();
    })?;
    cx.update(|window, cx| capture(window, cx, &dir.join("overview-end.png")))??;
    this.update(cx, |this, cx| {
        this.page_scroll.set_offset(point(px(0.), px(0.)));
        this.screen = Screen::Sessions;
        this.schedule_animation(cx);
        cx.notify();
    })?;
    cx.update(|window, cx| capture(window, cx, &dir.join("sessions.png")))??;
    this.update(cx, |this, cx| {
        this.screen = Screen::Usage;
        cx.notify();
    })?;
    cx.update(|window, cx| capture(window, cx, &dir.join("usage.png")))??;
    this.update(cx, |this, cx| {
        this.page_scroll.scroll_to_bottom();
        cx.notify();
    })?;
    cx.update(|window, cx| capture(window, cx, &dir.join("usage-end.png")))??;
    // The most expensive session listed, if any.
    let key = this.update(cx, |this, cx| {
        let key = this.hub.read(cx).snapshot.as_ref().and_then(|s| {
            s.sessions
                .iter()
                .max_by(|a, b| {
                    let usd = |x: &AgentSession| x.cost_usd.value().copied().unwrap_or(0.0);
                    usd(a).total_cmp(&usd(b))
                })
                .map(|x| (x.provider, x.session_id.clone()))
        });
        this.screen = Screen::Sessions;
        this.show_detail(key.clone(), cx);
        key
    })?;
    if key.is_some() {
        for _ in 0..50 {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            let ready = this.update(cx, |this, cx| {
                let detail = this
                    .hub
                    .read(cx)
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.detail.clone());
                detail.is_some_and(|d| Some(&d.key) == key.as_ref())
            })?;
            if ready {
                break;
            }
        }
        cx.update(|window, cx| capture(window, cx, &dir.join("session-detail.png")))??;
        this.update(cx, |this, cx| {
            this.page_scroll.scroll_to_bottom();
            cx.notify();
        })?;
        cx.update(|window, cx| capture(window, cx, &dir.join("session-detail-end.png")))??;
    }
    for (agent, file) in [
        (Provider::ClaudeCode, "cats.png"),
        (Provider::Codex, "cats-codex.png"),
        (Provider::Grok, "cats-grok.png"),
        (Provider::Qwen, "cats-qwen.png"),
        (Provider::Gemini, "cats-gemini.png"),
        (Provider::Copilot, "cats-copilot.png"),
        (Provider::Goose, "cats-goose.png"),
        (Provider::OpenCode, "cats-opencode.png"),
    ] {
        this.update(cx, |this, cx| {
            this.screen = Screen::Appearance;
            this.cats_agent = agent;
            this.schedule_animation(cx);
            cx.notify();
        })?;
        cx.update(|window, cx| capture(window, cx, &dir.join(file)))??;
    }
    this.update(cx, |this, cx| {
        this.screen = Screen::Settings;
        this.page_scroll.set_offset(point(px(0.), px(0.)));
        this.schedule_animation(cx);
        cx.notify();
    })?;
    cx.update(|window, cx| capture(window, cx, &dir.join("settings.png")))??;
    this.update(cx, |this, cx| {
        this.page_scroll.scroll_to_bottom();
        cx.notify();
    })?;
    cx.update(|window, cx| capture(window, cx, &dir.join("settings-end.png")))??;
    // The Phones screen from fixtures: no bridge, no network.
    for (file, fixture) in phone_fixtures(crate::hub::now_ms()) {
        this.update(cx, |this, cx| {
            this.hub.update(cx, |hub, cx| {
                hub.phone_fixture = Some(fixture);
                hub.phones_changed(cx);
            });
            this.screen = Screen::Phones;
            this.page_scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        })?;
        cx.update(|window, cx| capture(window, cx, &dir.join(file)))??;
    }
    this.update(cx, |this, cx| {
        this.screen = Screen::Cleanup;
        this.page_scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    })?;
    cx.update(|window, cx| capture(window, cx, &dir.join("cleanup.png")))??;
    // From a fixture, with the first row's End clicked once.
    this.update(cx, |this, cx| {
        let armed = this.hub.update(cx, |hub, _| {
            let s = hub.snapshot.as_mut()?;
            s.cleanup = cleanup::fixture(s.taken_at_ms);
            s.cleanup.items[0].process
        });
        this.armed = armed.map(|p| (p, Instant::now()));
        cx.notify();
    })?;
    cx.update(|window, cx| capture(window, cx, &dir.join("cleanup-fixture.png")))??;
    this.update(cx, |this, cx| {
        this.page_scroll.scroll_to_bottom();
        cx.notify();
    })?;
    cx.update(|window, cx| capture(window, cx, &dir.join("cleanup-fixture-end.png")))??;
    // The desktop strip in both heights, from fixture cats when no session is live.
    let hub = this.update(cx, |this, _| this.hub.clone())?;
    for (mode, file, popover) in [
        (
            crate::desktop_strip::StripMode::Slim,
            "strip-slim.png",
            "strip-slim-popover.png",
        ),
        (
            crate::desktop_strip::StripMode::Full,
            "strip-full.png",
            "strip-full-popover.png",
        ),
    ] {
        let strip = cx
            .update(|_, cx| crate::desktop_strip::open_for_screenshot(hub.clone(), mode, cx))?
            .context("cannot open the desktop strip")?;
        cx.background_executor()
            .timer(Duration::from_millis(500))
            .await;
        // Through the window, not the view: drawing renders the root view.
        cx.update(|_, cx| {
            cx.update_window(strip.into(), |_, window, cx| {
                capture(window, cx, &dir.join(file))
            })
        })???;
        // Then with the first cat's popover pinned open.
        strip.update(cx, |v, _, cx| v.pin_first(cx))?;
        cx.update(|_, cx| {
            cx.update_window(strip.into(), |_, window, cx| {
                let saved = capture(window, cx, &dir.join(popover));
                window.remove_window();
                saved
            })
        })???;
    }
    tracing::info!(dir = %dir.display(), "saved screenshots");
    Ok(())
}

/// The Phones screen's states for screenshots, each with its `phones` settings.
#[cfg(feature = "screenshot")]
fn phone_fixtures(now: i64) -> [(&'static str, (crate::phones::View, crate::settings::Phones)); 5] {
    use crate::phones::{Phone, Qr, Started, State, View};
    use crate::settings::Phones;
    // Any 25×25 pattern does for layout: three finder squares and a scatter.
    let dark = (0..25 * 25usize)
        .map(|i| {
            let (x, y) = (i % 25, i / 25);
            let ring = |cx: usize, cy: usize| {
                let d = x.abs_diff(cx).max(y.abs_diff(cy));
                d <= 3 && d != 2
            };
            if !(8..17).contains(&x) && y < 8 || x < 8 && y >= 17 {
                ring(3, 3) || ring(21, 3) || ring(3, 21)
            } else {
                (x * 7 + y * 13 + x * y) % 3 == 0
            }
        })
        .collect();
    let relay = Phones {
        relay: Some("https://relay.example.com".into()),
        direct: true,
    };
    let phone = |id: &str, name: Option<&str>, state, code: Option<&str>, seen, direct| Phone {
        id: id.into(),
        name: name.map(str::to_owned),
        state,
        code: code.map(str::to_owned),
        last_seen_ms: seen,
        direct,
    };
    let view = View {
        available: true,
        ..View::default()
    };
    let paired = View {
        phones: vec![
            phone(
                "a",
                Some("Work iPhone"),
                State::Paired,
                None,
                Some(now - 6 * 60_000),
                true,
            ),
            phone(
                "b",
                None,
                State::Gone,
                None,
                Some(now - 3 * 86_400_000),
                false,
            ),
        ],
        relay_key: Some(true),
        ..view.clone()
    };
    let error = crate::phones::View {
        error: Some(
            rust_i18n::t!(
                "phones.reach_error",
                error = rust_i18n::t!("common.network_timeout")
            )
            .to_string(),
        ),
        ..paired.clone()
    };
    [
        ("phones-empty.png", (view.clone(), Phones::default())),
        (
            "phones-qr.png",
            (
                View {
                    pending: Some(Started {
                        id: "fixture".into(),
                        link: String::new(),
                        expires_at_ms: now + 9 * 60_000 + 41_000,
                        qr: Qr { size: 25, dark },
                    }),
                    relay_key: Some(true),
                    ..view.clone()
                },
                relay.clone(),
            ),
        ),
        (
            "phones-confirm.png",
            (
                View {
                    // The second one's code is still being worked out.
                    phones: vec![
                        phone(
                            "a",
                            Some("Work iPhone"),
                            State::Confirming,
                            Some("123456"),
                            None,
                            false,
                        ),
                        phone("b", None, State::Confirming, None, None, false),
                    ],
                    ..view.clone()
                },
                relay.clone(),
            ),
        ),
        ("phones-paired.png", (paired, relay.clone())),
        ("phones-error.png", (error, relay)),
    ]
}

/// Draws a fresh frame and reads it back. Drawing here rather than waiting
/// for the display link also works while the window is not on screen.
#[cfg(feature = "screenshot")]
fn capture(window: &mut Window, cx: &mut App, path: &std::path::Path) -> anyhow::Result<()> {
    window.draw(cx).clear(cx);
    window.render_to_image()?.save(path)?;
    Ok(())
}

// ------------------------------------------------------------------ layout

/// 4-based spacing scale. Major groups are `GROUP` apart, items in a group `S`..`M`.
mod sp {
    pub const XS: f32 = 4.;
    pub const S: f32 = 8.;
    pub const M: f32 = 12.;
    pub const L: f32 = 16.;
    pub const XL: f32 = 24.;
    pub const GROUP: f32 = 32.;
}

/// Type scale in px. Nothing is larger than the screen title.
mod ty {
    pub const LABEL: f32 = 12.;
    pub const BODY: f32 = 13.;
    pub const RIBBON: f32 = 12.;
    pub const ROW_TITLE: f32 = 15.;
    pub const PLATE: f32 = 17.;
    pub const FIGURE: f32 = 25.;
    pub const TITLE: f32 = 28.;
}

const TITLEBAR_H: f32 = 38.;
const SIDEBAR_W: f32 = 176.;
/// Horizontal padding of a screen's content.
const CONTENT_PAD: f32 = sp::XL;
const CHART_H: f32 = 96.;

/// Roster cells: never narrower than this, `CELL_GAP` apart, at most three across.
const CELL_MIN: f32 = 368.;
const CELL_GAP: f32 = sp::L;
const MAX_COLUMNS: usize = 3;
/// Roster stage size and sprite scale.
const STAGE: f32 = 76.;
const STAGE_SCALE: f32 = 2.5;
const CELL_RADIUS: f32 = 22.;
/// The pale ring around the cell that needs you.
const RING: f32 = 3.;
/// Ended sessions shown after the live ones, newest first.
const RECENT_ENDED: usize = 3;
/// The cat's hop when its cell changes rank.
const BOUNCE: Duration = Duration::from_millis(250);
const BOUNCE_PX: f32 = 6.;

/// How many whole cells fit across a window this wide.
fn roster_columns(window_width: f32) -> usize {
    let available = window_width - SIDEBAR_W - 2. * CONTENT_PAD;
    (((available + CELL_GAP) / (CELL_MIN + CELL_GAP)).floor() as usize).clamp(1, MAX_COLUMNS)
}

/// Column title, width (0 takes the remaining space) and right alignment.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Column {
    title: &'static str,
    width: f32,
    numeric: bool,
}

const fn col(title: &'static str, width: f32, numeric: bool) -> Column {
    Column {
        title,
        width,
        numeric,
    }
}

/// Empty sprite columns left of the cat in every stationary frame, read from
/// the sprite data: room the sprint's speed lines and dust use.
static CAT_LEFT_PAD: LazyLock<usize> = LazyLock::new(|| {
    [
        CatState::Sleeping,
        CatState::Sitting,
        CatState::LookingAround,
        CatState::Running,
    ]
    .into_iter()
    .flat_map(frames)
    .map(|f| {
        (0..f.width())
            .find(|&x| (0..f.height()).any(|y| f.ink(x, y) != Ink::Clear))
            .unwrap_or(f.width())
    })
    .min()
    .unwrap_or(0)
});

/// How far a cat drawn at `scale` is shifted left so a stationary cat starts at its box's edge.
fn cat_overhang(scale: f32) -> f32 {
    *CAT_LEFT_PAD as f32 * scale
}

/// The Sessions table's cats.
const TABLE_CAT_SCALE: f32 = 2.;
const TABLE_GAP: f32 = 8.;
/// A stationary table cat's width, and the ribbon beside it.
fn table_cat_w() -> f32 {
    32. * TABLE_CAT_SCALE - cat_overhang(TABLE_CAT_SCALE)
}

const SESSION_COLUMNS: [Column; 9] = [
    col("common.status", 152., false),
    col("common.project", 0., false),
    col("common.model", 86., false),
    col("common.started", 66., true),
    col("common.duration", 74., true),
    col("common.active_est", 76., true),
    col("common.tokens", 58., true),
    col("common.est_cost", 106., true),
    col("common.claude_code", 110., true),
];
/// The narrowest the project column gets before the table scrolls sideways.
const PROJECT_MIN: f32 = 104.;
/// Left out where the whole table does not fit: Model, Started and Claude
/// Code's own cost record, so the columns shown end on a whole column.
const NARROW_HIDDEN: [usize; 3] = [2, 3, 8];

/// The Sessions columns shown in a window this wide.
fn session_columns(window_width: f32) -> Vec<usize> {
    let all: Vec<usize> = (0..SESSION_COLUMNS.len()).collect();
    if table_width(&all) <= window_width - SIDEBAR_W - 2. * CONTENT_PAD {
        all
    } else {
        all.into_iter()
            .filter(|i| !NARROW_HIDDEN.contains(i))
            .collect()
    }
}

/// The least width that shows these columns whole.
fn table_width(columns: &[usize]) -> f32 {
    columns
        .iter()
        .map(|&i| SESSION_COLUMNS[i].width)
        .sum::<f32>()
        + (columns.len() - 1) as f32 * TABLE_GAP
        + PROJECT_MIN
}
/// Peak of the chart's y axis: the smallest 1, 2, 3, 4, 5, 6 or 8 times a power of ten
/// at or above the history's peak. None when there is nothing to scale.
fn axis_max(history: &[f32]) -> Option<f32> {
    // Any non-finite sample leaves a flat baseline with no peak label.
    if history.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let peak = history.iter().copied().fold(0., f32::max);
    if peak <= 0. {
        return None;
    }
    let base = 10f32.powf(peak.log10().floor());
    [1., 2., 3., 4., 5., 6., 8., 10.]
        .into_iter()
        .map(|m| m * base)
        // Relative tolerance: log10 and powf are not exact.
        .find(|&v| v >= peak * (1. - 1e-6))
}

/// As many decimals as the tidy maximum needs: 0.05, 0.2, 5, 100.
fn axis_label(v: f32) -> String {
    // The small offset absorbs log10's error at exact powers of ten.
    let decimals = (-(v.log10() + 1e-4).floor()).max(0.) as usize;
    format::decimal(f64::from(v), decimals, decimals)
}

// ------------------------------------------------------------------ render

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme();
        let nav = [
            self.nav(
                rust_i18n::t!("overview.title").to_string(),
                Screen::Overview,
                t,
                cx,
            ),
            self.nav(
                rust_i18n::t!("sessions.title").to_string(),
                Screen::Sessions,
                t,
                cx,
            ),
            self.nav(
                rust_i18n::t!("usage.title").to_string(),
                Screen::Usage,
                t,
                cx,
            ),
            self.nav(
                rust_i18n::t!("cleanup.title").to_string(),
                Screen::Cleanup,
                t,
                cx,
            ),
            self.nav(
                rust_i18n::t!("appearance.title").to_string(),
                Screen::Appearance,
                t,
                cx,
            ),
            self.nav(
                rust_i18n::t!("phones.title").to_string(),
                Screen::Phones,
                t,
                cx,
            ),
            self.nav(
                rust_i18n::t!("settings.title").to_string(),
                Screen::Settings,
                t,
                cx,
            ),
        ];
        let width = f32::from(window.viewport_size().width);
        let view = cx.weak_entity();
        let hub = self.hub.read(cx);
        let order = hub
            .snapshot
            .as_ref()
            .map(|s| roster(&s.sessions, |x| self.sprinting(x)))
            .unwrap_or_default();
        if let Some(s) = &hub.snapshot {
            self.track_ranks(s, &order, hub.motion.enabled);
        }
        let banner = (self.screen != Screen::Settings)
            .then(|| settings::banner(hub, &self.hub, t, view.clone()))
            .flatten();
        let content = match (self.screen, &hub.snapshot) {
            // Needs no agent data.
            (Screen::Appearance, _) => self.appearance_screen(t, view.clone()).into_any_element(),
            (Screen::Phones, _) => {
                let phone = settings::PhoneControls {
                    relay: &self.relay_field,
                    key: &self.key_field,
                    forget: &self.forget_focus,
                    view: view.clone(),
                };
                settings::phones_screen(hub, &self.hub, phone, t, &self.page_scroll)
                    .into_any_element()
            }
            (Screen::Settings, _) => {
                settings::screen(hub, &self.hub, t, &self.page_scroll).into_any_element()
            }
            (_, None) => div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .text_color(rgb(t.muted))
                .child(if hub.stopped {
                    rust_i18n::t!("common.stopped").to_string()
                } else {
                    rust_i18n::t!("common.reading").to_string()
                })
                .children(
                    cx.global::<Shared>()
                        .backup
                        .iter()
                        .map(|saved| backup_note(saved, t)),
                )
                .into_any_element(),
            (Screen::Overview, Some(s)) => {
                let mut messages = notes(s, hub.stopped, t);
                if let Some(saved) = &cx.global::<Shared>().backup {
                    messages.push(backup_note(saved, t));
                }
                self.overview(s, &order, messages, width, t, view)
                    .into_any_element()
            }
            (Screen::Sessions, Some(s)) => match &self.detail {
                Some(key) => charts::session_detail(
                    s,
                    key,
                    self.profile(s, key, t),
                    notes(s, hub.stopped, t),
                    t,
                    view,
                    &self.page_scroll,
                )
                .into_any_element(),
                None => self
                    .sessions(s, notes(s, hub.stopped, t), width, t, view)
                    .into_any_element(),
            },
            (Screen::Usage, Some(s)) => {
                let hidden = hub.settings.agents().hidden();
                charts::usage(
                    s,
                    &hidden,
                    notes(s, hub.stopped, t),
                    t,
                    &self.page_scroll,
                    hub,
                    &self.hub,
                )
                .into_any_element()
            }
            (Screen::Cleanup, Some(s)) => self
                .cleanup_screen(s, notes(s, hub.stopped, t), t, view)
                .into_any_element(),
        };
        div()
            .size_full()
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .track_focus(&self.focus)
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
            .flex()
            .bg(rgb(t.window))
            .font_family(FONT_FAMILY)
            .font_features(tabular())
            .text_color(rgb(t.text))
            .text_size(px(ty::BODY))
            .child(
                // Full height under the traffic lights, as in a native sidebar.
                div()
                    .w(px(SIDEBAR_W))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .bg(rgb(t.chrome))
                    .border_r_1()
                    .border_color(rgb(t.border))
                    .child(div().h(px(TITLEBAR_H)).flex_none())
                    .child(
                        div()
                            .flex_1()
                            .px(px(sp::S))
                            .pt(px(sp::S))
                            .flex()
                            .flex_col()
                            .gap(px(sp::XS))
                            .children(nav),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    // Clear of the title bar, where the window is dragged.
                    .child(div().h(px(TITLEBAR_H - sp::M)).flex_none())
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .children(banner)
                            .child(content),
                    ),
            )
    }
}

/// The roster's order: live sessions ranked needs-you, sprinting, working,
/// idle, then the newest few ended ones. Within a rank, the snapshot's order
/// (newest activity first). Indexes into the snapshot's sessions.
fn roster(
    sessions: &[AgentSession],
    sprinting: impl Fn(&AgentSession) -> bool,
) -> Vec<(usize, Ribbon)> {
    let live = sessions
        .iter()
        .enumerate()
        .filter(|(_, x)| x.status.is_live());
    let ended = sessions
        .iter()
        .enumerate()
        .filter(|(_, x)| !x.status.is_live())
        .take(RECENT_ENDED);
    let mut order: Vec<(usize, Ribbon)> = live
        .chain(ended)
        .map(|(i, x)| (i, Ribbon::of(x.status, sprinting(x))))
        .collect();
    // Stable: equal ranks keep the snapshot's order.
    order.sort_by_key(|&(_, r)| r);
    order
}

/// "6 min", "2 h 05 min", "3 d 4 h": a span at a glance.
fn ago(ms: i64) -> String {
    let m = ms.max(0) / 60_000;
    match m {
        0 => rust_i18n::t!("format.under_minute").to_string(),
        1..60 => rust_i18n::t!("format.minutes", minutes = m).to_string(),
        60..1_440 => rust_i18n::t!(
            "format.span_hours",
            hours = m / 60,
            minutes = format!("{:02}", m % 60)
        )
        .to_string(),
        _ => {
            rust_i18n::t!("format.span_days", days = m / 1_440, hours = m % 1_440 / 60).to_string()
        }
    }
}

/// "118 tok/s", "4.2 tok/s".
fn rate_text(r: f32) -> String {
    if r >= 9.95 {
        rust_i18n::t!("overview.rate", rate = format::decimal(f64::from(r), 0, 0)).to_string()
    } else {
        rust_i18n::t!("overview.rate", rate = format::decimal(f64::from(r), 1, 1)).to_string()
    }
}

/// The roster's first live project leads the bubble when an agent needs you.
fn overview_bubble(path: Option<&str>, need: usize, working: usize, idle: usize) -> String {
    if need > 0 {
        let project = format::project_name(path);
        return match (project, need) {
            (DASH, 1) => rust_i18n::t!("overview.one_need"),
            (DASH, _) => rust_i18n::t!("overview.many_need", count = format::integer(need as u64)),
            (_, 1) => rust_i18n::t!("overview.waiting_one", project = project),
            _ => rust_i18n::t!(
                "overview.waiting_more",
                project = project,
                more = format::integer((need - 1) as u64)
            ),
        }
        .to_string();
    }
    match working {
        0 if idle > 0 => rust_i18n::t!("overview.quiet"),
        0 => rust_i18n::t!("overview.no_live"),
        1 => rust_i18n::t!(
            "overview.working_one",
            count = format::integer(working as u64)
        ),
        _ => rust_i18n::t!(
            "overview.working_other",
            count = format::integer(working as u64)
        ),
    }
    .to_string()
}

/// An idle session's cat falls asleep after this long without activity.
const DOZE_AFTER_MS: i64 = 10 * 60_000;

/// Idle for at least [`DOZE_AFTER_MS`], timed like the card's "Idle …" note.
/// Unknown activity time never dozes.
fn dozes(x: &AgentSession, now_ms: i64) -> bool {
    x.status == SessionStatus::Idle
        && x.last_activity_at_ms
            .is_some_and(|t| now_ms - t >= DOZE_AFTER_MS)
}

/// One honest line about what the session is doing, from measured fields only.
fn note(x: &AgentSession, r: Ribbon, now_ms: i64) -> String {
    let since = x.last_activity_at_ms.map(|at| ago(now_ms - at));
    let ended_at = x
        .ended_at_ms
        .or(x.last_activity_at_ms)
        .map(|ms| format::start_time(ms, now_ms));
    match r {
        Ribbon::NeedsYou => match since {
            Some(s) => rust_i18n::t!("overview.need_since", time = s).to_string(),
            None => rust_i18n::t!("overview.need").to_string(),
        },
        Ribbon::Sprinting | Ribbon::Working => {
            let mut line = rate_text(x.output_rate);
            if let Some(c) = x.resources.value().and_then(|r| r.cpu_percent) {
                line += &rust_i18n::t!(
                    "overview.cpu",
                    percent = format::decimal(f64::from(c), 0, 0)
                );
            }
            line
        }
        Ribbon::Idle => match since {
            Some(s) => rust_i18n::t!("overview.idle_since", time = s).to_string(),
            None => rust_i18n::t!("overview.idle_title").to_string(),
        },
        Ribbon::Failed => match ended_at {
            Some(at) => rust_i18n::t!("overview.failed_at", time = at).to_string(),
            None => rust_i18n::t!("overview.failed_api").to_string(),
        },
        Ribbon::History => ended_at.unwrap_or_else(|| DASH.to_string()),
        Ribbon::Ended => match ended_at {
            Some(at) => rust_i18n::t!("overview.ended_at", time = at).to_string(),
            None => rust_i18n::t!("overview.ended_title").to_string(),
        },
    }
}

impl AppView {
    fn sprinting(&self, x: &AgentSession) -> bool {
        self.cats
            .get(&(x.provider, x.session_id.clone()))
            .is_some_and(|c| c.state() == CatState::Sprinting)
    }

    /// Notes each cell's ribbon; a cell whose ribbon changed bounces its cat once.
    fn track_ranks(&mut self, s: &Snapshot, order: &[(usize, Ribbon)], motion: bool) {
        let mut ranks = HashMap::with_capacity(order.len());
        for &(i, r) in order {
            let key = (s.sessions[i].provider, s.sessions[i].session_id.clone());
            if motion && self.ranks.get(&key).is_some_and(|old| *old != r) {
                self.bounce_seq += 1;
                self.bounced
                    .insert(key.clone(), (Instant::now(), self.bounce_seq));
            }
            ranks.insert(key, r);
        }
        self.ranks = ranks;
        self.bounced.retain(|_, (at, _)| at.elapsed() < BOUNCE);
    }

    fn nav(
        &self,
        label: String,
        screen: Screen,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let on = self.screen == screen;
        div()
            .id(SharedString::from(label.clone()))
            .role(Role::Tab)
            .aria_label(label.clone())
            .aria_selected(on)
            // One point less padding makes room for the focus ring's border,
            // so the sidebar lays out exactly as it did without one.
            .px(px(sp::M - 1.))
            .py(px(6. - 1.))
            .rounded(px(12.))
            .with_focus_ring(t)
            .map(|d| {
                if on {
                    d.bg(rgb(t.selected))
                        .border_color(rgb(t.border))
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    d.text_color(rgb(t.muted)).hover(|s| s.bg(rgb(t.surface)))
                }
            })
            .truncate()
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.screen = screen;
                this.show_detail(None, cx);
                this.schedule_animation(cx);
            }))
    }

    fn overview(
        &self,
        s: &Snapshot,
        order: &[(usize, Ribbon)],
        notes: Vec<Div>,
        width: f32,
        t: Theme,
        view: WeakEntity<Self>,
    ) -> impl IntoElement {
        let live = order
            .iter()
            .filter(|(i, _)| s.sessions[*i].status.is_live());
        let count = |r: &[Ribbon]| live.clone().filter(|(_, x)| r.contains(x)).count();
        let (need, working, resting) = (
            count(&[Ribbon::NeedsYou]),
            count(&[Ribbon::Sprinting, Ribbon::Working]),
            count(&[Ribbon::Idle]),
        );
        let live_total = need + working + resting;
        let active_total = need + working;
        let lead = live.map(|&(i, _)| &s.sessions[i]).next();
        let bubble_text = overview_bubble(
            lead.and_then(|x| x.project_path.as_deref()),
            need,
            working,
            resting,
        );
        let (hero_sprite, hero_look) = match lead {
            Some(x) => {
                let key = (x.provider, x.session_id.clone());
                self.session_sprite(x, &key)
            }
            None => (
                self.empty_cat.sprite(),
                self.settings.looks().get(Provider::ClaudeCode),
            ),
        };
        let mut cells: Vec<gpui::AnyElement> = Vec::new();
        if lead.is_none() {
            cells.push(self.empty_cell(t).into_any_element());
        }
        cells.extend(order.iter().map(|&(i, r)| {
            self.cell(i, &s.sessions[i], r, s.taken_at_ms, t, &view)
                .into_any_element()
        }));
        let subtitle = rust_i18n::t!(
            if live_total == 1 {
                "overview.live_one"
            } else {
                "overview.live_other"
            },
            count = format::integer(live_total as u64)
        );
        div()
            .id("overview")
            .track_scroll(&self.page_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(CONTENT_PAD))
            .pt(px(sp::M))
            .pb(px(sp::XL))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap(px(sp::M))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(heading(rust_i18n::t!("overview.roster").to_string()))
                            .child(secondary(&subtitle, t)),
                    )
                    .child(today_figure(s, t).ml_auto()),
            )
            .children(notes.into_iter().map(|n| n.mt(px(sp::M))))
            .child(
                div()
                    .mt(px(sp::L))
                    .p(px(10.))
                    .rounded(px(34.))
                    .bg(rgb(t.sky_border))
                    .border_1()
                    .border_color(rgb(t.border))
                    .child(
                        div().relative().child(sky_backdrop(t, 26.)).child(
                            div()
                                .relative()
                                .px(px(sp::XL))
                                .py(px(sp::XL))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(sp::L))
                                .child(
                                    div()
                                        .pt(px(sp::S))
                                        .pb(px(sp::XS))
                                        .ml(px(-cat_overhang(4.5)))
                                        .child(cat(hero_sprite, hero_look, 4.5)),
                                )
                                .child(speech_bubble(bubble_text, t))
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .justify_center()
                                        .gap(px(10.))
                                        .child(status_count_pill(Ribbon::NeedsYou, need, t))
                                        .child(status_count_pill(Ribbon::Working, working, t))
                                        .child(status_count_pill(Ribbon::Idle, resting, t)),
                                ),
                        ),
                    ),
            )
            .child(today_summary_card(s, t).mt(px(sp::L)))
            .child(
                div()
                    .mt(px(sp::XL))
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(ty::PLATE))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(t.text))
                            .child(rust_i18n::t!("sessions.title").to_string()),
                    )
                    .child(secondary(
                        &rust_i18n::t!(
                            "overview.active_count",
                            active = format::integer(active_total as u64),
                            total = format::integer(live_total as u64)
                        ),
                        t,
                    )),
            )
            .child(
                div()
                    .mt(px(sp::M))
                    .grid()
                    .grid_cols(roster_columns(width) as u16)
                    .gap(px(CELL_GAP))
                    .children(cells),
            )
            .child(legend(t).mt(px(sp::XL)))
            .child(
                card(t)
                    .mt(px(sp::L))
                    .child(rate(s, t, self.rate_hover, view.clone()))
                    .child(machine_line(s, t).mt(px(sp::L))),
            )
    }

    /// A roster cell: the cat on its agent's stage, name plate and ribbon, one
    /// line about what it is doing, and its figures. A click opens its profile.
    fn cell(
        &self,
        i: usize,
        x: &AgentSession,
        r: Ribbon,
        now_ms: i64,
        t: Theme,
        view: &WeakEntity<Self>,
    ) -> Stateful<Div> {
        let key = (x.provider, x.session_id.clone());
        let ended = !x.status.is_live();
        let need = r == Ribbon::NeedsYou;
        let name = format::project_name(x.project_path.as_deref()).to_string();
        let line = note(x, r, now_ms);
        let sep = rust_i18n::t!("common.list_separator");
        let label = format!(
            "{name}{sep}{}{sep}{}{sep}{line}",
            x.provider.label(),
            r.label()
        );
        let view = view.clone();
        let open = key.clone();
        div()
            .id(("cell", i))
            .role(Role::Button)
            .aria_label(format::cost_label(label, x.cost_usd, x.unpriced_events))
            .tab_index(0)
            .cursor_pointer()
            .p(px(RING))
            .rounded(px(CELL_RADIUS + RING))
            .when(need, |d| d.bg(rgb(t.ring)))
            .focus_visible(|s| s.bg(rgb(t.text)))
            .on_click(move |_, _, cx| {
                view.update(cx, |v, cx| {
                    v.screen = Screen::Sessions;
                    v.show_detail(Some(open.clone()), cx);
                    v.schedule_animation(cx);
                })
                .ok();
            })
            .child(
                div()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(sp::L - 2.))
                    .px(px(sp::L + 2.))
                    .py(px(sp::L))
                    .rounded(px(CELL_RADIUS))
                    .bg(rgb(t.card))
                    .border_1()
                    .border_color(rgb(if need { t.need } else { t.keyline }))
                    .child(self.stage(x, &key, STAGE, STAGE, STAGE_SCALE, t))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(sp::S))
                            .child(plate(&name, x.model.as_deref(), r, ty::PLATE, ended, t))
                            .child(div().truncate().text_color(rgb(t.muted)).child(line))
                            .child(facts(x, t)),
                    ),
            )
    }

    fn session_sprite(&self, x: &AgentSession, key: &CatKey) -> (&'static Sprite, Look) {
        let look = self.settings.looks().get(x.provider);
        if !x.status.is_live() {
            return (&frames(CatState::Sleeping)[0], look);
        }
        let animator = self.cats.get(key).unwrap_or(&self.empty_cat);
        let animation = self.settings.animation();
        let (sprite, runner) = animator.sprite_with_runner(animation.sprint_runner);
        (sprite, animation.look_for(runner, look))
    }

    /// The cat on its stage: the live animation, or asleep and faded once the
    /// session has ended. It hops once when its cell has just changed rank.
    fn stage(&self, x: &AgentSession, key: &CatKey, w: f32, h: f32, scale: f32, t: Theme) -> Div {
        let ended = !x.status.is_live();
        let (sprite, look) = self.session_sprite(x, key);
        // Centre the stationary cat; a sprint's speed lines run off the left.
        let cat = div()
            .relative()
            .ml(px(-cat_overhang(scale)))
            .child(cat_with(sprite, look, scale, ended));
        let cat = match self.bounced.get(key) {
            Some(&(_, n)) => cat
                .with_animation(
                    ElementId::NamedInteger("bounce".into(), n),
                    Animation::new(BOUNCE).with_easing(|v: f32| 1. - (1. - v).powi(3)),
                    |d, v| d.top(px(-BOUNCE_PX * (std::f32::consts::PI * v).sin())),
                )
                .into_any_element(),
            None => cat.into_any_element(),
        };
        div()
            .relative()
            .w(px(w))
            .h(px(h))
            .flex_none()
            .rounded(px(16.))
            .when(ended, |d| d.bg(rgb(t.stage_ended)))
            .overflow_hidden()
            .flex()
            .items_end()
            .justify_center()
            .pb(px(h * 0.1))
            .when(!ended, |d| d.child(sky_backdrop(t, 16.)))
            .child(div().relative().child(cat))
    }

    /// Stands first in the roster while no agent is live.
    fn empty_cell(&self, t: Theme) -> Div {
        div().p(px(RING)).child(
            div()
                .flex()
                .items_center()
                .gap(px(sp::L - 2.))
                .px(px(sp::L))
                .py(px(sp::M + 2.))
                .rounded(px(CELL_RADIUS))
                .bg(rgb(t.card))
                .border_1()
                .border_color(rgb(t.keyline))
                .child(
                    div()
                        .size(px(STAGE))
                        .flex_none()
                        .rounded(px(16.))
                        .bg(rgb(t.stage_ended))
                        .overflow_hidden()
                        .flex()
                        .items_end()
                        .justify_center()
                        .pb(px(STAGE * 0.1))
                        .child(div().ml(px(-cat_overhang(STAGE_SCALE))).child(cat(
                            self.empty_cat.sprite(),
                            self.settings.looks().get(Provider::ClaudeCode),
                            STAGE_SCALE,
                        ))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(sp::XS + 2.))
                        .child(
                            div()
                                .text_size(px(ty::PLATE))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(rust_i18n::t!("overview.no_agents").to_string()),
                        )
                        .child(
                            div()
                                .text_color(rgb(t.muted))
                                .child(rust_i18n::t!("overview.start_agent").to_string()),
                        ),
                ),
        )
    }

    /// A session's profile above its charts: a large stage, plate, ribbon and figures.
    fn profile(&self, s: &Snapshot, key: &Key, t: Theme) -> Div {
        let Some(x) = s
            .sessions
            .iter()
            .find(|x| x.provider == key.0 && x.session_id == key.1)
        else {
            return div()
                .child(heading(key.0.label()))
                .child(secondary(rust_i18n::t!("sessions.missing").as_ref(), t));
        };
        let r = Ribbon::of(x.status, self.sprinting(x));
        let path = x.project_path.as_deref();
        let mut sub = vec![path.map_or(
            rust_i18n::t!("common.unknown_path").to_string(),
            format::display_path,
        )];
        if let Some(m) = &x.model {
            sub.push(m.clone());
        }
        let mut when = vec![];
        if let Some(ms) = x.started_at_ms {
            when.push(
                rust_i18n::t!(
                    "sessions.started",
                    time = format::start_time(ms, s.taken_at_ms)
                )
                .to_string(),
            );
        }
        if let Some(ms) = x.wall_ms(s.taken_at_ms) {
            when.push(format::duration(ms));
        }
        if !x.provider.history_only() {
            when.push(
                rust_i18n::t!("sessions.active", time = format::duration(x.active_ms)).to_string(),
            );
        }
        div()
            .flex()
            .items_center()
            .gap(px(sp::XL))
            .child(
                self.stage(x, key, 168., 120., 4., t)
                    .rounded(px(CELL_RADIUS)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(sp::XS + 2.))
                    .child(plate(
                        format::project_name(path),
                        x.model.as_deref(),
                        r,
                        ty::TITLE,
                        !x.status.is_live(),
                        t,
                    ))
                    .child(div().truncate().child(note(x, r, s.taken_at_ms)))
                    .child(facts(x, t).id("profile-cost").when(
                        x.unpriced_events > 0 && x.cost_usd.value().is_some(),
                        |d| {
                            d.role(Role::Group).aria_label(format::cost_label(
                                x.provider.label().to_string(),
                                x.cost_usd,
                                x.unpriced_events,
                            ))
                        },
                    ))
                    .child(secondary(&sub.join(" · "), t).truncate())
                    .child(secondary(&when.join(" · "), t))
                    .children((x.provider == Provider::ClaudeCode).then(|| {
                        secondary(
                            &rust_i18n::t!(
                                "sessions.recorded_cost",
                                cost =
                                    format::recorded_cost(x.recorded_cost).unwrap_or(DASH.into())
                            ),
                            t,
                        )
                    })),
            )
    }
}

/// 3-stop sky gradient backdrop matching `design/phone/SPEC.md` (0% -> 52% -> 100%).
fn sky_backdrop(t: Theme, radius: f32) -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .child(
            div()
                .w_full()
                .h(relative(0.52))
                .flex_none()
                .rounded_t(px(radius))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(rgb(t.sky_top), 0.),
                    linear_color_stop(rgb(t.sky_mid), 1.),
                )),
        )
        .child(
            div()
                .w_full()
                .flex_1()
                .rounded_b(px(radius))
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(rgb(t.sky_mid), 0.),
                    linear_color_stop(rgb(t.sky_bot), 1.),
                )),
        )
}

/// 18px rounded square letter badge tinted by model (`design/phone/SPEC.md`).
fn model_badge(name: &str, model: Option<&str>) -> Div {
    let letter = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| DASH.to_string());
    div()
        .size(px(18.))
        .flex_none()
        .rounded(px(5.))
        .bg(rgb(Theme::model_badge(model)))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(BADGE_INK))
        .child(letter)
}

/// Phone-aligned name plate: status dot pill, model letter badge, and project name.
fn plate(name: &str, model: Option<&str>, r: Ribbon, size: f32, ended: bool, t: Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(sp::S))
        .min_w_0()
        .child(ribbon(r, t))
        .child(model_badge(name, model))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(size))
                .font_weight(FontWeight::MEDIUM)
                .when(ended, |d| d.text_color(rgb(t.muted)))
                .child(name.to_string()),
        )
}

/// Phone-aligned status pill: `#F0F0E7`/`#26242B` capsule, 1px border, 8px status dot, ink label.
fn ribbon(r: Ribbon, t: Theme) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .px(px(10.))
        .py(px(4.))
        .rounded_full()
        .bg(rgb(t.pill))
        .border_1()
        .border_color(rgb(t.border))
        .text_color(rgb(t.text))
        .text_size(px(ty::RIBBON))
        .line_height(px(16.))
        .font_weight(FontWeight::MEDIUM)
        .child(div().size(px(8.)).rounded_full().bg(rgb(t.dot(r))))
        .child(r.label())
}

/// ≈ cost, tokens and the agent, the figures emphasised.
fn facts(x: &AgentSession, t: Theme) -> Div {
    let figure = |v: String| div().font_weight(FontWeight::BOLD).child(v);
    div()
        .flex()
        .flex_wrap()
        .gap_x(px(sp::M + 2.))
        .gap_y(px(2.))
        .text_size(px(ty::LABEL))
        .text_color(rgb(t.muted))
        .child(div().text_color(rgb(t.text)).child(figure(
            format::approx_cost(x.cost_usd).unwrap_or(DASH.into()),
        )))
        .child(
            div()
                .flex()
                .gap(px(3.))
                .child(figure(format::tokens(x.tokens.total())).text_color(rgb(t.text)))
                .child(rust_i18n::t!("overview.tok").to_string()),
        )
        .child(x.provider.label())
        .children(format::partial_note(x.cost_usd, x.unpriced_events))
}

fn speech_bubble(text: String, t: Theme) -> Div {
    // A triangle up to the cat. It is the bubble's sibling, not its child, because GPUI
    // paints a div's border over its children and the tail must cover the top one.
    let tail = canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            for (inset, color) in [(0., t.border), (1.4, t.bubble)] {
                let mut path = gpui::PathBuilder::fill();
                let half = px(10. - inset);
                path.move_to(point(b.center().x - half, b.bottom()));
                path.line_to(point(b.center().x, b.top() + px(inset)));
                path.line_to(point(b.center().x + half, b.bottom()));
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, rgb(color));
                }
            }
        },
    )
    .absolute()
    .left_0()
    .right_0()
    .top(px(-9.))
    .h(px(10.));
    let bubble = div()
        .px(px(22.))
        .py(px(14.))
        .rounded(px(22.))
        .bg(rgb(t.bubble))
        .border_1()
        .border_color(rgb(t.border))
        .text_size(px(16.))
        .line_height(px(23.))
        .font_weight(FontWeight::MEDIUM)
        .child(text);
    div().relative().max_w(px(520.)).child(bubble).child(tail)
}

fn status_count_pill(r: Ribbon, count: usize, t: Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .pl(px(12.))
        .pr(px(8.))
        .py(px(6.))
        .rounded_full()
        .bg(rgb(t.pill))
        .border_1()
        .border_color(rgb(t.border))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(t.text))
        .child(div().size(px(10.)).rounded_full().bg(rgb(t.dot(r))))
        .child(r.label())
        .child(
            div()
                .px(px(8.))
                .py(px(2.))
                .rounded(px(10.))
                .bg(rgb(t.chip))
                .border_1()
                .border_color(rgb(t.border))
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(t.text))
                .child(format::integer(count as u64)),
        )
}

/// Phone-aligned 3-column Today metrics card (Tokens / Est. cost / Output).
fn today_summary_card(s: &Snapshot, t: Theme) -> Div {
    let tokens = format::tokens(s.today_tokens.total());
    let cost = format::approx_cost(s.today_cost_usd).unwrap_or_else(|| DASH.into());
    let output = rate_text(s.output_rate);
    let metric = |label: &str, value: String| {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(secondary(label, t))
            .child(
                div()
                    .text_size(px(ty::FIGURE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.text))
                    .child(value),
            )
    };
    div()
        .px(px(22.))
        .py(px(18.))
        .rounded(px(CELL_RADIUS))
        .bg(rgb(t.card))
        .border_1()
        .border_color(rgb(t.keyline))
        .flex()
        .items_start()
        .gap(px(sp::XL))
        .child(metric(&rust_i18n::t!("common.tokens"), tokens))
        .child(today_cost_note(
            metric(&rust_i18n::t!("common.est_cost"), cost),
            "today-card",
            s,
            t,
        ))
        .child(metric(&rust_i18n::t!("usage.output"), output))
}

fn today_cost_note(d: Div, id: &'static str, s: &Snapshot, t: Theme) -> Stateful<Div> {
    d.id(id).when_some(
        format::partial_note(s.today_cost_usd, s.today_unpriced_events),
        |d, note| {
            let cost = format::approx_cost(s.today_cost_usd).unwrap_or_default();
            d.role(Role::Group)
                .aria_label(format!(
                    "{} {cost}{}{}",
                    rust_i18n::t!("menubar.cost"),
                    rust_i18n::t!("common.list_separator"),
                    note
                ))
                .child(secondary(&note, t))
        },
    )
}

/// Today's estimated cost and the fullest plan limit, at the right of the header.
fn today_figure(s: &Snapshot, t: Theme) -> Stateful<Div> {
    let (cost, what) = match format::approx_cost(s.today_cost_usd) {
        Some(c) => (c, rust_i18n::t!("overview.today_estimate").to_string()),
        None => (DASH.into(), rust_i18n::t!("overview.no_price").to_string()),
    };
    let limit = crate::menubar::tightest_limit(&s.limits, s.taken_at_ms).map(|(p, l, w)| {
        (
            p,
            w,
            crate::menubar::as_of(l.ts_ms, s.taken_at_ms).unwrap_or_default(),
        )
    });
    let limit = match limit {
        None => secondary(
            rust_i18n::t!("overview.plan_limit", value = DASH).as_ref(),
            t,
        ),
        Some((p, w, as_of)) if crate::menubar::out_of_date(w, s.taken_at_ms) => secondary(
            rust_i18n::t!("overview.limit_stale", provider = p.label(), as_of = as_of).as_ref(),
            t,
        ),
        Some((p, w, as_of)) => {
            let pct = w.used_percent.clamp(0., 100.);
            let resets = w.resets_at_s.map(|r| {
                rust_i18n::t!(
                    "overview.resets",
                    time = format::reset_label(r, s.taken_at_ms)
                )
                .to_string()
            });
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(secondary(
                    &format!("{} {}", p.label(), charts::window_name(w.window_minutes)),
                    t,
                ))
                .child(
                    div()
                        .w(px(56.))
                        .h(px(4.))
                        .rounded_full()
                        .bg(rgb(t.border))
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(pct as f32 / 100.))
                                .rounded_full()
                                .bg(rgb(charts::limit_color(p, pct, false, t))),
                        ),
                )
                .child(secondary(
                    &format!(
                        "{}{}{as_of}",
                        format::percent(w.used_percent, 0),
                        resets.unwrap_or_default()
                    ),
                    t,
                ))
        }
    };
    let figure = div()
        .flex()
        .flex_col()
        .items_end()
        .child(
            div()
                .text_size(px(ty::FIGURE))
                .font_weight(FontWeight::SEMIBOLD)
                .child(cost),
        )
        .child(secondary(&what, t));
    today_cost_note(figure, "today-header", s, t).child(limit)
}

/// What each status dot colour means.
fn legend(t: Theme) -> Div {
    div().flex().flex_wrap().gap(px(sp::L)).children(
        [
            Ribbon::NeedsYou,
            Ribbon::Sprinting,
            Ribbon::Working,
            Ribbon::Idle,
            Ribbon::Failed,
            Ribbon::Ended,
        ]
        .map(|r| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .size(px(10.))
                        .rounded_full()
                        .bg(rgb(t.dot(r)))
                        .when(r == Ribbon::Ended, |d| {
                            d.border_1().border_color(rgb(t.ended_text))
                        }),
                )
                .child(secondary(&r.label(), t))
        }),
    )
}

/// A rounded card on the ground, holding one chart or figure group.
fn card(t: Theme) -> Div {
    div()
        .p(px(sp::L + 4.))
        .rounded(px(CELL_RADIUS))
        .bg(rgb(t.card))
        .border_1()
        .border_color(rgb(t.keyline))
        .flex()
        .flex_col()
}

/// Indexing note and error banner, shown between the title and the content.
fn notes(s: &Snapshot, stopped: bool, t: Theme) -> Vec<Div> {
    let stopped_message = rust_i18n::t!("common.stopped");
    let errors: Vec<&str> = s
        .errors
        .iter()
        .map(String::as_str)
        .chain(stopped.then_some(stopped_message.as_ref()))
        .collect();
    let mut notes = Vec::new();
    if s.indexing && !stopped {
        notes.push(secondary(rust_i18n::t!("overview.indexing").as_ref(), t));
    }
    if !errors.is_empty() {
        notes.push(
            div()
                .px(px(sp::M))
                .py(px(sp::S))
                .rounded(px(10.))
                .bg(rgb(t.banner))
                .border_1()
                .border_color(rgb(t.banner_border))
                .text_size(px(ty::LABEL))
                .flex()
                .flex_col()
                .gap(px(sp::XS))
                .children(errors.into_iter().map(|e| div().child(e.to_string()))),
        );
    }
    notes
}

/// The agents' CPU and memory, and the whole Mac's GPU, as text.
fn machine_line(s: &Snapshot, t: Theme) -> Div {
    let fig = |v: String| div().font_weight(FontWeight::MEDIUM).child(v);
    let word = |v: &str| div().text_color(rgb(t.muted)).child(v.to_string());
    let dot = || word("·");
    let cpu = s
        .agents_cpu_percent
        .map(|c| format::percent(f64::from(c), 1));
    let gpu = s
        .system_gpu_percent
        .value()
        .map(|g| format::percent(f64::from(*g), 0));
    let has_gpu = gpu.is_some();
    div()
        .flex()
        .flex_wrap()
        .gap(px(sp::XS))
        .text_size(px(ty::LABEL))
        .child(word(rust_i18n::t!("overview.all_cpu").as_ref()))
        .child(fig(cpu.clone().unwrap_or(DASH.into())))
        .when(cpu.is_some(), |d| {
            d.child(word(rust_i18n::t!("overview.one_core").as_ref()))
        })
        .child(dot())
        .child(word(&rust_i18n::t!("overview.ram")))
        .child(fig(s.agents_rss_bytes.map_or(DASH.into(), format::bytes)))
        .child(dot())
        .child(
            div()
                .id("gpu")
                .flex()
                .gap(px(sp::XS))
                .child(word(&rust_i18n::t!("overview.gpu")))
                .child(
                    gpu.clone()
                        .map_or(word(rust_i18n::t!("overview.unavailable").as_ref()), fig),
                )
                .when(gpu.is_some(), |d| {
                    d.child(word(rust_i18n::t!("overview.whole_mac").as_ref()))
                })
                .tooltip(move |_, cx| {
                    cx.new(|_| Tooltip {
                        text: if has_gpu {
                            rust_i18n::t!("overview.gpu_tip").to_string()
                        } else {
                            rust_i18n::t!("overview.gpu_unreadable").to_string()
                        }
                        .into(),
                        t,
                    })
                    .into()
                }),
        )
}

struct Tooltip {
    text: SharedString,
    t: Theme,
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(sp::S))
            .py(px(sp::XS))
            .rounded(px(8.))
            .bg(rgb(self.t.card))
            .border_1()
            .border_color(rgb(self.t.border))
            .font_family(FONT_FAMILY)
            .text_size(px(ty::LABEL))
            .text_color(rgb(self.t.text))
            .child(self.text.clone())
    }
}

/// Time span of the output rate chart.
pub(crate) const RATE_SPAN_MS: i64 = 120_000;
/// Samples further apart than three idle ticks (5 s) are not joined by a line.
pub(crate) const RATE_GAP_MS: i64 = 15_000;

/// The output rate: current value and a chart of the last two minutes.
fn rate(
    s: &Snapshot,
    t: Theme,
    hover: Option<gpui::Point<gpui::Pixels>>,
    view: WeakEntity<AppView>,
) -> Div {
    let end = s.rate_history.last().map_or(0, |&(at, _)| at);
    let in_span: Vec<f32> = s
        .rate_history
        .iter()
        .filter(|&&(at, _)| (end - RATE_SPAN_MS..=end).contains(&at))
        .map(|&(_, v)| v)
        .collect();
    let max = axis_max(&in_span);
    let move_view = view.clone();
    let axis_w = px(48.);
    div()
        .flex()
        .flex_col()
        .child(section_label(rust_i18n::t!("overview.output_rate").to_string(), t).mb(px(sp::S)))
        .child(
            div()
                .flex()
                .gap(px(sp::XL))
                .child(
                    div()
                        .w(px(184.))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(ty::FIGURE))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format::decimal(f64::from(s.output_rate), 1, 1)),
                        )
                        .child(secondary(rust_i18n::t!("overview.rate_note").as_ref(), t)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(sp::XS))
                        .child(
                            div()
                                .flex()
                                .gap(px(sp::S))
                                .child(
                                    // One label line taller than the chart and raised
                                    // half a line, so each label centres on its line.
                                    div()
                                        .w(axis_w)
                                        .h(px(CHART_H + sp::L))
                                        .mt(px(-sp::S))
                                        .flex_none()
                                        .flex()
                                        .flex_col()
                                        .justify_between()
                                        .items_end()
                                        .text_size(px(ty::LABEL))
                                        .line_height(px(sp::L))
                                        .text_color(rgb(t.muted))
                                        .child(max.map(axis_label).unwrap_or_default())
                                        .child(format::integer(0)),
                                )
                                .child(
                                    div()
                                        .id("rate-chart")
                                        .flex_1()
                                        .h(px(CHART_H))
                                        .on_mouse_move(move |e, _, cx| {
                                            move_view
                                                .update(cx, |v, cx| {
                                                    if v.rate_hover != Some(e.position) {
                                                        v.rate_hover = Some(e.position);
                                                        cx.notify();
                                                    }
                                                })
                                                .ok();
                                        })
                                        .on_hover(move |over, _, cx| {
                                            if !*over {
                                                view.update(cx, |v, cx| {
                                                    if v.rate_hover.take().is_some() {
                                                        cx.notify();
                                                    }
                                                })
                                                .ok();
                                            }
                                        })
                                        .child(timeseries::time_series(
                                            s.rate_history.clone(),
                                            end,
                                            RATE_SPAN_MS,
                                            RATE_GAP_MS,
                                            max,
                                            hover,
                                            timeseries::Colors {
                                                line: t.text,
                                                base: t.muted,
                                                grid: t.border,
                                                text: t.text,
                                                card: t.card,
                                            },
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .ml(axis_w + px(sp::S))
                                .flex()
                                .justify_between()
                                .text_size(px(ty::LABEL))
                                .text_color(rgb(t.muted))
                                .child(rust_i18n::t!("format.two_minutes_ago").to_string())
                                .child(rust_i18n::t!("format.now").to_string()),
                        ),
                ),
        )
}

// ---------------------------------------------------------------- sessions

impl AppView {
    fn sessions(
        &self,
        s: &Snapshot,
        notes: Vec<Div>,
        width: f32,
        t: Theme,
        view: WeakEntity<AppView>,
    ) -> impl IntoElement {
        let w = |i: usize| SESSION_COLUMNS[i].width;
        let columns = session_columns(width);
        let show = |i: usize| columns.contains(&i);
        let shown: Vec<Column> = columns.iter().map(|&i| SESSION_COLUMNS[i]).collect();
        let n = s.sessions.len();
        div()
            .flex_1()
            .min_h_0()
            .px(px(CONTENT_PAD))
            .pt(px(sp::M))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(sp::M))
                    .child(heading(rust_i18n::t!("sessions.title").to_string()))
                    .child(secondary(
                        rust_i18n::t!(
                            if n == 1 {
                                "sessions.count_one"
                            } else {
                                "sessions.count_other"
                            },
                            count = format::integer(n as u64)
                        )
                        .as_ref(),
                        t,
                    )),
            )
            .children(notes.into_iter().map(|n| n.mt(px(sp::M))))
            .child(
                div()
                    .id("sessions-scroll")
                    .mt(px(sp::XL))
                    .flex_1()
                    .min_h_0()
                    .overflow_scroll()
                    .child(
                        div()
                            .min_w(px(table_width(&columns)))
                            .pb(px(sp::XL))
                            .flex()
                            .flex_col()
                            .child(header(&shown, t))
                            .children(s.sessions.iter().enumerate().map(|(i, x)| {
                                let key = (x.provider, x.session_id.clone());
                                let r = Ribbon::of(x.status, self.sprinting(x));
                                let ended = !x.status.is_live();
                                let (sprite, look) = self.session_sprite(x, &key);
                                let view = view.clone();
                                let sep = rust_i18n::t!("common.list_separator");
                                div()
                                    .id(("session", i))
                                    .role(Role::Button)
                                    .aria_label(format::cost_label(
                                        format!(
                                            "{}{sep}{}{sep}{}",
                                            format::project_name(x.project_path.as_deref()),
                                            x.provider.label(),
                                            r.label()
                                        ),
                                        x.cost_usd,
                                        x.unpriced_events,
                                    ))
                                    .tab_index(0)
                                    .cursor_pointer()
                                    .rounded(px(10.))
                                    .hover(|d| d.bg(rgb(t.surface)))
                                    .focus_visible(|d| d.bg(rgb(t.selected)))
                                    .on_click(move |_, _, cx| {
                                        view.update(cx, |v, cx| {
                                            v.show_detail(Some(key.clone()), cx)
                                        })
                                        .ok();
                                    })
                                    .flex()
                                    .items_center()
                                    .gap(px(TABLE_GAP))
                                    .py(px(sp::S))
                                    .border_b_1()
                                    .border_color(rgb(t.border))
                                    .child(
                                        div()
                                            .w(px(w(0)))
                                            .flex_none()
                                            .flex()
                                            .items_center()
                                            .flex_wrap()
                                            .gap_x(px(sp::S))
                                            .child(
                                                div()
                                                    .w(px(table_cat_w()))
                                                    .flex_none()
                                                    .overflow_hidden()
                                                    .child(
                                                        div()
                                                            .ml(px(-cat_overhang(TABLE_CAT_SCALE)))
                                                            .child(cat_with(
                                                                sprite,
                                                                look,
                                                                TABLE_CAT_SCALE,
                                                                ended,
                                                            )),
                                                    ),
                                            )
                                            .child(ribbon(r, t)),
                                    )
                                    .child(project_cell(x, t))
                                    .when(show(2), |d| {
                                        d.child(match &x.model {
                                            Some(m) => div()
                                                .w(px(w(2)))
                                                .flex_none()
                                                .truncate()
                                                .child(m.clone()),
                                            None => secondary(DASH, t).w(px(w(2))).flex_none(),
                                        })
                                    })
                                    .when(show(3), |d| {
                                        let (top, below) = match x.started_at_ms {
                                            Some(ms) => {
                                                let (first, second) =
                                                    format::start_time_parts(ms, s.taken_at_ms);
                                                (Some(first), second.map(Some))
                                            }
                                            None => (None, None),
                                        };
                                        d.child(figures(w(3), top, below, t))
                                    })
                                    .child(figures(
                                        w(4),
                                        x.wall_ms(s.taken_at_ms).map(format::duration),
                                        None,
                                        t,
                                    ))
                                    .child(figures(
                                        w(5),
                                        (!x.provider.history_only())
                                            .then(|| format::duration(x.active_ms)),
                                        None,
                                        t,
                                    ))
                                    .child(figures(
                                        w(6),
                                        Some(format::tokens(x.tokens.total())),
                                        None,
                                        t,
                                    ))
                                    .child(figures(
                                        w(7),
                                        format::approx_cost(x.cost_usd),
                                        format::session_cost_note(x.cost_usd, x.unpriced_events)
                                            .map(Some),
                                        t,
                                    ))
                                    .when(show(8), |d| {
                                        d.child(figures(
                                            w(8),
                                            format::recorded_cost(x.recorded_cost),
                                            None,
                                            t,
                                        ))
                                    })
                            }))
                            .child(
                                secondary(
                                    &rust_i18n::t!(if show(8) {
                                        "sessions.cost_note"
                                    } else {
                                        "sessions.narrow_note"
                                    }),
                                    t,
                                )
                                .mt(px(sp::M)),
                            )
                            .child(
                                secondary(rust_i18n::t!("sessions.click").as_ref(), t)
                                    .mt(px(sp::S)),
                            ),
                    ),
            )
    }
}
// ------------------------------------------------------------------ pieces

fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(ty::TITLE))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

fn section_label(text: impl Into<SharedString>, t: Theme) -> Div {
    secondary(text.into().as_ref(), t).font_weight(FontWeight::BOLD)
}

fn backup_note(text: &str, t: Theme) -> Div {
    div().child(
        secondary(text, t)
            .id("history-backup")
            .role(Role::Label)
            .aria_label(text.to_owned()),
    )
}

fn secondary(text: &str, t: Theme) -> Div {
    div()
        .text_size(px(ty::LABEL))
        .text_color(rgb(t.muted))
        .child(text.to_string())
}

/// The quiet header row of a table.
fn header(columns: &[Column], t: Theme) -> Div {
    let mut d = div()
        .flex()
        .gap(px(TABLE_GAP))
        .py(px(sp::S))
        .border_b_1()
        .border_color(rgb(t.border))
        .text_size(px(ty::LABEL))
        .text_color(rgb(t.muted));
    for c in columns {
        let cell = if c.width == 0. {
            div().flex_1().min_w_0()
        } else {
            div().w(px(c.width)).flex_none()
        };
        d = d.child(
            cell.when(c.numeric, |c| c.text_right())
                .child(rust_i18n::t!(c.title).to_string()),
        );
    }
    d
}

/// Project name over the agent and the full path; takes all spare width. The
/// agent is named in text, never told by the cat's colour alone.
fn project_cell(s: &AgentSession, t: Theme) -> Div {
    let path = s.project_path.as_deref();
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .min_w_0()
                .child(model_badge(format::project_name(path), s.model.as_deref()))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(ty::ROW_TITLE))
                        .font_weight(FontWeight::MEDIUM)
                        .when(!s.status.is_live(), |d| d.text_color(rgb(t.muted)))
                        .child(format::project_name(path).to_string()),
                ),
        )
        .child(
            secondary(
                &format!(
                    "{} · {}",
                    s.provider.label(),
                    path.map_or(
                        rust_i18n::t!("common.unknown_path").to_string(),
                        format::display_path
                    )
                ),
                t,
            )
            .truncate(),
        )
}

/// A right-aligned figure, with an optional secondary line below; None shows the dash.
/// Wraps rather than clipping from the left so leading signs (`≈`, currency, first digit)
/// are never silently amputated if an extreme value exceeds the column width.
fn figures(width: f32, top: Option<String>, below: Option<Option<String>>, t: Theme) -> Div {
    let value = |text: Option<String>, size: f32, color: u32| {
        let d = div().w_full().text_right().text_size(px(size));
        match text {
            Some(text) => d.text_color(rgb(color)).child(text),
            None => d.text_color(rgb(t.muted)).child(DASH),
        }
    };
    div()
        .w(px(width))
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .child(value(top, ty::BODY, t.text))
        .children(below.map(|b| value(b, ty::LABEL, t.muted)))
}

/// A keyboard focus ring that takes no extra room: the border is always there,
/// coloured only while focused from the keyboard.
trait FocusRing: StatefulInteractiveElement + Styled {
    fn with_focus_ring(self, t: Theme) -> Self {
        self.tab_index(0)
            .border_1()
            .border_color(transparent_black())
            .focus_visible(|s| s.border_color(rgb(t.text)))
    }
}

impl<E: StatefulInteractiveElement + Styled> FocusRing for E {}

fn rgba([r, g, b, a]: [u8; 4]) -> Rgba {
    Rgba {
        r: r as f32 / 255.,
        g: g as f32 / 255.,
        b: b as f32 / 255.,
        a: a as f32 / 255.,
    }
}

/// An ended session's cat: its coat in grey, a little faded, so the live cats lead.
fn faded(c: Rgba) -> Rgba {
    let grey = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
    Rgba {
        r: grey,
        g: grey,
        b: grey,
        a: c.a * 0.6,
    }
}

/// One run of equal colour in a sprite row: x, y, length, colour.
pub(crate) type Run = (usize, usize, usize, Rgba);

/// Row-major pixels `w` wide as runs of equal colour; clear pixels are left out.
pub(crate) fn pixel_runs(pixels: &[Option<[u8; 4]>], w: usize) -> Vec<Run> {
    let mut runs = Vec::new();
    for (y, row) in pixels.chunks(w).enumerate() {
        let mut x = 0;
        while x < w {
            let (start, color) = (x, row[x]);
            while x < w && row[x] == color {
                x += 1;
            }
            if let Some(c) = color {
                runs.push((start, y, x - start, rgba(c)));
            }
        }
    }
    runs
}

/// A look's sprite as runs, memoised: a pattern costs a pass over every pixel,
/// and the Appearance screen repaints all its swatches on each preview frame.
fn runs(sprite: &'static Sprite, look: Look) -> Arc<[Run]> {
    type Key = (&'static str, Option<&'static str>, usize);
    static CACHE: LazyLock<Mutex<HashMap<Key, Arc<[Run]>>>> = LazyLock::new(Default::default);
    let key = (
        look.coat.id,
        look.eye.map(|e| e.id),
        std::ptr::from_ref(sprite) as usize,
    );
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    // ponytail: dropped wholesale when full; an LRU if anyone browses that many looks.
    if cache.len() >= 4096 {
        cache.clear();
    }
    cache
        .entry(key)
        .or_insert_with(|| pixel_runs(&look.paint(sprite), sprite.width()).into())
        .clone()
}

/// Paints a sprite with square pixels, one quad per run of
/// equal colour in a row.
fn cat(sprite: &'static Sprite, look: Look, scale: f32) -> impl IntoElement {
    cat_with(sprite, look, scale, false)
}

/// [`cat`], [`faded`] when `ended`.
fn cat_with(sprite: &'static Sprite, look: Look, scale: f32, ended: bool) -> impl IntoElement {
    runs_canvas(
        runs(sprite, look),
        sprite.width(),
        sprite.height(),
        scale,
        ended,
    )
}

/// Runs of a `w` × `h` pixel image drawn with square `scale`-point pixels.
pub(crate) fn runs_canvas(
    runs: Arc<[Run]>,
    w: usize,
    h: usize,
    scale: f32,
    ended: bool,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            // Whole-point origin keeps every sprite pixel on device-pixel edges.
            let origin = point(b.origin.x.round(), b.origin.y.round());
            for &(x, y, len, color) in runs.iter() {
                window.paint_quad(fill(
                    Bounds::new(
                        origin + point(px(x as f32 * scale), px(y as f32 * scale)),
                        size(px(len as f32 * scale), px(scale)),
                    ),
                    if ended { faded(color) } else { color },
                ));
            }
        },
    )
    .w(px(w as f32 * scale))
    .h(px(h as f32 * scale))
    .flex_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: u32) -> f64 {
        let ch = |shift: u32| {
            let v = ((c >> shift) & 0xFF) as f64 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn runs_rebuild_the_painted_pixels_and_are_memoised() {
        use agentpulse_animation::{find_coat, find_eye};
        let sprite = &frames(CatState::Sitting)[0];
        let look = Look {
            coat: find_coat("calico").unwrap(),
            eye: find_eye("blue"),
        };
        let first = runs(sprite, look);
        assert!(Arc::ptr_eq(&first, &runs(sprite, look)));
        let own_eyes = runs(sprite, Look { eye: None, ..look });
        assert!(!Arc::ptr_eq(&first, &own_eyes));
        let w = sprite.width();
        let mut rebuilt = vec![None; w * sprite.height()];
        for &(x, y, len, color) in first.iter() {
            rebuilt[y * w + x..][..len].fill(Some(color));
        }
        let painted: Vec<_> = look
            .paint(sprite)
            .into_iter()
            .map(|p| p.map(rgba))
            .collect();
        assert!(rebuilt == painted);
    }

    #[test]
    fn text_meets_wcag_aa_in_both_themes() {
        for t in [LIGHT, DARK] {
            // Each text colour against every background it is drawn on.
            let pairs = [
                (
                    &[t.text][..],
                    &[
                        t.window,
                        t.chrome,
                        t.surface,
                        t.selected,
                        t.banner,
                        t.card,
                        t.pill,
                        t.chip,
                        t.bubble,
                        t.remove_bg,
                    ][..],
                ),
                (
                    &[t.muted],
                    &[
                        t.window, t.chrome, t.surface, t.selected, t.card, t.pill, t.bubble,
                    ],
                ),
                (&[t.card], &[t.work]),
                (
                    &[BADGE_INK],
                    &[
                        Theme::model_badge(Some("opus")),
                        Theme::model_badge(Some("gpt")),
                        Theme::model_badge(Some("sonnet")),
                        Theme::model_badge(Some("haiku")),
                        Theme::model_badge(None),
                    ],
                ),
                // The Phones screen's errors.
                (&[t.failed], &[t.card]),
            ];
            for (fgs, bgs) in pairs {
                for (&fg, &bg) in fgs.iter().flat_map(|f| bgs.iter().map(move |b| (f, b))) {
                    let c = contrast(fg, bg);
                    assert!(c >= 4.5, "{fg:06x} on {bg:06x}: {c:.2}");
                }
            }
            for bg in [t.work, t.idle] {
                assert!(contrast(t.card, bg) >= 3.0);
            }
            // Graphical objects on the cards and ground: chart series and
            // marks, the ended legend swatch's outline, and the keyline of
            // the cell that needs you.
            for fg in [
                t.text,
                t.muted,
                t.ended_text,
                t.waiting,
                t.failed,
                t.series_claude,
                t.series_codex,
                t.need,
            ] {
                for bg in [t.card, t.window] {
                    let c = contrast(fg, bg);
                    assert!(c >= 3.0, "{fg:06x} on {bg:06x}: {c:.2}");
                }
            }
        }
    }

    #[test]
    fn roster_ranks_who_needs_you_first() {
        use agentpulse_core::{Reading, TokenUsage};
        let session = |id: &str, status| AgentSession {
            provider: Provider::ClaudeCode,
            session_id: id.into(),
            project_path: None,
            model: None,
            status,
            started_at_ms: None,
            last_activity_at_ms: Some(0),
            ended_at_ms: None,
            active_ms: 0,
            tokens: TokenUsage::default(),
            cost_usd: Reading::Unavailable,
            unpriced_events: 0,
            output_rate: 0.,
            process: None,
            resources: Reading::Unavailable,
            recorded_cost: Reading::Unavailable,
        };
        use SessionStatus::*;
        let sessions = vec![
            session("idle", Idle),
            session("busy", Active),
            session("fast", Active),
            session("asks", Waiting),
            session("done1", Completed),
            session("fail", Failed),
            session("done2", Completed),
            session("done3", Completed),
        ];
        let order = roster(&sessions, |x| x.session_id == "fast");
        let ids: Vec<&str> = order
            .iter()
            .map(|(i, _)| sessions[*i].session_id.as_str())
            .collect();
        // Only the newest three ended sessions; failed ranks before ended.
        assert_eq!(
            ids,
            ["asks", "fast", "busy", "idle", "fail", "done1", "done2"]
        );
        assert_eq!(order[0].1, Ribbon::NeedsYou);
        assert_eq!(order[1].1, Ribbon::Sprinting);
    }

    #[test]
    fn overview_bubble_prioritizes_waiting_then_working() {
        let path = Some("/projects/demo");
        assert_eq!(
            overview_bubble(path, 3, 1, 1),
            "demo and 2 more are waiting for you."
        );
        assert_eq!(overview_bubble(path, 1, 1, 0), "demo is waiting for you.");
        assert_eq!(overview_bubble(None, 1, 1, 0), "1 needs you");
        assert_eq!(overview_bubble(path, 0, 2, 1), "2 agents working.");
        assert_eq!(overview_bubble(path, 0, 1, 0), "1 agent working.");
        assert_eq!(overview_bubble(path, 0, 0, 1), "All quiet.");
        assert_eq!(overview_bubble(None, 0, 0, 0), "No live sessions.");
    }

    #[test]
    fn notes_say_what_was_measured() {
        assert_eq!(ago(0), "under 1 min");
        assert_eq!(ago(6 * 60_000 + 59_000), "6 min");
        assert_eq!(ago(125 * 60_000), "2 h 05 min");
        assert_eq!(ago((3 * 24 + 4) * 3_600_000), "3 d 4 h");
        assert_eq!(rate_text(118.4), "118 tok/s");
        assert_eq!(rate_text(4.25), "4.2 tok/s");
    }

    #[test]
    fn idle_cats_doze_after_ten_minutes() {
        use agentpulse_core::{Reading, TokenUsage};
        let session = |status, last| AgentSession {
            provider: Provider::Codex,
            session_id: "s".into(),
            project_path: None,
            model: None,
            status,
            started_at_ms: None,
            last_activity_at_ms: last,
            ended_at_ms: None,
            active_ms: 0,
            tokens: TokenUsage::default(),
            cost_usd: Reading::Unavailable,
            unpriced_events: 0,
            output_rate: 0.,
            process: None,
            resources: Reading::Unavailable,
            recorded_cost: Reading::Unavailable,
        };
        let now = 100 * 60_000;
        let at = |min: i64| Some(now - min * 60_000);
        assert!(!dozes(&session(SessionStatus::Idle, at(9)), now));
        assert!(dozes(&session(SessionStatus::Idle, at(10)), now));
        assert!(dozes(&session(SessionStatus::Idle, at(90)), now));
        // Unknown activity time, or not idle: awake.
        assert!(!dozes(&session(SessionStatus::Idle, None), now));
        assert!(!dozes(&session(SessionStatus::Waiting, at(90)), now));
    }

    #[test]
    fn roster_fits_whole_cells() {
        assert_eq!(roster_columns(880.), 1);
        assert_eq!(roster_columns(1120.), 2);
        assert_eq!(roster_columns(1440.), 3);
        assert_eq!(roster_columns(3000.), MAX_COLUMNS);
        for w in (880..=3000).step_by(8).map(|w| w as f32) {
            let n = roster_columns(w) as f32;
            let available = w - SIDEBAR_W - 2. * CONTENT_PAD;
            assert!(
                n * CELL_MIN + (n - 1.) * CELL_GAP <= available || n == 1.,
                "{w}"
            );
        }
    }

    #[test]
    fn axis_max_rounds_up_to_a_tidy_number() {
        assert_eq!(axis_max(&[]), None);
        assert_eq!(axis_max(&[0.]), None);
        assert_eq!(axis_max(&[1., f32::NAN]), None);
        assert_eq!(axis_max(&[f32::INFINITY]), None);
        assert_eq!(axis_max(&[28.8, 3.]), Some(30.));
        assert_eq!(axis_max(&[65.8]), Some(80.));
        assert_eq!(axis_max(&[100.]), Some(100.));
        assert_eq!(axis_max(&[110.]), Some(200.));
        assert_eq!(axis_max(&[1.0]), Some(1.));
        assert_eq!(axis_max(&[0.3]), Some(0.3));
        // The label always shows the value the top line stands for.
        let label = |peak: f32| axis_max(&[peak]).map(axis_label);
        for (peak, shown) in [
            (0.004, "0.004"),
            (0.015, "0.02"),
            (0.033, "0.04"),
            (0.1, "0.1"),
            (0.2, "0.2"),
            (0.4, "0.4"),
            (1., "1"),
            (4.2, "5"),
            (28.8, "30"),
            (100., "100"),
            (110., "200"),
            (203., "300"),
        ] {
            assert_eq!(label(peak).as_deref(), Some(shown), "peak {peak}");
        }
    }

    #[test]
    fn session_table_shows_whole_columns() {
        // The whole Sessions table fits the default window; the minimum window
        // drops columns instead of slicing one at its edge.
        assert_eq!(session_columns(1120.).len(), SESSION_COLUMNS.len());
        let narrow = session_columns(880.);
        assert!(narrow.iter().all(|i| !NARROW_HIDDEN.contains(i)));
        let room = 880. - SIDEBAR_W - 2. * CONTENT_PAD;
        assert!(table_width(&narrow) <= room, "{}", table_width(&narrow));
        // The leading column holds the cat and a 96px pill. Longer translations wrap below the cat.
        assert!(table_cat_w() + sp::S + 96. <= SESSION_COLUMNS[0].width);
        // Cost columns leave room for 4-digit localized USD estimates (`≈ USD1,372.50`) and
        // recorded costs with unknown-model markers (`USD1,234.50 +?`) on one line.
        assert!(SESSION_COLUMNS[7].width >= 104.);
        assert!(SESSION_COLUMNS[8].width >= 108.);
        // Started splits non-today timestamps onto two lines (`12月25日` over `15:26`), so 66 pt
        // holds two-digit CJK month/day dates without clipping.
        assert!(SESSION_COLUMNS[3].width >= 64.);
    }

    #[test]
    fn contrast_formula() {
        assert!((contrast(0x000000, 0xFFFFFF) - 21.0).abs() < 1e-9);
        assert!((contrast(0x777777, 0xFFFFFF) - 4.48).abs() < 0.01);
    }
}
