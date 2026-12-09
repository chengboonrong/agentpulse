# Touch Bar Runner Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Show the menu bar cat, as a ginger tabby, and the chosen sprint runner in the Touch Bar's Control Strip, always visible, tap to open the dashboard.

**Architecture:** A `TouchBarItem` in `agentpulse-platform-macos` wraps the private DFRFoundation Control Strip API behind a safe, fallible constructor. The app creates it next to the `StatusItem` and hands it to `Hub`, whose `refresh_icon` pushes each frame to both. A new `animation.touch_bar` setting shows or hides it.

**Tech Stack:** Rust, objc2 0.6 / objc2-app-kit 0.3 (already in Cargo.lock through gpui), GPUI, rust-i18n.

**Spec:** `docs/superpowers/specs/2026-12-06-touch-bar-runner-design.md`

## Global Constraints

- Private API only through `dlopen("/System/Library/PrivateFrameworks/DFRFoundation.framework/DFRFoundation")` + `dlsym("DFRElementSetControlStripPresenceForIdentifier")` and the selector `addSystemTrayItem:` sent to the `NSTouchBarItem` class. No link-time dependency on DFRFoundation.
- If any of the three is missing, `TouchBarItem::new` returns `None`; the app carries on with no Touch Bar item and never panics.
- Item identifier: `io.github.chengboonrong.agentpulse.runner`.
- No new crates; only new feature flags on `objc2-app-kit` (`NSTouchBar`, `NSTouchBarItem`, `NSCustomTouchBarItem`) and whatever the dlopen call needs (`libc` is not a dependency: declare `dlopen`/`dlsym` in an `extern "C"` block as `lib.rs` already does for Carbon).
- The Touch Bar cat is always the ginger tabby: `Look::default_for(Provider::ClaudeCode).palette()`. Runners use the exact coloured bitmap the menu bar gets.
- Setting key `animation.touch_bar`, default `true`.
- Copy: `settings.touch_bar` = "Show in Touch Bar" (and the four translations in Task 2).
- Commit messages: one plain sentence, like the repo's history ("Keep coloured sprint icons legible in the menu bar").
- Run `cargo clippy --workspace --all-targets` and `cargo test --workspace` clean before each commit.

## Review Focus

1. **Mac without a Touch Bar** (most users): `TouchBarItem::new` must still succeed or return `None` quietly, with no log noise above debug and no visible effect. Pinned by the Task 1 test, which runs on CI Macs with no Touch Bar.
2. **Setting toggled off then on while running**: the item disappears and comes back at once, still animating. Pinned by Task 3 step 5 (manual check) and Task 1's `set_shown` test.
3. **Settings file written by an older version** (no `touch_bar` key) or with a non-bool value: loads as `true`. Pinned by the Task 2 test.
4. **Cat pose vs runner sprint**: idle and running poses get the ginger cat; a sprint with a coloured runner gets the runner's palette, not ginger. Pinned by the Task 3 tests.
5. **Stale data and waiting dot** still show in the Touch Bar: the fade and dot are applied to the ginger bitmap too. Pinned by the Task 3 test with `stale: true, dot: true`.

---

### Task 1: `TouchBarItem` in the platform crate

**Files:**
- Create: `crates/agentpulse-platform-macos/src/touch_bar.rs`
- Modify: `crates/agentpulse-platform-macos/src/lib.rs` (add `mod touch_bar; pub use touch_bar::TouchBarItem;`)
- Modify: `crates/agentpulse-platform-macos/Cargo.toml` (objc2-app-kit features `NSTouchBar`, `NSTouchBarItem`, `NSCustomTouchBarItem`)

**Interfaces:**
- Produces:
  - `pub struct TouchBarItem` (holds the `NSCustomTouchBarItem`, its `NSButton`, the tap target, an image cache keyed by RGBA bytes, and the resolved presence function pointer).
  - `pub fn new(mtm: MainThreadMarker, on_tap: Box<dyn Fn()>) -> Option<TouchBarItem>`: resolves the private API, builds a borderless `NSButton` (`imageScaling = ScaleNone`) inside an `NSCustomTouchBarItem` with the identifier above, calls `addSystemTrayItem:`, and sets presence `true`. Tap calls `on_tap`.
  - `pub fn set_icon(&self, rgba: &[u8], width: usize, height: usize)`: RGBA at 2 px per point, shown at `width / 2 × height / 2` points, never a template. Skips the call when the same bitmap is already shown, as `StatusItem::set_icon` does. Reuse `status_item::template_image` for the `NSImage` (make it `pub(crate)`), calling `setTemplate(false)`.
  - `pub fn set_shown(&self, shown: bool)`: presence on or off.
  - `pub fn set_accessibility_label(&self, label: &str)`: on the button.
  - `impl Drop`: presence `false`.

