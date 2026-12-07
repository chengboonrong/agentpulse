# Phone app redesign: build spec

Source of truth: `design/phone/mac-detail-v2.html` (the Mac screen, from Juice). Open it in
a browser to see it. Every other phone screen is built only from its system below.
References behind it: `research/phone/patterns.md`.

## Owner-approved corrections to the design (do not build these parts)

- No "Error" status pill. The payload's counts are only needs you / working / idle.
- No per-session meter bars (the 12-tick bars). There is no history data.
- No bottom tab bar (Macs / Catalog / Profile). The app has no tabs.
- Status words are the app's own: "needs you", "working", "idle" (not "Waiting").
- The cat is the app's real sprite from the payload (`CatView`), not the black cat drawn
  in the HTML. Keep its pixel-crisp rendering and its existing animation rules.
- Costs stay marked as estimates ("est.", and the payload's cost note).

## Tokens (light, from the HTML)

| Token | Light | Dark (derived, the design has no dark) | Job |
|---|---|---|---|
| ground | #F0EEF3 | #121114 | Screen background |
| ink | #171516 | #F3F1F5 | Titles, values |
| muted | #6B6970 | #9A979E | Subtitles, labels, meta (the HTML's #929093 is 2.8-3.0:1 on ground/card; #6B6970 is 4.7-5.1:1) |
| card | #FAF8FA | #1D1B20 | Cards, round buttons |
| border | #D7D5D8 | #34313A | 1px card / pill / button border |
| pill | #F0F0E7 | #26242B | Status pills |
| chip | #FAFAFA | #2E2B33 | Count chip inside a pill |
| bubble | #F1F0E9 | #26242B | Speech bubble |
| sky-top | #75A9EF | #22305E | Sky gradient 0% |
| sky-mid | #C7E0F3 | #3B3F70 | Sky gradient 52% |
| sky-bot | #F4F2EC | #1D1B20 | Sky gradient 100% |
| sky-border | #F5F3EC | #1D1B20 | 10px frame around the sky |
| dot-needs-you | #F0B429 | #F0B429 | Status dot |
| dot-working | #2DA67A | #3CC08F | Status dot |
| dot-idle | #A6A5A8 | #7E7C82 | Status dot |
| remove-bg | #D7B8B5 | #4A2F2E | Remove button fill (label in ink) |
| badge-opus | #B8A8DC | same | Project badge tint when model contains "opus" |
| badge-gpt | #A6D8D0 | same | model contains "gpt" or "codex" |
| badge-sonnet | #F0D8A8 | same | model contains "sonnet" |
| badge-haiku | #F0B429 | same | model contains "haiku"; anything else: border colour |

Badge label colour is always #171516 (the tints are light in both modes).

## Type

The HTML uses Inter. Use the platform system font (SF Pro / Roboto); no bundled fonts.
Tabular digits for every number. Floor: no text below 11pt, and nothing that carries data below 12pt.

| Role | Size / line | Weight | Extra |
|---|---|---|---|
| Screen title | 30 / 36 | semibold (600) | tracking -0.6 |
| Subtitle | 15 / 21 | regular | muted |
| Bubble | 16 / 23 | medium (500) | |
| Section title, session name | 17 / 24 | medium | |
| Metric value | 25 / 30 | semibold | tracking -0.5, tabular |
| Pill text | 13 / 18 | medium | |
| Count chip | 12 | semibold | |
| Metric label, section count | 12-13 / 16-18 | regular | muted |
| Session meta | 13 / 18 | regular | muted, tabular (HTML had 11.5; raised for legibility) |
| Badge letter | 11 | semibold | badge 18pt square (HTML had 10 on 16) |

## Shapes and spacing

- Screen side padding 20. Card radius 22, padding 18 x 20, 1px border, no shadow.
- Sky band: 12 side margin, radius 44, 10px sky-border frame, vertical gradient
  sky-top -> sky-mid (52%) -> sky-bot. Height: fit content (cat, bubble, pills) with
  generous air; the HTML's 700px is too tall for a phone, aim for ~420-460pt.
- Inside the sky, top to bottom: the cat (about 188pt wide, centred), the speech bubble
  (radius 22, padding 18 x 22, a small rotated-square tail on its lower left), then the
  status pills centred and wrapping, gap 9.
- Status pill: radius 24 (capsule), padding 12 x 14, 1px border, pill fill; a 10pt dot,
  6 gap, label, then a count chip (radius 10, padding 3 x 8, chip fill, 1px border).
- Round button (back, settings, add): 46pt circle, card fill, 1px border, muted icon.
- Header: round back button at left, title + subtitle to its right (title left edge 70).
- Gaps: header -> sky 18; sky -> today card 22; today -> "Sessions" 36; header -> list 16;
  between session cards 14.
- Motion (respect Reduce Motion): cards rise 12pt + fade in, staggered ~70ms; bubble
  scales from 0.96; pills rise 6pt. Press: scale 0.98.

## Mac screen content (top to bottom)

1. Header: back, title = Mac name, subtitle "4 agents · As of 1:38 AM · Connected
   directly" (relay: "Through the relay"). Stale / unreachable / problem / update notices
   go directly under the header as a card with muted text (keep the existing wording).
2. Sky band with the cat. Bubble text from the state, first match wins:
   needs you > 0: "<first needs-you project> is waiting for you." (more than one:
   "<project> and <n> more are waiting for you.");
   working > 0: "<n> agent(s) working."; idle only: "All quiet."; no sessions: "No live
   sessions." Stale: prefix the existing "last known" wording. Localise like the
   existing strings.
3. Pills: needs you n, working n, idle n (always all three, 0 allowed).
4. Today card: 3 columns, Tokens / Est. cost / Output; values from the payload.
5. "Sessions" + "<active> of <total> active" (active = not idle).
6. Session cards: top row = status pill (dot + word, no chip) then project badge (16pt
   square, radius 5, project's first letter uppercased, tint by model) + project name;
   meta row = "1.2M tokens", "$4.10 est.", running timer, gap 18. Cards stay tappable
   where sessions are selectable today (iPad / tablet panes).
7. Cost note centred, muted 13 (the payload's note).
8. Remove button: full width, radius 22 (pill), remove-bg, ink label, trash icon,
   "Remove" keeps its confirmation dialog.

## Other screens, from the same system

- **Macs list**: header title "Macs" with round settings and add buttons at the right.
  Each Mac is a card: a 64pt sky tile (radius 16, the sky gradient) holding the Mac's cat
  sprite (grey silhouette when there is no payload yet), then name (17 medium), the three
  status pills in compact form (dot + count only, pill padding 6 x 10), and the muted
  "Updated 1 minute ago · Direct" line. Problems in muted text with the existing wording.
- **Empty state (no Macs)**: the sky band with the sleeping/silhouette cat, bubble with
  the existing three pairing steps, and a full-width "Pair a Mac" button (ink fill, card
  text, pill radius).
- **Session (iPad / tablet pane)**: header + one card with Status (pill), Model, Running
  for, Tokens, Cost rows (label muted, value ink 17), "As of" note below.
- **Settings, Notifications, Pair**: keep the platform controls (toggles, pickers,
  camera, buttons) and all behaviour. Restyle only: ground background, grouped sections
  as cards (card fill, 1px border, radius 22), section titles 17 medium, footers muted 13,
  round header buttons. No new features.

## Out of scope

Widgets, Live Activity, the watch app, notifications content, store screenshots.
