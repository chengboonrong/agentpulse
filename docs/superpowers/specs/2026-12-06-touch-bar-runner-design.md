# Touch Bar runner

## Intent

On a MacBook Pro with a Touch Bar, show the menu bar cat (and the chosen sprint
runner) in the Touch Bar, always visible while coding, so a glance down at the
keyboard tells whether agents are working.

## Goals

- An item in the Touch Bar's Control Strip that shows the same pose and
  frame as the menu bar icon: sleeping or sitting when idle, running while
  agents work, the chosen sprint runner (in its chosen colour) while they
  sprint, faded when the data is stale, with the waiting dot.
- Visible whatever app is in front.
- Tapping it opens the AgentPulse dashboard.

## Non-goals

- A full-width Touch Bar scene (approach B). Possible later.
- Session counts, text or controls in the Touch Bar.
- Any change to the menu bar icon.

## Anti-goals

- Covering the front app's Touch Bar controls, Esc or the function keys.
- Crashing or misbehaving if Apple removes the private API: it must fail
  silently, leaving the menu bar untouched.

## Constraints

- Apple's public NSTouchBar API only shows while the app is frontmost, and
  AgentPulse is a menu bar app. Showing it at all times needs the private
  DFRFoundation API that Pock and MTMR use:
  `DFRElementSetControlStripPresenceForIdentifier` (dlsym from
  `/System/Library/PrivateFrameworks/DFRFoundation.framework`) and the
  private class method `+[NSTouchBarItem addSystemTrayItem:]`.
- Spike (2026-12-06, throwaway, not in the repo): an accessory app
  registering an `NSCustomTouchBarItem` holding a borderless `NSButton`
  with the cat's sprint loop at 50 ms a frame showed up and animated in the
  owner's Control Strip. The same build ran without error on a Mac with no
  Touch Bar (MacBookPro18,2, macOS 27), so registering is harmless there.
- AgentPulse is distributed outside the App Store (Homebrew cask, direct
  download), so the private API does not block distribution.

## Approaches

- **A. Control Strip item mirroring the menu bar icon.** Chosen by the
  owner. Always visible, never covers app controls; one small button.
- **B. A plus a full-width scene on tap.** More to build; hides the app's
  Touch Bar while open. Deferred.
- **Full-width scene always up (MTMR style).** Dropped: hides the editor's
  Touch Bar controls and Esc while coding.
- **Public NSTouchBar API.** Dropped: only shows while AgentPulse is in
  front, which is almost never while coding.

## Design

- **Platform** (`agentpulse-platform-macos`, new `touch_bar.rs`): a
  `TouchBarItem` with `new(on_tap)`, `set_icon(rgba, width, height)`,
  `set_shown` and `set_accessibility_label`, built like `StatusItem`
  (bitmaps cached by pixels; unchanged frames skipped). `Drop` removes the
  Control Strip presence. If the framework, the function or the selector is
  missing, `new` returns `None` and logs once at debug.
- **App** (`hub.rs`): `refresh_icon` passes the Touch Bar item the same
  sprite, stale fade and waiting dot as the status item, and the
  accessibility label follows the status item's.
- **Ginger cat** (owner's decision): the menu bar cat is a monochrome
  template image, but in the Touch Bar the cat is always the ginger tabby
  (`Look::default_for(Provider::ClaudeCode).palette()`, the website's cat),
  in every pose. So when the status item gets a template icon, the Touch Bar
  gets `menubar::icon` of the same sprite with the ginger palette instead;
  runners use the same coloured bitmap as the menu bar. Animation timing, Reduce Motion and the
  animation switch carry over because the frames are the same.
- **Tap**: sends `MenuAction::OpenDashboard` through the existing channel.
- **Setting**: a "Show in Touch Bar" switch, on by default, with the other
  animation settings. Turning it off drops the item at once. Strings in all
  five locales.

## Calls made without the owner (correct any)

- Mirror the menu bar icon exactly, including idle poses, rather than show
  only while agents work: the item stays put, and its presence tells you
  AgentPulse is running.
- Tap opens the dashboard.
- On by default, with a Settings switch to turn it off.
- Runners keep their chosen colours, as in the menu bar.

## Left to the builder

- Image point size inside the Control Strip button (keep sprite pixels at a
  whole number of device pixels, as the spike's 32 × 16 pt did).
- Which objc2-app-kit features to enable (`NSTouchBar`, `NSTouchBarItem`,
  `NSCustomTouchBarItem`, already in Cargo.lock through gpui).
- Where the switch sits among the animation settings.
