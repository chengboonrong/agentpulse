//! What the menu bar item shows, derived from a snapshot. The AppKit side is
//! `agentpulse_platform_macos::StatusItem`; this module is pure and tested.

use std::collections::BTreeMap;

use agentpulse_animation::{
    CatAnimator, CatState, Ink, Look, Palette, SprintRunner, Sprite, frames, rasterize,
    skid_frames, windup_frames,
};
use agentpulse_core::{AgentSession, Provider, RateLimits, RateWindow, SessionStatus};
use agentpulse_platform_macos::{
    MenuAction, MenuImage, MenuLine, MenuPanel, MenuRow, PanelChart, PanelRow, WIDEST_TITLE,
};

use crate::collector::Snapshot;
use crate::format::{self, DASH};
use crate::settings::Looks;
use crate::ui::charts::menu_limit_color;
use crate::ui::timeseries::columns;
use crate::ui::{RATE_GAP_MS, RATE_SPAN_MS};

/// Integer scale of the 32x16 sprites: 64x32 pixels shown 16 points high,
/// one sprite pixel per Retina point pair.
pub const SCALE: usize = 2;
pub const POINTS_HIGH: f64 = 16.0;
const MAX_SESSION_ROWS: usize = 5;
/// Longer project names are cut to this many characters, so a session row is
/// rarely wider than the panels.
const MAX_PROJECT_CHARS: usize = 24;
/// The icon fades once the latest snapshot is older than this.
pub const STALE_AFTER_MS: i64 = 60_000;
/// "Updated just now" below this age.
const JUST_NOW_MS: i64 = 15_000;
/// A plan-limit reading older than this says when it was taken.
const LIMIT_AS_OF_AFTER_MS: i64 = 3_600_000;
/// A faded icon keeps this share of its alpha.
const STALE_ALPHA: f32 = 0.45;

/// Template mask: macOS uses only the alpha. The eye is a cut-out and dust is faint.
const MASK: Palette = Palette {
    outline: [0, 0, 0, 255],
    body: [0, 0, 0, 255],
    shade: [0, 0, 0, 255],
    belly: [0, 0, 0, 255],
    eye: [0, 0, 0, 0],
    accent: [0, 0, 0, 255],
    dust: [0, 0, 0, 115],
};

/// Animator input for the one menu bar cat: any Active agent runs at the
/// overall output rate, with the CPU of the Active agents' process trees
/// summed (None when none of them has a CPU reading); else any Waiting looks
/// around; else any Idle sits; with no live session, no snapshot yet, or
/// collection stopped it sleeps.
pub fn cat_input(s: Option<&Snapshot>, stopped: bool) -> (Option<SessionStatus>, f32, Option<f32>) {
    let Some(s) = s.filter(|_| !stopped) else {
        return (None, 0.0, None);
    };
    let has = |st| s.sessions.iter().any(|x| x.status == st);
    if has(SessionStatus::Active) {
        let cpu = s
            .sessions
            .iter()
            .filter(|x| x.status == SessionStatus::Active)
            .filter_map(|x| x.resources.value()?.cpu_percent)
            .reduce(|a, b| a + b);
        (Some(SessionStatus::Active), s.output_rate, cpu)
    } else {
        let status = [SessionStatus::Waiting, SessionStatus::Idle]
            .into_iter()
            .find(|&st| has(st));
        (status, 0.0, None)
    }
}

/// Number of Active agents, capped at "99+"; empty (hidden) when there are
/// none or the counts are stale because collection stopped.
pub fn title(s: Option<&Snapshot>, stopped: bool) -> String {
    let active = s
        .filter(|_| !stopped)
        .map_or(0, |s| count(s, SessionStatus::Active));
    match active {
        0 => String::new(),
        1..=99 => active.to_string(),
        _ => WIDEST_TITLE.into(),
    }
}

/// The menu at wall-clock `now_ms`: the counts and freshness, the live sessions
/// (those waiting for you first, each opening its detail when clicked), today's
/// figures, the output rate with its chart, the agents' CPU and memory, then
/// each agent's plan limits. Sessions already in `open`, the rows of a menu now
/// open, keep their places, so none moves away from the pointer.
pub fn lines(
    s: Option<&Snapshot>,
    stopped: bool,
    now_ms: i64,
    looks: &Looks,
    open: &[MenuRow],
) -> Vec<MenuRow> {
    let age = s.map(|s| updated(now_ms - s.taken_at_ms));
    let status = |symbol, title: String| {
        MenuRow::Panel(MenuPanel {
            symbol,
            title,
            value: String::new(),
            rows: age.iter().map(|a| row(a.clone(), String::new())).collect(),
            chart: None,
        })
    };
    let mut out = Vec::new();
    if stopped {
        out.push(status(
            "exclamationmark.triangle",
            rust_i18n::t!("menubar.stopped").to_string(),
        ));
    }
    let Some(s) = s else {
        if !stopped {
            out.push(status(
                "hourglass",
                rust_i18n::t!("menubar.reading").to_string(),
            ));
        }
        return out;
    };
    if !stopped {
        let (active, waiting, idle) = (
            count(s, SessionStatus::Active),
            count(s, SessionStatus::Waiting),
            count(s, SessionStatus::Idle),
        );
        out.push(if active + waiting + idle == 0 {
            status("moon.zzz", rust_i18n::t!("menubar.none").to_string())
        } else {
            let counts = rust_i18n::t!(
                "menubar.counts",
                active = format::integer(active as u64),
                waiting = format::integer(waiting as u64),
                idle = format::integer(idle as u64)
            );
            status("pawprint", counts.to_string())
        });
    }
    let mut live: Vec<&AgentSession> = s.sessions.iter().filter(|x| x.status.is_live()).collect();
    // Stable: within each group the snapshot's order, newest activity first.
    live.sort_by_key(|x| {
        let action = Some(MenuAction::OpenSession(session_id(x)));
        let place = open
            .iter()
            .position(|r| matches!(r, MenuRow::Line(l) if l.action == action));
        (
            place.unwrap_or(usize::MAX),
            x.status != SessionStatus::Waiting,
        )
    });
    out.extend(live.into_iter().take(MAX_SESSION_ROWS).map(|x| {
        MenuRow::Line(MenuLine {
            text: truncate(format::project_name(x.project_path.as_deref())),
            // The state word too, so the picture is not the only cue.
            subtitle: Some(format!(
                "{} · {}",
                x.provider.label(),
                status_label(x.status)
            )),
            trailing: Some(
                x.wall_ms(s.taken_at_ms)
                    .map_or(DASH.into(), format::duration),
            ),
            image: Some(session_tile(x.status, looks.get(x.provider))),
            action: Some(MenuAction::OpenSession(session_id(x))),
        })
    }));
    let mut panels = vec![
        MenuPanel {
            symbol: "dollarsign.circle",
            title: rust_i18n::t!("menubar.cost").to_string(),
            value: format::approx_cost(s.today_cost_usd).unwrap_or(DASH.into()),
            rows: vec![row(
                rust_i18n::t!("menubar.tokens").to_string(),
                format::tokens(s.today_tokens.total()),
            )],
            chart: None,
        },
        MenuPanel {
            symbol: "waveform.path.ecg",
            title: rust_i18n::t!("menubar.output").to_string(),
            value: rust_i18n::t!(
                "menubar.output_rate",
                value = format::decimal(f64::from(s.output_rate), 1, 1)
            )
            .to_string(),
            rows: vec![],
            chart: Some(PanelChart {
                points: rate_points(&s.rate_history, s.taken_at_ms),
                color: crate::ui::MENU_WORK,
            }),
        },
    ];
    // No live process, nothing to show.
    if s.agents_cpu_percent.is_some() || s.agents_rss_bytes.is_some() {
        panels.push(MenuPanel {
            symbol: "cpu",
            title: rust_i18n::t!("overview.all_cpu").to_string(),
            value: s
                .agents_cpu_percent
                .map_or(DASH.into(), |c| format::percent(f64::from(c), 0)),
            rows: vec![row(
                rust_i18n::t!("menubar.memory").to_string(),
                s.agents_rss_bytes.map_or(DASH.into(), format::bytes),
            )],
            chart: None,
        });
    }
    panels.extend(
        s.limits
            .iter()
            .filter_map(|(&p, l)| limit_panel(p, l, now_ms)),
    );
    for panel in panels {
        out.extend([MenuRow::Separator, MenuRow::Panel(panel)]);
    }
    out
}

