//! `settings.json` in the data directory: each agent's cat coat and eye colour,
//! the animation, the update check, the phone link, the clean-up of idle
//! and orphaned processes, and the agents left out of what AgentPulse shows.
//!
//! ```json
//! {"cats": {"claude-code": {"coat": "calico", "eye": "blue"}, "codex": {"coat": "tuxedo", "eye": null}},
//!  "animation": {"enabled": true, "menu_bar": false, "speed": 1.0, "sprint_runner": "dog", "runner_colours": {"dog": "cream"}, "touch_bar": true},
//!  "updates": {"auto": true, "last_checked_ms": 0, "dismissed": "0.0.5", "notified": ["0.0.5"]},
//!  "phones": {"relay": "https://relay.example", "direct": true},
//!  "cleanup": {"warn_after_hours": 3, "clean_after_hours": 24, "auto_clean": true},
//!  "agents": {"hidden": ["codex"]},
//!  "strip": {"mode": "slim", "pin": "above", "hud_expanded": true}}
//! ```
//!
//! `eye: null` keeps the coat's own eyes. A missing file, section, entry or
//! field, or a null, means the default. With a warning, the default is also
//! used for: a section that is not an object; a cat entry that is not
//! `{"coat": <string>, "eye": <string or null>}`, names an unknown agent or an
//! unknown coat (that agent's default look); an unknown eye (the coat's own);
//! a field of the wrong type or an unknown strip mode or pin (that field); a speed outside 0.25 to 3 is clamped;
//! a clean-up hours value that is 0 or not a whole number (that field); a
//! `clean_after_hours` below `warn_after_hours` is raised to it; a `hidden`
//! that is not a list of strings (none hidden).
//! A file that is read whole but is not a JSON object is moved to
//! `settings.json.bad-<unix ms>`, never over an earlier one, and the defaults
//! are used. A file that cannot be read is left alone: the defaults are used
//! and nothing is saved over it.
//!
//! Every change first takes up what is on disk (another instance may have
//! written it), then writes back only what it changed: one agent's entry in
//! `cats`, or the whole `animation`, `updates`, `phones`, `cleanup`, `agents` or `strip` section.
//! Unknown top-level keys and the other entries in `cats`, including agents this
//! version does not know, are kept, as are unknown agents in `hidden`; unknown fields
//! inside `animation`, `updates`, `phones`, `cleanup`, `agents` or `strip` are dropped when that
//! section is saved. A blank relay is null.

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use agentpulse_animation::{Look, Motion, SprintRunner, find_coat, find_eye};
use agentpulse_core::Provider;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::desktop_strip::{PinLayer, Strip, StripMode};

pub const FILE_NAME: &str = "settings.json";

/// Each agent's look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Looks {
    claude_code: Look,
    codex: Look,
    open_code: Look,
    grok: Look,
    qwen: Look,
    gemini: Look,
    copilot: Look,
    goose: Look,
}

impl Default for Looks {
    fn default() -> Self {
        Looks {
            claude_code: Look::default_for(Provider::ClaudeCode),
            codex: Look::default_for(Provider::Codex),
            open_code: Look::default_for(Provider::OpenCode),
            grok: Look::default_for(Provider::Grok),
            qwen: Look::default_for(Provider::Qwen),
            gemini: Look::default_for(Provider::Gemini),
            copilot: Look::default_for(Provider::Copilot),
            goose: Look::default_for(Provider::Goose),
        }
    }
}

impl Looks {
    pub fn get(&self, p: Provider) -> Look {
        match p {
            Provider::ClaudeCode => self.claude_code,
            Provider::Codex => self.codex,
            Provider::OpenCode => self.open_code,
            Provider::Grok => self.grok,
            Provider::Qwen => self.qwen,
            Provider::Gemini => self.gemini,
            Provider::Copilot => self.copilot,
            Provider::Goose => self.goose,
        }
    }

    fn set(&mut self, p: Provider, look: Look) {
        match p {
            Provider::ClaudeCode => self.claude_code = look,
            Provider::Codex => self.codex = look,
            Provider::OpenCode => self.open_code = look,
            Provider::Grok => self.grok = look,
            Provider::Qwen => self.qwen = look,
            Provider::Gemini => self.gemini = look,
            Provider::Copilot => self.copilot = look,
            Provider::Goose => self.goose = look,
        }
    }
}

/// The animation as chosen in Settings, before environment overrides and Reduce Motion.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Animation {
    pub enabled: bool,
    pub menu_bar: bool,
    pub speed: f32,
    #[serde(serialize_with = "runner_id")]
    pub sprint_runner: SprintRunner,
    pub runner_colours: RunnerColours,
    /// The cat in the Touch Bar's Control Strip.
    pub touch_bar: bool,
}

impl Animation {
    /// The menu bar and Touch Bar share one animator. Only advance frames
    /// when at least one of them needs motion.
    pub fn icon_motion(self, motion: Motion, has_touch_bar: bool) -> Motion {
        Motion {
            enabled: motion.enabled && (self.menu_bar || (has_touch_bar && self.touch_bar)),
            ..motion
        }
    }

