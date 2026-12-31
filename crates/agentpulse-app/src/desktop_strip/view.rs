//! The strip's content: the ledge (and in Full the studio), one cat per live
//! session, the HUD, and a cat's popover.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use agentpulse_animation::Look;
use agentpulse_platform_macos::strip_window::{StripNsWindow, StripWatch};
use gpui::{
    Bounds, Context, Entity, FontWeight, Pixels, Role, SharedString, Subscription, Task, Window,
    canvas, div, fill, point, prelude::*, px, rgb, size,
};

use super::sprites::{CELL_H, CELL_W, runs};
use super::{Pose, StripMode, macos_window, tick_interval};
use crate::collector::Snapshot;
use crate::format;
use crate::hub::Hub;
use crate::menubar::session_id;
use crate::ui::{BADGE_INK, Theme, runs_canvas};

const LEDGE: f32 = 24.;
/// Full mode's studio wall above the ledge; the rest of the window is sky.
const STUDIO: f32 = 112.;
const EDGE: f32 = 16.;
const GAP: f32 = 8.;
const PILL_W: f32 = 348.;
const PILL_H: f32 = 24.;
const BOX_W: f32 = 268.;
const POP_W: f32 = 252.;
const POP_H: f32 = 70.;
/// Full mode's server rack, left of the cats.
const RACK_W: f32 = 28.;
/// The most rows the HUD box lists.
const HUD_ROWS: usize = 5;
const MONO: &str = "Menlo";
const FONT_SIZE: f32 = 11.;

const INK: u32 = 0x121114;
const BRICK: u32 = 0x1c1a21;
const MORTAR: u32 = 0x0b0a0d;
const PAPER: u32 = 0xf2efe6;
const MUTED: u32 = 0xa9a3b5;
const GRASS: u32 = 0x3fae4a;
const GRASS_DARK: u32 = 0x2c8a37;
const WOOD: u32 = 0x8b5a2b;
const WOOD_DARK: u32 = 0x5c3a1a;
const LED_ON: u32 = 0x5cff7a;
const LED_WARM: u32 = 0xffb84c;

fn tag_colour(p: Pose) -> u32 {
    match p {
        Pose::Type => 0x5cff7a,
        Pose::Sprint => 0x3ce0ff,
        Pose::Wait => 0xff3c8e,
        Pose::Sleep => 0xcfe3ff,
    }
}

/// What the strip shows of one live session.
struct Cat {
    id: String,
    look: Look,
    pose: Pose,
    name: String,
    model: Option<String>,
    tokens: u64,
    cost: agentpulse_core::Reading<f64>,
    unpriced: u64,
    cpu: Option<f32>,
    rss: Option<u64>,
}

/// The HUD's totals.
struct Today {
    tokens: u64,
    cost: agentpulse_core::Reading<f64>,
    unpriced: u64,
}

impl Today {
    // Keep complete totals in one text run, including their original rounding
    // and truncation. Only mixed amounts need a separate, fixed-width suffix.
    fn hud_line(&self, boxed: bool, mut text: String) -> (String, Option<String>) {
        let cost = format::compact_cost(self.cost, self.unpriced);
        if self.unpriced > 0 {
            return (text, cost);
        }
        if let Some(cost) = cost {
            text.push_str(if boxed { " " } else { " · " });
            text.push_str(&cost);
        }
        (text, None)
    }

    fn label(&self) -> String {
        format::cost_label_with_title(
            rust_i18n::t!("strip.label").to_string(),
            self.cost,
            self.unpriced,
            "menubar.cost",
        )
    }
}

fn pill_text(cats: &[Cat], tokens: String) -> String {
    let work = cats
        .iter()
        .filter(|c| matches!(c.pose, Pose::Type | Pose::Sprint))
        .count();
    let wait = cats.iter().filter(|c| c.pose == Pose::Wait).count();
    format!(
        "{} · {} · {}",
        rust_i18n::t!("strip.hud_work", count = format::integer(work as u64)),
        rust_i18n::t!("strip.hud_wait", count = format::integer(wait as u64)),
        tokens
    )
}