fn row(label: String, value: String) -> PanelRow {
    PanelRow {
        label,
        value,
        meter: None,
    }
}

/// A 40×24 pt tile: the agent's cat in the pose of its state, on sky while
/// working, amber when it needs you and grey at rest.
fn session_tile(status: SessionStatus, look: Look) -> MenuImage {
    const W: usize = 80;
    const H: usize = 48;
    const RADIUS: f32 = 12.0;
    let (state, top, bottom) = match status {
        SessionStatus::Active => (CatState::Running, 0x75A9EF, 0xC7E0F3),
        SessionStatus::Waiting => (CatState::LookingAround, 0xF0B429, 0xF6E5BD),
        _ => (CatState::Sitting, 0xA6A5A8, 0xD7D5D8),
    };
    let sprite = &frames(state)[0];
    let cat = look.paint(sprite);
    let (w, h) = (sprite.width() * SCALE, sprite.height() * SCALE);
    let (left, up) = ((W - w) / 2, H - h - 4);
    let mut rgba = Vec::with_capacity(W * H * 4);
    for y in 0..H {
        let t = y as f32 / (H - 1) as f32;
        let sky = [16, 8, 0].map(|shift: u32| {
            let channel = |c: u32| ((c >> shift) & 0xFF) as f32;
            channel(top) * (1.0 - t) + channel(bottom) * t
        });
        for x in 0..W {
            // Distance outside the rounded corner, antialiased over one pixel.
            let past = |v: usize, len: usize| {
                let v = v as f32 + 0.5;
                (RADIUS - v.min(len as f32 - v)).max(0.0)
            };
            let cover = (RADIUS + 0.5 - past(x, W).hypot(past(y, H))).clamp(0.0, 1.0);
            let ink = x
                .checked_sub(left)
                .zip(y.checked_sub(up))
                .filter(|&(x, y)| x < w && y < h)
                .and_then(|(x, y)| cat[y / SCALE * sprite.width() + x / SCALE])
                .unwrap_or([0; 4]);
            let a = f32::from(ink[3]) / 255.0;
            rgba.extend(
                [0, 1, 2].map(|i| (sky[i] * (1.0 - a) + f32::from(ink[i]) * a).round() as u8),
            );
            rgba.push((cover * 255.0).round() as u8);
        }
    }
    MenuImage {
        rgba,
        width: W,
        height: H,
    }
}

/// "Updated just now", "Updated 40 s ago", "Updated 3 min ago", "Updated 2 h ago".
fn updated(age_ms: i64) -> String {
    let s = age_ms.max(0) / 1000;
    match s {
        _ if age_ms < JUST_NOW_MS => rust_i18n::t!("menubar.updated_now").to_string(),
        0..60 => {
            rust_i18n::t!("menubar.updated_seconds", n = format::integer(s as u64)).to_string()
        }
        60..3_600 => rust_i18n::t!(
            "menubar.updated_minutes",
            n = format::integer((s / 60) as u64)
        )
        .to_string(),
        _ => rust_i18n::t!(
            "menubar.updated_hours",
            n = format::integer((s / 3_600) as u64)
        )
        .to_string(),
    }
}

fn truncate(name: &str) -> String {
    if name.chars().count() <= MAX_PROJECT_CHARS {
        return name.into();
    }
    name.chars()
        .take(MAX_PROJECT_CHARS - 1)
        .chain(['…'])
        .collect()
}

/// What a session row's [`MenuAction::OpenSession`] carries.
pub fn session_id(x: &AgentSession) -> String {
    format!("{}/{}", x.provider.as_str(), x.session_id)
}

/// An agent's plan limits: one metered row per window. None without a window.
fn limit_panel(p: Provider, l: &RateLimits, now_ms: i64) -> Option<MenuPanel> {
    let mut rows: Vec<PanelRow> = l
        .primary
        .iter()
        .chain(&l.secondary)
        .map(|w| limit_row(p, w, now_ms))
        .collect();
    if rows.is_empty() {
        return None;
    }
    if let Some(at) = as_of(l.ts_ms, now_ms) {
        rows.push(row(at.trim_start_matches(" · ").into(), String::new()));
    }
    Some(MenuPanel {
        symbol: "gauge.with.dots.needle.50percent",
        title: p.label().into(),
        value: String::new(),
        rows,
        chart: None,
    })
}

/// Past its reset time the reading no longer describes the window. The one
/// test the menu, the Overview header and the Usage screen share.
pub fn out_of_date(w: &RateWindow, now_ms: i64) -> bool {
    w.resets_at_s.is_some_and(|r| r * 1000 < now_ms)
}