    pub fn look_for(self, runner: SprintRunner, cat: Look) -> Look {
        runner.look(cat, self.runner_colours.get(runner))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct RunnerColours {
    dog: Option<&'static str>,
    rabbit: Option<&'static str>,
    bicycle: Option<&'static str>,
    motorbike: Option<&'static str>,
}

impl RunnerColours {
    pub fn get(self, runner: SprintRunner) -> Option<&'static str> {
        match runner {
            SprintRunner::Cat => None,
            SprintRunner::Dog => self.dog,
            SprintRunner::Rabbit => self.rabbit,
            SprintRunner::Bicycle => self.bicycle,
            SprintRunner::Motorbike => self.motorbike,
        }
    }

    fn set(&mut self, runner: SprintRunner, colour: Option<&'static str>) {
        match runner {
            SprintRunner::Cat => {}
            SprintRunner::Dog => self.dog = colour,
            SprintRunner::Rabbit => self.rabbit = colour,
            SprintRunner::Bicycle => self.bicycle = colour,
            SprintRunner::Motorbike => self.motorbike = colour,
        }
    }

    fn parse(values: &Map<String, Value>) -> Self {
        let mut colours = Self::default();
        for runner in SprintRunner::ALL {
            let value = field(Some(values), "animation.runner_colours", runner.id(), |v| {
                let id = v.as_str()?;
                runner.colours().iter().find(|c| c.id == id).map(|c| c.id)
            });
            colours.set(runner, value);
        }
        colours
    }
}

fn runner_id<S: serde::Serializer>(
    runner: &SprintRunner,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(runner.id())
}

impl Default for Animation {
    fn default() -> Self {
        Animation {
            enabled: true,
            menu_bar: false,
            speed: 1.0,
            sprint_runner: SprintRunner::Cat,
            runner_colours: RunnerColours::default(),
            touch_bar: true,
        }
    }
}

/// The speeds Settings offers; any other stored speed is clamped to [`SPEED_RANGE`].
pub const SPEEDS: [f32; 4] = [0.5, 1.0, 1.5, 2.0];
const SPEED_RANGE: (f32, f32) = (0.25, 3.0);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Updates {
    pub auto: bool,
    /// When the last check finished, successful or not; 0 means never.
    pub last_checked_ms: i64,
    /// The release whose banner was dismissed.
    pub dismissed: Option<String>,
    /// Releases already announced through macOS notifications.
    notified: BTreeSet<String>,
}

impl Default for Updates {
    fn default() -> Self {
        Updates {
            auto: true,
            last_checked_ms: 0,
            dismissed: None,
            notified: BTreeSet::new(),
        }
    }
}

/// The relay a phone pairs through when the user hasn't set their own.
pub const PUBLIC_RELAY: &str = "https://relay.snitco.com";

/// The phone link (docs/mobile.md, "Mac client").
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Phones {
    /// The user's own relay; None uses [`PUBLIC_RELAY`].
    pub relay: Option<String>,
    /// The direct connection on the same network.
    pub direct: bool,
}

impl Default for Phones {
    fn default() -> Self {
        Phones {
            relay: None,
            direct: true,
        }
    }
}

/// When idle or orphaned processes are warned about and ended.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Cleanup {
    pub warn_after_hours: u32,
    /// Never below `warn_after_hours`.
    pub clean_after_hours: u32,
    pub auto_clean: bool,
}

impl Default for Cleanup {
    fn default() -> Self {
        Cleanup {
            warn_after_hours: 3,
            clean_after_hours: 24,
            auto_clean: true,
        }
    }
}

impl Cleanup {
    fn raised(self) -> Self {
        Cleanup {
            clean_after_hours: self.clean_after_hours.max(self.warn_after_hours),
            ..self
        }
    }
}

/// The hours Settings offers for the warning and for the clean-up.
pub const WARN_CHOICES: [u32; 4] = [1, 3, 6, 12];
pub const CLEAN_CHOICES: [u32; 4] = [12, 24, 48, 72];

/// The agents left out of everything AgentPulse shows; their data is still collected.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Agents {
    /// [`Provider::as_str`] keys, with those this version does not know, so a
    /// newer build's choice is never lost.
    hidden: Vec<String>,
}

impl Agents {
    pub fn is_hidden(&self, p: Provider) -> bool {
        self.hidden.iter().any(|k| k == p.as_str())
    }

    /// The hidden agents this version knows.
    pub fn hidden(&self) -> BTreeSet<Provider> {
        self.hidden
            .iter()
            .filter_map(|k| Provider::parse(k))
            .collect()
    }