/// Size the entire mixed line before placing cats, popovers and hit targets.
/// Preserve the original bounds for complete and unavailable amounts.
fn hud_width(
    boxed: bool,
    text: &str,
    cost: Option<&str>,
    unpriced: u64,
    measure: impl FnOnce(String) -> f32,
) -> f32 {
    let min = if boxed { BOX_W } else { PILL_W };
    let Some(cost) = cost.filter(|_| unpriced > 0) else {
        return min;
    };
    // Both borders, panel padding, total padding (box only) and button padding.
    let (line, padding) = if boxed {
        (
            format!("{}{text} {cost}[_][-]", rust_i18n::t!("strip.today")),
            4. + 8. + 8. + 12.,
        )
    } else {
        (format!("{text} · {cost}[+]"), 4. + 12. + 6.)
    };
    // Separate flex children round their widths independently.
    min.max(measure(line).ceil() + padding + 3.)
}

pub struct StripView {
    hub: Entity<Hub>,
    /// Screenshots set the mode; otherwise it is the settings'.
    forced: Option<StripMode>,
    frame: usize,
    interval: Option<Duration>,
    ticker: Option<Task<()>>,
    hovered: Option<String>,
    pinned: Option<String>,
    /// What takes the mouse, in window points; the sky around it lets clicks through.
    hits: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    /// None if GPUI's handle is not AppKit's; the strip then stays where GPUI put it.
    ns: Option<Rc<StripNsWindow>>,
    _watch: Option<StripWatch>,
    _hub: Subscription,
    _screens: Task<()>,
}

impl StripView {
    pub fn new(
        hub: Entity<Hub>,
        forced: Option<StripMode>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let observe = cx.observe(&hub, |v, _, cx| {
            v.schedule(cx);
            cx.notify();
        });
        let hits = Rc::new(RefCell::new(Vec::<Bounds<Pixels>>::new()));
        let (tx, rx) = async_channel::unbounded::<()>();
        let ns = macos_window::ns_window(window).map(Rc::new);
        // Screenshots draw offscreen: no click-through, no screen watching.
        let watch = ns.as_ref().filter(|_| forced.is_none()).map(|ns| {
            let hits = hits.clone();
            StripWatch::new(
                ns,
                Box::new(move || {
                    tx.try_send(()).ok();
                }),
                Box::new(move |x, y| {
                    let p = point(px(x as f32), px(y as f32));
                    hits.borrow().iter().any(|b| b.contains(&p))
                }),
            )
        });
        let screens = cx.spawn(async move |this, cx| {
            while rx.recv().await.is_ok() {
                if this.update(cx, |v, cx| v.place(cx)).is_err() {
                    return;
                }
            }
        });
        let mut view = StripView {
            hub,
            forced,
            frame: 0,
            interval: None,
            ticker: None,
            hovered: None,
            pinned: None,
            hits,
            ns,
            _watch: watch,
            _hub: observe,
            _screens: screens,
        };
        view.place(cx);
        view.schedule(cx);
        view
    }

    fn mode(&self, cx: &gpui::App) -> StripMode {
        self.forced
            .unwrap_or_else(|| self.hub.read(cx).settings.strip().mode)
    }

    /// Re-applies level and anchoring, for a mode, pin or screen change.
    pub fn place(&mut self, cx: &mut Context<Self>) {
        let (mode, pin) = (self.mode(cx), self.hub.read(cx).settings.strip().pin);
        let Some(ns) = self.ns.clone() else { return };
        // On the next turn of the loop, as GPUI's own resize does: AppKit reports
        // the new size from inside `setFrame`, which must not land in an update.
        cx.spawn(async move |_, _| macos_window::place(&ns, mode, pin))
            .detach();
        cx.notify();
    }

