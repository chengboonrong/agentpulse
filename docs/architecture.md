# Architecture

AgentPulse watches AI coding agents running on this Mac. It reads the files the agents
already write, measures their processes, and shows the result in a native window. On its own
it makes one network call, the update check. Clicking **Check quota** runs the Antigravity
CLI, which contacts Google, and a paired phone uses the relay (see
[telemetry-spec.md](telemetry-spec.md#network)). It stores no conversation content.

## Data flow

```text
 agent files                     collector thread                         UI thread (GPUI)
┌────────────────────┐   poll   ┌──────────────────────────────┐ snapshot ┌──────────────────┐
│ ~/.claude/projects │ ───────▶ │ adapters → PollBatch each     │ ───────▶ │ views render the │
│ ~/.claude/sessions │          │ storage  → idempotent upsert  │ channel  │ latest snapshot  │
│ ~/.codex/sessions  │          │ cost     → price per response │          │ cat animators    │
└────────────────────┘          │ process  → tree CPU / RSS     │          └──────────────────┘
 OS process table  ───sample──▶ │ core     → status, rates      │
 (+ codex open files)           │                               │
                                └───────────────┬──────────────┘
                                                ▼
                                   SQLite (sessions, usage_events,
                                           ingest_files)
```

The UI never reads agent files or the database. It receives a `Snapshot` and draws it.
The one message the other way is which session's detail is open: the window sends that key
over a channel, the collector wakes, queries that session's requests and carries them in
the following snapshots. Collectors know nothing about GPUI, so they are tested headless
and `agentpulse --dump` prints a snapshot as JSON with no window.

## Crates

| Crate | Responsibility | Depends on |
|---|---|---|
| `agentpulse-core` | Domain types, the `AgentAdapter` trait, pure rules (status, active time, rolling rate) | serde |
| `agentpulse-telemetry` | Claude Code and Codex adapters, and the file tailing they share (`tail.rs`: cached file list, hot files, 5 s rescan, read budget) | core, process |
| `agentpulse-cost` | Price table (TOML) and per-response cost | core |
| `agentpulse-process` | Process sampling through libproc, PID-reuse check, tree attribution, open files of a process | core, libc |
| `agentpulse-storage` | SQLite schema, migrations, idempotent ingestion, totals | core, rusqlite |
| `agentpulse-animation` | Original cat sprites, coats and eye colours (`coats.rs`), and the animation state machine | core |
| `agentpulse-platform-macos` | AppKit bridge: menu-bar status item (with its update item), Reduce Motion; whole-Mac GPU through IOKit; `fetch` (`fetch.rs`), one HTTPS GET through an ephemeral NSURLSession | objc2, block2 |
| `agentpulse-app` | Collector loop, app hub, GPUI window, menu-bar cat, widget export, settings (`settings.rs`), the update check (`updates.rs`: parse and compare GitHub's release list; scheduled by the hub), the `agentpulse` binary | all of the above, gpui |

The handoff brief proposed nine crates. One is not created yet because it would be
empty: `agentpulse-ui`. The UI lives in the app crate: `ui.rs` holds the window, Overview
and Sessions, `ui/charts.rs` the Usage screen and the session detail, `ui/cats.rs` the
Appearance screen, and `ui/settings.rs` the Settings screen (animation, update check) and the
new-release banner shown on the other screens. Charts are drawn by hand (divs for bars that carry a tooltip, `canvas` for lines
and dense series); there is no chart library.

Outside the Rust workspace, `macos/` holds the Swift widget extension and `scripts/bundle.sh`
assembles and signs `AgentPulse.app`.

## Decisions

### GPUI pinned to a Zed commit
`gpui` and `gpui_platform` come from `zed-industries/zed` at
`27bbbc1cc480a7500cec122f120e796d1fb8500c`. The crates.io release (0.2.2) predates the
current API by 13 months, and the only crates.io packaging of the current API is a
third-party mirror. Both sources were built and launched on macOS 27 before choosing. The
rev is the single place to bump; `Cargo.lock` pins everything else.

`runtime_shaders` is enabled so the build does not need Xcode's separately downloaded Metal
Toolchain. Shaders compile at launch instead. For a distributed release build, install the
toolchain and drop the feature.

Unstable surface used: window and titlebar options, `canvas` painting, `cx.spawn` async
closures, window appearance and activation observers. See `repository-audit.md` for the
list and the gaps (no status item, no Reduce Motion wiring, no release-build window capture).

### Threads and a channel, no async runtime
One collector thread does blocking file and SQLite I/O and sends snapshots over a channel.
The UI awaits the channel, so it wakes when there is something new and not on a timer.
Tokio is not a dependency: nothing here is concurrent I/O. It can be added when an adapter
needs it.

### Adapters are polled and stateless about progress
`AgentAdapter::poll(offsets, since)` returns a `PollBatch`. Offsets live in SQLite and are
written in the same transaction as the data they cover, so a crash cannot skip or repeat
records. The collector holds a list of adapters (Claude Code, and Codex when a Codex root
can be named) and polls each one in turn. Errors are kept per adapter: one failing adapter
keeps its last good data and reports its error, and the others carry on. A missing agent
directory is not an error. A broken or missing agent never takes the window down.

Sessions and live-session meters are keyed by `(provider, session id)`, so two agents can
never merge rows even if their ids collide.

### Every measurement says how it is known
`Reading::Measured`, `Reading::Estimated` and `Reading::Unavailable` are distinct in the
types and in the UI. Costs are always `Estimated`. CPU is `None` until two samples exist.
Sessions with no verified local process have `Unavailable` resources and no PID.

### Idempotent token accounting
A usage event is keyed by `(provider, event_id)`, where `event_id` is the API response id.
It belongs to the session named in the record itself, not to the file it was found in,
because Claude Code copies history between session files.
Re-reading a file, reading duplicate records, or seeing the same response in two files all
converge on one row. On conflict the larger usage wins, so order does not matter.
Session totals are sums over rows, never running counters.

### Prices are data
At startup the app loads the [embedded rates](../crates/agentpulse-cost/pricing.toml)
or a complete replacement from `pricing.toml` in the data directory (by default
`~/Library/Application Support/AgentPulse`). If loading the custom table fails,
the app reports the error and uses the embedded rates. Correcting the file later
does not change estimates saved during recovery. A valid table never draws
missing rates from the embedded table.

Ingestion prefers an agent's recorded charge. Otherwise it estimates each
response at the applicable model and tier rates. Missing prices are stored as
SQL `NULL`, distinct from a known zero.

On each launch the collector scans through the last event present at startup,
up to 1,024 rows per tick. It uses the current table and stored request flags to
fill eligible gaps. Recovery never reprices a known amount, including zero.
Claude Code and Codex rows from before schema 7 lack those flags. For unpriced
rows, a second pass reads previously tracked transcripts and requires a match
on provider, response ID, session, model, timestamp and token counts. It saves
recovered flags even if the rate is still missing, so a later launch can use a
new rate without rereading the transcript.

Recovery commits in batches. A database error such as a lock stops both passes
for that run. Committed work survives. A folder discovery error stops replay
only for the affected provider. Discovery may skip an unreadable subfolder
without a message in the app. Resolve the lock or restore folder access, then
quit and reopen the app to retry. See [pricing and recovery limits](telemetry-spec.md#known-pricing-and-recovery-limits).

### Process sampling uses libproc directly, not sysinfo
`sysinfo` 0.40 was tried first and dropped. On macOS it leaves a process's CPU reading at
its last non-zero value when the process goes idle, which would overstate agent CPU
indefinitely, and one sample cost 24 ms. Calling `proc_listallpids`, `proc_pidinfo` and
`proc_pid_rusage` directly costs about 3 ms, reads exactly zero for an idle process, and
matches `ps` for tree size and memory.

### Process identity is PID plus start time
A live session is attached to a process only when the PID exists and its OS start time
matches what the agent recorded. Each process is attributed to its nearest agent ancestor,
so nested agents never count a process twice.

Codex writes no registry, so a Codex session is live when a `codex` process holds its
rollout open (found through libproc's file-descriptor calls). The process is attached only
when it holds exactly one root session; a process hosting several sessions still bounds the
process tree but is counted for none of them, so its CPU and memory are never split by
guesswork or counted twice.

### The app outlives its window
A hub entity, not tied to any window, owns the snapshot stream, the menu-bar cat and the
status item. The window observes the hub and holds only view state. Closing the window
leaves the collector and the menu bar running; "Open AgentPulse" in the menu or a Dock
click brings a window back, and only Quit ends the process. The window and the menu bar
read the same snapshot, so they cannot disagree.

### Menu bar through AppKit, kept cheap
GPUI has no status item, so `agentpulse-platform-macos` wraps `NSStatusItem`. The cat is a
template image (macOS tints it for light and dark menu bars) at a fixed width, so nothing in
the menu bar shifts when its pose changes. By default, the menu bar holds the first
frame of each pose. Setting `animation.menu_bar` to true opts into the current animation
speed, subject to the global animation setting and Reduce Motion. The Touch Bar mirrors
the same frame when shown. With animation off, the icon timer runs only while a
smoothed reading may cross a sprint threshold. Motion is capped at 5 frames a second.
The [roadmap](roadmap.md) records the original forced-sprint measurements behind this cap.
Frames are cached images, and menu rows are applied only when the menu opens.
Most of the remaining per-frame cost is AppKit mirroring the status window.

### Widgets read a file, not the app
A WidgetKit extension is a sandboxed process that cannot talk to the Rust app. When run
from inside the bundle, the app writes a small `widget.json` (counts, display strings, the
cat's sprite rows; never a path or session id) and asks WidgetKit to reload, sparingly,
through a one-function Swift dylib it `dlopen`s. The extension reads that one directory
through a read-only sandbox exception. An app group container was the first choice and was
abandoned: without a provisioning profile macOS 27 denies the unsandboxed app access to it
with no prompt. `macos/README.md` has the details and the App Store caveat.

### Coats are a palette plus a per-pixel pattern
A `Look` (coat and eye colour) paints a sprite frame into RGBA. Flat coats only swap the
palette; patterned ones recolour body, shade and belly pixels from the pixel's position and
the frame's body box, deterministically, so every frame of every state works and nothing
flickers. Each agent's look is kept in `settings.json` in the data directory (`settings.rs`),
shared by the window and the widget exporter. The widget payload stays one colour per
character: pattern colours get extra characters in the rows.

### Animation follows telemetry, not a clock
A cat's state comes from session status. Its speed comes from a smoothed rolling token
rate; a high token rate or, while Active, a busy process tree makes it sprint. Timers run only while something is animating and the window is active; with Reduce
Motion or animation disabled the cat changes pose on state changes and nothing else runs.

## Storage

`~/Library/Application Support/AgentPulse/agentpulse.db` (directory 0700, file 0600, WAL).
Override the directory with `AGENTPULSE_DATA_DIR`.

| Table | Contents |
|---|---|
| `sessions` | id, provider, project path, model, first and last activity, estimated active time, last-error flag, Claude Code's own cost record (USD, as-of time, unknown-model flag) |
| `usage_events` | one row per API response: model, time, five token buckets, estimated cost |
| `ingest_files` | byte offset per transcript file |

Next to it, `settings.json` (`settings.rs`) stores the agent cat styles in `cats`,
motion, sprint runner and saved runner colours in `animation`, and release checks in
`updates`. The window, the hub and the widget exporter share one in-memory copy. The
Appearance screen saves cat styles and runner choices. The Settings screen saves motion
and `updates.auto`. Dismissing the banner saves `updates.dismissed`, and a finished release
check saves `updates.last_checked_ms`. Each
write first takes up the file on disk into memory (so another instance's choices show here
too), then replaces only what it changed (one agent's entry in `cats`, or the whole
`animation` or `updates` section) and goes through a temp file and rename. Unknown top-level
keys and the other entries in `cats`, including unknown agents and entries this version
cannot read, are kept; unknown fields inside `animation` or `updates` are dropped when that
section is saved. A missing file, section, entry or field means the default. A section that
is not an object, a cat entry that does not parse or names an unknown coat, and a field of the
wrong type each fall back to the default for just that part, with a warning; an unknown eye
falls back to the coat's own, and a speed outside 0.25 to 3 is clamped. A file read whole
whose content is not a JSON object is moved to `settings.json.bad-<unix ms>` (never over an
earlier one) and the defaults are used; a file that cannot be read (for example, no
permission) is left alone, the defaults are used, and no save is written over it.

Schema changes are numbered migrations tracked in `PRAGMA user_version`. A database from a
newer AgentPulse is refused, not downgraded. Migration 2 added the recorded-cost columns and
cleared `ingest_files`, so an existing install re-reads its recent transcripts once to pick up
cost records it had already passed (usage upserts are idempotent; about 0.1 s). The recorded
cost is upserted only by a record with a later as-of time, so re-reading changes nothing.

### Backups before schema 7

GUI startup (including screenshots), `--dump` and `--bench` synchronously open the
same store before the collector thread starts. A new, empty database and a
current database need no backup. For an older database, reserve the writer with
`BEGIN IMMEDIATE` and recheck the version. A separate SQLite reader takes a
snapshot including committed WAL frames. The online backup API cannot use the
connection already in a write transaction as its reader.

Before opening SQLite, follow at most 40 database links, resolving the parent
directory at each step. Stop if any link has its own `-wal`, `-shm` or `-journal`.
Only the final, recognizable history may have companions. Use its name and
directory for the reader, writer, SQLite companions and backup. Refuse hard
links and unsafe companion entries. A missing main file with a WAL or rollback
journal, or a zero-byte main file with a nonempty WAL or rollback journal,
must stop before SQLite can discard recovery data. Keep the complete set for
offline repair. A lone shared-memory index contains no history.
Check for SQLite read-only fallback and restrict the owned source's mode before
copying. Stage the copy and its SQLite sidecars in a
private temporary directory beside the database. On macOS, clear inherited
access rules on the staging directory and copy before writing. Close it in DELETE
mode, reopen it alone and check its size, old version, table and column names and
`quick_check`. This check skips uniqueness and index-to-table comparisons.
On macOS, flush the file, rename it exclusively to `agentpulse-schema-<old>-<id>.db`
and flush the directories. Confirm that the published file is the same private,
standalone file that passed validation. Only then apply every pending migration
and update `user_version` in the reserved transaction. SQLite may recover journals
and maintain sidecars during open. Switching to WAL before the copy could change
the source, and SQLite cannot switch inside the transaction. Request WAL after
commit and use NORMAL only with confirmed WAL. If contention keeps the database
in rollback mode, use EXTRA and request WAL again on the next open.

Allow space for roughly one database plus temporary files. A failed backup stops
the upgrade. Reopen after fixing the problem to retry. Each finished copy stays
until manually deleted. A crash before commit may leave a complete backup or an
unpublished temporary file. A retry takes a fresh snapshot because an older
app may have written new data. Use local storage with SQLite locks and durable
exclusive rename support. Anyone who can write to the folder can change both
the history and its backup, so a private folder is safer. The Overview and CLI show
the saved path locally on the upgrading launch.

SQLite locks do not span synced replicas. Before upgrading, restoring or
cleaning up, quit all copies on every Mac sharing or syncing the folder and
wait for sync to finish. On the tested macOS exFAT and FAT32 volumes, setting
the private ACL and exclusive rename both failed with ENOTSUP. Keep the
original and copy the whole offline set to private local APFS storage first.

After confirming the history is intact, show hidden entries in Finder with
Command-Shift-. and remove only abandoned `.agentpulse-<id>.tmp` staging
directories, including their `copy.db` and companions. The ID is 24 hex digits.
Earlier previews used that temporary filename directly with possible
`-journal`, `-wal` and `-shm` suffixes. Never remove the live database set or
finished backups during cleanup. No launch scans for or reuses old stages.

For an optional manual copy and offline restore, [follow the upgrade steps](../README.md#before-upgrading-from-0019-or-earlier).
Quit every GUI and CLI copy first. A manual backup includes the database and all
existing `-wal`, `-shm` and `-journal` files. To restore, move that entire live set
aside, then copy just the chosen automatic backup under the original database
name (normally `agentpulse.db`) or restore one complete manual set. For links, use
the final target’s directory, name and matching companions throughout. Reopen
with the original version. Later activity may be lost.

Not stored: prompts, responses, tool inputs or outputs, file contents, API keys. The parser
does not deserialize those fields at all.

### Usage queries are cached in two parts
The Usage screen needs 30 days of per-day aggregates. Past days change rarely, so they are
queried once indexing has finished, then at local midnight and at most every 10 minutes.
Today's part (per-day totals since midnight, cache reads, the timeline) is a cheap query on
the `ts` index and runs with the session rows, after new data or every 30 s. The existing
indexes cover every query, so no migration was added.

## What is deliberately not built yet

The OpenCode adapter, resource history tables, retention pruning, per-agent GPU,
alerts, a notarized distributable. Each is listed with its phase in
`roadmap.md`.
