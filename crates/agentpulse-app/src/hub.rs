//! App-level state that outlives the window: the snapshot stream, the motion
//! settings, the update check, the phone link and the menu bar item with its cat.
//! The window observes it.

use std::time::{Duration, Instant};

use agentpulse_animation::{CatAnimator, CatState, Motion, SprintRunner};
use agentpulse_platform_macos::{MenuRow, StatusItem, TouchBarItem, reduce_motion};
use gpui::{Context, Task, prelude::*};

use crate::antigravity::{self, Quota};
use crate::collector::Snapshot;
use crate::desktop_strip::{self, Strip};
use crate::menubar::{self, POINTS_HIGH, Pose};
use crate::phones::{self, PhoneLink};
use crate::settings::{self, Settings};
use crate::updates::{self, Check, Release};

/// Shortest time between menu bar icon frames.
/// 5 fps: at 10 fps AppKit's per-frame work put a sprinting cat at 3-3.7% CPU.
const MENU_BAR_FRAME: Duration = Duration::from_millis(200);
/// Automatic update checks are this far apart.
pub const UPDATE_EVERY_MS: i64 = 2 * 60 * 60 * 1000;

pub struct Hub {
    pub snapshot: Option<Snapshot>,
    /// The snapshot channel closed; the last snapshot is no longer current.
    pub stopped: bool,
    pub motion: Motion,
    pub settings: Settings,
    /// An update check is running.
    pub checking: bool,
    pub antigravity: Quota,
    /// The latest check's result, this run.
    pub last_check: Option<Result<Check, String>>,
    /// The newer release found this run; a later failed check keeps it.
    found: Option<Release>,
    pub checked_at_ms: i64,
    /// Automatic checks may run: the normal window, not screenshot mode.
    auto_checks: bool,
    update_timer: Option<Task<()>>,
    check_task: Option<Task<()>>,
    pub phones: PhoneLink,
    /// The Phones screen's own error: a bad address or key, or a pairing that did not start.
    pub phone_error: Option<String>,
    /// "Pair a Phone" was clicked and the worker has not answered yet.
    pub pairing_starting: bool,
    /// Repaints each second while a QR code's countdown runs.
    countdown: Option<Task<()>>,
    /// The Phones screen's view and settings in screenshot mode, instead of the real ones.
    #[cfg(feature = "screenshot")]
    pub phone_fixture: Option<(phones::View, settings::Phones)>,
    cat: CatAnimator,
    pose: Pose,
    last_tick: Instant,
    item: StatusItem,
    /// None on a macOS without the private Control Strip API.
    touch_bar: Option<TouchBarItem>,
    title: String,
    /// What VoiceOver says for the item.
    label: String,
    lines: Vec<MenuRow>,
    timer: Option<Task<()>>,
    /// Fades the icon once the latest snapshot gets too old, if no newer one
    /// comes: at most one wakeup a minute.
    stale_timer: Option<Task<()>>,
    /// Keeps the rows' "Updated …" current while the menu is open.
    menu_timer: Option<Task<()>>,
    _snapshots: Task<()>,
    _phone_changes: Task<()>,
}