- [ ] **Step 1: Write the failing test** in `touch_bar.rs`, using the main-thread-marker pattern from `status_item.rs`'s `rows_become_menu_items_and_update_in_place` (its SAFETY comment applies: nothing is shown).

```rust
#[test]
fn registers_and_takes_frames_without_a_touch_bar() {
    // SAFETY: test only; see status_item's rows test.
    let mtm = unsafe { MainThreadMarker::new_unchecked() };
    let Some(item) = TouchBarItem::new(mtm, Box::new(|| {})) else {
        return; // The private API is gone on this macOS: the app must cope, and does.
    };
    let frame = vec![255u8; 64 * 32 * 4];
    item.set_icon(&frame, 64, 32);
    item.set_icon(&frame, 64, 32); // unchanged: skipped
    assert_eq!(item.button.image().unwrap().size(), NSSize::new(32.0, 16.0));
    item.set_shown(false);
    item.set_shown(true);
    item.set_accessibility_label("2 running");
}
```

- [ ] **Step 2: Run it to see it fail**

Run: `cargo test -p agentpulse-platform-macos touch_bar`
Expected: compile error, `TouchBarItem` not found.

- [ ] **Step 3: Implement `touch_bar.rs`** with the interfaces above. The spike's working sequence, for reference: create `NSCustomTouchBarItem(identifier)`, set its `view` to the button, `msg_send![class!(NSTouchBarItem), addSystemTrayItem: &*item]`, then `presence(identifier_cfstring, true)`. `presence` is `unsafe extern "C" fn(*const AnyObject /* CFString / NSString, toll-free */, bool)`. The tap target is a `define_class!` NSObject subclass like `status_item::Target`, with one action `tapped:`.

- [ ] **Step 4: Run the test**

Run: `cargo test -p agentpulse-platform-macos touch_bar`
Expected: PASS (on this MacBookPro18,2 the API resolves, so the asserts run).

- [ ] **Step 5: Commit**

```bash
git add crates/agentpulse-platform-macos
git commit -m "Add a Touch Bar Control Strip item to the macOS platform crate"
```

### Task 2: The `animation.touch_bar` setting and its switch

**Files:**
- Modify: `crates/agentpulse-app/src/settings.rs` (`Animation` gains `pub touch_bar: bool`; `Default` sets `true`; the parser reads `field(animation, "animation", "touch_bar", Value::as_bool).unwrap_or(a.touch_bar)`; module doc example gains `"touch_bar": true`)
- Modify: `crates/agentpulse-app/src/ui/settings.rs` (`animation_card`: a `switch("touch-bar", …)` directly after the "Play animations" switch, calling `h.toggle_touch_bar(cx)`)
- Modify: `crates/agentpulse-app/src/hub.rs` (stub `pub fn toggle_touch_bar(&mut self, cx: &mut Context<Self>)` that flips the setting and calls `self.follow(cx)`; Task 3 adds the item call)
- Modify: `crates/agentpulse-app/locales/{en,ja,ms,zh-Hans,zh-Hant}.yml` (after `settings.animate`)

| Locale | `settings.touch_bar` |
|---|---|
| en | "Show in Touch Bar" |
| ja | "Touch Barに表示" |
| ms | "Tunjukkan dalam Touch Bar" |
| zh-Hans | "在触控栏中显示" |
| zh-Hant | "在觸控列中顯示" |

**Interfaces:**
- Produces: `Animation::touch_bar: bool`; `Hub::toggle_touch_bar(&mut self, cx: &mut Context<Self>)`.

- [ ] **Step 1: Write the failing test** in `settings.rs`'s tests, next to `sprint_runner_defaults_to_cat_and_round_trips`:

```rust
#[test]
fn touch_bar_defaults_on_and_round_trips() {
    let dir = temp_dir("touch-bar");
    let settings = Settings::load(&dir);
    assert!(settings.animation().touch_bar);
    settings.update_animation(|a| a.touch_bar = false);
    assert!(!Settings::load(&dir).animation().touch_bar);
    assert!(state(r#"{"animation":{"enabled":true}}"#).animation.touch_bar);
    assert!(state(r#"{"animation":{"touch_bar":"no"}}"#).animation.touch_bar);
    fs::remove_dir_all(&dir).unwrap();
}
```