    /// One timer at the busiest cat's pace; none while nothing moves.
    fn schedule(&mut self, cx: &mut Context<Self>) {
        let hub = self.hub.read(cx);
        let interval = hub
            .motion
            .enabled
            .then(|| tick_interval(live(hub.snapshot.as_ref()).map(|(_, p)| p)))
            .flatten();
        if interval == self.interval {
            return;
        }
        self.interval = interval;
        if interval.is_none() {
            // Reduce Motion or no cats: hold the first frame.
            self.frame = 0;
        }
        self.ticker = interval.map(|every| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(every).await;
                    let ticked = this.update(cx, |v, cx| {
                        v.frame = v.frame.wrapping_add(1);
                        cx.notify();
                    });
                    if ticked.is_err() {
                        return;
                    }
                }
            })
        });
    }

    fn set_strip(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut super::Strip) + 'static) {
        self.hub.update(cx, |h, cx| h.update_strip(f, cx));
    }

    /// Pins the first cat's popover, for screenshots.
    #[cfg(feature = "screenshot")]
    pub fn pin_first(&mut self, cx: &mut Context<Self>) {
        self.pinned = self.cats(cx).0.first().map(|c| c.id.clone());
        cx.notify();
    }

    fn cats(&self, cx: &gpui::App) -> (Vec<Cat>, Today) {
        let hub = self.hub.read(cx);
        #[allow(unused_mut)]
        let (mut cats, today) = Self::strip_data(hub.snapshot.as_ref(), &hub.settings.looks());
        #[cfg(feature = "screenshot")]
        if self.forced.is_some() && cats.is_empty() {
            cats = fixture();
        }
        (cats, today)
    }

    fn strip_data(s: Option<&Snapshot>, looks: &crate::settings::Looks) -> (Vec<Cat>, Today) {
        // Each cat keeps its spot: the snapshot's newest-activity order would swap
        // busy cats on every update, under the pointer.
        let mut sessions: Vec<_> = live(s).collect();
        sessions.sort_by(|(a, _), (b, _)| {
            (a.started_at_ms, &a.session_id).cmp(&(b.started_at_ms, &b.session_id))
        });
        let cats = sessions
            .into_iter()
            .map(|(x, pose)| Cat {
                id: session_id(x),
                look: looks.get(x.provider),
                pose,
                name: format::project_name(x.project_path.as_deref()).to_string(),
                model: x.model.clone(),
                tokens: x.tokens.total(),
                cost: x.cost_usd,
                unpriced: x.unpriced_events,
                cpu: x.resources.value().and_then(|r| r.cpu_percent),
                rss: x.resources.value().map(|r| r.rss_bytes),
            })
            .collect();
        let today = Today {
            tokens: s.map_or(0, |s| s.today_tokens.total()),
            cost: s.map_or(agentpulse_core::Reading::Unavailable, |s| s.today_cost_usd),
            unpriced: s.map_or(0, |s| s.today_unpriced_events),
        };
        (cats, today)
    }
}

/// Live sessions and their poses, in the snapshot's order (newest activity first).
fn live(s: Option<&Snapshot>) -> impl Iterator<Item = (&agentpulse_core::AgentSession, Pose)> + '_ {
    s.into_iter()
        .flat_map(|s| &s.sessions)
        .filter_map(|x| Some((x, Pose::of(x)?)))
}