impl Hub {
    pub fn new(
        rx: async_channel::Receiver<Snapshot>,
        item: StatusItem,
        touch_bar: Option<TouchBarItem>,
        settings: Settings,
        phones: PhoneLink,
        cx: &mut Context<Self>,
    ) -> Self {
        let snapshots = cx.spawn(async move |this, cx| {
            while let Ok(snap) = rx.recv().await {
                if this.update(cx, |hub, cx| hub.apply(snap, cx)).is_err() {
                    return;
                }
            }
            // The collector thread is gone: say so rather than show its last numbers as live.
            tracing::error!("collector stopped");
            this.update(cx, |hub, cx| {
                hub.stopped = true;
                hub.follow(cx);
            })
            .ok();
        });
        let changes = phones.changes();
        let phone_changes = cx.spawn(async move |this, cx| {
            while changes.recv().await.is_ok() {
                if this.update(cx, |hub, cx| hub.phones_changed(cx)).is_err() {
                    return;
                }
            }
        });
        let motion = motion(&settings);
        tracing::info!(
            animation = motion.enabled,
            speed = motion.speed,
            "animation settings"
        );
        // Quitting does not drop the hub, so take the cat out of the Control Strip here.
        cx.on_app_quit(|hub: &mut Hub, _| {
            if let Some(bar) = &hub.touch_bar {
                bar.set_shown(false);
            }
            let cancel = match &hub.antigravity {
                Quota::Checking(tx) => Some(tx.clone()),
                _ => None,
            };
            async move {
                if let Some(tx) = cancel {
                    let _ = tx.try_send(());
                    // The worker drops its receiver after reaping the CLI.
                    tx.closed().await;
                }
            }
        })
        .detach();
        let cat = CatAnimator::new();
        let mut hub = Hub {
            snapshot: None,
            stopped: false,
            motion,
            settings,
            checking: false,
            antigravity: antigravity::initial(),
            last_check: None,
            found: None,
            checked_at_ms: 0,
            auto_checks: false,
            update_timer: None,
            check_task: None,
            phones,
            phone_error: None,
            pairing_starting: false,
            countdown: None,
            #[cfg(feature = "screenshot")]
            phone_fixture: None,
            pose: Pose::of(&cat),
            cat,
            last_tick: Instant::now(),
            item,
            touch_bar,
            title: String::new(),
            label: String::new(),
            lines: Vec::new(),
            timer: None,
            stale_timer: None,
            menu_timer: None,
            _snapshots: snapshots,
            _phone_changes: phone_changes,
        };
        hub.refresh_icon();
        hub.refresh_text();
        hub
    }

    fn apply(&mut self, snap: Snapshot, cx: &mut Context<Self>) {
        // Read on every snapshot, so a Reduce Motion change applies even with no window open.
        self.refresh_motion();
        self.snapshot = Some(snap);
        self.follow(cx);
        if self.stale_timer.is_none() {
            self.arm_stale(cx);
        }
        // Timers stop while the Mac sleeps, so an overdue check starts here.
        if self.check_due() {
            self.check_now(cx);
        }
    }

    fn check_due(&self) -> bool {
        let u = self.settings.updates();
        self.auto_checks
            && u.auto
            && !self.checking
            && now_ms().saturating_sub(u.last_checked_ms) >= UPDATE_EVERY_MS
    }

    fn refresh_motion(&mut self) {
        let motion = motion(&self.settings);
        if motion != self.motion {
            tracing::info!(
                enabled = motion.enabled,
                speed = motion.speed,
                "animation settings changed"
            );
            self.motion = motion;
        }
    }

    /// Turns the stored animation on or off, saves it and applies it at once.
    pub fn toggle_animation(&mut self, cx: &mut Context<Self>) {
        self.settings.update_animation(|a| a.enabled = !a.enabled);
        self.refresh_motion();
        self.follow(cx);
    }

    pub fn toggle_menu_bar_animation(&mut self, cx: &mut Context<Self>) {
        self.settings.update_animation(|a| a.menu_bar = !a.menu_bar);
        self.refresh_motion();
        self.follow(cx);
    }

