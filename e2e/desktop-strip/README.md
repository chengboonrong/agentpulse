# Desktop strip: end-to-end run (PR #115)

macOS, main display 1920×1080 at 1×, Dock at the bottom (visible frame y=94, height 956).
Debug build of this PR's branch, run in isolation: `HOME`, `CLAUDE_CONFIG_DIR` and `AGENTPULSE_DATA_DIR`
point to a temp dir, and the other agents' root variables are unset. A script writes synthetic Claude
Code transcripts: `relay-demo` at about 200 tok/s (sprint), `agentpulse-demo` at about 10 tok/s (type),
and `notes-demo` last active 60 s ago (idle). No real session data appears.

The "click probe" is a plain test window from another process. It fills the band behind the strip,
logs every click it receives, and is the frontmost app for the whole run. Input is posted with
`cliclick -e 400`, so pointer moves arrive as real mouse-move events. The menu bar rows are clicked
through System Events.

## Results

| Check | Evidence | Result |
|---|---|---|
| Slim window flush above the Dock, full width | WindowServer: layer 3 (`NSFloatingWindowLevel`), 1920×76 at y=910 (= 1080 − 94 − 76) | pass |
| Full height | WindowServer: 1920×176 at y=810 | pass |
| Click on empty sky passes through | probe log: `click 1 at 900,925` | pass |
| Click on the ledge is taken by the strip | no probe log entry for (900,975) | pass |
| Clicking a cat does not steal focus | frontmost app is still `probe` after the click | pass |
| Hover shows popover; click pins; it stays after the pointer leaves; a second click unpins | video 0:10–0:20, `popover-pinned.png` | pass |
| HUD `[+]` Slim→Full, `[-]` collapse, pill `[+]` expand, `[_]` →Slim; each saved to settings.json | video 0:20–0:30, settings.json after each step | pass |
| Menu row "Pin": Behind Windows | WindowServer level −2147483622 (`kCGDesktopWindowLevel`+1); the probe covers the strip (`pin-behind.png`, video 0:37–0:42) | pass |
| Menu row "Desktop Strip": Slim→Full→Off (window closes)→Slim (reopens) | video 0:47–0:60 | pass |
| Re-anchors when the Dock auto-hides | WindowServer y=910 → 1004 (auto-hidden) → 910 (restored) | pass |
| Cats animate per state (type, sprint with speed lines, sleep with Zzz) | GIFs | pass |

Not covered here: the waiting cat and its `!` badge (needs a live agent process waiting on the user),
the Dock on the left or right, multiple displays, Spaces and full-screen apps, Retina 2× (this display is 1×), and CPU use.

## Findings

1. **Fixed in this PR:** cats swapped places on almost every update, because the strip used the
   snapshot's newest-activity order. A click aimed at one cat could land on another. Cats are now
   ordered by session start, then id.
2. **Known limitation:** a click posted in the same instant as a jump from the sky onto a cat
   (no mouse-move events in between) still goes to the window behind. Click-through switches off on
   the move event, so it comes too late. Real pointer movement, and `cliclick -e`, send move events first and work correctly.
3. **Cosmetic:** the popover covers the cat to its right, and long model names are cut off without an ellipsis.

## Script log
```
01:55:56 slim: typing, sprinting, sleeping cats
01:55:57 click empty sky -> probe behind receives it
01:55:59 click ledge -> strip takes it, probe does not
01:56:02 hover cat -> popover
01:56:04 click cat -> popover pinned; front app: probe
01:56:06 pointer leaves -> pinned popover stays
01:56:09 click cat again -> unpinned
01:56:13 HUD [+] -> Full
01:56:17 HUD box [-] -> collapsed to pill
01:56:20 pill [+] -> box expanded
01:56:22 box [_] -> Slim
01:56:29 menu: Pin -> Behind Windows (probe covers strip)
01:56:34 menu: Pin -> Above Windows
01:56:38 menu: Desktop Strip -> Full
01:56:43 menu: Desktop Strip -> Off (window closes)
01:56:48 menu: Desktop Strip -> Slim (reopens)
01:56:51 done; front app: probe
```

Probe click log:
```
click 1 at 900,925
```

Dock check (strip window bounds from WindowServer):
```
shown: Height=76;Width=1920;X=0;Y=910;}1
autohidden: Height=76;Width=1920;X=0;Y=1004;}1
restored: Height=76;Width=1920;X=0;Y=910;}1
```

## Follow-up: popover overlap and name truncation fixed

Rendered offscreen by the app's own screenshot target, using sample sessions (`--screenshot`), from the merged code on `main`.

- `fixed-slim-popover.png`: the Slim popover sits in the space after the last cat, and the selected cat is outlined.
- `fixed-full-popover.png`: the Full popover sits above its cat, away from the other cats and the HUD.
- Long project and model names end with "…".