/// " · as of 14:05" for a plan-limit reading taken more than an hour before `now_ms`.
pub fn as_of(ts_ms: i64, now_ms: i64) -> Option<String> {
    (now_ms - ts_ms > LIMIT_AS_OF_AFTER_MS).then(|| {
        rust_i18n::t!("menubar.as_of", time = format::start_time(ts_ms, now_ms)).to_string()
    })
}

/// The window nearest its limit across all agents, current readings first:
/// the one the Overview header and the widget show.
pub fn tightest_limit(
    limits: &BTreeMap<Provider, RateLimits>,
    now_ms: i64,
) -> Option<(Provider, &RateLimits, &RateWindow)> {
    limits
        .iter()
        .flat_map(|(&p, l)| l.primary.iter().chain(&l.secondary).map(move |w| (p, l, w)))
        .max_by(|(_, _, a), (_, _, b)| {
            (!out_of_date(a, now_ms))
                .cmp(&!out_of_date(b, now_ms))
                .then(a.used_percent.total_cmp(&b.used_percent))
        })
}

/// "5h · resets in 1h 12m" and "62% used", or "5h" and "Out of date".
fn limit_row(p: Provider, w: &RateWindow, now_ms: i64) -> PanelRow {
    let stale = out_of_date(w, now_ms);
    let mut label = localized_window(w.window_minutes);
    if let Some(r) = w.resets_at_s.filter(|_| !stale) {
        let time = format::duration((r * 1000 - now_ms) as u64);
        label += &format!(" · {}", rust_i18n::t!("menubar.limit_resets", time = time));
    }
    PanelRow {
        label,
        value: if stale {
            rust_i18n::t!("menubar.out_of_date").to_string()
        } else {
            let percent = format::decimal(w.used_percent, 0, 0);
            rust_i18n::t!("menubar.limit_used", percent = percent).to_string()
        },
        meter: Some((
            w.used_percent / 100.0,
            menu_limit_color(p, w.used_percent, stale),
        )),
    }
}

/// "5h", "weekly", "daily", "90m": a window's name in a narrow row.
fn localized_window(minutes: Option<u64>) -> String {
    match minutes {
        Some(10_080) => rust_i18n::t!("menubar.weekly").to_string(),
        Some(1_440) => rust_i18n::t!("menubar.daily").to_string(),
        Some(m) if m > 0 && m % 1_440 == 0 => {
            rust_i18n::t!("menubar.days", n = m / 1_440).to_string()
        }
        Some(m) if m > 0 && m % 60 == 0 => rust_i18n::t!("menubar.hours", n = m / 60).to_string(),
        Some(m) => rust_i18n::t!("menubar.minutes", n = m).to_string(),
        None => rust_i18n::t!("menubar.plan").to_string(),
    }
}

/// Stable English label carried in widget payloads; data, not presentation.
pub fn short_window(minutes: Option<u64>) -> String {
    match minutes {
        Some(10_080) => "weekly".into(),
        Some(1_440) => "daily".into(),
        Some(m) if m > 0 && m % 1_440 == 0 => format!("{}d", m / 1_440),
        Some(m) if m > 0 && m % 60 == 0 => format!("{}h", m / 60),
        Some(m) => format!("{m}m"),
        None => "plan".into(),
    }
}

/// The output rate over the chart's span ending at `end_ms`: one point per bar,
/// the column's peak, as a share of the span's peak. A column with no sample
/// stays blank where the samples around it are more than the chart's gap apart;
/// between joined samples it takes the lower of the two, as the chart's line
/// passes there.
fn rate_points(history: &[(i64, f32)], end_ms: i64) -> Vec<Option<f32>> {
    const COLS: usize = 60;
    let samples: Vec<(i64, f32)> = history
        .iter()
        .copied()
        .filter(|(_, v)| v.is_finite())
        .collect();
    let cols = columns(&samples, end_ms - RATE_SPAN_MS, end_ms, COLS, RATE_GAP_MS);
    let mut peaks = vec![None; COLS];
    let mut prev: Option<(usize, f32)> = None;
    for &(c, a, b, breaks) in &cols {
        let v = a.max(b).max(0.0);
        if let Some((pc, pv)) = prev.filter(|&(pc, _)| !breaks && c > pc + 1) {
            peaks[pc + 1..c].fill(Some(pv.min(v)));
        }
        peaks[c] = Some(v);
        prev = Some((c, v));
    }
    let top = peaks.iter().flatten().fold(0f32, |m, &v| m.max(v));
    if top > 0.0 {
        peaks.iter_mut().flatten().for_each(|v| *v /= top);
    }
    peaks
}

/// The latest snapshot is too old to trust, or collection stopped.
pub fn stale(s: Option<&Snapshot>, stopped: bool, now_ms: i64) -> bool {
    stopped || s.is_some_and(|s| now_ms - s.taken_at_ms > STALE_AFTER_MS)
}

/// What VoiceOver says for the menu bar item.
pub fn accessibility_label(s: Option<&Snapshot>, stopped: bool, now_ms: i64) -> String {
    if stale(s, stopped, now_ms) {
        return rust_i18n::t!("menubar.not_updating").to_string();
    }
    let Some(s) = s else {
        return "AgentPulse".into();
    };
    let parts: Vec<String> = [
        (SessionStatus::Waiting, "menubar.access_waiting"),
        (SessionStatus::Active, "menubar.access_active"),
        (SessionStatus::Idle, "menubar.access_idle"),
    ]
    .into_iter()
    .map(|(st, word)| (count(s, st), word))
    .filter(|&(n, _)| n > 0)
    .map(|(n, word)| rust_i18n::t!(word, n = format::integer(n as u64)).to_string())
    .collect();
    if parts.is_empty() {
        rust_i18n::t!("menubar.none_accessibility").to_string()
    } else {
        let sep = rust_i18n::t!("common.list_separator");
        rust_i18n::t!("menubar.accessibility", states = parts.join(sep.as_ref())).to_string()
    }
}

/// Any session is waiting for you, while collection runs.
pub fn waiting(s: Option<&Snapshot>, stopped: bool) -> bool {
    !stopped && s.is_some_and(|s| count(s, SessionStatus::Waiting) > 0)
}

fn count(s: &Snapshot, status: SessionStatus) -> usize {
    s.sessions.iter().filter(|x| x.status == status).count()
}

/// Which poses can animate when motion is enabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pose {
    Still(CatState),
    Loop(CatState),
    Windup,
    Skid,
}

