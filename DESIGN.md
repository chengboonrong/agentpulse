---
name: AgentPulse
description: An offline observatory for AI coding agents, where each session is a pixel cat on its own stage.
colors:
  ground: "#F0EEF3"
  sidebar: "#EAE7EF"
  surface: "#E6E3EC"
  border: "#D7D5D8"
  selected: "#FAF8FA"
  ink: "#171516"
  muted: "#5E5C63"
  warning: "#B4690E"
  error: "#B83B3B"
  banner: "#F5F3EC"
  banner-border: "#D7D5D8"
  card: "#FAF8FA"
  keyline: "#D7D5D8"
  pill: "#F0F0E7"
  chip: "#FAFAFA"
  bubble: "#F1F0E9"
  sky-border: "#F5F3EC"
  sky-top: "#75A9EF"
  sky-mid: "#C7E0F3"
  sky-bot: "#F4F2EC"
  stage-claude: "#E8EFFA"
  stage-codex: "#E4ECF7"
  stage-ended: "#ECEAEF"
  need-halo: "#F6E5BD"
  need-border: "#9A6500"
  switch-on: "#1F7A59"
  switch-off: "#6B6970"
  ended-outline: "#525057"
  remove-bg: "#D7B8B5"
  dot-need: "#F0B429"
  dot-sprint: "#D97706"
  dot-work: "#2DA67A"
  dot-idle: "#A6A5A8"
  dot-fail: "#C94A4A"
  dot-ended: "#C6C4CA"
  series-claude: "#C86428"
  series-codex: "#4E65C4"
  dark-ground: "#121114"
  dark-sidebar: "#17161A"
  dark-surface: "#222027"
  dark-border: "#34313A"
  dark-selected: "#26242B"
  dark-ink: "#F3F1F5"
  dark-muted: "#A4A1AA"
  dark-warning: "#F0B429"
  dark-error: "#F07B78"
  dark-banner: "#26242B"
  dark-banner-border: "#34313A"
  dark-card: "#1D1B20"
  dark-keyline: "#34313A"
  dark-pill: "#26242B"
  dark-chip: "#2E2B33"
  dark-bubble: "#26242B"
  dark-sky-border: "#1D1B20"
  dark-sky-top: "#22305E"
  dark-sky-mid: "#3B3F70"
  dark-sky-bot: "#1D1B20"
  dark-stage-claude: "#262B45"
  dark-stage-codex: "#232C42"
  dark-stage-ended: "#242228"
  dark-need-halo: "#3D3014"
  dark-need-border: "#F0B429"
  dark-switch-on: "#3CC08F"
  dark-switch-off: "#9A979E"
  dark-ended-outline: "#D7D5DC"
  dark-remove-bg: "#4A2F2E"
  dark-dot-need: "#F0B429"
  dark-dot-sprint: "#F59E0B"
  dark-dot-work: "#3CC08F"
  dark-dot-idle: "#7E7C82"
  dark-dot-fail: "#EF6C6C"
  dark-dot-ended: "#524F59"
  dark-series-claude: "#F0A070"
  dark-series-codex: "#95A4F0"
  badge-ink: "#171516"
  badge-opus: "#B8A8DC"
  badge-gpt: "#A6D8D0"
  badge-sonnet: "#F0D8A8"
  badge-haiku: "#F0B429"
  badge-default: "#D7D5D8"
typography:
  headline:
    fontFamily: ".AppleSystemUIFont, SF Pro, system-ui"
    fontSize: "28px"
    fontWeight: 600
    fontFeature: "\"tnum\" 1"
  figure:
    fontFamily: ".AppleSystemUIFont, SF Pro, system-ui"
    fontSize: "25px"
    fontWeight: 600
    fontFeature: "\"tnum\" 1"
  plate:
    fontFamily: ".AppleSystemUIFont, SF Pro, system-ui"
    fontSize: "17px"
    fontWeight: 500
    fontFeature: "\"tnum\" 1"
  row-title:
    fontFamily: ".AppleSystemUIFont, SF Pro, system-ui"
    fontSize: "15px"
    fontWeight: 500
    fontFeature: "\"tnum\" 1"
  body:
    fontFamily: ".AppleSystemUIFont, SF Pro, system-ui"
    fontSize: "13px"
    fontWeight: 400
    fontFeature: "\"tnum\" 1"
  label:
    fontFamily: ".AppleSystemUIFont, SF Pro, system-ui"
    fontSize: "12px"
    fontWeight: 400
    fontFeature: "\"tnum\" 1"
  status:
    fontFamily: ".AppleSystemUIFont, SF Pro, system-ui"
    fontSize: "12px"
    fontWeight: 500
    lineHeight: "16px"
    fontFeature: "\"tnum\" 1"
