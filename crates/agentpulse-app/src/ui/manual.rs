//! The Clean-up screen's manual cards: Disk caches, Worktrees and This Mac.
//! Check lists what it finds and changes nothing; every action takes the same
//! two clicks as End. Results live in the window's memory only.

use std::collections::{HashMap, HashSet};

use agentpulse_process::Pressure;

use super::cleanup::{CONFIRM, danger, line_row};
use super::settings::{button, card_title};
use super::*;
use crate::tidy::{self, Action, Cache, CacheRow, Mac, WorktreeScan};

#[derive(Clone, Copy, PartialEq)]
enum Card {
    Caches,
    Worktrees,
    Mac,
}

/// Title, Check's accessible label, and the line shown before the first Check.
fn cards() -> [(Card, &'static str, &'static str, &'static str); 3] {
    [
        (
            Card::Caches,
            "cleanup.disk",
            "cleanup.check_disk",
            "cleanup.disk_blurb",
        ),
        (
            Card::Worktrees,
            "cleanup.worktrees",
            "cleanup.check_worktrees",
            "cleanup.worktrees_blurb",
        ),
        (
            Card::Mac,
            "cleanup.this_mac",
            "cleanup.check_mac",
            "cleanup.mac_blurb",
        ),
    ]
}

#[derive(Default)]
pub(super) struct Manual {
    caches: Option<Vec<CacheRow>>,
    worktrees: Option<WorktreeScan>,
    mac: Option<Mac>,
    /// Per card, in [`Card`] order.
    checking: [bool; 3],
    /// Bytes freed this session, per card.
    freed: [u64; 3],
    running: HashSet<Action>,
    /// What each finished action freed, or its error, until its card's next Check.
    done: HashMap<Action, Result<u64, String>>,
    /// The action whose button was clicked once, and when.
    armed: Option<(Action, Instant)>,
}

enum Checked {
    Caches(Vec<CacheRow>),
    Worktrees(WorktreeScan),
    Mac(Mac),
}

fn card_of(a: &Action) -> Card {
    match a {
        Action::Clean(_) => Card::Caches,
        Action::Prune(_) | Action::Remove { .. } => Card::Worktrees,
        Action::ShutDownSimulators | Action::DeleteUnavailableSimulators => Card::Mac,
    }
}

/// The button's label, then the armed one's.
fn labels(a: &Action) -> (String, String) {
    match a {
        Action::Clean(Cache::BrewFormulae) | Action::Remove { .. } => (
            rust_i18n::t!("cleanup.remove").to_string(),
            rust_i18n::t!("cleanup.confirm_remove").to_string(),
        ),
        Action::Clean(_) => (
            rust_i18n::t!("cleanup.clean").to_string(),
            rust_i18n::t!("cleanup.confirm_clean").to_string(),
        ),
        Action::Prune(_) => (
            rust_i18n::t!("cleanup.prune").to_string(),
            rust_i18n::t!("cleanup.confirm_prune").to_string(),
        ),
        Action::ShutDownSimulators => (
            rust_i18n::t!("cleanup.shutdown_all").to_string(),
            rust_i18n::t!("cleanup.confirm_shutdown").to_string(),
        ),
        Action::DeleteUnavailableSimulators => (
            rust_i18n::t!("cleanup.delete_unavailable").to_string(),
            rust_i18n::t!("cleanup.confirm_delete").to_string(),
        ),
    }
}

fn pressure(p: Option<Pressure>) -> String {
    match p {
        Some(Pressure::Normal) => rust_i18n::t!("cleanup.pressure_normal").to_string(),
        Some(Pressure::Warn) => rust_i18n::t!("cleanup.pressure_high").to_string(),
        Some(Pressure::Critical) => rust_i18n::t!("cleanup.pressure_critical").to_string(),
        None => rust_i18n::t!("cleanup.pressure_unknown").to_string(),
    }
}

fn path(p: &std::path::Path) -> String {
    format::display_path(&p.to_string_lossy())
}

impl AppView {
    pub(super) fn manual_cards(&self, t: Theme, view: &WeakEntity<Self>) -> Vec<Div> {
        let m = &self.manual;
        cards()
            .into_iter()
            .map(|(which, title, aria, blurb)| {
                let rows = match which {
                    Card::Caches => m.caches.as_ref().map(|c| self.cache_rows(c, t, view)),
                    Card::Worktrees => m.worktrees.as_ref().map(|r| self.worktree_rows(r, t, view)),
                    Card::Mac => m.mac.as_ref().map(|x| self.mac_rows(x, t, view)),
                };
                let body = match (rows, which) {
                    (None, _) => vec![secondary(&rust_i18n::t!(blurb), t)],
                    (Some(r), Card::Caches) if r.is_empty() => {
                        vec![secondary(rust_i18n::t!("cleanup.no_tools").as_ref(), t)]
                    }
                    (Some(r), Card::Worktrees) if r.is_empty() => {
                        vec![secondary(rust_i18n::t!("cleanup.no_stale").as_ref(), t)]
                    }
                    // This Mac always has its swap row.
                    (Some(r), _) => r,
                };
                card(t)
                    .mt(px(sp::L))
                    .gap(px(sp::M))
                    .child(self.card_head(
                        which,
                        &rust_i18n::t!(title),
                        &rust_i18n::t!(aria),
                        t,
                        view,
                    ))
                    .children(body)
            })
            .collect()
    }

    fn card_head(
        &self,
        card: Card,
        title: &str,
        aria: &str,
        t: Theme,
        view: &WeakEntity<Self>,
    ) -> Div {
        let i = card as usize;
        let freed = self.manual.freed[i];
        let check = if self.manual.checking[i] {
            secondary(rust_i18n::t!("cleanup.checking").as_ref(), t)
                .flex_none()
                .into_any_element()
        } else {
            let v = view.clone();
            button(
                ("tidy-check", i),
                rust_i18n::t!("cleanup.check").as_ref(),
                t,
            )
            .aria_label(aria.to_string())
            .on_click(move |_, _, cx| {
                v.update(cx, |v, cx| v.check(card, cx)).ok();
            })
            .into_any_element()
        };
        div()
            .flex()
            .items_center()
            .gap(px(sp::M))
            .child(div().flex_1().child(card_title(title)))
            .when(freed > 0, |d| {
                d.child(
                    secondary(
                        rust_i18n::t!("cleanup.freed", bytes = format::bytes(freed)).as_ref(),
                        t,
                    )
                    .flex_none(),
                )
            })
            .child(check)
    }

    /// A row with an optional action button.
    #[allow(clippy::too_many_arguments)]
    fn row(
        &self,
        n: usize,
        name: &str,
        line: String,
        bytes: u64,
        action: Option<Action>,
        t: Theme,
        view: &WeakEntity<Self>,
    ) -> Div {
        let m = &self.manual;
        let done = action.as_ref().and_then(|a| m.done.get(a));
        // A failed action's status and stderr replace the line.
        let line = match done {
            Some(Err(e)) => e.clone(),
            _ => line,
        };
        let row = line_row(name, &line, bytes, t);
        let Some(a) = action else {
            return row;
        };
        // A failed worktree action requires a new Check before another confirmation.
        if matches!(done, Some(Err(_))) && card_of(&a) == Card::Worktrees {
            return row;
        }
        let end: gpui::AnyElement = match done {
            _ if m.running.contains(&a) => secondary(rust_i18n::t!("cleanup.cleaning").as_ref(), t)
                .flex_none()
                .into_any_element(),
            Some(Ok(0)) => secondary(rust_i18n::t!("cleanup.done").as_ref(), t)
                .flex_none()
                .into_any_element(),
            Some(Ok(freed)) => secondary(
                rust_i18n::t!("cleanup.freed", bytes = format::bytes(*freed)).as_ref(),
                t,
            )
            .flex_none()
            .into_any_element(),
            Some(Err(_)) | None => {
                let (label, confirm_label) = labels(&a);
                let armed = m.armed.as_ref().is_some_and(|(x, _)| *x == a);
                let (b, label) = if armed {
                    (danger(("tidy", n), &confirm_label, t), confirm_label)
                } else {
                    (button(("tidy", n), &label, t), label)
                };
                let v = view.clone();
                b.aria_label(
                    rust_i18n::t!("cleanup.action_name", label = label, name = name).to_string(),
                )
                .on_click(move |_, _, cx| {
                    v.update(cx, |v, cx| v.click(a.clone(), cx)).ok();
                })
                .into_any_element()
            }
        };
        row.child(end)
    }

    fn cache_rows(&self, caches: &[CacheRow], t: Theme, view: &WeakEntity<Self>) -> Vec<Div> {
        caches
            .iter()
            .enumerate()
            .map(|(k, r)| {
                let a = Action::Clean(r.cache);
                let line = match (&r.error, r.cache) {
                    (Some(e), _) => e.clone(),
                    (None, Cache::BrewFormulae) => r.formulae.join(", "),
                    (None, _) => r.dir.as_deref().map(path).unwrap_or_default(),
                };
                // What's left after a clean.
                let bytes = match self.manual.done.get(&a) {
                    Some(Ok(freed)) => r.bytes.saturating_sub(*freed),
                    _ => r.bytes,
                };
                // A failed Check offers nothing to clean.
                let action = r.error.is_none().then_some(a);
                self.row(k, &r.cache.name(), line, bytes, action, t, view)
            })
            .collect()
    }

    fn worktree_rows(&self, scan: &WorktreeScan, t: Theme, view: &WeakEntity<Self>) -> Vec<Div> {
        let mut rows = Vec::new();
        if !scan.errors.is_empty() {
            rows.push(secondary(
                rust_i18n::t!("cleanup.scan_incomplete").as_ref(),
                t,
            ));
            rows.extend(scan.errors.iter().map(|e| secondary(e, t)));
        }
        for repo in &scan.repos {
            if let Some(preview) = &repo.prune {
                let n = preview.registrations.len();
                let line = rust_i18n::t!(
                    if n == 1 {
                        "cleanup.registration_one"
                    } else {
                        "cleanup.registration_other"
                    },
                    n = n,
                    names = preview.registrations.join(", ")
                )
                .to_string();
                let a = Action::Prune(preview.clone());
                rows.push(self.row(
                    1000 + rows.len(),
                    &path(&preview.main),
                    line,
                    0,
                    Some(a),
                    t,
                    view,
                ));
            }
            for s in &repo.stale {
                let mut line = format!("{} · {}", s.why, path(&s.path));
                if let Some(reason) = &s.blocker {
                    line.push_str(&format!(" · {reason}"));
                }
                line.push_str(&format!(
                    " · {}",
                    rust_i18n::t!("cleanup.estimated_tree_size")
                ));
                rows.push(self.row(
                    1000 + rows.len(),
                    &s.name,
                    line,
                    s.bytes,
                    s.remove.clone(),
                    t,
                    view,
                ));
            }
        }
        rows
    }

    fn mac_rows(&self, mac: &Mac, t: Theme, view: &WeakEntity<Self>) -> Vec<Div> {
        let total = mac.swap_total.map_or(format::DASH.into(), format::bytes);
        let swap = rust_i18n::t!(
            "cleanup.swap_line",
            total = total,
            pressure = pressure(mac.pressure)
        )
        .to_string();
        let mut rows = vec![self.row(
            2000,
            rust_i18n::t!("cleanup.swap_used").as_ref(),
            swap,
            mac.swap_used.unwrap_or(0),
            None,
            t,
            view,
        )];
        if let Some(s) = &mac.simulators {
            let shut = (s.booted > 0).then_some(Action::ShutDownSimulators);
            let line = rust_i18n::t!(
                if s.booted == 1 {
                    "cleanup.booted_one"
                } else {
                    "cleanup.booted_other"
                },
                n = s.booted
            )
            .to_string();
            rows.push(self.row(
                2001,
                rust_i18n::t!("cleanup.simulators").as_ref(),
                line,
                0,
                shut,
                t,
                view,
            ));
            let delete = (s.unavailable > 0).then_some(Action::DeleteUnavailableSimulators);
            let line = rust_i18n::t!(
                if s.unavailable == 1 {
                    "cleanup.no_runtime_one"
                } else {
                    "cleanup.no_runtime_other"
                },
                n = s.unavailable
            )
            .to_string();
            rows.push(self.row(
                2002,
                rust_i18n::t!("cleanup.unavailable_simulators").as_ref(),
                line,
                s.unavailable_bytes,
                delete,
                t,
                view,
            ));
        }
        // Report only: stopping a VM or an emulator can corrupt its disk.
        for (k, (product, rss)) in mac.vms.iter().enumerate() {
            let line = rust_i18n::t!("cleanup.quit_app").to_string();
            rows.push(self.row(2100 + k, product, line, *rss, None, t, view));
        }
        rows
    }

    /// Every session's project in the snapshot, de-duplicated, and the live ones'.
    fn projects(&self, cx: &App) -> (Vec<String>, Vec<String>) {
        let (mut projects, mut live) = (Vec::new(), Vec::new());
        if let Some(s) = &self.hub.read(cx).snapshot {
            for x in &s.sessions {
                if let Some(p) = &x.project_path {
                    projects.push(p.clone());
                    if x.status.is_live() {
                        live.push(p.clone());
                    }
                }
            }
        }
        projects.sort();
        projects.dedup();
        (projects, live)
    }

    /// Runs a card's Check off the UI thread. Changes nothing on disk.
    fn check(&mut self, card: Card, cx: &mut Context<Self>) {
        let i = card as usize;
        if self.manual.checking[i] {
            return;
        }
        self.manual.checking[i] = true;
        if card == Card::Worktrees {
            self.manual.worktrees = None;
            self.manual.armed.take_if(|(a, _)| card_of(a) == card);
        }
        self.manual.done.retain(|a, _| card_of(a) != card);
        let (projects, live) = self.projects(cx);
        let job = cx.background_spawn(async move {
            match card {
                Card::Caches => Checked::Caches(tidy::check_caches()),
                Card::Worktrees => Checked::Worktrees(tidy::check_worktrees(&projects, &live)),
                Card::Mac => Checked::Mac(tidy::check_mac()),
            }
        });
        cx.spawn(async move |this, cx| {
            let found = job.await;
            this.update(cx, |this, cx| {
                let m = &mut this.manual;
                m.checking[i] = false;
                match found {
                    Checked::Caches(c) => m.caches = Some(c),
                    Checked::Worktrees(r) => m.worktrees = Some(r),
                    Checked::Mac(x) => m.mac = Some(x),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// The first click arms `a` for [`CONFIRM`]; a second click within that runs it.
    fn click(&mut self, a: Action, cx: &mut Context<Self>) {
        let m = &mut self.manual;
        if m.armed
            .as_ref()
            .is_some_and(|(x, at)| *x == a && at.elapsed() < CONFIRM)
        {
            m.armed = None;
            self.run(a, cx);
        } else {
            let at = Instant::now();
            m.armed = Some((a.clone(), at));
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(CONFIRM).await;
                this.update(cx, |this, cx| {
                    // Only this arming: a later click has its own timer.
                    let m = &mut this.manual;
                    if m.armed.as_ref().is_some_and(|(x, t)| *x == a && *t == at) {
                        m.armed = None;
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    /// Runs a confirmed action off the UI thread and records what it freed.
    fn run(&mut self, a: Action, cx: &mut Context<Self>) {
        if !self.manual.running.insert(a.clone()) {
            return;
        }
        let job = {
            let a = a.clone();
            // The live sessions now, not at Check: an agent may have started since.
            let (_, live) = self.projects(cx);
            cx.background_spawn(async move { tidy::act(&a, &live) })
        };
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |this, cx| {
                if let Err(e) = &result {
                    tracing::warn!(error = %e, action = ?a, "clean-up action failed");
                }
                let m = &mut this.manual;
                m.running.remove(&a);
                if let Ok(freed) = result {
                    m.freed[card_of(&a) as usize] += freed;
                }
                m.done.insert(a, result);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