impl Pose {
    pub fn of(cat: &CatAnimator) -> Pose {
        let sprite = cat.sprite().rows();
        let playing = |set: &[Sprite]| set.iter().any(|f| f.rows() == sprite);
        if playing(windup_frames()) {
            Pose::Windup
        } else if playing(skid_frames()) {
            Pose::Skid
        } else {
            match cat.state() {
                s @ (CatState::Running | CatState::Sprinting) => Pose::Loop(s),
                s => Pose::Still(s),
            }
        }
    }

    pub fn animated(self) -> bool {
        !matches!(self, Pose::Still(_))
    }

    /// A moving Touch Bar can be mid-transition while the menu bar already
    /// shows the first frame of the target pose.
    pub fn frame(
        self,
        cat: &CatAnimator,
        runner: SprintRunner,
        animate: bool,
    ) -> (&'static Sprite, SprintRunner) {
        let pose = if animate {
            self
        } else {
            Pose::Still(cat.state())
        };
        match pose {
            Pose::Still(CatState::Sprinting) => (&runner.frames()[0], runner),
            Pose::Still(s) => (&frames(s)[0], SprintRunner::Cat),
            _ => cat.sprite_with_runner(runner),
        }
    }
}

pub struct Icon {
    pub rgba: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

/// Bitmap for a sprite at `SCALE`. Every pose uses the full canvas,
/// where the stationary cat always sits at the same place, so the cat does not
/// move when the pose changes. `stale` fades it; `dot` adds the waiting dot in
/// the top-left corner, clear of the stationary poses and inside the canvas, so
/// the item keeps its width.
pub fn icon(sprite: &Sprite, stale: bool, dot: bool, palette: Option<Palette>) -> Icon {
    let (width, height) = (sprite.width() * SCALE, sprite.height() * SCALE);
    let mut rgba = rasterize(sprite, &palette.unwrap_or(MASK), SCALE);
    if let Some(palette) = palette {
        // Give the coloured outline an edge that reads against either menu bar tone.
        let [r, g, b, _] = palette.outline.map(u32::from);
        let edge = if 299 * r + 587 * g + 114 * b < 128_000 {
            [224, 228, 236, 255]
        } else {
            [25, 28, 34, 255]
        };
        for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (i % width, i / width);
            if pixel[3] == 0
                && [
                    (x.wrapping_sub(1), y),
                    (x + 1, y),
                    (x, y.wrapping_sub(1)),
                    (x, y + 1),
                ]
                .into_iter()
                .any(|(x, y)| sprite.ink(x / SCALE, y / SCALE) == Ink::Outline)
            {
                *pixel = edge;
            }
        }
    }
    if dot {
        // A 7 px disc with a 2 px clear ring, so it stays apart from a running cat's dust.
        let (cx, cy) = (4.0f32, 4.0f32);
        for y in 0..10 {
            for x in 0..10 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let i = (y * width + x) * 4;
                if d <= 3.5 {
                    // Template icons get the system tint. Coloured icons need their own rim.
                    let tone = if palette.is_some() && d > 2.5 { 255 } else { 0 };
                    rgba[i..i + 4].copy_from_slice(&[tone, tone, tone, 255]);
                } else if d <= 5.5 {
                    rgba[i + 3] = 0;
                }
            }
        }
    }
    if stale {
        for a in rgba.iter_mut().skip(3).step_by(4) {
            *a = (*a as f32 * STALE_ALPHA).round() as u8;
        }
    }
    Icon {
        rgba,
        width,
        height,
    }
}

/// The Touch Bar's bitmap: the menu bar icon, but a template (uncoloured) cat
/// becomes the ginger tabby, the website's cat. Runners keep their palette.
pub fn touch_bar_icon(sprite: &Sprite, stale: bool, dot: bool, palette: Option<Palette>) -> Icon {
    let ginger = || Look::default_for(Provider::ClaudeCode).palette();
    icon(sprite, stale, dot, Some(palette.unwrap_or_else(ginger)))
}

/// Writes the exact bitmaps handed to the status item, tinted the way macOS
/// tints a template image: black on a light menu bar, white on a dark one.
/// Also the faded and waiting-dot icons.
#[cfg(feature = "screenshot")]
pub fn preview(dir: &std::path::Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut shots: Vec<(String, &Sprite)> = [
        CatState::Sleeping,
        CatState::Sitting,
        CatState::LookingAround,
    ]
    .into_iter()
    .map(|s| (format!("{s:?}"), &frames(s)[0]))
    .collect();
    shots.push(("Running".into(), &frames(CatState::Running)[0]));
    for (name, set) in [
        ("Sprinting", frames(CatState::Sprinting)),
        ("Windup", windup_frames()),
        ("Skid", skid_frames()),
    ] {
        shots.extend(
            set.iter()
                .enumerate()
                .map(|(i, f)| (format!("{name}-{i}"), f)),
        );
    }
    let mut images: Vec<(String, Icon)> = shots
        .into_iter()
        .map(|(name, sprite)| (name, icon(sprite, false, false, None)))
        .collect();
    let sitting = &frames(CatState::Sitting)[0];
    let looking = &frames(CatState::LookingAround)[0];
    images.push(("Sitting-stale".into(), icon(sitting, true, false, None)));
    images.push(("LookingAround-dot".into(), icon(looking, false, true, None)));
    images.push((
        "LookingAround-dot-stale".into(),
        icon(looking, true, true, None),
    ));
    images.push((
        "Running-dot".into(),
        icon(&frames(CatState::Running)[0], false, true, None),
    ));
    images.push((
        "Sprinting-dot".into(),
        icon(&frames(CatState::Sprinting)[0], false, true, None),
    ));
    const PAD: usize = 4;
    for (name, icon) in images {
        let (w, h) = (icon.width + 2 * PAD, 2 * (icon.height + 2 * PAD));
        let mut rgb = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            // Top half light menu bar, bottom half dark.
            let (bg, ink) = if y < h / 2 {
                (236.0, 0.0)
            } else {
                (40.0, 255.0)
            };
            let iy = (y % (h / 2)).checked_sub(PAD).filter(|&v| v < icon.height);
            for x in 0..w {
                let ix = x.checked_sub(PAD).filter(|&v| v < icon.width);
                let a = match (ix, iy) {
                    (Some(ix), Some(iy)) => {
                        icon.rgba[(iy * icon.width + ix) * 4 + 3] as f32 / 255.0
                    }
                    _ => 0.0,
                };
                let v = (bg + (ink - bg) * a).round() as u8;
                rgb.extend([v, v, v]);
            }
        }
        let file = std::io::BufWriter::new(std::fs::File::create(
            dir.join(format!("{}.png", name.to_lowercase())),
        )?);
        let mut enc = png::Encoder::new(file, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()?.write_image_data(&rgb)?;
    }
    tracing::info!(dir = %dir.display(), "saved menu bar previews");
    Ok(())
}