rounded:
  control: "8px"
  inset: "10px"
  nav: "12px"
  stage: "16px"
  card: "22px"
  sky: "26px"
  frame: "34px"
  full: "9999px"
spacing:
  xs: "4px"
  s: "8px"
  m: "12px"
  l: "16px"
  xl: "24px"
  group: "32px"
components:
  sky-frame:
    backgroundColor: "{colors.sky-border}"
    rounded: "{rounded.frame}"
    padding: "10px"
  bubble:
    backgroundColor: "{colors.bubble}"
    textColor: "{colors.ink}"
    rounded: "{rounded.card}"
    padding: "14px 22px"
  status-pill:
    backgroundColor: "{colors.pill}"
    textColor: "{colors.ink}"
    typography: "{typography.status}"
    rounded: "{rounded.full}"
    padding: "4px 10px"
  count-chip:
    backgroundColor: "{colors.chip}"
    rounded: "{rounded.inset}"
    padding: "2px 8px"
  today:
    backgroundColor: "{colors.card}"
    rounded: "{rounded.card}"
    padding: "18px 22px"
  roster-cell:
    backgroundColor: "{colors.card}"
    textColor: "{colors.ink}"
    rounded: "{rounded.card}"
    padding: "16px 18px"
  chart-card:
    backgroundColor: "{colors.card}"
    rounded: "{rounded.card}"
    padding: "20px"
  nav-item:
    textColor: "{colors.muted}"
    rounded: "{rounded.nav}"
    padding: "5px 11px"
  nav-item-selected:
    backgroundColor: "{colors.selected}"
    textColor: "{colors.ink}"
  session-row:
    rounded: "{rounded.inset}"
    padding: "8px 0"
  banner:
    backgroundColor: "{colors.banner}"
    typography: "{typography.label}"
    rounded: "{rounded.inset}"
    padding: "8px 12px"
  tooltip:
    backgroundColor: "{colors.card}"
    textColor: "{colors.ink}"
    typography: "{typography.label}"
    rounded: "{rounded.control}"
    padding: "4px 8px"
---

# AgentPulse desktop design system

The macOS window shares the sky, status pills, project badges and Today metrics with the
[phone design](design/phone/SPEC.md). The desktop keeps its sidebar, multi-column roster,
session history and detail charts. The tokens above mirror the GPUI theme in
[`ui.rs`](crates/agentpulse-app/src/ui.rs). Widgets have their own SwiftUI styling.

## Surfaces and type

| Surface | Light | Dark |
| --- | --- | --- |
| Ground | #F0EEF3 | #121114 |
| Sidebar | #EAE7EF | #17161A |
| Card | #FAF8FA | #1D1B20 |
| Border and keyline | #D7D5D8 | #34313A |
| Ink | #171516 | #F3F1F5 |
| Muted | #5E5C63 | #A4A1AA |
| Pill | #F0F0E7 | #26242B |
| Count chip | #FAFAFA | #2E2B33 |
| Speech bubble | #F1F0E9 | #26242B |
| Sky at 0%, 52%, 100% | #75A9EF → #C7E0F3 → #F4F2EC | #22305E → #3B3F70 → #1D1B20 |

Use flat cards with a 22px radius and 1px borders. Reserve gradients for the sky and
live cat stages. The desktop muted colours keep secondary text legible on sidebar,
hover and selected fills. The contrast test checks 4.5∶1 for text and 3∶1 for chart
marks, switch thumbs and the highlighted roster border.