impl Render for StripView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.mode(cx);
        let strip = self.hub.read(cx).settings.strip();
        let full = mode == StripMode::Full;
        let (cats, today) = self.cats(cx);
        let size_ = window.viewport_size();
        let (w, h) = (f32::from(size_.width), f32::from(size_.height));
        let scale = if full { 2. } else { 1. };
        let wall_top = h - LEDGE - if full { STUDIO } else { 0. };
        let boxed = full && strip.hud_expanded;
        let tokens = format::tokens(today.tokens);
        let text = if boxed {
            tokens
        } else {
            pill_text(&cats, tokens)
        };
        let (text, cost) = today.hud_line(boxed, text);
        let width = hud_width(boxed, &text, cost.as_deref(), today.unpriced, |line| {
            let run = gpui::TextRun {
                len: line.len(),
                font: gpui::font(MONO).bold(),
                ..Default::default()
            };
            window
                .text_system()
                .shape_line(line.into(), px(FONT_SIZE), &[run], None)
                .width
                .into()
        });
        let hud = if boxed {
            Bounds::new(
                point(px(w - EDGE - width), px(wall_top + 6.)),
                size(px(width), px(STUDIO - 12.)),
            )
        } else {
            let y = if full {
                wall_top + 8.
            } else {
                (h - LEDGE - PILL_H) / 2.
            };
            Bounds::new(
                point(px(w - EDGE - width), px(y)),
                size(px(width), px(PILL_H)),
            )
        };
        let hud_left = f32::from(hud.origin.x);
        let cells = cat_cells(full, h, hud_left, cats.len());
        let placed: Vec<(Bounds<Pixels>, &Cat)> = cells.iter().copied().zip(&cats).collect();
        let shown = self.pinned.as_ref().or(self.hovered.as_ref());
        let popover = placed
            .iter()
            .find(|(_, c)| Some(&c.id) == shown)
            .map(|&(b, cat)| (popover_at(full, b, &cells, hud_left), cat));
        let selected = popover.map(|(_, c)| c.id.clone());

        // What takes the mouse; everything else is sky that clicks pass through.
        let mut hits = vec![Bounds::new(
            point(px(0.), px(wall_top)),
            size(px(w), px(h - wall_top)),
        )];
        hits.extend(placed.iter().map(|(b, _)| *b));
        hits.push(hud);
        hits.extend(popover.map(|(b, _)| b));
        *self.hits.borrow_mut() = hits;

        let frame = self.frame;
        let backdrop = canvas(
            |_, _, _| {},
            move |b, _, window, _| paint_backdrop(b, full, wall_top, frame, window),
        )
        .absolute()
        .size_full();

        div()
            .id("desktop-strip")
            .role(Role::Group)
            .aria_label(today.label())
            .size_full()
            .relative()
            .font_family(MONO)
            .text_size(px(FONT_SIZE))
            // A header and HUD_ROWS rows fit the box at this height.
            .line_height(px(14.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(PAPER))
            .child(backdrop)
            .children(placed.iter().map(|&(b, cat)| {
                // Full's popover sits right above its cat; Slim's is off to the side.
                let on = !full && selected.as_ref() == Some(&cat.id);
                self.cat(b, cat, scale, on, cx)
            }))
            .child(if boxed {
                self.hud_box(hud, &cats, text, cost, cx).into_any_element()
            } else {
                self.hud_pill(hud, text, cost, full, cx).into_any_element()
            })
            .children(popover.map(|(b, cat)| self.popover(b, cat, cx)))
    }
}

/// Each cat's cell, left to right on the ledge, as many as fit left of the HUD.
/// Slim keeps a popover's width free after the last cat, since it has no room above them.
fn cat_cells(full: bool, h: f32, hud_left: f32, n: usize) -> Vec<Bounds<Pixels>> {
    let scale = if full { 2. } else { 1. };
    let (cell_w, cell_h) = (CELL_W as f32 * scale, CELL_H as f32 * scale);
    let first = EDGE + if full { RACK_W + GAP } else { 0. };
    let reserved = if full { 0. } else { POP_W + GAP };
    // Full's popover needs its width left of the HUD; no room, no cats (narrower than any Mac screen).
    if full && hud_left - GAP - POP_W < 4. {
        return Vec::new();
    }
    // Cats GAP apart and GAP clear of the HUD (or the popover's slot).
    let fits = ((hud_left - reserved - first) / (cell_w + GAP)).max(0.) as usize;
    (0..n.min(fits))
        .map(|i| {
            Bounds::new(
                point(
                    px(first + i as f32 * (cell_w + GAP)),
                    px(h - LEDGE - cell_h),
                ),
                size(px(cell_w), px(cell_h)),
            )
        })
        .collect()
}

/// Where `cat`'s popover goes without covering any cat or the HUD: in Full above
/// the cat, on the studio wall; in Slim in the slot after the last cat.
fn popover_at(
    full: bool,
    cat: Bounds<Pixels>,
    cells: &[Bounds<Pixels>],
    hud_left: f32,
) -> Bounds<Pixels> {
    let (x, y) = if full {
        let x = f32::from(cat.origin.x).min(hud_left - GAP - POP_W).max(4.);
        (x, f32::from(cat.origin.y) - 4. - POP_H)
    } else {
        let end = cells.last().map_or(EDGE, |c| f32::from(c.right()) + GAP);
        // Slim is barely taller than the popover: it sits 4 pt above the window's
        // bottom (the ledge's, under the cats' feet), over the ledge.
        (end, f32::from(cat.bottom()) + LEDGE - 4. - POP_H)
    };
    Bounds::new(point(px(x), px(y)), size(px(POP_W), px(POP_H)))
}