pub fn status_label(status: SessionStatus) -> String {
    match status {
        SessionStatus::Waiting => rust_i18n::t!("menubar.status_waiting").to_string(),
        SessionStatus::Active => rust_i18n::t!("menubar.status_active").to_string(),
        SessionStatus::Idle => rust_i18n::t!("menubar.status_idle").to_string(),
        SessionStatus::History => rust_i18n::t!("usage.usage").to_string(),
        SessionStatus::Completed => rust_i18n::t!("menubar.status_completed").to_string(),
        SessionStatus::Failed => rust_i18n::t!("menubar.status_failed").to_string(),
    }
}
#[cfg(test)]
mod tests {
    use std::time::Duration;

    use agentpulse_animation::{Look, Motion};
    use agentpulse_core::{Provider, Reading, ResourceUsage, TokenUsage};

    use super::*;

    #[test]
    fn touch_bar_cat_is_ginger_and_runners_keep_their_colours() {
        let ginger = Look::default_for(Provider::ClaudeCode).palette();
        let sitting = &frames(CatState::Sitting)[0];
        assert_eq!(
            touch_bar_icon(sitting, false, false, None).rgba,
            icon(sitting, false, false, Some(ginger)).rgba
        );
        let dog = SprintRunner::Dog.colour(None).unwrap().look().palette();
        let sprint = &frames(CatState::Sprinting)[0];
        assert_eq!(
            touch_bar_icon(sprint, false, false, Some(dog)).rgba,
            icon(sprint, false, false, Some(dog)).rgba
        );
    }

    #[test]
    fn touch_bar_icon_keeps_fade_and_waiting_dot() {
        let ginger = Look::default_for(Provider::ClaudeCode).palette();
        let running = &frames(CatState::Running)[0];
        assert_eq!(
            touch_bar_icon(running, true, true, None).rgba,
            icon(running, true, true, Some(ginger)).rgba
        );
    }

    fn session(status: SessionStatus, path: &str) -> AgentSession {
        AgentSession {
            provider: Provider::ClaudeCode,
            session_id: path.into(),
            project_path: Some(path.into()),
            model: None,
            status,
            started_at_ms: Some(0),
            last_activity_at_ms: None,
            ended_at_ms: None,
            active_ms: 0,
            tokens: TokenUsage::default(),
            cost_usd: Reading::Unavailable,
            unpriced_events: 0,
            output_rate: 0.0,
            process: None,
            resources: Reading::Unavailable,
            recorded_cost: Reading::Unavailable,
        }
    }

    fn snapshot(statuses: &[SessionStatus]) -> Snapshot {
        Snapshot {
            taken_at_ms: 46 * 60_000,
            sessions: statuses
                .iter()
                .enumerate()
                .map(|(i, &st)| session(st, &format!("/work/p{i}")))
                .collect(),
            today_tokens: TokenUsage {
                output: 104_000_000,
                ..TokenUsage::default()
            },
            today_cost_usd: Reading::Estimated(55.55),
            today_unpriced_events: 0,
            output_rate: 28.8,
            rate_history: vec![],
            agents_cpu_percent: None,
            agents_rss_bytes: None,
            system_gpu_percent: Reading::Unavailable,
            indexing: false,
            errors: vec![],
            usage: None,
            limits: Default::default(),
            detail: None,
            cleanup: Default::default(),
        }
    }

    #[test]
    fn overall_cat_follows_the_busiest_agent() {
        use SessionStatus::*;
        let input = |st: &[SessionStatus]| cat_input(Some(&snapshot(st)), false);
        assert_eq!(cat_input(None, false), (None, 0.0, None));
        assert_eq!(input(&[]), (None, 0.0, None));
        assert_eq!(input(&[Completed, Failed]), (None, 0.0, None));
        assert_eq!(input(&[Idle, Completed]), (Some(Idle), 0.0, None));
        assert_eq!(input(&[Idle, Waiting]), (Some(Waiting), 0.0, None));
        assert_eq!(input(&[Idle, Active, Waiting]), (Some(Active), 28.8, None));
        // A stopped collector's last snapshot no longer drives the cat.
        assert_eq!(
            cat_input(Some(&snapshot(&[Active])), true),
            (None, 0.0, None)
        );
    }

    #[test]
    fn overall_cat_cpu_is_the_active_agents_sum() {
        use SessionStatus::*;
        let cpu = |x: &mut AgentSession, c: Option<f32>| {
            x.resources = Reading::Measured(ResourceUsage {
                cpu_percent: c,
                rss_bytes: 1,
                process_count: 1,
            });
        };
        let mut s = snapshot(&[Active, Active, Active, Idle]);
        cpu(&mut s.sessions[0], Some(70.0));
        cpu(&mut s.sessions[1], Some(50.0));
        cpu(&mut s.sessions[2], None); // not yet valid: left out, not counted as 0
        cpu(&mut s.sessions[3], Some(500.0)); // idle: a background build does not count
        assert_eq!(cat_input(Some(&s), false).2, Some(120.0));
        // No Active agent with a reading: unavailable.
        for x in s.sessions.iter_mut().take(2) {
            x.resources = Reading::Unavailable;
        }
        assert_eq!(cat_input(Some(&s), false).2, None);
    }

    #[test]
    fn title_counts_active_agents_and_hides_zero() {
        use SessionStatus::*;
        assert_eq!(title(None, false), "");
        assert_eq!(title(Some(&snapshot(&[Idle, Waiting])), false), "");
        assert_eq!(title(Some(&snapshot(&[Active, Idle, Active])), false), "2");
        assert_eq!(title(Some(&snapshot(&[Active; 99])), false), "99");
        assert_eq!(title(Some(&snapshot(&[Active; 100])), false), "99+");
        assert_eq!(title(Some(&snapshot(&[Active, Active])), true), "");
    }

    /// Each row as the menu shows it, a panel on one line.
    fn dump(rows: &[MenuRow]) -> Vec<String> {
        rows.iter()
            .map(|row| match row {
                MenuRow::Separator => "---".into(),
                MenuRow::Panel(p) => {
                    let chart = p.chart.as_ref().map_or("", |_| " <chart>");
                    format!("[{}] {}{chart}", p.symbol, p.spoken())
                }
                MenuRow::Line(l) => format!(
                    "{} | {} | {} -> {:?}",
                    l.text,
                    l.subtitle.as_deref().unwrap_or_default(),
                    l.trailing.as_deref().unwrap_or_default(),
                    l.action.as_ref().unwrap()
                ),
            })
            .collect()
    }