- [ ] **Step 2: Run it to see it fail**

Run: `cargo test -p agentpulse-app touch_bar_defaults_on_and_round_trips`
Expected: compile error, no field `touch_bar`.

- [ ] **Step 3: Implement** the field, default, parser line, switch, hub stub and five locale strings.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p agentpulse-app`
Expected: PASS, including any locale-completeness test.

- [ ] **Step 5: Commit**

```bash
git add crates/agentpulse-app
git commit -m "Add a Show in Touch Bar setting"
```

### Task 3: Ginger Touch Bar frames, wired into the hub

**Files:**
- Modify: `crates/agentpulse-app/src/menubar.rs` (new `touch_bar_icon`, tests beside the existing `icon` tests)
- Modify: `crates/agentpulse-app/src/hub.rs` (`Hub` field `touch_bar: Option<TouchBarItem>`; `Hub::new` takes it after `item`; `refresh_icon`, the accessibility-label update at the existing `set_accessibility_label` call, and `toggle_touch_bar` use it)
- Modify: `crates/agentpulse-app/src/ui.rs` (create it after `StatusItem::new`, sending `MenuAction::OpenDashboard` through a clone of `tx`; pass it to `Hub::new`; call `set_shown(settings.animation().touch_bar)` once)

**Interfaces:**
- Consumes: `TouchBarItem::{new, set_icon, set_shown, set_accessibility_label}` (Task 1); `Animation::touch_bar`, `Hub::toggle_touch_bar` (Task 2).
- Produces: `pub fn touch_bar_icon(sprite: &Sprite, stale: bool, dot: bool, palette: Option<Palette>) -> Icon` in `menubar.rs`, equal to `icon(sprite, stale, dot, Some(palette.unwrap_or(ginger)))` where `ginger = Look::default_for(Provider::ClaudeCode).palette()`.

- [ ] **Step 1: Write the failing tests** in `menubar.rs`'s tests:

```rust
#[test]
fn touch_bar_cat_is_ginger_and_runners_keep_their_colours() {
    let ginger = Look::default_for(Provider::ClaudeCode).palette();
    let sitting = &frames(CatState::Sitting)[0];
    assert_eq!(touch_bar_icon(sitting, false, false, None).rgba,
               icon(sitting, false, false, Some(ginger)).rgba);
    let dog = SprintRunner::Dog.colour(None).unwrap().look().palette();
    let sprint = &frames(CatState::Sprinting)[0];
    assert_eq!(touch_bar_icon(sprint, false, false, Some(dog)).rgba,
               icon(sprint, false, false, Some(dog)).rgba);
}

#[test]
fn touch_bar_icon_keeps_fade_and_waiting_dot() {
    let ginger = Look::default_for(Provider::ClaudeCode).palette();
    let running = &frames(CatState::Running)[0];
    assert_eq!(touch_bar_icon(running, true, true, None).rgba,
               icon(running, true, true, Some(ginger)).rgba);
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p agentpulse-app touch_bar_`
Expected: compile error, `touch_bar_icon` not found.

- [ ] **Step 3: Implement `touch_bar_icon`**, then the hub wiring. In `refresh_icon`, after `self.item.set_icon(...)`: if `self.touch_bar` is `Some` and `self.settings.animation().touch_bar`, push `icon.rgba` when `palette` is `Some` (no second rasterise), else `touch_bar_icon(sprite, stale, dot, None)`. `toggle_touch_bar` calls `set_shown(new value)` and, when turned on, `refresh_icon()` so it shows the current frame at once.

- [ ] **Step 4: Run the full suite and lint**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets`
Expected: all PASS, no warnings.

- [ ] **Step 5: Check it in the real app** (manual; the owner runs the Touch Bar part on their Touch Bar Mac)

Run: `cargo run -p agentpulse-app` on this Mac: the app starts, the menu bar icon behaves as before, and no Touch Bar error is logged. Then on the Touch Bar Mac, with a build of this branch: the ginger cat sits in the Control Strip, runs while an agent works, the chosen runner sprints in its colour, a tap opens the dashboard, and turning "Show in Touch Bar" off and on hides and restores it immediately.

- [ ] **Step 6: Commit**

```bash
git add crates/agentpulse-app
git commit -m "Show the menu bar cat as a ginger tabby in the Touch Bar"
```