/// Positioned at `b` in the window.
fn at(b: Bounds<Pixels>) -> gpui::Div {
    div()
        .absolute()
        .left(b.origin.x)
        .top(b.origin.y)
        .w(b.size.width)
        .h(b.size.height)
}

/// An 8-bit box: flat fill, a 2 pt square border.
fn panel(b: Bounds<Pixels>) -> gpui::Div {
    at(b).bg(rgb(INK)).border_2().border_color(rgb(PAPER))
}

fn button(id: &'static str, text: &str, label: String) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .px(px(3.))
        .text_color(rgb(PAPER))
        .hover(|s| s.bg(rgb(PAPER)).text_color(rgb(INK)))
        .child(text.to_string())
}

impl StripView {
    fn cat(
        &self,
        b: Bounds<Pixels>,
        cat: &Cat,
        scale: f32,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = cat.id.clone();
        let (hover_id, click_id) = (id.clone(), id.clone());
        let waiting = cat.pose == Pose::Wait;
        let sep = rust_i18n::t!("common.list_separator");
        at(b)
            .id(SharedString::from(format!("cat-{id}")))
            .role(Role::Button)
            .aria_label(format::cost_label(
                format!("{}{sep}{}", cat.name, cat.pose.tag()),
                cat.cost,
                cat.unpriced,
            ))
            .cursor_pointer()
            .child(runs_canvas(
                runs(cat.look, cat.pose, self.frame),
                CELL_W,
                CELL_H,
                scale,
                false,
            ))
            // Ties the cat to its popover when that sits elsewhere.
            .when(selected, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_2()
                        .border_color(rgb(PAPER)),
                )
            })
            .on_hover(cx.listener(move |v, on: &bool, _, cx| {
                if *on {
                    v.hovered = Some(hover_id.clone());
                } else if v.hovered.as_ref() == Some(&hover_id) {
                    v.hovered = None;
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |v, _, _, cx| {
                if waiting {
                    // A waiting cat needs the user: straight to its session.
                    let hub = v.hub.clone();
                    crate::ui::open_session(&hub, &click_id, cx);
                } else {
                    v.pinned = (v.pinned.as_ref() != Some(&click_id)).then(|| click_id.clone());
                    cx.notify();
                }
            }))
    }

    fn hud_pill(
        &self,
        b: Bounds<Pixels>,
        text: String,
        cost: Option<String>,
        full: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        panel(b)
            .flex()
            .items_center()
            .justify_between()
            .px(px(6.))
            .child(if let Some(cost) = cost {
                div()
                    .flex()
                    .min_w_0()
                    .child(div().truncate().min_w_0().child(text))
                    .child(div().flex_none().child(format!(" · {cost}")))
            } else {
                div().overflow_hidden().whitespace_nowrap().child(text)
            })
            .child(
                button(
                    "hud-expand",
                    "[+]",
                    rust_i18n::t!("strip.expand").to_string(),
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.set_strip(cx, move |s| {
                        if full {
                            s.hud_expanded = true;
                        } else {
                            s.mode = StripMode::Full;
                            s.hud_expanded = true;
                        }
                    })
                })),
            )
    }

    fn hud_box(
        &self,
        b: Bounds<Pixels>,
        cats: &[Cat],
        text: String,
        cost: Option<String>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let total = div().flex_1().min_w_0().px(px(4.));
        let total = if let Some(cost) = cost {
            total
                .flex()
                .child(div().min_w_0().truncate().child(text))
                .child(div().flex_none().child(format!(" {cost}")))
        } else {
            total.truncate().child(text)
        };
        panel(b)
            .flex()
            .flex_col()
            .gap(px(1.))
            .p(px(4.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(
                        div()
                            .text_color(rgb(MUTED))
                            .child(rust_i18n::t!("strip.today").to_string()),
                    )
                    .child(total)
                    .child(
                        button("hud-slim", "[_]", rust_i18n::t!("strip.slim").to_string())
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.set_strip(cx, |s| s.mode = StripMode::Slim)
                            })),
                    )
                    .child(
                        button(
                            "hud-collapse",
                            "[-]",
                            rust_i18n::t!("strip.collapse").to_string(),
                        )
                        .on_click(
                            cx.listener(|v, _, _, cx| v.set_strip(cx, |s| s.hud_expanded = false)),
                        ),
                    ),
            )
            .children(cats.iter().take(HUD_ROWS).map(|c| {
                div()
                    .flex()
                    .gap(px(4.))
                    .child(
                        div()
                            .w(px(64.))
                            .flex_none()
                            .text_color(rgb(tag_colour(c.pose)))
                            .child(format!("[{}]", c.pose.tag())),
                    )
                    .child(div().flex_1().truncate().child(c.name.clone()))
                    .child(div().flex_none().child(format::tokens(c.tokens)))
            }))
    }

    fn popover(
        &self,
        b: Bounds<Pixels>,
        cat: &Cat,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = cat.id.clone();
        let keep = id.clone();
        let usage = match format::compact_cost(cat.cost, cat.unpriced) {
            Some(c) => format!(
                "{} · {c}",
                rust_i18n::t!("strip.tokens", tokens = format::tokens(cat.tokens))
            ),
            None => rust_i18n::t!("strip.tokens", tokens = format::tokens(cat.tokens)).to_string(),
        };
        let machine = rust_i18n::t!(
            "strip.cpu_ram",
            cpu = cat
                .cpu
                .map_or(format::DASH.to_string(), |c| format::percent(
                    f64::from(c),
                    0
                )),
            ram = cat.rss.map_or(format::DASH.to_string(), format::bytes)
        )
        .to_string();
        panel(b)
            .id("popover")
            .flex()
            .flex_col()
            .gap(px(1.))
            .p(px(4.))
            .on_hover(cx.listener(move |v, on: &bool, _, cx| {
                if *on {
                    v.hovered = Some(keep.clone());
                } else if v.hovered.as_ref() == Some(&keep) {
                    v.hovered = None;
                }
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .gap(px(4.))
                    .child(div().flex_1().truncate().child(cat.name.clone()))
                    .children(cat.model.as_ref().map(|m| {
                        div()
                            .flex_none()
                            .max_w(px(110.))
                            .truncate()
                            .px(px(3.))
                            .bg(rgb(Theme::model_badge(Some(m))))
                            .text_color(rgb(BADGE_INK))
                            .child(m.clone())
                    })),
            )
            .child(div().child(usage))
            .child(div().text_color(rgb(MUTED)).child(machine))
            .child(
                div().flex().child(
                    button(
                        "open-session",
                        &format!("[{}]", rust_i18n::t!("strip.open")),
                        rust_i18n::t!("strip.open").to_string(),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        let hub = v.hub.clone();
                        v.pinned = None;
                        v.hovered = None;
                        cx.notify();
                        crate::ui::open_session(&hub, &id, cx);
                    })),
                ),
            )
    }
}