    fn rows(s: Option<&Snapshot>, stopped: bool, now_ms: i64) -> Vec<String> {
        dump(&lines(s, stopped, now_ms, &Looks::default(), &[]))
    }

    #[test]
    fn menu_rows() {
        use SessionStatus::*;
        let mut s = snapshot(&[Active, Idle, Waiting, Idle, Idle, Idle, Completed]);
        s.agents_cpu_percent = Some(43.4);
        let now = s.taken_at_ms + 3_000;
        assert_eq!(
            rows(Some(&s), false, now),
            [
                "[pawprint] 1 active · 1 waiting · 4 idle, Updated just now",
                // Waiting first, then the snapshot's order; capped at five.
                "p2 | Claude Code · Waiting | 46m 00s -> OpenSession(\"claude-code//work/p2\")",
                "p0 | Claude Code · Active | 46m 00s -> OpenSession(\"claude-code//work/p0\")",
                "p1 | Claude Code · Idle | 46m 00s -> OpenSession(\"claude-code//work/p1\")",
                "p3 | Claude Code · Idle | 46m 00s -> OpenSession(\"claude-code//work/p3\")",
                "p4 | Claude Code · Idle | 46m 00s -> OpenSession(\"claude-code//work/p4\")",
                "---",
                "[dollarsign.circle] Est. cost today ≈ $55.55, Tokens today 104M",
                "---",
                "[waveform.path.ecg] Output 28.8 tok/s <chart>",
                "---",
                "[cpu] All agents: CPU 43%, Memory —",
            ]
        );
        let mut s = snapshot(&[Completed]);
        s.today_cost_usd = Reading::Unavailable;
        let now = s.taken_at_ms + 125_000;
        let none = rows(Some(&s), false, now);
        assert_eq!(none[0], "[moon.zzz] No agents running, Updated 2 min ago");
        assert_eq!(
            none[2],
            "[dollarsign.circle] Est. cost today —, Tokens today 104M"
        );
        assert_eq!(none.len(), 5, "no CPU panel without a live process");
        let stopped = "[exclamationmark.triangle] Data collection stopped";
        assert_eq!(
            rows(Some(&s), true, now)[0],
            format!("{stopped}, Updated 2 min ago")
        );
        assert_eq!(rows(None, false, 0), ["[hourglass] Reading agent data…"]);
        assert_eq!(rows(None, true, 0), [stopped]);
    }

    #[test]
    fn sessions_keep_their_places_while_the_menu_is_open() {
        use SessionStatus::*;
        let mut s = snapshot(&[Active, Active, Idle]);
        let looks = Looks::default();
        let show = |s: &Snapshot, open: &[MenuRow]| lines(Some(s), false, 0, &looks, open);
        let names = |rows: &[MenuRow]| -> Vec<String> {
            let name = |r: &MenuRow| match r {
                MenuRow::Line(l) => Some(l.text.clone()),
                _ => None,
            };
            rows.iter().filter_map(name).collect()
        };
        let open = show(&s, &[]);
        assert_eq!(names(&open), ["p0", "p1", "p2"]);
        // p1 writes, p2 starts waiting, and a new session comes first.
        s.sessions.swap(0, 1);
        s.sessions[2].status = Waiting;
        s.sessions.insert(0, session(Active, "/work/new"));
        assert_eq!(names(&show(&s, &open)), ["p0", "p1", "p2", "new"]);
        assert_eq!(names(&show(&s, &[])), ["p2", "new", "p1", "p0"]);
    }

    #[test]
    fn long_project_names_are_cut() {
        assert_eq!(truncate("agentpulse"), "agentpulse");
        assert_eq!(
            truncate("a-very-long-project-name-indeed"),
            "a-very-long-project-nam…"
        );
    }

    #[test]
    fn session_tiles_differ_by_state_and_have_round_corners() {
        use SessionStatus::*;
        let look = Look::default_for(Provider::ClaudeCode);
        let [active, waiting, idle] = [Active, Waiting, Idle].map(|s| session_tile(s, look));
        assert_eq!((active.width, active.height), (80, 48));
        assert_eq!(active.rgba.len(), 80 * 48 * 4);
        assert!(active != waiting && waiting != idle && active != idle);
        assert_eq!(active.rgba[3], 0, "clear corner");
        assert_eq!(active.rgba[40 * 4 + 3], 255, "opaque top edge");
        let body = look.palette().body;
        assert!(idle.rgba.as_chunks::<4>().0.contains(&body), "the cat");
    }

    #[test]
    fn the_item_tells_voiceover_its_state() {
        use SessionStatus::*;
        let s = snapshot(&[Active, Waiting, Active, Completed]);
        let now = s.taken_at_ms;
        assert_eq!(
            accessibility_label(Some(&s), false, now),
            "AgentPulse, 1 waiting, 2 active"
        );
        assert_eq!(
            accessibility_label(Some(&snapshot(&[Completed])), false, now),
            "AgentPulse, no agents running"
        );
        assert_eq!(accessibility_label(None, false, now), "AgentPulse");
        assert_eq!(
            accessibility_label(Some(&s), true, now),
            "AgentPulse, not updating"
        );
        assert_eq!(
            accessibility_label(Some(&s), false, now + STALE_AFTER_MS + 1),
            "AgentPulse, not updating"
        );
    }

    #[test]
    fn freshness_counts_up_from_the_snapshot() {
        assert_eq!(updated(0), "Updated just now");
        assert_eq!(updated(14_999), "Updated just now");
        assert_eq!(updated(15_000), "Updated 15 s ago");
        assert_eq!(updated(59_999), "Updated 59 s ago");
        assert_eq!(updated(60_000), "Updated 1 min ago");
        assert_eq!(updated(59 * 60_000), "Updated 59 min ago");
        assert_eq!(updated(3 * 3_600_000), "Updated 3 h ago");
        // A clock that went back reads as fresh, not as a negative age.
        assert_eq!(updated(-5_000), "Updated just now");
    }

