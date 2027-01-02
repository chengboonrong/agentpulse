<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/icon-dark.png">
    <img src="assets/logo/icon-light.png" width="128" height="128" alt="AgentPulse icon: a pixel cat's face peeking up from the bottom edge">
  </picture>
</p>

# AgentPulse

English · [简体中文](README.zh-Hans.md) · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · [Bahasa Melayu](README.ms.md) · [AgentPulse website](https://agentpulse.snitco.com/)

Watch your agents work. A native macOS app that shows what the AI coding agents on this
Mac are doing right now: tokens, estimated cost, runtime, CPU and memory, with a pixel cat
per agent whose behaviour follows the agent's real activity.

<p align="center">
  <a href="https://agentpulse.snitco.com/video/agentpulse-en.mp4">
    <img src="site/video/agentpulse-en.png" width="640" alt="Three pixel cats show which sessions are working, waiting for you or idle"><br>
    <strong>▶ Watch the 24-second AgentPulse demo</strong>
  </a>
</p>

This is an early build: **Claude Code**, **Codex CLI**, **OpenCode**, **Grok CLI**,
**Qwen Code** and **Gemini CLI** sessions, five screens (Overview,
Sessions with a per-session detail, Usage, Clean-up and Cats), a menu-bar cat, an 8-bit desktop
strip above the Dock, and desktop widgets. AgentPulse v0.0.19 for Mac also reads
**GitHub Copilot CLI** shutdown summaries and **Goose** token history.
Neither shows live status or cost. See
[docs/roadmap.md](docs/roadmap.md) for what is and is not built.

![Overview, dark](docs/screenshots/dark/overview.png)

## Screenshots

The app's screenshot mode renders the Mac windows with sample Claude Code and Codex
sessions. The widget views also use sample data.

### Window

| Overview, light | Sessions |
|---|---|
| ![Overview, light](docs/screenshots/light/overview.png) | ![Sessions](docs/screenshots/dark/sessions.png) |
| **Minimum size, 880 × 560.** Fewer columns, no sideways scroll. | **No agents.** The empty state. |
| ![Overview at minimum size](docs/screenshots/light/overview-min.png) | ![Empty overview](docs/screenshots/light/overview-empty.png) |
| **Usage.** Daily estimated cost, cache efficiency, today's timeline. | **Session detail.** Context size per request and running cost. |
| ![Usage](docs/screenshots/light/usage.png) | ![Session detail](docs/screenshots/light/session-detail.png) |
| **Appearance.** Choose a sprint runner, coat and eye colour. | |
| ![Appearance](docs/screenshots/dark/cats.png) | |

### Menu bar

Next to the active agent count, the cat changes pose as activity changes. It stays still
between changes by default, including after an upgrade. Turn on **Settings → Animation →
Animate the menu bar cat** to play the running and sprinting loops at your saved speed.
The Touch Bar mirrors the same pose and frame when shown. Wind-up and skid appear
only with animation on. The previews show each pose on light
and dark bars, enlarged 8×.

| Sleeping | Sitting | Looking around | Running | Wind-up | Sprinting | Skid |
|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| ![Sleeping](docs/screenshots/menubar/sleeping.png) | ![Sitting](docs/screenshots/menubar/sitting.png) | ![Looking around](docs/screenshots/menubar/lookingaround.png) | ![Running](docs/screenshots/menubar/running.png) | ![Wind-up](docs/screenshots/menubar/windup.png) | ![Sprinting](docs/screenshots/menubar/sprinting.png) | ![Skid](docs/screenshots/menubar/skid.png) |
| No agents | Idle | Waiting on you | Working | Before a sprint | Heavy output | Stopping |

### Desktop strip

An optional 8-bit strip docked above the Dock, one pixel cat per live agent at its desk:
typing when working, sprinting under heavy output, a "!" when it waits on you, asleep when
idle. Slim (76 pt) and Full (176 pt, with a brick wall and a server rack); a HUD on the right
shows today's figures. Hover or click a cat for its project, model, tokens and cost.

![Desktop strip, Slim, with a cat's popover open](docs/screenshots/strip/slim.png)
![Desktop strip, Full, with a cat's popover open](docs/screenshots/strip/full.png)

### Widgets

<p>
  <img src="docs/screenshots/widgets/data-small-light.png" alt="Small widget, light" height="170">
  <img src="docs/screenshots/widgets/data-small-dark.png" alt="Small widget, dark" height="170">
  <img src="docs/screenshots/widgets/data-small-accented.png" alt="Small widget, tinted style" height="170">
</p>
<p>
  <img src="docs/screenshots/widgets/data-medium-light.png" alt="Medium widget, light" height="170">
  <img src="docs/screenshots/widgets/data-medium-dark.png" alt="Medium widget, dark" height="170">
</p>
<p>
  <img src="docs/screenshots/widgets/stale-medium-light.png" alt="Medium widget with old data" height="170">
  <img src="docs/screenshots/widgets/not-running-medium-light.png" alt="Medium widget when AgentPulse isn't running" height="170">
</p>

Small and medium, light, dark and tinted; then the old-data state (nothing for 75 minutes)
and the app-not-running state.

### Cat in motion

Sprite loops at their real frame timing, on a light and a dark half. The sprint appears only
under heavy output, with a wind-up when it starts and a skid when it stops.

Open **Appearance → Sprint runner** to preview a cat, dog, rabbit, bicycle or motorbike.
Each alternative has three saved colour choices. The selected runner animates on the Mac,
paired phones and Apple Watch during sprints. Widgets show a still frame. [Apple Watch setup](ios/README.md#apple-watch)

| Running | Wind-up | Sprinting | Skid |
|:-:|:-:|:-:|:-:|
| <img src="assets/cats/anim-running.png" alt="Run cycle" width="128"> | <img src="assets/cats/anim-windup.png" alt="Wind-up" width="128"> | <img src="assets/cats/anim-sprinting.png" alt="Sprint" width="128"> | <img src="assets/cats/anim-skid.png" alt="Skid stop" width="128"> |

## What it does

- Finds Claude Code, Codex, OpenCode, Grok CLI, Qwen Code and Gemini CLI sessions, including
  subagents,
  and tails their transcripts (OpenCode's are read from its SQLite store).
  Each row says which agent it is.
- Imports only [GitHub Copilot CLI shutdown summaries](docs/telemetry-spec.md#github-copilot-cli)
  for completed and failed sessions. The first import checks only journals modified since local midnight or 24 hours ago, whichever is earlier. Token increases count on the day of shutdown.
  Each increase is inferred from successive summaries, so totals can be too low or
  too high: a resumed session that restarts its counters can be undercounted, and
  counters that go down, for example after a correction, count again in full.
  Live status, request timing and cost are unavailable.
- Reads only [Goose token history](docs/telemetry-spec.md#goose) from the shared
  CLI and Desktop usage ledger (schema 18, verified against v1.64.0). History
  may only appear after Goose closes. No live status, client attribution or cost.
  **Using Goose with Claude Code or Codex CLI?** If both tools save the same
  usage, combined token totals count it twice, including on widgets and phones.
  Goose adds no cost. Turn off **Goose** in **Settings → Agents** to exclude
  all Goose usage from totals. Collection continues, and turning it back on
  restores the full history, including any overlap.
- Counts repeated copies of a response within a Claude Code transcript once.
  From Codex rollouts it keeps only metadata and discards message, tool and reasoning content.
- Estimates cost from an editable price table. Costs are always labelled as estimates.
- Maps each running session to its process by PID and start time (for Codex, the process
  holding its rollout open), and measures the CPU and resident memory of its whole process
  tree. A Codex process that hosts several sessions is shown as unavailable rather than
  split between them.
- Shows status from the agent's own state: active, waiting, idle, completed, failed
  (Codex reports only active and idle while running).
- Keeps history in a local SQLite database.
- Usage screen: estimated cost per day for 30 days by agent, cache efficiency and what
  caching saved, today's sessions on a timeline, and each agent's plan limit (Claude Code's
  needs the status line command under [Claude Code plan limits](#claude-code-plan-limits)). Clicking a session
  shows its context size per request and its cumulative estimated cost. Days with no stored
  data are drawn as such, never as zero.
- Lets you dress each agent's cat: 47 coats (tabbies, calico, colourpoints, a galaxy…)
  and 7 eye colours in **Appearance → Agent cats**. The widget uses the chosen cat appearance.
- Animates one cat per live agent: sitting when idle, looking around when waiting, running
  when working, and a cartoon-style sprint (spinning legs, speed lines, dust) under heavy
  output.
- An optional desktop strip above the Dock (menu bar or **Settings → Desktop strip**: Off,
  Slim or Full, pinned above or behind your windows). It stays on every Space, follows the
  Dock when it moves or hides, and lets clicks on its empty sky through to the windows
  underneath.
- Lives in the menu bar: a cat that follows overall activity, the number of active agents,
  and a menu with your sessions, today's figures and plan limits. Close the window (⌘W) to keep collecting and syncing
  with paired phones in the background. Reopen it from the menu bar or Dock. Quit (⌘Q)
  stops collection and sync.
- Small and medium desktop widgets (see [macos/README.md](macos/README.md)). The widget's cat
  wears the coat of the agent it follows, so with default settings a widget driven by Codex
  shows Codex's dark cat, not the ginger one.

AgentPulse keeps its data on this machine unless you pair a phone (below). It never stores,
shows or sends prompt, response or file content. Reading a log may load whole lines into
memory; AgentPulse keeps only the metadata it needs and discards the rest. Apart from
requests for phones (below), it makes one kind of network request on its own: the
update check, an HTTPS
`GET https://api.github.com/repos/chengboonrong/agentpulse/releases?per_page=10` with the
headers `User-Agent: AgentPulse/<version>`, `Accept: application/vnd.github+json` and
`Accept-Language: en`, plus the standard `Accept-Encoding` that macOS adds. It sends no
cookies, identifiers or anything about you or your agents; like any connection, GitHub sees
your IP address. GitHub replies with the public list of AgentPulse releases, from
which AgentPulse reads each version, date, notes and page link. It checks every 2 hours by
default; turn off "Check for updates automatically" in Settings to stop that. "Check Now"
works either way. A new release shows an in-app notice and triggers a one-time macOS
notification when system notification permissions allow it. Only clicking "Install Update"
(in the notice or Settings) or the menu's "Update Available" item starts the installer,
[Sparkle](https://sparkle-project.org), which then
asks GitHub for
`https://github.com/chengboonrong/agentpulse/releases/latest/download/appcast.xml` and,
once you confirm in its window, downloads that release's `AgentPulse-<version>.zip`
(GitHub redirects both to `release-assets.githubusercontent.com`). These requests send
`User-Agent: AgentPulse/<version>`, `Accept-Language: en`, an `Accept` header and the
standard `Accept-Encoding`, no cookies and no system profile. A pre-release is not offered
to Sparkle; its button opens the release's GitHub page. Sparkle installs the update only
if its signature checks out, and keeps the running version otherwise. Values AgentPulse
cannot measure are shown as unavailable, not as zero.
Clicking **Check quota** under [Antigravity CLI quota](#antigravity-cli-quota) runs your
installed `agy`, which contacts Google with its own sign-in. AgentPulse reads none of its
credentials and keeps only the balances, in memory.

Phones (in the sidebar; opt-in, see [docs/mobile.md](docs/mobile.md)) make no request until
you start pairing a phone. After a pairing is removed or cancelled, or its code
expires, the Mac asks the relay to delete it, and retries while the app is running,
including after a restart, until the relay confirms deletion or no longer accepts the
pairing's token. Pairing goes through the AgentPulse relay at
`relay.snitco.com` unless you set your own relay address. A paired phone gets the
widget's metadata (live sessions with their project's folder name, today's tokens and cost,
the output rate, the cat) and each reported plan window's usage and reset time. These
are sealed end to end for that phone. AgentPulse never sends paths, prompts or code.
The relay stores that ciphertext and passes on the phone's sealed replies; it can't read
either. "Direct connection" (on by default) also sends
it straight to the phone on the same network: the Mac advertises Bonjour `_agentpulse._tcp`
while a phone is paired, and the connection is encrypted with the pairing's keys.

## Install

AgentPulse requires macOS 14 or later on Apple Silicon. Choose one of these ways to
install the notarized Mac app, then open AgentPulse from Applications.

### Before upgrading from 0.0.19 or earlier

The first launch of this build upgrades the local database to schema 7. It keeps
your history and existing prices. **The upgrade is one-way. AgentPulse 0.0.19
and older cannot open the upgraded database.**

On first open, including `--dump` or `--bench`, AgentPulse saves a private,
standalone backup next to `agentpulse.db` before upgrading an older database.
For example, `agentpulse-schema-6-<id>.db` contains the schema number **before**
the upgrade. Allow roughly another database’s worth of space plus room for
temporary files. Each completed copy stays until you delete it. An interrupted
upgrade can leave an extra copy. If the backup fails, fix the reported problem
and reopen AgentPulse. A fresh install needs no backup.
Anyone who can write to the folder can change both your history and its backup,
so a private folder is safer.

If you share or sync the folder, quit every copy on **every Mac** and wait for
sync to finish before upgrading or restoring. SQLite locks do not coordinate
separate synced copies. For a linked folder or database, work beside the actual
database, using its real name and matching companions throughout these steps.
For example, if the final target is `history`, replace `agentpulse.db` with
`history` below, including in names like `history-wal` and when restoring.
Check for conflicts beside each link first. Do not use hard links.

If the database is missing or empty but recovery files remain, keep every file.
With all copies closed, restore the original database and its matching files
together before reopening. Never guess which database a journal belongs to.

On exFAT and FAT32, AgentPulse cannot publish a private backup without risking
replacement. With all copies closed, copy the complete data folder, including
the actual database and its companions, to a private local APFS folder. Check
the copy and point AgentPulse at it before reopening. Keep the original.

1. Before updating, choose **Quit AgentPulse** from the menu bar. Closing the
   window leaves the app running. Stop any command-line copies too.
2. In Finder, choose **Go → Go to Folder** and enter
   `~/Library/Application Support/AgentPulse`. If you set `AGENTPULSE_DATA_DIR`,
   use that directory instead.
3. **Optional manual backup.** Copy `agentpulse.db` and any accompanying `agentpulse.db-wal`,
   `agentpulse.db-shm` and `agentpulse.db-journal` files together to a new,
   private folder outside the data directory. Before updating, compare the
   file names and sizes in the backup with the originals.

To roll back, quit **all** copies again and keep them closed. Move the upgraded
`agentpulse.db` and all its companion files listed above together to a **different**
folder. For an automatic backup, copy just the chosen backup into the data
directory as `agentpulse.db`, leaving the backup intact. For a manual backup,
copy the entire saved set back with its original names. Never mix sets.
Reinstall and open the version used before the upgrade. Activity after the
backup may be lost.

For a 0.0.19 backup, download the DMG or ZIP from the
[AgentPulse 0.0.19 release](https://github.com/chengboonrong/agentpulse/releases/tag/v0.0.19).
The install script and Homebrew cask don’t let you select an older version.

**After an interruption**, quit all copies again and wait for sync. In Finder,
press **Command-Shift-.** to show hidden items. Only after confirming you have
your history, remove abandoned `.agentpulse-<id>.tmp` staging folders beside it
(including `copy.db` and its companions). Earlier previews may leave a file with
that same temporary name and suffixes `-journal`, `-wal` or `-shm`. The ID is 24
hexadecimal characters. Leave the live database, its companions and finished
`agentpulse-schema-…` backups alone. If unsure, keep the files.

### Recovering missing prices

At launch, AgentPulse tries to fill in missing estimates without changing known
charges, including zeroes. Older Claude Code and Codex responses need matching
records in previously tracked transcripts. A database lock can stop recovery
without losing saved data. It won't retry automatically during that run. Once
the lock clears, quit and reopen AgentPulse. AgentPulse may skip an inaccessible
subfolder without showing a message. Restore folder access before reopening.
See [known limits](docs/telemetry-spec.md#known-pricing-and-recovery-limits).

A custom `pricing.toml` in the data directory replaces the entire built-in table.
Check it before the first launch. AgentPulse doesn't fill gaps in a valid file
with built-in rates. If the file is invalid, AgentPulse reports the error and
uses built-in rates. Fixing the file later won't change estimates saved during recovery.

The 0.0.19 table lacks Claude Opus 5.6, Claude Sonnet 5.6, GPT-6.2 Sol,
GPT-6.2 Astra and GPT-6.3 Astra. Copy each missing model's complete `[[model]]` entry,
including any `[model.long_context]` section, from the
[built-in table](crates/agentpulse-cost/pricing.toml). For existing GPT entries,
add the matching `cache_write_30m` rate to both the model and its long-context
section, if present. Without that rate, Codex responses with cache writes stay
unpriced. Save the file, then quit and reopen AgentPulse.

### Homebrew

```sh
brew install --cask chengboonrong/tap/agentpulse
```

Use `brew upgrade --cask chengboonrong/tap/agentpulse` for Homebrew-managed updates.
If you installed from the original tap, keep using `brew upgrade --cask chengboonrong/agentpulse/agentpulse`.

### Shell

```sh
curl -fsSLo install-agentpulse.sh https://raw.githubusercontent.com/chengboonrong/agentpulse/main/scripts/install.sh &&
  sh install-agentpulse.sh
```

The script verifies the release and installs it in `/Applications`. To install only
for your account, run `sh install-agentpulse.sh "$HOME/Applications"` instead.
The installer stops if AgentPulse is already in the chosen directory. Use the app's
update command for an existing shell installation.

## Build from source

Install [stable Rust](https://rustup.rs/), [Xcode 26 or later](https://developer.apple.com/xcode/)
and XcodeGen. Select the full Xcode installation and finish its first-launch setup.
Install the [Metal Toolchain](https://developer.apple.com/documentation/Xcode/downloading-and-installing-additional-xcode-components)
from Xcode’s Components settings if it is missing.

```sh
brew install xcodegen
git clone https://github.com/chengboonrong/agentpulse.git
cd agentpulse
scripts/bundle.sh --local
open target/bundle/AgentPulse.app
```

This builds the app bundle with its widgets and Swift bridges, using an ad hoc
signature for use on your Mac. See [macos/README.md](macos/README.md) for
certificate-signed development builds and notarized releases.

The first build fetches GPUI from the Zed repository at a pinned commit and takes a few
minutes.

For development, you can also run the Rust app directly without the bundled Swift components.

```sh
cargo run --release -p agentpulse-app             # app window
cargo run --release -p agentpulse-app -- --dump    # one snapshot as JSON
cargo run --release -p agentpulse-app -- --bench   # collector overhead over 20 s
cargo test --workspace
```

## Configuration

| Setting | How |
|---|---|
| Data directory | `AGENTPULSE_DATA_DIR` (default `~/Library/Application Support/AgentPulse`) |
| Claude Code directory | `CLAUDE_CONFIG_DIR` (default `~/.claude`) |
| Codex directory | `CODEX_HOME` (default `~/.codex`) |
| OpenCode store | `XDG_DATA_HOME` (default `~/.local/share`), then `opencode/opencode.db` |
| Grok CLI directory | `GROK_HOME` (default `~/.grok`) |
| Qwen Code directory | `QWEN_RUNTIME_DIR` (default `~/.qwen`) |
| Gemini CLI directory | `GEMINI_CLI_HOME`, then `.gemini` (default `~/.gemini`) |
| Goose store | `$GOOSE_PATH_ROOT/data/sessions/sessions.db` or `$XDG_DATA_HOME/goose/sessions/sessions.db` (default `~/.local/share/goose/sessions/sessions.db`) |
| GitHub Copilot CLI directory | `COPILOT_HOME` (default `~/.copilot`) |
| Prices | A valid `pricing.toml` in the data directory replaces the [built-in table](crates/agentpulse-cost/pricing.toml) entirely. If the file is invalid, AgentPulse uses built-in rates. Later edits won't change estimates saved during recovery. Quit and reopen after editing. |
| Animation on/off | `AGENTPULSE_ANIMATION=on` or `off` overrides **Play animations**. The menu bar and Touch Bar also require **Animate the menu bar cat**. macOS Reduce Motion stops all cat animation. |
| Animation speed | The Settings screen. `AGENTPULSE_ANIMATION_SPEED=1.5` (0.25 to 3) overrides it |
| Log level | `AGENTPULSE_LOG=debug` |
| Cat coats | Under **Appearance → Agent cats**, pick an agent, coat and eye colour. Choices are saved to `settings.json` |

### Antigravity CLI quota

In **Usage → Antigravity CLI**, click **Check quota** to see the remaining five-hour
and weekly balances by model group and any reset times Google reports. This appears
when AgentPulse starts with `agy` in `~/.local/bin`, `/opt/homebrew/bin` or `/usr/local/bin`.
Use Antigravity CLI 1.5.22 or later with a Google account.

Only that click runs `agy --version` and then [`agy usage --json`](https://antigravity.google/docs/cli/commands/usage/).
The CLI contacts Google using its own sign-in and may start helpers configured for it.
AgentPulse keeps the reading in memory
on this Mac until the next check or quit. Check again after a reset or account switch.
These balances belong to Antigravity. Gemini CLI and Claude Code have separate limits.

### Claude Code plan limits

Claude Code writes its 5-hour and weekly plan usage nowhere on disk. It hands it only to a
[status line command](https://code.claude.com/docs/en/statusline), and only on Pro, Max
and Ultra plans. AgentPulse does not change your Claude Code settings. To show these limits,
set `statusLine` yourself in Claude Code's `settings.json` (in `~/.claude`, unless you set
`CLAUDE_CONFIG_DIR`):

```json
"statusLine": {
  "type": "command",
  "command": "p=$(cat); case $p in *'\"rate_limits\"'*) f=\"${CLAUDE_CONFIG_DIR:-$HOME/.claude}/agentpulse-rate-limits.json\"; printf %s \"$p\" > \"$f.$$\" && mv \"$f.$$\" \"$f\";; esac; printf %s \"$p\" | { YOUR_STATUS_LINE; }"
}
```

Replace `YOUR_STATUS_LINE` with the value of your current `statusLine.command`, pasted
exactly as it appears in `settings.json`. If you have none, delete
`; printf %s \"$p\" | { YOUR_STATUS_LINE; }`. The command saves Claude Code's status line data
to `agentpulse-rate-limits.json`, then passes it on unchanged. AgentPulse never sends
this file off your Mac. It holds session metadata such as the model, working directory and
cost. It can include the session's title: a name you set, or one Claude Code generates, such
as a short summary of your first prompt. AgentPulse uses only its `rate_limits`.
The reading is as current as Claude Code's last status line update. To stop, restore
your old `statusLine`, delete the file, and reopen AgentPulse.

## Documentation

- [docs/repository-audit.md](docs/repository-audit.md): what was learned from related projects and GPUI.
- [docs/architecture.md](docs/architecture.md): crates, data flow and decisions.
- [docs/telemetry-spec.md](docs/telemetry-spec.md): what is read, how each number is derived, and how sure it is.
- [docs/roadmap.md](docs/roadmap.md): status and next steps.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT), at your option.