    /// Saves the animation speed and applies it at once.
    pub fn set_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        self.settings.update_animation(|a| a.speed = speed);
        self.refresh_motion();
        self.follow(cx);
    }

    pub fn toggle_touch_bar(&mut self, cx: &mut Context<Self>) {
        self.settings
            .update_animation(|a| a.touch_bar = !a.touch_bar);
        let on = self.settings.animation().touch_bar;
        if let Some(bar) = &self.touch_bar {
            bar.set_shown(on);
        }
        if on {
            self.refresh_icon();
        }
        self.follow(cx);
    }

    pub fn set_sprint_runner(&mut self, runner: SprintRunner, cx: &mut Context<Self>) {
        self.settings.set_sprint_runner(runner);
        self.refresh_icon();
        cx.notify();
    }

    pub fn set_runner_colour(
        &mut self,
        runner: SprintRunner,
        colour: &'static str,
        cx: &mut Context<Self>,
    ) {
        self.settings.set_runner_colour(runner, colour);
        self.refresh_icon();
        cx.notify();
    }

    /// Saves a desktop strip change, then opens, closes or re-places the strip.
    pub fn update_strip(&mut self, f: impl FnOnce(&mut Strip), cx: &mut Context<Self>) {
        self.settings.update_strip(f);
        self.refresh_text();
        // The strip window reads the hub as it opens, so not inside this update.
        let hub = cx.entity();
        cx.defer(move |cx| desktop_strip::sync(hub, cx));
        cx.notify();
    }

    /// Saves the clean-up settings; the collector reads them on its next tick.
    pub fn set_cleanup(&mut self, c: settings::Cleanup, cx: &mut Context<Self>) {
        self.settings.set_cleanup(c);
        cx.notify();
    }

    /// The release newer than this build found this run, if any.
    pub fn available(&self) -> Option<&Release> {
        self.found.as_ref()
    }

    /// Starts automatic checks, if they are on. Only the normal window calls this.
    pub fn start_update_checks(&mut self, cx: &mut Context<Self>) {
        self.auto_checks = true;
        self.schedule_check(cx);
    }

    pub fn toggle_auto_updates(&mut self, cx: &mut Context<Self>) {
        let mut u = self.settings.updates();
        u.auto = !u.auto;
        self.settings.set_updates(u);
        self.schedule_check(cx);
        cx.notify();
    }

    /// Hides the banner for this release; Settings and the menu still show it.
    pub fn dismiss(&mut self, version: &str, cx: &mut Context<Self>) {
        let mut u = self.settings.updates();
        u.dismissed = Some(version.to_string());
        self.settings.set_updates(u);
        cx.notify();
    }

    pub fn refresh_quota(&mut self, cx: &mut Context<Self>) {
        if matches!(self.antigravity, Quota::Checking(_) | Quota::NotInstalled) {
            return;
        }
        let (tx, cancel) = async_channel::bounded(1);
        self.antigravity = Quota::Checking(tx);
        cx.notify();
        let fetch = cx.background_spawn(async move { antigravity::refresh(cancel) });
        cx.spawn(async move |this, cx| {
            let reading = fetch.await;
            this.update(cx, |hub, cx| {
                hub.antigravity = reading.map_or(Quota::Failed, Quota::Loaded);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Asks GitHub now, unless a check is already running.
    pub fn check_now(&mut self, cx: &mut Context<Self>) {
        if self.checking {
            return;
        }
        self.checking = true;
        cx.notify();
        let fetch = cx.background_spawn(async { updates::check() });
        self.check_task = Some(cx.spawn(async move |this, cx| {
            let result = fetch.await;
            this.update(cx, |hub, cx| {
                if let Err(e) = &result {
                    tracing::warn!(error = %e, "update check failed");
                }
                let release = match &result {
                    Ok(Check::Available(release)) => Some(release),
                    _ => None,
                };
                if hub
                    .settings
                    .finish_update_check(now_ms(), release.map(|r| r.version.as_str()))
                    && let Some(release) = release
                {
                    let title = rust_i18n::t!("settings.available", version = &release.version);
                    let body = rust_i18n::t!("notify.update_body");
                    agentpulse_platform_macos::notify(&title, &body);
                }
                hub.show_check(result, cx);
            })
            .ok();
        }));
    }

    /// Shows a finished check's result and plans the next automatic one.
    pub fn show_check(&mut self, result: Result<Check, String>, cx: &mut Context<Self>) {
        self.checking = false;
        self.checked_at_ms = now_ms();
        match &result {
            Ok(Check::Available(r)) => self.found = Some(r.clone()),
            Ok(Check::UpToDate) => self.found = None,
            Err(_) => {}
        }
        self.last_check = Some(result);
        tracing::info!(
            available = ?self.available().map(|r| r.version.as_str()),
            "update check done"
        );
        let update_title = self
            .available()
            .map(|r| rust_i18n::t!("menubar.update", version = &r.version).to_string());
        self.item.set_update(update_title.as_deref());
        self.phones
            .set_update(self.available().map(|r| r.version.clone()));
        self.schedule_check(cx);
        cx.notify();
    }

    /// The next automatic check: [`UPDATE_EVERY_MS`] after the last one,
    /// or now if that has passed. None while automatic checks are off.
    fn schedule_check(&mut self, cx: &mut Context<Self>) {
        self.update_timer = None;
        let u = self.settings.updates();
        if !(self.auto_checks && u.auto) {
            return;
        }
        let wait = u
            .last_checked_ms
            .saturating_add(UPDATE_EVERY_MS)
            .saturating_sub(now_ms())
            .clamp(0, UPDATE_EVERY_MS);
        self.update_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(wait as u64))
                .await;
            this.update(cx, |hub, cx| hub.check_now(cx)).ok();
        }));
    }

    /// What the Phones screen shows: the worker's view and the `phones` settings.
    pub fn phone_state(&self) -> (phones::View, settings::Phones) {
        #[cfg(feature = "screenshot")]
        if let Some(fixture) = &self.phone_fixture {
            return fixture.clone();
        }
        (self.phones.view(), self.settings.phones())
    }

    pub fn phones_changed(&mut self, cx: &mut Context<Self>) {
        let counting = self.phone_state().0.pending.is_some();
        self.countdown = counting.then(|| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
            })
        });
        cx.notify();
    }

    /// Saves the `phones` settings changed by `f` and tells the worker.
    fn change_phones(&mut self, f: impl FnOnce(&mut settings::Phones), cx: &mut Context<Self>) {
        let mut p = self.settings.phones();
        f(&mut p);
        self.settings.set_phones(p);
        self.phones.settings_changed();
        cx.notify();
    }

    /// Saves a typed relay address; false, with the card's error set, when it is not one.
    pub fn save_relay(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let relay = settings::relay_address(text);
        self.phone_error = relay
            .is_none()
            .then(|| rust_i18n::t!("phones.invalid_address").to_string());
        match relay {
            Some(relay) => self.change_phones(|p| p.relay = Some(relay), cx),
            None => cx.notify(),
        }
        self.phone_error.is_none()
    }

    pub fn clear_relay(&mut self, cx: &mut Context<Self>) {
        self.phone_error = None;
        self.change_phones(|p| p.relay = None, cx);
    }

    pub fn toggle_direct(&mut self, cx: &mut Context<Self>) {
        self.change_phones(|p| p.direct = !p.direct, cx);
    }

    /// Saves a typed relay key straight to the Keychain; false, with the card's
    /// error set, when it is not one. Never shown or logged.
    pub fn save_relay_key(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let key = Some(text.trim())
            .filter(|k| !k.is_empty() && k.len() <= 256 && !k.contains(char::is_whitespace));
        self.phone_error = key
            .is_none()
            .then(|| rust_i18n::t!("phones.invalid_key").to_string());
        // Bound to the address it is saved for, so it never goes to another relay.
        match (key, self.settings.phones().relay) {
            (Some(key), Some(relay)) => self.phones.set_relay_key(Some((relay, key.to_string()))),
            (Some(_), None) => {
                self.phone_error = Some(rust_i18n::t!("phones.address_first").to_string())
            }
            (None, _) => {}
        }
        cx.notify();
        self.phone_error.is_none()
    }

    pub fn pair_phone(&mut self, cx: &mut Context<Self>) {
        if self.pairing_starting {
            return;
        }
        self.pairing_starting = true;
        self.phone_error = None;
        let result = self.phones.start_pairing();
        cx.spawn(async move |this, cx| {
            let result = result.recv().await;
            this.update(cx, |hub, cx| {
                hub.pairing_starting = false;
                hub.phone_error = match result {
                    Ok(Ok(_)) => None,
                    Ok(Err(e)) => Some(e),
                    Err(_) => Some(rust_i18n::t!("phones.link_stopped").to_string()),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Applies the current snapshot and stopped flag to the cat, title and rows.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let (status, rate, cpu) = menubar::cat_input(self.snapshot.as_ref(), self.stopped);
        self.cat.set_input(status, rate, cpu);
        self.refresh_text();
        // Starts a pending wind-up or skid now rather than at the next timer;
        // a still pose ends the timer.
        self.tick_cat(cx);
        cx.notify();
    }

    /// Pushes the current frame to the status item, which skips unchanged images.
    fn refresh_icon(&mut self) {
        let pose = Pose::of(&self.cat);
        if pose != self.pose {
            tracing::debug!(?pose, "menu bar icon");
            self.pose = pose;
        }
        let s = self.snapshot.as_ref();
        let animation = self.settings.animation();
        let (sprite, runner) = if pose == Pose::Loop(CatState::Sprinting) {
            self.cat.sprite_with_runner(animation.sprint_runner)
        } else {
            (pose.sprite(&self.cat), SprintRunner::Cat)
        };
        let palette = runner
            .colour(animation.runner_colours.get(runner))
            .map(|colour| colour.look().palette());
        let stale = menubar::stale(s, self.stopped, now_ms());
        let dot = menubar::waiting(s, self.stopped);
        let icon = menubar::icon(sprite, stale, dot, palette);
        self.item.set_icon(
            &icon.rgba,
            icon.width,
            icon.height,
            POINTS_HIGH,
            palette.is_none(),
        );
        if let Some(bar) = &self.touch_bar
            && animation.touch_bar
        {
            if palette.is_some() {
                bar.set_icon(&icon.rgba, icon.width, icon.height);
            } else {
                let ginger = menubar::touch_bar_icon(sprite, stale, dot, None);
                bar.set_icon(&ginger.rgba, ginger.width, ginger.height);
            }
        }
    }

    /// Title and rows follow snapshots, not animation frames.
    fn refresh_text(&mut self) {
        let title = menubar::title(self.snapshot.as_ref(), self.stopped);
        if title != self.title {
            tracing::debug!(title, "menu bar title");
            self.item.set_title(&title);
            self.title = title;
        }
        let now = now_ms();
        let label = menubar::accessibility_label(self.snapshot.as_ref(), self.stopped, now);
        if label != self.label {
            self.item.set_accessibility_label(&label);
            if let Some(bar) = &self.touch_bar {
                bar.set_accessibility_label(&label);
            }
            self.label = label;
        }
        let looks = self.settings.looks();
        let open: &[MenuRow] = match self.menu_timer {
            Some(_) => &self.lines,
            None => &[],
        };
        let mut lines = menubar::lines(self.snapshot.as_ref(), self.stopped, now, &looks, open);
        lines.push(MenuRow::Separator);
        lines.extend(desktop_strip::menu_lines(self.settings.strip()).map(MenuRow::Line));
        if lines != self.lines {
            self.item.set_lines(&lines);
            self.lines = lines;
        }
    }

    /// Wakes when the latest snapshot would turn stale. If a newer one came
    /// meanwhile it waits again for that one; otherwise the icon fades and the
    /// rows' freshness catches up.
    fn arm_stale(&mut self, cx: &mut Context<Self>) {
        let Some(taken) = self.snapshot.as_ref().map(|s| s.taken_at_ms) else {
            return;
        };
        let wait = (taken + menubar::STALE_AFTER_MS + 1 - now_ms()).max(0) as u64;
        self.stale_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(wait))
                .await;
            this.update(cx, |hub, cx| {
                hub.stale_timer = None;
                hub.refresh_icon();
                hub.refresh_text();
                if !menubar::stale(hub.snapshot.as_ref(), hub.stopped, now_ms()) {
                    hub.arm_stale(cx);
                }
            })
            .ok();
        }));
    }

    /// While the menu is open its rows are recomputed each second, so the
    /// freshness row keeps counting even when no snapshot arrives.
    pub fn menu_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.menu_timer = open.then(|| {
            cx.spawn(async move |this, cx| {
                loop {
                    let tick = this.update(cx, |hub, _| hub.refresh_text());
                    if tick.is_err() {
                        return;
                    }
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                }
            })
        });
    }

    /// The Touch Bar mirrors the menu bar frame. Showing it never starts animation.
    /// A still cat may need a tick to cross a sprint threshold.
    fn tick_icon(
        cat: &mut CatAnimator,
        dt: Duration,
        motion: Motion,
        animation: settings::Animation,
    ) -> Option<Duration> {
        let motion = Motion {
            enabled: motion.enabled && animation.menu_bar,
            ..motion
        };
        cat.tick(dt, motion);
        cat.next_frame_in(motion)
    }

    /// The menu bar stays visible when the dashboard closes.
    fn tick_cat(&mut self, cx: &mut Context<Self>) {
        let dt = self.last_tick.elapsed();
        self.last_tick = Instant::now();
        let next = Self::tick_icon(&mut self.cat, dt, self.motion, self.settings.animation());
        self.refresh_icon();
        self.timer = None;
        if !self.pose.animated() {
            return;
        }
        let Some(next) = next else {
            return;
        };
        // A 16 pt icon needs no more than 5 fps. Ticking with the real elapsed
        // time keeps the animation's speed; faster loops just skip frames.
        let next = next.max(MENU_BAR_FRAME);
        let wait = next.saturating_sub(self.last_tick.elapsed());
        self.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |hub, cx| hub.tick_cat(cx)).ok();
        }));
    }
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// `AGENTPULSE_ANIMATION` (`on` or `off`) and a numeric
/// `AGENTPULSE_ANIMATION_SPEED`, the developer knobs that win over Settings.
/// Other values are ignored, with one warning.
fn env_animation() -> (Option<bool>, Option<f32>) {
    static WARNED: std::sync::Once = std::sync::Once::new();
    let enabled = std::env::var("AGENTPULSE_ANIMATION").ok().and_then(|v| {
        match v.to_ascii_lowercase().as_str() {
            "on" => Some(true),
            "off" => Some(false),
            _ => {
                WARNED.call_once(|| {
                    tracing::warn!(value = %v, "AGENTPULSE_ANIMATION is not on or off, ignored");
                });
                None
            }
        }
    });
    let speed = std::env::var("AGENTPULSE_ANIMATION_SPEED")
        .ok()
        .and_then(|v| v.parse().ok());
    (enabled, speed)
}