/// The ledge, and in Full the brick studio wall with its blinking server rack.
/// Whole-point rectangles only, so nothing is antialiased.
fn paint_backdrop(b: Bounds<Pixels>, full: bool, wall_top: f32, frame: usize, window: &mut Window) {
    let o = b.origin;
    let w = f32::from(b.size.width);
    let h = f32::from(b.size.height);
    let mut rect = |x: f32, y: f32, rw: f32, rh: f32, c: u32| {
        window.paint_quad(fill(
            Bounds::new(o + point(px(x), px(y)), size(px(rw), px(rh))),
            rgb(c),
        ));
    };
    if full {
        rect(0., wall_top, w, STUDIO, BRICK);
        // Mortar: a line under each 8 pt course, a joint every 32 pt, offset each course.
        let mut y = wall_top + 7.;
        let mut course = 0;
        while y < h - LEDGE {
            rect(0., y, w, 1., MORTAR);
            let mut x = if course % 2 == 0 { 0. } else { 16. };
            while x < w {
                rect(x, y - 7., 1., 7., MORTAR);
                x += 32.;
            }
            y += 8.;
            course += 1;
        }
        // Server rack with LEDs that blink with the frames.
        let (rx, ry) = (EDGE, wall_top + 8.);
        let rh = STUDIO - 16.;
        rect(rx, ry, RACK_W, rh, 0x2b2a33);
        let mut slot = 0;
        let mut sy = ry + 4.;
        while sy + 8. < ry + rh {
            rect(rx + 3., sy, RACK_W - 6., 6., 0x3d3b48);
            let on = (frame / 2 + slot) % 3;
            rect(
                rx + 5.,
                sy + 2.,
                2.,
                2.,
                if on == 0 { LED_WARM } else { LED_ON },
            );
            if on != 1 {
                rect(rx + 9., sy + 2., 2., 2., LED_ON);
            }
            sy += 10.;
            slot += 1;
        }
    }
    // Grass on a wooden ledge, in 4 pt blocks.
    let top = h - LEDGE;
    rect(0., top, w, LEDGE, WOOD);
    rect(0., top, w, 4., GRASS);
    let mut x = 0.;
    let mut i = 0;
    while x < w {
        if i % 3 != 1 {
            rect(x, top + 4., 4., 2., GRASS_DARK);
        }
        if i % 8 == 0 {
            rect(x, top + 8., 1., LEDGE - 8., WOOD_DARK);
        }
        x += 4.;
        i += 1;
    }
    rect(0., top + 15., w, 1., WOOD_DARK);
}