Use system SF Pro with tabular digits throughout. Screen titles are 28px semibold,
headline values 25px semibold and project names 17px medium. Table names use 15px
medium. Body text is 13px and secondary labels are 12px. The 11px project initial
always uses dark ink on a light tint.

## Window and navigation

The default window is 1120 × 720 and the minimum is 880 × 560. The full-height 176px
sidebar leaves 38px for the title bar. The scrolling content column has 24px side
padding. The selected tab has a 1px border, a 12px radius and a semibold label.
Reserve the border on inactive items so keyboard focus never moves the layout.

The sidebar is the window's only glass: its colour at 70% (light) or 75% (dark) over the
blurred desktop, with every label in ink because muted text falls below 4.5∶1 there. Under
Reduce Transparency or Increase Contrast it is opaque with muted inactive labels. Content,
cards, cells and pills stay opaque.

## Overview

The header shows the local live count, today's cost estimate and the tightest plan
limit. Indexing and error notices precede the sky.

- **Sky.** A 10px frame surrounds the vertical gradient. Centre the first live
  session's animated sprite above a 520px maximum-width bubble with a lower-left
  tail. The 16px medium message names the first project needing attention and
  counts any others. Otherwise it gives the working count, quiet state or empty state.
- **Status counts.** Always show needs you, working and idle, including zeroes.
  Each capsule has a 10px dot, 13px label and 12px semibold count chip. Sprinting
  contributes to working. Wrap the group when space runs out.
- **Today.** Three equal columns show total tokens today, estimated cost today and
  the current aggregate output rate in tokens per second. Keep the estimate marker
  and use a dash for unavailable values.
- **Sessions.** The active count includes waiting and working sessions. The total
  also includes idle sessions. Recent history stays out of both counts.

### Roster and session detail

Use one to three whole columns with a 340px minimum cell width and 16px gaps. The
order is needs you, sprinting, working, idle, failed and ended. Preserve snapshot
order within each rank and include the three most recent non-live sessions.

Each cell pairs a 76px sky tile with the status pill, project badge and name. Below
are an activity note, estimated cost, tokens and provider. A needs-you cell uses a
high-contrast amber border and a 3px halo. Keyboard focus uses the same space in ink.
A change of rank lifts the cat 6px over 250ms when motion is enabled. Ended cats
sleep on a neutral tile in greyscale at 60% opacity.

The compact pill pairs an 8px dot with a 12px status word. Keep the word visible
for every state. The 18px badge uses the project's first alphanumeric character,
uppercased. Opus uses lavender, GPT and Codex mint, Sonnet sand, Haiku amber and
other models light grey in both appearances.

Opening a cell or a table row shows Session Detail with a 168 × 120 stage, the
same pill and badge, project metadata and charts. The Sessions table gives the
cat and pill 152px. Long translations wrap below the cat. Numeric columns align
right. Narrow windows drop Model, Started and Claude Code's recorded cost together.

## Menu bar menu

A native `NSMenu`, so clicks, arrow keys and dismissal are the system's. From the top:
the counts and freshness, up to five sessions (those waiting for you first), then a
panel each for cost, output, the agents' CPU and memory, and every agent's plan limits.
A session is a native item with a 40 × 24 tile: its cat on sky while working, on amber
when it needs you and on grey at rest. Panels are 360px wide or as wide as the menu,
with a 20pt SF Symbol, a 13px semibold headline and 11px details. Figures align right.
Plan bars use the colours below.

## Charts and controls

Chart cards use 20px padding. Draw 1px gridlines and a muted baseline. Missing days
use three faint dots. Plan bars use the provider colour below 75%, the warning
colour from 75%, the error colour from 90% and muted when stale.

Appearance uses a sky behind the paired cat preview. Eye chips and coat swatches
use 1px borders with ink for the selection. Settings switches use green and grey
tracks with a card-coloured thumb. The pairing confirmation uses card text on
green. Armed removal buttons use ink on the theme's removal fill. Keep keyboard
focus visible and preserve the existing confirmation steps.