/// Whether an environment variable in effect decides the animation instead of Settings.
pub fn env_overrides_animation() -> bool {
    env_animation() != (None, None)
}

/// Settings, overridden by the environment; Reduce Motion always stops it.
pub fn motion(settings: &Settings) -> Motion {
    let a = settings.animation();
    let (enabled, speed) = env_animation();
    Motion {
        enabled: enabled.unwrap_or(a.enabled) && !reduce_motion(),
        speed: speed.unwrap_or(a.speed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentpulse_animation::frames;
    use agentpulse_core::SessionStatus;

    #[test]
    fn menu_bar_with_touch_bar_shown_only_wakes_for_pending_pose_changes() {
        let animation = settings::Animation::default();
        assert!(animation.enabled && animation.touch_bar && !animation.menu_bar);
        let motion = Motion {
            enabled: animation.enabled,
            speed: animation.speed,
        };
        let tick = |cat: &mut CatAnimator, dt| Hub::tick_icon(cat, dt, motion, animation);
        let mut cat = CatAnimator::new();
        cat.set_input(Some(SessionStatus::Active), 0.0, None);
        assert_eq!(tick(&mut cat, MENU_BAR_FRAME), None);
        assert_eq!(cat.sprite().rows(), frames(CatState::Running)[0].rows());
        cat.set_input(Some(SessionStatus::Active), 100.0, None);
        assert!(tick(&mut cat, Duration::ZERO).is_some());
        assert_eq!(tick(&mut cat, Duration::from_secs(2)), None);
        assert_eq!(Pose::of(&cat), Pose::Loop(CatState::Sprinting));
        let (sprite, runner) = cat.sprite_with_runner(SprintRunner::Dog);
        assert_eq!(runner, SprintRunner::Dog);
        assert_eq!(sprite.rows(), runner.frames()[0].rows());
        cat.set_input(Some(SessionStatus::Waiting), 0.0, None);
        assert_eq!(tick(&mut cat, Duration::ZERO), None);
        assert_eq!(Pose::of(&cat), Pose::Still(CatState::LookingAround));
    }

    #[test]
    fn menu_bar_opt_in_follows_live_motion_and_stops_immediately() {
        let live = Motion {
            enabled: true,
            speed: 0.5,
        };
        let mut animation = settings::Animation {
            menu_bar: true,
            ..Default::default()
        };
        let mut cat = CatAnimator::new();
        cat.set_input(Some(SessionStatus::Active), 0.0, None);
        let mut control = CatAnimator::new();
        control.set_input(Some(SessionStatus::Active), 0.0, None);
        let dt = Duration::from_millis(400);
        for touch_bar in [true, false] {
            animation.touch_bar = touch_bar;
            control.tick(dt, live);
            assert_eq!(
                Hub::tick_icon(&mut cat, dt, live, animation),
                control.next_frame_in(live)
            );
            assert_eq!(cat.sprite().rows(), control.sprite().rows());
        }
        animation.touch_bar = true;
        let disabled = Motion {
            enabled: false,
            ..live
        };
        assert_eq!(Hub::tick_icon(&mut cat, dt, disabled, animation), None);
        assert!(Hub::tick_icon(&mut cat, dt, live, animation).is_some());
        assert_ne!(cat.sprite().rows(), frames(CatState::Running)[0].rows());
        animation.menu_bar = false;
        assert_eq!(
            Hub::tick_icon(&mut cat, Duration::ZERO, live, animation),
            None
        );
        assert_eq!(cat.sprite().rows(), frames(CatState::Running)[0].rows());
    }
}