    #[test]
    fn limit_rows() {
        let now = 1_800_000_000_000;
        let window = |minutes, pct, resets_in_s: Option<i64>| RateWindow {
            used_percent: pct,
            window_minutes: Some(minutes),
            resets_at_s: resets_in_s.map(|d| now / 1000 + d),
        };
        let mut s = snapshot(&[]);
        s.limits.insert(
            Provider::Codex,
            RateLimits {
                ts_ms: now,
                plan_type: Some("plus".into()),
                primary: Some(window(300, 62.4, Some(72 * 60))),
                secondary: Some(window(10_080, 15.0, Some(-1))),
            },
        );
        assert_eq!(
            rows(Some(&s), false, now)[5..],
            [
                "---",
                "[gauge.with.dots.needle.50percent] Codex, \
                 5h · resets in 1h 12m 62% used, weekly Out of date",
            ]
        );
        let shown = |w: &RateWindow| {
            let r = limit_row(Provider::Codex, w, now);
            (r.label, r.value, r.meter.unwrap())
        };
        let (label, value, (share, normal)) = shown(&window(90, 3.0, None));
        assert_eq!((&*label, &*value, share), ("90m", "3% used", 0.03));
        // The colour warns as the Usage screen's bar does; out of date is muted.
        let near = shown(&window(300, 80.0, Some(60))).2.1;
        let full = shown(&window(300, 95.0, Some(60))).2.1;
        let stale = shown(&window(300, 95.0, Some(-1))).2.1;
        assert!(normal != near && near != full && full != stale && stale != normal);
        // Claude Code's panel comes first, in the same form.
        let claude = RateLimits {
            ts_ms: now,
            plan_type: None,
            primary: Some(window(300, 10.0, Some(600))),
            secondary: Some(window(10_080, 80.0, Some(86_400))),
        };
        let mut both = s.clone();
        both.limits.insert(Provider::ClaudeCode, claude);
        assert_eq!(
            rows(Some(&both), false, now)[6],
            "[gauge.with.dots.needle.50percent] Claude Code, \
             5h · resets in 10m 00s 10% used, weekly · resets in 1d 00h 80% used"
        );
        // The header shows the fullest current window, never an out-of-date one.
        let (p, _, w) = tightest_limit(&both.limits, now).unwrap();
        assert_eq!((p, w.used_percent), (Provider::ClaudeCode, 80.0));
        let (p, _, w) = tightest_limit(&s.limits, now).unwrap();
        assert_eq!((p, w.used_percent), (Provider::Codex, 62.4));
        // A reading over an hour old says when it was taken.
        s.limits.get_mut(&Provider::Codex).unwrap().ts_ms = now - 3_600_001;
        let at = format::start_time(now - 3_600_001, now);
        assert!(rows(Some(&s), false, now)[6].ends_with(&format!(", as of {at}")));
        assert_eq!(
            as_of(now - 3_600_000, now),
            None,
            "an hour exactly is recent"
        );
        // No reading: no panel.
        assert_eq!(rows(Some(&snapshot(&[])), false, now).len(), 5);
    }

    #[test]
    fn rate_points_leave_gaps_blank_and_keep_zero() {
        // One sample a second; nothing from 40 s to 80 s (the Mac slept); zero for the first 10 s.
        let history: Vec<(i64, f32)> = (0..120)
            .filter(|i| !(40..80).contains(i))
            .map(|i| (i * 1000, if i < 10 { 0.0 } else { 10.0 }))
            .chain([(5_500, f32::NAN)])
            .collect();
        let points = rate_points(&history, 119_000);
        assert_eq!(points.len(), 60);
        assert_eq!(points[1], Some(0.0), "measured zero");
        assert_eq!(points[59], Some(1.0), "the peak fills the height");
        assert!(points[22..38].iter().all(|p| p.is_none()), "{points:?}");
        assert!(
            points[..19]
                .iter()
                .chain(&points[42..])
                .all(|p| p.is_some())
        );
        // 5 s samples (no live agent) leave no holes: joined samples carry across.
        let sparse: Vec<(i64, f32)> = (-1..24).map(|i| (i * 5_000, 4.0)).collect();
        assert!(rate_points(&sparse, 115_000).iter().all(|p| p.is_some()));
        // No history: nothing drawn.
        assert!(rate_points(&[], 0).iter().all(|p| p.is_none()));
    }

    #[test]
    fn icon_fades_when_stale_and_shows_the_waiting_dot() {
        use SessionStatus::*;
        let sprite = &frames(CatState::LookingAround)[0];
        let plain = icon(sprite, false, false, None);
        let faded = icon(sprite, true, false, None);
        let max = |i: &Icon| i.rgba.iter().skip(3).step_by(4).copied().max().unwrap();
        assert_eq!((max(&plain), max(&faded)), (255, 115));
        assert_eq!((faded.width, faded.height), (plain.width, plain.height));
        let dot = icon(sprite, false, true, None);
        let a = |i: &Icon, x: usize, y: usize| i.rgba[(y * i.width + x) * 4 + 3];
        assert_eq!(
            (a(&plain, 4, 4), a(&dot, 4, 4)),
            (0, 255),
            "dot in the corner"
        );
        assert_eq!(a(&dot, 9, 4), 0, "clear ring around it");
        assert_eq!((dot.width, dot.height), (64, 32), "same canvas, same width");
        // Outside the dot's corner the cat is untouched.
        let corner = |i: usize| (i / 4) % 64 < 10 && (i / 4) / 64 < 10;
        assert!(
            plain
                .rgba
                .iter()
                .zip(&dot.rgba)
                .enumerate()
                .all(|(i, (p, d))| corner(i) || p == d)
        );

        let s = snapshot(&[Active, Waiting]);
        let now = s.taken_at_ms;
        assert!(waiting(Some(&s), false));
        assert!(!waiting(Some(&s), true), "stopped: the counts are stale");
        assert!(!waiting(Some(&snapshot(&[Active])), false));
        assert!(!stale(Some(&s), false, now + STALE_AFTER_MS));
        assert!(stale(Some(&s), false, now + STALE_AFTER_MS + 1));
        assert!(stale(Some(&s), true, now));
        assert!(!stale(None, false, now), "no data yet is not stale data");
    }

    #[test]
    fn sprint_runner_palette_changes_the_menu_bar_bitmap() {
        let runner = agentpulse_animation::SprintRunner::Dog;
        let sprite = &runner.frames()[0];
        let cream = runner.colour(Some("cream")).unwrap().look().palette();
        let black = runner.colour(Some("black")).unwrap().look().palette();
        let cream_icon = icon(sprite, false, false, Some(cream));
        let black_icon = icon(sprite, false, false, Some(black));
        assert_eq!((cream_icon.width, cream_icon.height), (64, 32));
        assert_ne!(cream_icon.rgba, black_icon.rgba);
        assert!(cream_icon.rgba.as_chunks::<4>().0.contains(&cream.body));
        assert!(black_icon.rgba.as_chunks::<4>().0.contains(&black.body));
    }