/// One cat per pose, for screenshots run without live sessions.
#[cfg(feature = "screenshot")]
fn fixture() -> Vec<Cat> {
    use agentpulse_core::Provider;
    [
        (
            Provider::ClaudeCode,
            Pose::Type,
            // Long enough to end in an ellipsis in the HUD row and the popover.
            "agentpulse-desktop-strip-worktree",
            "claude-sonnet-4-5-20250929",
            412_000,
            1.84,
        ),
        (
            Provider::Codex,
            Pose::Sprint,
            "relay",
            "gpt-5-codex",
            268_000,
            0.92,
        ),
        (Provider::Grok, Pose::Wait, "site", "grok-4", 96_000, 0.31),
        (
            Provider::OpenCode,
            Pose::Sleep,
            "notes",
            "sonnet-4-5",
            64_000,
            0.13,
        ),
    ]
    .into_iter()
    .map(|(p, pose, name, model, tokens, usd)| Cat {
        id: format!("{}:{name}", p.as_str()),
        look: Look::default_for(p),
        pose,
        name: name.into(),
        model: Some(model.into()),
        tokens,
        cost: agentpulse_core::Reading::Estimated(usd),
        unpriced: 0,
        cpu: Some(12.),
        rss: Some(340 << 20),
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mode, window height and the HUD's left edge: a 1920 pt screen, and
    /// windows so narrow that one cat barely fits.
    const MODES: [(bool, f32, f32); 6] = [
        (false, 76., 1920. - EDGE - PILL_W),
        (true, 176., 1920. - EDGE - BOX_W),
        (false, 76., 300.),
        (true, 176., 160.),
        (true, 176., 200.),
        (true, 176., 250.),
    ];

    #[test]
    fn mixed_strip_keeps_session_and_daily_counts_separate() {
        use crate::collector::{Group, build_snapshot};
        use agentpulse_core::{Provider, Reading, TokenUsage};
        use agentpulse_storage::{SessionRow, Totals};

        let row = SessionRow {
            session_id: "test".into(),
            project_path: None,
            model: None,
            started_at_ms: None,
            last_activity_at_ms: Some(0),
            active_ms: 0,
            last_error: false,
            tokens: TokenUsage::default(),
            cost_usd: 0.,
            priced_events: 1,
            unpriced_events: 2,
            recorded_cost: None,
        };
        let snapshot = build_snapshot(
            &[Group {
                provider: Provider::ClaudeCode,
                rows: &[row],
                live: &[],
            }],
            &Totals {
                cost_usd: 12892.,
                priced_events: 2,
                unpriced_events: 1235,
                ..Default::default()
            },
            None,
            &Default::default(),
            0,
        );
        let (cats, today) = StripView::strip_data(Some(&snapshot), &Default::default());
        assert_eq!(cats[0].unpriced, 2);
        assert_eq!(cats[0].cost, Reading::Estimated(0.));
        assert_eq!(
            format::compact_cost(cats[0].cost, cats[0].unpriced).unwrap(),
            "$0.00 +?"
        );
        assert_eq!(
            today.label(),
            "AgentPulse desktop strip, Est. cost today ≈ $12,892.00, + 1,235 unpriced records excluded"
        );
    }

    #[test]
    fn strip_only_splits_mixed_totals() {
        use agentpulse_core::Reading::{Estimated, Unavailable};
        for (boxed, text, sep) in [
            (true, "101B", " "),
            (false, "0 WORK · 0 WAIT · 101B", " · "),
        ] {
            let line = |cost, unpriced| {
                Today {
                    tokens: 101_000_000_000,
                    cost,
                    unpriced,
                }
                .hud_line(boxed, text.into())
            };
            for (usd, amount) in [
                (1_860_000., "≈ $1,860,000.00"),
                (1.24, "≈ $1.24"),
                (0., "$0.00"),
            ] {
                assert_eq!(
                    line(Estimated(usd), 0),
                    (format!("{text}{sep}{amount}"), None)
                );
                assert_eq!(
                    line(Estimated(usd), 1),
                    (text.into(), Some(format!("{amount} +?")))
                );
            }
            assert_eq!(line(Unavailable, 2), (text.into(), None));
            assert_eq!(line(Unavailable, 0), (text.into(), None));
        }
    }

    #[test]
    fn mixed_strip_grows_only_when_the_whole_line_needs_room() {
        for (boxed, min) in [(true, BOX_W), (false, PILL_W)] {
            let text = if boxed {
                "757J"
            } else {
                "0 KERJA · 0 TUNGGU · 757J"
            };
            let cost = Some("≈ USD12,892.00 +?");
            assert_eq!(hud_width(boxed, text, cost, 0, |_| panic!()), min);
            assert_eq!(hud_width(boxed, text, None, 1, |_| panic!()), min);
            assert_eq!(hud_width(boxed, text, cost, 1, |_| 100.), min);
            let width = hud_width(boxed, text, cost, 1, |line| {
                assert!(line.contains("757J"));
                assert!(line.contains("≈ USD12,892.00 +?"));
                assert!(line.contains(if boxed { "[_][-]" } else { "[+]" }));
                min + 10.
            });
            assert!(width >= min + 10. + if boxed { 32. } else { 22. });
            let left = 880. - EDGE - width;
            let cells = cat_cells(boxed, if boxed { 176. } else { 76. }, left, 40);
            assert!(!cells.is_empty());
            for &cell in &cells {
                assert!(f32::from(cell.right()) <= left - GAP);
                assert!(f32::from(popover_at(boxed, cell, &cells, left).right()) <= left - GAP);
            }
        }
    }

    #[test]
    fn popovers_cover_no_cat_and_no_hud() {
        for (full, h, hud_left) in MODES {
            for n in [1, 3, 40] {
                let cells = cat_cells(full, h, hud_left, n);
                assert!(cells.len() <= n);
                for &cat in &cells {
                    let pop = popover_at(full, cat, &cells, hud_left);
                    assert!(
                        cells.iter().all(|c| !c.intersects(&pop)),
                        "full={full} n={n}: popover {pop:?} covers a cat"
                    );
                    assert!(f32::from(pop.right()) <= hud_left - GAP, "covers the HUD");
                    assert!(f32::from(pop.left()) >= 0. && f32::from(pop.top()) >= 0.);
                    assert!(f32::from(pop.bottom()) <= h, "leaves the window");
                }
            }
        }
    }
}