    fn set_hidden(&mut self, p: Provider, hidden: bool) {
        self.hidden.retain(|k| k != p.as_str());
        if hidden {
            self.hidden.push(p.as_str().into());
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    looks: Looks,
    animation: Animation,
    updates: Updates,
    phones: Phones,
    cleanup: Cleanup,
    agents: Agents,
    strip: Strip,
}

/// What one change touches; only that part of the file is rewritten.
#[derive(Clone, Copy)]
enum Part {
    Cat(Provider),
    Animation,
    Updates,
    Phones,
    Cleanup,
    Agents,
    Strip,
}

#[derive(Serialize, Deserialize)]
struct Choice {
    coat: String,
    #[serde(default)]
    eye: Option<String>,
}

impl Choice {
    fn of(l: Look) -> Value {
        let c = Choice {
            coat: l.coat.id.into(),
            eye: l.eye.map(|e| e.id.into()),
        };
        serde_json::to_value(c).expect("plain strings serialize")
    }
}

/// The file's object and the settings in it, or None when it is not a JSON
/// object. A bad section, entry or value inside is warned about and replaced
/// by its default.
fn parse(bytes: &[u8]) -> Option<(Map<String, Value>, State)> {
    let map: Map<String, Value> = match serde_json::from_slice(bytes) {
        Ok(m) => m,
        Err(e) => {
            tracing::warn!(error = %e, "corrupt {FILE_NAME}");
            return None;
        }
    };
    let section = |name: &str| {
        let v = map.get(name).filter(|v| !v.is_null())?;
        if !v.is_object() {
            tracing::warn!(value = %v, "bad {name} in {FILE_NAME}, using the defaults");
        }
        v.as_object()
    };
    let (cats, animation, updates) = (section("cats"), section("animation"), section("updates"));
    let (phones, cleanup, agents) = (section("phones"), section("cleanup"), section("agents"));
    let strip = section("strip");
    let (a, u, p) = (Animation::default(), Updates::default(), Phones::default());
    let c = Cleanup::default();
    let hours = |name: &str| {
        field(cleanup, "cleanup", name, |v| {
            v.as_u64()
                .filter(|&h| h > 0)
                .and_then(|h| u32::try_from(h).ok())
        })
    };
    let speed = field(animation, "animation", "speed", Value::as_f64).map_or(a.speed, |v| v as f32);
    let speed = if speed.is_finite() {
        speed.clamp(SPEED_RANGE.0, SPEED_RANGE.1)
    } else {
        a.speed
    };
    let state = State {
        looks: cats.map(parse_cats).unwrap_or_default(),
        animation: Animation {
            enabled: field(animation, "animation", "enabled", Value::as_bool).unwrap_or(a.enabled),
            menu_bar: field(animation, "animation", "menu_bar", Value::as_bool)
                .unwrap_or(a.menu_bar),
            speed,
            sprint_runner: field(animation, "animation", "sprint_runner", |v| {
                let id = v.as_str()?;
                SprintRunner::ALL
                    .into_iter()
                    .find(|runner| runner.id() == id)
            })
            .unwrap_or_default(),
            runner_colours: field(animation, "animation", "runner_colours", |v| {
                v.as_object().map(RunnerColours::parse)
            })
            .unwrap_or_default(),
            touch_bar: field(animation, "animation", "touch_bar", Value::as_bool)
                .unwrap_or(a.touch_bar),
        },
        updates: Updates {
            auto: field(updates, "updates", "auto", Value::as_bool).unwrap_or(u.auto),
            last_checked_ms: field(updates, "updates", "last_checked_ms", Value::as_i64)
                .unwrap_or(u.last_checked_ms),
            dismissed: field(updates, "updates", "dismissed", |v| {
                v.as_str().map(str::to_owned)
            }),
            notified: field(updates, "updates", "notified", |v| {
                v.as_array()?
                    .iter()
                    .map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default(),
        },
        phones: Phones {
            relay: field(phones, "phones", "relay", |v| v.as_str().map(str::to_owned))
                .and_then(blank_is_none),
            direct: field(phones, "phones", "direct", Value::as_bool).unwrap_or(p.direct),
        },
        cleanup: Cleanup {
            warn_after_hours: hours("warn_after_hours").unwrap_or(c.warn_after_hours),
            clean_after_hours: hours("clean_after_hours").unwrap_or(c.clean_after_hours),
            auto_clean: field(cleanup, "cleanup", "auto_clean", Value::as_bool)
                .unwrap_or(c.auto_clean),
        }
        .raised(),
        agents: Agents {
            hidden: field(agents, "agents", "hidden", |v| {
                v.as_array()?
                    .iter()
                    .map(|k| k.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default(),
        },
        strip: Strip {
            mode: field(strip, "strip", "mode", |v| StripMode::parse(v.as_str()?))
                .unwrap_or_default(),
            pin: field(strip, "strip", "pin", |v| PinLayer::parse(v.as_str()?)).unwrap_or_default(),
            hud_expanded: field(strip, "strip", "hud_expanded", Value::as_bool)
                .unwrap_or(Strip::default().hud_expanded),
        },
    };
    Some((map, state))
}

/// A relay address from pasted text, without a trailing slash: `https://…`, or for
/// testing `http://localhost` (the only plain-HTTP host the link accepts). None for anything else.
pub fn relay_address(text: &str) -> Option<String> {
    let s = text.trim().trim_end_matches('/');
    let (plain, rest) = match s.strip_prefix("https://") {
        Some(rest) => (false, rest),
        None => (true, s.strip_prefix("http://")?),
    };
    let host = rest.split(['/', ':']).next().unwrap_or_default();
    // No user info, query or fragment: `http://localhost:80@evil.example` is evil.example.
    let ok = !host.is_empty()
        && !s.contains(|c: char| c.is_whitespace() || matches!(c, '@' | '?' | '#'))
        && (!plain || host == "localhost");
    ok.then(|| s.to_string())
}

fn blank_is_none(s: String) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// `section.name`, if present, null or of the right type; a wrong type is warned about.
fn field<T>(
    section: Option<&Map<String, Value>>,
    s: &str,
    name: &str,
    get: impl Fn(&Value) -> Option<T>,
) -> Option<T> {
    let v = section?.get(name).filter(|v| !v.is_null())?;
    let got = get(v);
    if got.is_none() {
        tracing::warn!(value = %v, "bad {s}.{name} in {FILE_NAME}, using the default");
    }
    got
}

/// Each entry on its own: a bad one is warned about and that agent keeps its default.
fn parse_cats(cats: &Map<String, Value>) -> Looks {
    let mut looks = Looks::default();
    for (key, value) in cats {
        let Some(p) = Provider::ALL.into_iter().find(|p| p.as_str() == key) else {
            tracing::warn!(agent = %key, "unknown agent in {FILE_NAME}, ignored");
            continue;
        };
        let choice: Choice = match serde_json::from_value(value.clone()) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!(error = %e, agent = %key, "bad cat in {FILE_NAME}, using the default");
                continue;
            }
        };
        let Some(coat) = find_coat(&choice.coat) else {
            tracing::warn!(coat = %choice.coat, agent = %key, "unknown coat, using the default");
            continue;
        };
        let eye = choice.eye.as_deref().and_then(|id| {
            let eye = find_eye(id);
            if eye.is_none() {
                tracing::warn!(eye = %id, agent = %key, "unknown eye colour, using the coat's own");
            }
            eye
        });
        looks.set(p, Look { coat, eye });
    }
    looks
}

/// Every section as written to the file.
fn sections(state: &State) -> Map<String, Value> {
    let cats = Provider::ALL
        .into_iter()
        .map(|p| (p.as_str().to_string(), Choice::of(state.looks.get(p))))
        .collect();
    Map::from_iter([
        ("cats".into(), Value::Object(cats)),
        (
            "animation".into(),
            serde_json::to_value(state.animation).expect("plain values"),
        ),
        (
            "updates".into(),
            serde_json::to_value(&state.updates).expect("plain values"),
        ),
        (
            "phones".into(),
            serde_json::to_value(&state.phones).expect("plain values"),
        ),
        (
            "cleanup".into(),
            serde_json::to_value(state.cleanup).expect("plain values"),
        ),
        (
            "agents".into(),
            serde_json::to_value(&state.agents).expect("plain values"),
        ),
        (
            "strip".into(),
            serde_json::to_value(state.strip).expect("plain values"),
        ),
    ])
}

/// The settings, shared by the window, the hub and the widget exporter, and their file.
#[derive(Clone)]
pub struct Settings {
    path: PathBuf,
    state: Arc<RwLock<State>>,
}

impl Settings {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join(FILE_NAME);
        let state = match on_disk(&path) {
            Ok(found) => found.map(|(_, s)| s).unwrap_or_default(),
            Err(e) => {
                tracing::warn!(error = %e, path = %path.display(), "cannot read settings, using defaults");
                State::default()
            }
        };
        Settings {
            path,
            state: Arc::new(RwLock::new(state)),
        }
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, State> {
        self.state.read().unwrap_or_else(|e| e.into_inner())
    }

    pub fn looks(&self) -> Looks {
        self.read().looks
    }

    pub fn animation(&self) -> Animation {
        self.read().animation
    }

    pub fn updates(&self) -> Updates {
        self.read().updates.clone()
    }

    pub fn phones(&self) -> Phones {
        self.read().phones.clone()
    }

    pub fn cleanup(&self) -> Cleanup {
        self.read().cleanup
    }

    pub fn agents(&self) -> Agents {
        self.read().agents.clone()
    }

    pub fn strip(&self) -> Strip {
        self.read().strip
    }

    pub fn update_strip(&self, update: impl FnOnce(&mut Strip)) {
        self.change(Part::Strip, |s| update(&mut s.strip));
    }

    pub fn set(&self, p: Provider, look: Look) {
        self.change(Part::Cat(p), |s| s.looks.set(p, look));
    }

    pub fn update_animation(&self, update: impl FnOnce(&mut Animation)) {
        self.change(Part::Animation, |s| update(&mut s.animation));
    }

    pub fn set_sprint_runner(&self, runner: SprintRunner) {
        self.update_animation(|a| a.sprint_runner = runner);
    }

    pub fn set_runner_colour(&self, runner: SprintRunner, colour: &'static str) {
        if runner.colours().iter().any(|c| c.id == colour) {
            self.update_animation(|a| a.runner_colours.set(runner, Some(colour)));
        }
    }

    pub fn set_updates(&self, u: Updates) {
        self.change(Part::Updates, |s| s.updates = u);
    }

    /// Records the check and claims a new release before asking macOS to notify.
    pub fn finish_update_check(&self, checked_at_ms: i64, available: Option<&str>) -> bool {
        let mut newly_notified = false;
        let saved = self.change(Part::Updates, |s| {
            s.updates.last_checked_ms = checked_at_ms;
            if let Some(version) = available {
                newly_notified = s.updates.notified.insert(version.to_owned());
            }
        });
        saved && newly_notified
    }

    pub fn set_phones(&self, p: Phones) {
        let p = Phones {
            relay: p.relay.and_then(blank_is_none),
            ..p
        };
        self.change(Part::Phones, |s| s.phones = p);
    }

    pub fn set_cleanup(&self, c: Cleanup) {
        self.change(Part::Cleanup, |s| s.cleanup = c.raised());
    }

    /// Hides or shows one agent, keeping what is on disk for the others.
    pub fn set_hidden(&self, p: Provider, hidden: bool) {
        self.change(Part::Agents, |s| s.agents.set_hidden(p, hidden));
    }

    /// Applies at once and saves the part it changed; a failed save is warned
    /// about and the change still holds until the app quits.
    fn change(&self, part: Part, f: impl FnOnce(&mut State)) -> bool {
        // Saved under the lock, so saves land in the order of the changes.
        let mut state = self.state.write().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = self.save(part, &mut state, f) {
            tracing::warn!(error = %e, path = %self.path.display(), "cannot save settings");
            return false;
        }
        true
    }

    /// Takes up what is on disk (another instance may have written it), applies
    /// `f`, and writes back only `part`, keeping every other key. With no usable
    /// file, writes all of this process's sections; a file that cannot be read
    /// is left alone and nothing is written. Through a temp file and rename, so
    /// a crash never leaves half a file.
    fn save(
        &self,
        part: Part,
        state: &mut State,
        f: impl FnOnce(&mut State),
    ) -> std::io::Result<()> {
        let disk = match on_disk(&self.path) {
            Ok(d) => d,
            Err(e) => {
                f(state);
                return Err(e);
            }
        };
        let mut file = match disk {
            Some((map, on_disk)) => {
                *state = on_disk;
                map
            }
            None => Map::new(),
        };
        f(state);
        if file.is_empty() {
            file = sections(state);
        }
        match part {
            Part::Cat(p) => {
                let mut cats = file
                    .get("cats")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                cats.insert(p.as_str().into(), Choice::of(state.looks.get(p)));
                file.insert("cats".into(), Value::Object(cats));
            }
            Part::Animation
            | Part::Updates
            | Part::Phones
            | Part::Cleanup
            | Part::Agents
            | Part::Strip => {
                let name = match part {
                    Part::Animation => "animation",
                    Part::Updates => "updates",
                    Part::Phones => "phones",
                    Part::Cleanup => "cleanup",
                    Part::Strip => "strip",
                    _ => "agents",
                };
                file.insert(name.into(), sections(state)[name].clone());
            }
        }
        let text = serde_json::to_string_pretty(&file).expect("plain values serialize");
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        // Per process: two instances sharing the directory never share a temp file.
        let tmp = self
            .path
            .with_extension(format!("json.{}.tmp", std::process::id()));
        let mut f = fs::File::create(&tmp)?;
        f.write_all((text + "\n").as_bytes())?;
        // On disk before the rename makes it the settings.
        f.sync_all()?;
        fs::rename(&tmp, &self.path)
    }
}

/// The file's object and settings, None when there is no file. A file read
/// whole whose content is not a JSON object is moved aside to
/// `settings.json.bad-<unix ms>` and is None; any other read error is returned
/// and the file left alone.
fn on_disk(path: &Path) -> std::io::Result<Option<(Map<String, Value>, State)>> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let parsed = parse(&bytes);
    if parsed.is_none() {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        // Never over an earlier backup.
        let bad = (ms..)
            .map(|ms| path.with_extension(format!("json.bad-{ms}")))
            .find(|p| !p.exists())
            .expect("an unused name");
        match fs::rename(path, &bad) {
            Ok(()) => {
                tracing::warn!(kept = %bad.display(), "corrupt settings moved aside, using defaults")
            }
            Err(e) => {
                tracing::warn!(error = %e, "cannot move corrupt settings aside");
                // Never write over a file that could not be kept.
                return Err(e);
            }
        }
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(text: &str) -> State {
        parse(text.as_bytes()).expect("a settings object").1
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("agentpulse-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn relay_addresses_are_https_or_this_mac() {
        let ok = |text: &str| relay_address(text).unwrap_or_default();
        assert_eq!(ok(" https://relay.example/ \n"), "https://relay.example");
        assert_eq!(ok("http://localhost:8787"), "http://localhost:8787");
        for bad in [
            "",
            "http://127.0.0.1:8787",
            "relay.example",
            "https://",
            "https://a b",
            "http://relay.example",
            "http://localhost.example",
            "ftp://localhost",
            "http://localhost:80@evil.example",
            "https://u:p@r.example",
            "https://r.example/?x",
        ] {
            assert_eq!(relay_address(bad), None, "{bad}");
        }
    }

    #[test]
    fn missing_file_is_the_defaults_and_choices_round_trip() {
        let dir = temp_dir("settings");
        let s = Settings::load(&dir);
        assert_eq!(s.looks(), Looks::default());
        let calico = Look {
            coat: find_coat("calico").unwrap(),
            eye: find_eye("blue"),
        };
        s.set(Provider::ClaudeCode, calico);
        assert_eq!(s.looks().get(Provider::ClaudeCode), calico);
        // The temp file was renamed into place, not left behind.
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, [FILE_NAME]);
        let again = Settings::load(&dir).looks();
        assert_eq!(again.get(Provider::ClaudeCode), calico);
        assert_eq!(
            again.get(Provider::Codex),
            Look::default_for(Provider::Codex)
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn bad_input_falls_back_without_failing() {
        for text in ["", "{", "[]", "3", "\u{0}"] {
            assert!(parse(text.as_bytes()).is_none(), "{text:?}");
        }
        assert!(parse(b"\xff\xfe").is_none());
        let looks = state(
            r#"{"cats": {
                "claude-code": {"coat": "no-such-coat", "eye": "blue"},
                "codex": {"coat": "tuxedo", "eye": "no-such-eye"},
                "opencode": {"coat": "van"},
                "someone-else": {"coat": "calico"}
            }, "future": true}"#,
        )
        .looks;
        assert_eq!(
            looks.get(Provider::ClaudeCode),
            Look::default_for(Provider::ClaudeCode)
        );
        let codex = looks.get(Provider::Codex);
        assert_eq!((codex.coat.id, codex.eye), ("tuxedo", None));
        assert_eq!(looks.get(Provider::OpenCode).coat.id, "van");
    }

    #[test]
    fn each_agent_keeps_its_own_look() {
        let mut looks = Looks::default();
        let coats = [
            "calico", "tuxedo", "van", "black", "lilac", "galaxy", "mint", "cream",
        ];
        for (p, id) in Provider::ALL.into_iter().zip(coats) {
            looks.set(
                p,
                Look {
                    coat: find_coat(id).unwrap(),
                    eye: None,
                },
            );
        }
        for (p, id) in Provider::ALL.into_iter().zip(coats) {
            assert_eq!(looks.get(p).coat.id, id, "{p:?}");
        }
        for p in Provider::ALL {
            assert_eq!(Looks::default().get(p), Look::default_for(p), "{p:?}");
        }
    }

    #[test]
    fn written_file_names_every_agent() {
        let v = Value::Object(sections(&State::default()));
        assert_eq!(v["cats"]["claude-code"]["coat"], "ginger-tabby");
        assert_eq!(v["cats"]["codex"]["coat"], "codex-night");
        assert_eq!(v["cats"]["opencode"]["eye"], Value::Null);
        assert_eq!(v["cats"]["qwen-code"]["coat"], "lilac");
        assert_eq!(v["cats"]["gemini-cli"]["coat"], "galaxy");
        assert_eq!(v["cats"]["goose"]["coat"], "cream");
        assert_eq!(v["cats"]["copilot-cli"]["coat"], "chrome-robot");
        assert_eq!(state(&v.to_string()), State::default());
    }

    #[test]
    fn a_cats_only_file_loads_with_default_animation_and_updates() {
        let s = state(r#"{"cats": {"codex": {"coat": "tuxedo", "eye": null}}}"#);
        assert_eq!(s.looks.get(Provider::Codex).coat.id, "tuxedo");
        assert_eq!(
            s.looks.get(Provider::Qwen),
            Look::default_for(Provider::Qwen)
        );
        assert_eq!(s.animation, Animation::default());
        assert_eq!(s.updates, Updates::default());
        assert_eq!(s.phones, Phones::default());
        assert_eq!(s.phones.relay, None);
        assert!(s.phones.direct);
    }

    #[test]
    fn runner_colours_stay_with_each_runner_across_selection_changes() {
        let dir = temp_dir("runner-colour-selection");
        let settings = Settings::load(&dir);
        let other_instance = Settings::load(&dir);
        settings.set_sprint_runner(SprintRunner::Dog);
        settings.set_runner_colour(SprintRunner::Dog, "cream");
        other_instance.update_animation(|a| a.speed = 1.5);
        settings.set_sprint_runner(SprintRunner::Bicycle);
        settings.set_runner_colour(SprintRunner::Bicycle, "gold");
        settings.set_runner_colour(SprintRunner::Dog, "gold");
        settings.set_sprint_runner(SprintRunner::Dog);

        let animation = Settings::load(&dir).animation();
        assert_eq!(animation.sprint_runner, SprintRunner::Dog);
        assert_eq!(animation.speed, 1.5);
        assert_eq!(
            animation.runner_colours.get(SprintRunner::Dog),
            Some("cream")
        );
        assert_eq!(
            animation.runner_colours.get(SprintRunner::Bicycle),
            Some("gold")
        );
        assert_eq!(animation.runner_colours.get(SprintRunner::Rabbit), None);
        assert_eq!(
            state(r#"{"animation":{"runner_colours":{"rabbit":"gold"}}}"#)
                .animation
                .runner_colours
                .get(SprintRunner::Rabbit),
            None
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn menu_bar_defaults_to_still_and_keeps_the_saved_speed() {
        let dir = temp_dir("menu-bar");
        let settings = Settings::load(&dir);
        assert!(!settings.animation().menu_bar);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(FILE_NAME),
            r#"{"animation":{"enabled":true,"speed":1.5}}"#,
        )
        .unwrap();
        let settings = Settings::load(&dir);
        let old = settings.animation();
        assert_eq!(
            old,
            Animation {
                speed: 1.5,
                ..Animation::default()
            }
        );
        for menu_bar in [true, false] {
            settings.update_animation(|a| a.menu_bar = menu_bar);
            assert_eq!(
                Settings::load(&dir).animation(),
                Animation { menu_bar, ..old }
            );
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn touch_bar_defaults_on_and_round_trips() {
        let dir = temp_dir("touch-bar");
        let settings = Settings::load(&dir);
        assert!(settings.animation().touch_bar);
        settings.update_animation(|a| a.touch_bar = false);
        assert!(!Settings::load(&dir).animation().touch_bar);
        assert!(
            state(r#"{"animation":{"enabled":true}}"#)
                .animation
                .touch_bar
        );
        assert!(
            state(r#"{"animation":{"touch_bar":"no"}}"#)
                .animation
                .touch_bar
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sprint_runner_defaults_to_cat_and_round_trips() {
        let dir = temp_dir("sprint-runner");
        let settings = Settings::load(&dir);
        assert_eq!(settings.animation().sprint_runner, SprintRunner::Cat);
        settings.set_sprint_runner(SprintRunner::Motorbike);
        assert_eq!(
            Settings::load(&dir).animation().sprint_runner,
            SprintRunner::Motorbike
        );
        assert_eq!(
            state(r#"{"animation":{"sprint_runner":"unknown"}}"#)
                .animation
                .sprint_runner,
            SprintRunner::Cat
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn release_notifications_are_claimed_once_across_restarts() {
        let dir = temp_dir("update-notifications");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(FILE_NAME),
            r#"{"updates":{"auto":false,"last_checked_ms":1,"dismissed":"0.0.11"}}"#,
        )
        .unwrap();
        let settings = Settings::load(&dir);
        assert!(settings.finish_update_check(2, Some("0.0.12")));
        assert!(!settings.finish_update_check(3, Some("0.0.12")));
        let restarted = Settings::load(&dir);
        assert!(!restarted.finish_update_check(4, None));
        assert!(!restarted.finish_update_check(5, Some("0.0.12")));
        assert!(restarted.finish_update_check(6, Some("0.0.13")));
        assert!(!restarted.finish_update_check(7, Some("0.0.12")));
        let updates = Settings::load(&dir).updates();
        assert_eq!(updates.last_checked_ms, 7);
        assert!(!updates.auto);
        assert_eq!(updates.dismissed.as_deref(), Some("0.0.11"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn every_section_round_trips() {
        let dir = temp_dir("settings-sections");
        let s = Settings::load(&dir);
        let animation = Animation {
            enabled: false,
            speed: 1.5,
            ..Animation::default()
        };
        let updates = Updates {
            auto: false,
            last_checked_ms: 1_763_000_000_000,
            dismissed: Some("0.0.5".into()),
            notified: BTreeSet::from(["0.0.5".into()]),
        };
        let phones = Phones {
            relay: Some("https://relay.example".into()),
            direct: false,
        };
        s.update_animation(|a| *a = animation);
        s.set_updates(updates.clone());
        s.set_phones(phones.clone());
        let cleanup = Cleanup {
            warn_after_hours: 6,
            clean_after_hours: 48,
            auto_clean: false,
        };
        s.set_cleanup(cleanup);
        let again = Settings::load(&dir);
        assert_eq!(again.cleanup(), cleanup);
        assert_eq!(again.animation(), animation);
        assert_eq!(again.updates(), updates);
        assert_eq!(again.phones(), phones);
        assert_eq!(again.looks(), Looks::default());
        assert_eq!(again.strip(), Strip::default());
        let strip = Strip {
            mode: StripMode::Full,
            pin: PinLayer::BehindWindows,
            hud_expanded: false,
        };
        s.update_strip(|x| *x = strip);
        assert_eq!(Settings::load(&dir).strip(), strip);
        assert_eq!(
            state(r#"{"strip": {"mode": "huge", "pin": 3}}"#).strip,
            Strip::default()
        );
        // A blank relay is stored as null.
        s.set_phones(Phones {
            relay: Some("  ".into()),
            direct: true,
        });
        let v: Value =
            serde_json::from_str(&fs::read_to_string(dir.join(FILE_NAME)).unwrap()).unwrap();
        assert_eq!(
            v["phones"],
            serde_json::json!({"relay": null, "direct": true})
        );
        assert_eq!(Settings::load(&dir).phones(), Phones::default());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn bad_values_fall_back_per_field() {
        let speed = |v: &str| {
            state(&format!(r#"{{"animation": {{"speed": {v}}}}}"#))
                .animation
                .speed
        };
        assert_eq!(speed("1.5"), 1.5);
        assert_eq!(speed("0.75"), 0.75);
        assert_eq!(speed("10"), 3.0);
        assert_eq!(speed("0"), 0.25);
        assert_eq!(speed("-2"), 0.25);
        assert_eq!(speed("\"fast\""), 1.0);
        let s = state(
            r#"{"animation": {"enabled": "no", "speed": 2},
                "updates": {"auto": false, "last_checked_ms": "soon", "dismissed": 5}}"#,
        );
        assert_eq!(
            s.animation,
            Animation {
                enabled: true,
                speed: 2.0,
                ..Animation::default()
            }
        );
        assert_eq!(
            s.updates,
            Updates {
                auto: false,
                ..Updates::default()
            }
        );
        assert_eq!(
            state(r#"{"cats": 3, "animation": 3, "updates": null, "phones": []}"#),
            State::default()
        );
        let p = state(r#"{"phones": {"relay": 5, "direct": "yes"}}"#).phones;
        assert_eq!(p, Phones::default());
        let p = state(r#"{"phones": {"relay": " https://r.example ", "direct": false}}"#).phones;
        assert_eq!(p.relay.as_deref(), Some("https://r.example"));
        assert!(!p.direct);
    }

    fn backups(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.starts_with("settings.json.bad-"))
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_corrupt_file_is_moved_aside_not_lost() {
        let dir = temp_dir("settings-corrupt");
        fs::create_dir_all(&dir).unwrap();
        let corrupt = "{\"cats\": {\"codex\": ";
        fs::write(dir.join(FILE_NAME), corrupt).unwrap();
        fs::write(dir.join("settings.json.bad-1"), "older").unwrap();
        let s = Settings::load(&dir);
        assert_eq!(s.looks(), Looks::default());
        assert!(!dir.join(FILE_NAME).exists());
        let kept = backups(&dir);
        assert_eq!(kept.len(), 2, "{kept:?}");
        assert_eq!(fs::read_to_string(dir.join(&kept[0])).unwrap(), "older");
        assert_eq!(fs::read_to_string(dir.join(&kept[1])).unwrap(), corrupt);
        // Corrupted again while running: the save keeps that one too.
        fs::write(dir.join(FILE_NAME), "[1]").unwrap();
        s.update_animation(|a| *a = Animation::default());
        let kept = backups(&dir);
        assert_eq!(kept.len(), 3, "{kept:?}");
        let texts: Vec<String> = kept
            .iter()
            .map(|n| fs::read_to_string(dir.join(n)).unwrap())
            .collect();
        assert!(texts.contains(&"[1]".to_string()), "{texts:?}");
        assert_eq!(Settings::load(&dir).animation(), Animation::default());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_unreadable_file_is_left_alone() {
        let dir = temp_dir("settings-unreadable");
        // A directory where the file should be: reading it fails with
        // "Is a directory", not NotFound.
        fs::create_dir_all(dir.join(FILE_NAME)).unwrap();
        let s = Settings::load(&dir);
        assert_eq!(s.animation(), Animation::default());
        let off = Animation {
            enabled: false,
            ..Animation::default()
        };
        s.update_animation(|a| *a = off);
        // The change holds in memory; nothing was written or moved.
        assert_eq!(s.animation(), off);
        assert!(dir.join(FILE_NAME).is_dir());
        assert!(backups(&dir).is_empty());
        let names: Vec<_> = fs::read_dir(&dir).unwrap().collect();
        assert_eq!(names.len(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn two_instances_keep_each_others_cats() {
        let dir = temp_dir("settings-two-cats");
        let (a, b) = (Settings::load(&dir), Settings::load(&dir));
        let look = |id| Look {
            coat: find_coat(id).unwrap(),
            eye: None,
        };
        a.set(Provider::Codex, look("tuxedo"));
        b.set(Provider::ClaudeCode, look("calico"));
        let on_disk = Settings::load(&dir).looks();
        assert_eq!(on_disk.get(Provider::Codex), look("tuxedo"));
        assert_eq!(on_disk.get(Provider::ClaudeCode), look("calico"));
        // `b` took up `a`'s choice when it saved.
        assert_eq!(b.looks().get(Provider::Codex), look("tuxedo"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_bad_cat_entry_spoils_only_itself_and_stays_on_disk() {
        let dir = temp_dir("settings-bad-cat");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(FILE_NAME),
            r#"{"cats": {"codex": {"coat": null}, "opencode": {"eye": "blue"},
                "claude-code": {"coat": "van"}, "future-agent": {"coat": "calico"}}}"#,
        )
        .unwrap();
        let s = Settings::load(&dir);
        let looks = s.looks();
        assert_eq!(looks.get(Provider::ClaudeCode).coat.id, "van");
        assert_eq!(
            looks.get(Provider::Codex),
            Look::default_for(Provider::Codex)
        );
        assert_eq!(
            looks.get(Provider::OpenCode),
            Look::default_for(Provider::OpenCode)
        );
        s.set(
            Provider::ClaudeCode,
            Look {
                coat: find_coat("calico").unwrap(),
                eye: None,
            },
        );
        let v: Value =
            serde_json::from_str(&fs::read_to_string(dir.join(FILE_NAME)).unwrap()).unwrap();
        assert_eq!(v["cats"]["claude-code"]["coat"], "calico");
        assert_eq!(v["cats"]["codex"], serde_json::json!({"coat": null}));
        assert_eq!(v["cats"]["opencode"], serde_json::json!({"eye": "blue"}));
        assert_eq!(v["cats"]["future-agent"]["coat"], "calico");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cleanup_defaults_and_round_trip() {
        assert_eq!(
            state("{}").cleanup,
            Cleanup {
                warn_after_hours: 3,
                clean_after_hours: 24,
                auto_clean: true
            }
        );
        let dir = temp_dir("cleanup-round-trip");
        let s = Settings::load(&dir);
        let c = Cleanup {
            warn_after_hours: 6,
            clean_after_hours: 48,
            auto_clean: false,
        };
        s.set_cleanup(c);
        assert_eq!(Settings::load(&dir).cleanup(), c);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn clean_after_never_below_warn_after() {
        let c = state(r#"{"cleanup": {"warn_after_hours": 12, "clean_after_hours": 2}}"#).cleanup;
        assert_eq!((c.warn_after_hours, c.clean_after_hours), (12, 12));
        let c = state(
            r#"{"cleanup": {"warn_after_hours": 0, "clean_after_hours": "x", "auto_clean": 1}}"#,
        )
        .cleanup;
        assert_eq!(c, Cleanup::default());
        let dir = temp_dir("cleanup-raise");
        let s = Settings::load(&dir);
        s.set_cleanup(Cleanup {
            warn_after_hours: 12,
            clean_after_hours: 2,
            auto_clean: true,
        });
        assert_eq!(s.cleanup().clean_after_hours, 12);
        assert_eq!(Settings::load(&dir).cleanup().clean_after_hours, 12);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn hidden_agents_round_trip_and_unknown_ones_are_kept() {
        assert_eq!(state("{}").agents, Agents::default());
        assert_eq!(
            state(r#"{"agents": {"hidden": ["codex", 3]}}"#).agents,
            Agents::default(),
            "not a list of strings"
        );
        let dir = temp_dir("settings-agents");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(FILE_NAME),
            r#"{"agents": {"hidden": ["future-agent", "grok"]}}"#,
        )
        .unwrap();
        let s = Settings::load(&dir);
        assert!(s.agents().is_hidden(Provider::Grok));
        assert_eq!(s.agents().hidden(), BTreeSet::from([Provider::Grok]));
        s.set_hidden(Provider::Codex, true);
        s.set_hidden(Provider::Grok, false);
        s.set_hidden(Provider::Codex, true);
        let v: Value =
            serde_json::from_str(&fs::read_to_string(dir.join(FILE_NAME)).unwrap()).unwrap();
        assert_eq!(
            v["agents"],
            serde_json::json!({"hidden": ["future-agent", "codex"]})
        );
        let again = Settings::load(&dir).agents();
        assert_eq!(again.hidden(), BTreeSet::from([Provider::Codex]));
        assert!(!again.is_hidden(Provider::ClaudeCode));
        for p in [Provider::Copilot, Provider::Goose] {
            s.set_hidden(p, true);
            assert!(Settings::load(&dir).agents().is_hidden(p));
            s.set_hidden(p, false);
        }
        assert_eq!(Settings::load(&dir).agents(), again);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_save_keeps_other_instances_sections_and_unknown_keys() {
        let dir = temp_dir("settings-shared");
        let (a, b) = (Settings::load(&dir), Settings::load(&dir));
        let calico = Look {
            coat: find_coat("calico").unwrap(),
            eye: None,
        };
        b.set(Provider::Codex, calico);
        let mut text: Map<String, Value> =
            serde_json::from_str(&fs::read_to_string(dir.join(FILE_NAME)).unwrap()).unwrap();
        text.insert("future".into(), serde_json::json!({"x": 1}));
        fs::write(dir.join(FILE_NAME), Value::Object(text).to_string()).unwrap();
        // `a` still holds the default cats in memory.
        a.set_updates(Updates {
            last_checked_ms: 5,
            ..Updates::default()
        });
        b.set_cleanup(Cleanup {
            warn_after_hours: 1,
            ..Cleanup::default()
        });
        a.set_phones(Phones::default());
        let v: Value =
            serde_json::from_str(&fs::read_to_string(dir.join(FILE_NAME)).unwrap()).unwrap();
        assert_eq!(v["cleanup"]["warn_after_hours"], 1);
        assert_eq!(v["future"]["x"], 1);
        assert_eq!(v["updates"]["last_checked_ms"], 5);
        assert_eq!(Settings::load(&dir).looks().get(Provider::Codex), calico);
        fs::remove_dir_all(&dir).unwrap();
    }
}