    #[test]
    fn coloured_sprint_has_a_two_tone_waiting_dot_and_contrast_edge() {
        let runner = agentpulse_animation::SprintRunner::Dog;
        let sprite = &runner.frames()[0];
        let palette = runner.colour(None).unwrap().look().palette();
        let plain = rasterize(sprite, &palette, SCALE);
        let edged = icon(sprite, false, false, Some(palette));
        let waiting = icon(sprite, false, true, Some(palette));
        let pixel = |x, y| waiting.rgba.as_chunks::<4>().0[y * waiting.width + x];
        assert_eq!(pixel(4, 4), [0, 0, 0, 255]);
        assert_eq!(pixel(1, 4), [255, 255, 255, 255]);
        assert_eq!(pixel(9, 4)[3], 0);
        assert!(
            (0..edged.rgba.len())
                .step_by(4)
                .any(|i| { plain[i + 3] == 0 && edged.rgba[i + 3] != 0 && edged.rgba[i] >= 200 })
        );
    }

    #[test]
    fn icon_is_a_full_canvas_template_mask() {
        let still = icon(&frames(CatState::Sitting)[0], false, false, None);
        assert_eq!((still.width, still.height), (64, 32));
        assert_eq!(still.rgba.len(), still.width * still.height * 4);
        // Only black, with the eye cut out and dust faint.
        let px = |i: &Icon| i.rgba.as_chunks::<4>().0.to_vec();
        assert!(px(&still).iter().all(|p| p[..3] == [0, 0, 0]));
        assert!(px(&still).iter().any(|p| p[3] == 255));
        let sprint = icon(&frames(CatState::Sprinting)[0], false, false, None);
        assert_eq!((sprint.width, sprint.height), (64, 32));
        assert!(px(&sprint).iter().any(|p| p[3] == 115));
    }

    #[test]
    fn menu_bar_stays_still_but_follows_sprints() {
        let motion = Motion {
            enabled: true,
            speed: 1.5,
        };
        let still = crate::settings::Animation::default().icon_motion(motion, false);
        let mut cat = CatAnimator::new();
        cat.set_input(Some(SessionStatus::Active), 0.0, None);
        cat.tick(Duration::from_millis(200), still);
        assert_eq!(cat.next_frame_in(still), None);
        assert_eq!(cat.sprite().rows(), frames(CatState::Running)[0].rows());
        cat.set_input(Some(SessionStatus::Active), 100.0, None);
        assert!(cat.next_frame_in(still).is_some());
        cat.tick(Duration::from_secs(2), still);
        assert_eq!(cat.sprite().rows(), frames(CatState::Sprinting)[0].rows());
        assert_eq!(cat.next_frame_in(still), None);
        cat.set_input(Some(SessionStatus::Waiting), 0.0, None);
        cat.tick(Duration::ZERO, still);
        assert_eq!(Pose::of(&cat), Pose::Still(CatState::LookingAround));
    }

    #[test]
    fn menu_bar_opt_in_uses_live_speed_and_respects_disabled_motion() {
        let live = Motion {
            enabled: true,
            speed: 0.5,
        };
        let disabled = Motion {
            enabled: false,
            ..live
        };
        let mut animation = crate::settings::Animation::default();
        let mut cat = CatAnimator::new();
        cat.set_input(Some(SessionStatus::Active), 0.0, None);
        animation.menu_bar = true;
        assert_eq!(animation.icon_motion(disabled, false), disabled);
        let moving = animation.icon_motion(live, false);
        assert_eq!(moving, live);
        cat.tick(Duration::from_millis(400), moving);
        assert_ne!(cat.sprite().rows(), frames(CatState::Running)[0].rows());
        animation.menu_bar = false;
        let still = animation.icon_motion(live, false);
        cat.tick(Duration::ZERO, still);
        assert_eq!(cat.sprite().rows(), frames(CatState::Running)[0].rows());
        assert_eq!(cat.next_frame_in(still), None);
    }

    #[test]
    fn menu_bar_skips_touch_bar_transitions() {
        let animation = crate::settings::Animation::default();
        let live = Motion {
            enabled: true,
            speed: 1.0,
        };
        let motion = animation.icon_motion(live, true);
        assert_eq!(motion, live);
        let mut cat = CatAnimator::new();
        cat.set_input(Some(SessionStatus::Active), 100.0, None);
        for _ in 0..20 {
            cat.tick(Duration::from_millis(50), motion);
            if Pose::of(&cat) == Pose::Windup {
                break;
            }
        }
        let pose = Pose::of(&cat);
        assert_eq!(pose, Pose::Windup);
        let dog = SprintRunner::Dog;
        assert_eq!(
            pose.frame(&cat, dog, false).0.rows(),
            dog.frames()[0].rows()
        );
        assert_eq!(pose.frame(&cat, dog, true).1, SprintRunner::Cat);
        cat.set_input(Some(SessionStatus::Idle), 0.0, None);
        cat.tick(Duration::ZERO, motion);
        let pose = Pose::of(&cat);
        assert_eq!(pose, Pose::Skid);
        assert_eq!(
            pose.frame(&cat, dog, false).0.rows(),
            frames(CatState::Sitting)[0].rows()
        );
    }

    #[test]
    fn only_moving_poses_animate() {
        let motion = Motion {
            enabled: true,
            speed: 1.0,
        };
        let mut cat = CatAnimator::new();
        assert_eq!(Pose::of(&cat), Pose::Still(CatState::Sleeping));
        cat.set_input(Some(SessionStatus::Active), 100.0, None);
        cat.tick(Duration::from_millis(1), motion);
        assert_eq!(Pose::of(&cat), Pose::Loop(CatState::Running));
        // Step like the timer does until the smoothed rate crosses the sprint threshold.
        for _ in 0..200 {
            if Pose::of(&cat) != Pose::Loop(CatState::Running) {
                break;
            }
            cat.tick(Duration::from_millis(50), motion);
        }
        assert_eq!(Pose::of(&cat), Pose::Windup);
        cat.tick(Duration::from_secs(1), motion);
        assert_eq!(Pose::of(&cat), Pose::Loop(CatState::Sprinting));
        cat.set_input(Some(SessionStatus::Idle), 0.0, None);
        cat.tick(Duration::from_millis(1), motion);
        assert_eq!(Pose::of(&cat), Pose::Skid);
        assert!(Pose::Skid.animated());
        cat.tick(Duration::from_secs(1), motion);
        let pose = Pose::of(&cat);
        assert_eq!(pose, Pose::Still(CatState::Sitting));
        assert!(!pose.animated());
        assert_eq!(
            pose.frame(&cat, SprintRunner::Cat, true).0.rows(),
            frames(CatState::Sitting)[0].rows()
        );
    }
}
