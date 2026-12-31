# Telemetry specification

What AgentPulse reads, how each number is derived, and how sure it is. Verified against
Claude Code 2.1.322 and Codex CLI 0.164.0 on macOS 27.0.

## Measurement classes

| Value | Class | Source |
|---|---|---|
| Tokens (input, output, cache writes, cache read) | Measured | Agent's own usage records |
| Model | Measured | Agent's records |
| Session start, last activity | Measured | Record timestamps |
| Live state (busy / idle / waiting) | Measured | Claude Code's live-session registry; for Codex, the rollouts a `codex` process holds open plus its task records (no waiting state) |
| Process CPU, resident memory | Measured | OS process table |
| Cost | **Estimated** | Tokens × price table |
| Claude Code's own session cost | Measured | The agent's `cost-state` record (per session, for the run that wrote it). Codex has no such record: always "—" |
| Plan limit (used %, window, reset) | Measured | Codex `token_count` records; Claude Code's status line payload, only when the user installs the status line command from the README |
| Active execution time | **Estimated** | Gaps between records ≤ 60 s |
| Status of a session with no registry entry | **Estimated** | Transcript age (30 s / 5 min) |
| Token rate | Derived | 30 s rolling window over measured tokens |
| GPU utilisation, whole Mac | Measured | IORegistry `PerformanceStatistics` (undocumented key) |
| Per-agent GPU | **Unavailable** | No documented macOS API |
| Waiting time, idle time as separate totals | **Unavailable** | Only the current state is observable |

## Transcript cursors

Claude Code, Codex, Grok, Qwen, Gemini and Copilot save each transcript's path, byte offset and Unix
file identity (`ino`, optional birth time in milliseconds since the Unix epoch). Birth time survives remounts; when unavailable, identity uses inode alone.
Non-live legacy cursors at EOF learn identity without reading. Files are statted
and filtered before opening with nonblocking, no-follow flags; symlinked transcript
files are skipped. Each read takes identity and size from an open file
handle and reads through that handle, bounded by that size. A changed identity or a
size below the saved offset restarts reading at zero; otherwise reading resumes at
the offset. Legacy cursors with unknown identity resume as before and learn the
identity, including at EOF. Only complete newline-terminated JSONL records advance
the offset. Usage, session updates and cursors commit together; replayed event IDs,
activity timestamps and cumulative recorded costs do not add to totals again.
In-place rewrites that preserve the inode are outside this check's scope.
Codex `.jsonl.zst` archives use the compressed file size as their offset. An unchanged
identity and size skips opening and decompression, even for a live thread. Any other
archive read starts at zero, rebuilds parser state, and decodes all frames as one
stream, so a line may span frames; a trailing partial line is ignored. Frame checksums,
when present, are validated before any output is accepted. A corrupt stream emits no
events or session updates, logs one warning and leaves the cursor unchanged; it is not
retried until its identity or size changes (a transient read error is retried).
Skippable frames are not supported. The read budget counts compressed bytes.
OpenCode's cursor remains a database timestamp watermark rather than a file offset.

## Claude Code

Root: `$CLAUDE_CONFIG_DIR`, else `~/.claude`.

### Transcripts
- `projects/<slug>/<sessionId>.jsonl`: the session.
- `projects/<slug>/<sessionId>/subagents/*.jsonl`: subagents of that session. Their tokens
  count toward the parent.

One JSON object per line. Fields read:

| Field | Use |
|---|---|
| `type` | `assistant` records carry usage |
| `timestamp` | Activity timeline, event time |
| `cwd` | Project path |
| `isApiErrorMessage` | Failed-session detection |
| `sessionId` | Which session the record belongs to (falls back to the file's id) |
| `message.id`, `requestId`, `uuid` | Event identity, in that order of preference |
| `message.model` | Model; `<synthetic>` records are not API calls and are skipped |
| `message.usage.*` | Tokens, `speed`, `inference_geo` |

No other field is deserialized. In particular `message.content` is never parsed into memory.

### Claude Code's cost record
Claude Code also appends `cost-state` records to the main transcript:
`{"type":"cost-state","sessionId":…,"totalCostUSD":…,"startTime":…,"totalDuration":…,"hasUnknownModelCost":…,"modelUsage":{…}}`.
Only `sessionId`, `totalCostUSD`, `startTime`, `totalDuration` and `hasUnknownModelCost` are
read; `modelUsage` is not.

- It is written at the end of the file when a session ends or saves its state, so a running
  session often has none yet. On the development machine 123 of 127 transcripts had one.
- Records are cumulative: a file can hold several with the same `startTime` and growing
  `totalCostUSD` and `totalDuration`. The figure is current at `startTime + totalDuration`,
  and the one with the latest such time wins, in storage as well as within one read.
- It belongs to the session named in the record, like usage records.
- A record whose `modelUsage` names no model carries $0 whatever the session spent (35 of
  138 records on the development machine), so it is skipped rather than allowed to win.
  Only the number of model names is read; their contents are skipped unread.
- `startTime` is when that Claude Code process started, so the figure covers that run. No
  local session had records from two runs, so whether a resumed run carries the earlier
  total over is unverified.
- It is per session, not per day, so it is shown beside each session's estimate and never
  added to the "today" totals. `hasUnknownModelCost` means Claude Code had no price for a model the
  session used, so its figure is short by that amount; the app marks it `+?`.
- It is the agent's own number and is shown as such ("Claude Code $1.24"), next to
  AgentPulse's estimate, which stays labelled as an estimate. A session without a record
  shows "—".

### Plan limits
Claude Code writes no plan-limit data to disk: transcripts carry none. It passes the plan's
windows only to the `statusLine` command, as `rate_limits` in the JSON on its stdin, e.g.
`{"five_hour":{"used_percentage":23.5,"resets_at":1738425600},"seven_day":{…}}`, with
`resets_at` in Unix seconds ([status line docs](https://code.claude.com/docs/en/statusline)).
`rate_limits` comes only for Pro, Max and Ultra plans, after a session's first response, and
each window can be missing.
- AgentPulse never edits Claude Code's settings. The README gives a `statusLine` command for
  the user to install. It saves the whole payload to `agentpulse-rate-limits.json` under the root, by
  write-then-rename through a per-process temporary file, only when the payload contains `"rate_limits"`, and passes the
  payload unchanged to the user's own status line command.
- Each poll reads that file. Only `rate_limits.five_hour` and `.seven_day`, each
  `used_percentage` and `resets_at`, are deserialized. The rest of the payload (model, working
  directory, cost, `spend_limit`…) is skipped unread. A missing or malformed file means no
  reading, not an error.
- The reading's time is the file's modification time, so it is as current as Claude Code's
  last status line update. Claude Code sends no window length, so `five_hour` is a 300-minute
  window and `seven_day` a 10080-minute one, named "5h" and "weekly" like Codex's.
- The status line docs list no per-model weekly windows (`seven_day_opus`,
  `seven_day_sonnet`, which the OAuth usage API has), so none are read. AgentPulse does not
  call that API.
- No credential is read and no host is contacted. Out-of-date handling and the "as of" note
  are the same as for Codex.

### Token accounting
- Claude Code writes one `assistant` record per content block, each repeating the response's
  full usage. Events are therefore keyed by `message.id` and stored once.
- A response can be logged first with partial usage and again with full usage; the larger
  record wins.
- Claude Code copies history into other session files (resume, fork). A copied record keeps
  its original `sessionId`, so it is credited to the session that produced it.
- `input_tokens` excludes cached tokens, so the five buckets are disjoint and sum to the total.
- Cache writes use `cache_creation.ephemeral_5m_input_tokens` and `ephemeral_1h_input_tokens`.
  If only the combined `cache_creation_input_tokens` is present, it is treated as 5-minute
  writes (the API default).
- Only `inference_geo: "us"` applies the US surcharge. Treat an empty value or
  `not_available` like absent metadata, at standard geography rates.
  See Anthropic’s [geography reporting](https://platform.claude.com/docs/en/manage-claude/usage-cost-api)
  and [data residency pricing](https://platform.claude.com/docs/en/manage-claude/data-residency).
- Thinking tokens are already included in `output_tokens`.
- Records with zero tokens are skipped.

### Live sessions
`sessions/<pid>.json`, written by each running Claude Code process:

| Field | Use |
|---|---|
| `pid`, `procStart` | Process identity. `procStart` is `ps -o lstart=` in UTC |
| `sessionId` | Join to the transcript |
| `status` | `busy` → Active, `waiting` → Waiting, `idle` → Idle |
| `startedAt`, `cwd` | Start time and project when the transcript is still empty |

A registry file is trusted only if the PID exists and the OS start time is within 2 s of
`procStart`. Stale files from crashed processes fail that check and are ignored.

## Codex CLI

Root: `$CODEX_HOME`, else `~/.codex`. A missing root is not an error; Codex simply shows no
sessions.

### Rollouts
- `sessions/YYYY/MM/DD/rollout-<timestamp>-<thread id>.jsonl` and `archived_sessions/…`:
  one file per thread. The thread id is the last 36 characters of the file name.
- Moving a rollout to the archive re-reads it under its new path; events are keyed by
  response id, so the totals do not change.
- Compressed archives (`.jsonl.zst`) are decoded with ruzstd and read through the same
  metadata parser. The thread id is the same as in the plain filename.
- Archives follow the same backfill window as plain rollouts: a file with no cursor
  and an mtime older than the collector's `since_ms` (midnight or 1 day back) is not
  read unless its thread is live. Only open plain `.jsonl` rollouts establish live
  threads. Codex compresses rollouts after about 7 days cold and preserves mtime.
  History already ingested from the plain form stays; event ids dedupe across forms.
  Archives fill in only eligible history inside that window or never seen plain;
  previously unseen archives still follow the same mtime gate.
- For plain/compressed twins in the same directory, only one is discovered per scan:
  compressed wins unless it is empty or a non-empty plain file's mtime is strictly newer.
  Switching forms replays the same response ids, so usage is not counted twice.

Rollout lines carry prompts, responses, reasoning, tool calls and file contents. The record
type sits in a line's first 256 bytes and is matched there before any parsing. Only these
records are deserialized, into structs that name only the fields below:

| Record | Fields read | Use |
|---|---|---|
| `session_meta` | `timestamp`, `payload.id`, `payload.session_id`, `payload.cwd` | Thread start, its root session, project path |
| `turn_context` | `payload.turn_id`, `payload.model` | Model per turn |
| `event_msg` `thread_settings_applied` | `thread_settings.model`, `thread_settings.service_tier` | Fallback model; pricing tier |
| `event_msg` `task_started`, `task_complete`, `turn_aborted` | type only | Busy or not |
| `event_msg` `token_count` | `timestamp`, `payload.rate_limits.primary` and `.secondary` (`used_percent`, `window_minutes`, `resets_at`), `payload.rate_limits.plan_type` | Plan limit |
| `token_usage_record` | `timestamp`, `session_id`, `turn_id`, `response_id`, `usage.*` | Tokens |

Every other line (messages, tool calls and outputs, reasoning, compaction) contributes only
the timestamp at its start, as activity. A line whose type is not found in
its first bytes is parsed for the metadata fields above rather than dropped.

### Token accounting
- One `token_usage_record` per response. Event id is `response_id`; time is the record's
  timestamp; session is `session_id`, the root session, so subagent threads count toward
  their parent.
- Subtract reads (`cached_input_tokens`) and writes (`cache_write_input_tokens`)
  from `input_tokens` to obtain ordinary input. Count each bucket once. In SQLite,
  `input` still includes writes for compatibility with earlier records. The
  `cache_write_30m` column identifies the write portion when known.
- Assume the [OpenAI default of 30 minutes](https://developers.openai.com/api/docs/guides/prompt-caching)
  for Codex writes, billed at 1.25 times the applicable input rate. Codex
  [records the count without a lifetime](https://github.com/openai/codex/blob/cc8ab2ea5654c15673ca3095fee461c88429a0c3/codex-rs/protocol/src/protocol.rs#L2657-L2693).
  Its [app server leaves the lifetime unset](https://github.com/openai/codex/blob/cc8ab2ea5654c15673ca3095fee461c88429a0c3/codex-rs/app-server/src/request_processors/turn_processor.rs#L844-L858).
  A [custom host can request 12 hours](https://github.com/openai/codex/blob/cc8ab2ea5654c15673ca3095fee461c88429a0c3/codex-rs/core/tests/suite/turn_input_submission.rs#L445-L477),
  so this assumption can underestimate its cost. Checked 2026-12-31 against
  Codex 0.180.0. Existing prices are never recalculated by recovery.
- The token figures of `token_count` events (`payload.info`) are not read. They repeat the
  same usage cumulatively.
- Model: the `turn_context` of the record's `turn_id`, else the latest
  `thread_settings_applied` model. The session's model shown is the root thread's newest.
- Tailing resumes mid-file, so each rollout's model, tier, session and busy state are kept
  across polls. A rollout first opened at a stored offset (after a restart) has its earlier
  lines re-read for that state only; their usage is not counted again.

### Plan limits
`token_count` events carry the subscription plan's usage, e.g. `{"limit_id":"codex",
"primary":{"used_percent":62.0,"window_minutes":10080,"resets_at":1795138706},
"secondary":null,"plan_type":"prolite",…}` (verified on local rollouts, Codex 0.164.0).
- Only the fields in the table above are deserialized; `credits`, `limit_id` and the rest
  are skipped.
- The newest reading by record timestamp wins, across all rollouts read in this run.
  It is kept in memory only. After a restart it is re-learned from rollouts read from the
  start or seeded (an open rollout, or one resumed mid-file); with no Codex running and
  nothing new to read, there is no reading until Codex writes one.
- The window is named from `window_minutes` (10080 weekly, 300 "5-hour"). A reading whose
  `resets_at` has passed is shown as out of date, not as current.
- Claude Code's limits come from elsewhere: see [Claude Code plan limits](#plan-limits).

### Live sessions and status
- A rollout is live when a process named `codex` holds it open. Open files come from libproc
  (`proc_pidinfo(PROC_PIDLISTFDS)`, then `proc_pidfdinfo(PROC_PIDFDVNODEPATHINFO)` per
  descriptor), checked against the process's start time to rule out PID reuse. The whole
  scan runs at most every 5 s, so a session is seen starting or ending up to 5 s late.
  Only open rollouts under the adapter's Codex home count; one under another `CODEX_HOME`
  is ignored.
- A live session is Active if its latest `task_started` has no later `task_complete`
  or `turn_aborted`, otherwise Idle. Codex CLI 0.164.0, 0.171.0 and 0.180.0 omit
  pending approval requests from rollouts. The reviewer setting alone cannot establish
  that a human prompt is open. All versions keep the same Active/Idle rule, so Codex
  never triggers a Waiting alert. See the [approval investigation and proposed opt-in
  design](superpowers/specs/2026-12-25-codex-approval-design.md).
- A `codex` process with exactly one root session open is that session's process, with CPU
  and memory of its tree. A process holding several (the VS Code extension and app-server
  run many threads in one process) makes each of them live, but none gets its resources:
  they show unavailable, and the process is counted for no one, including any agent it
  runs under. Such processes keep rollouts from days ago open, so a session there is live
  only if any of its rollouts held by that process has a line timestamped within the last
  hour; otherwise it is treated like any session without an open rollout. A session whose
  process holds only its rollouts stays live however old they are.
- Without an open rollout the generic transcript-age rule applies. Codex has no API-error
  marker that was verified, so a Codex session ends as Completed, never Failed.

### Cost
Rates are OpenAI API list prices (source and date in `pricing.toml`). A request above
272,000 prompt tokens uses the long-context rates. `service_tier` `fast` or `priority` is
billed at 2×. A missing or `default` tier uses standard rates. Other tiers stay unpriced.

## Grok CLI

Root: `$GROK_HOME`, else `~/.grok`. A missing root or `sessions/` folder is not an error;
Grok simply shows no sessions. Verified against grok 1.0.88.

### Source files and privacy
- `sessions/<percent-encoded cwd>/<session id>/`: one folder per session. The folder name
  is the session id; its parent's name decodes exactly to the working folder
  (`%2FUsers%2Fx%2Fp` → `/Users/x/p`), so no file is read for it.
- Only two files per session are ever opened: `usage.json` and `events.jsonl`. Discovery
  yields no other name, and symlinks are not followed. The session folder also holds the
  conversation (`chat_history.jsonl`, `updates.jsonl`), `system_prompt.txt`,
  `prompt_context.json`, `tool_definitions.json` and `summary.json`; none is opened.
- `events.jsonl` (append-only, one JSON object per line) is parsed into a struct naming
  only `ts` and `type`; every other field (tool names, MCP targets, error messages) is
  skipped unread.
- Of `usage.json` only `updatedAt` and, per entry of `turns`, `turnNumber`, `endedAt`,
  `primaryModelId` and `modelUsage.<model>` (`inputTokens`, `outputTokens`,
  `cachedReadTokens`, `cacheCreationTokens`, `costUsdTicks`) are read. The `session`
  totals are not read.

| File | Read as | Use |
|---|---|---|
| `events.jsonl` `turn_started`, `turn_ended` | `ts`, `type`, `model_id` | Busy or not, model before the first turn ends |
| `events.jsonl` `permission_requested`, `permission_resolved` | `ts`, `type` | Waiting or not |
| `events.jsonl` any other line | `ts` | Activity, session start |
| `usage.json` | fields above | Tokens, cost, model |

### Token accounting
- `usage.json` is rewritten whole at the end of each turn and only grows. It is read in
  full whenever its size changes; one file caught mid-write does not parse, so its cursor
  is not advanced and the next poll retries.
- One event per turn and model in `modelUsage`. Event id is `<session id>:<turnNumber>:<model>`,
  so re-reading earlier turns upserts the same rows; time is `endedAt` (else `updatedAt`).
  Entries with no tokens are skipped.
- `inputTokens` includes `cachedReadTokens`, and `outputTokens` includes `reasoningTokens`
  (both checked: per-call prompt and completion tokens summed exactly to them). Buckets:
  cache read = `cachedReadTokens`; input = `inputTokens` − cached, saturating at 0;
  output = `outputTokens`; cache write (5 min) = `cacheCreationTokens` (0 in every local
  file). `reasoningTokens` is not read.
- The session's model is the newest turn's `primaryModelId`. Until the first turn ends there
  is no `usage.json`, so meanwhile the model is `turn_started.model_id` (the model chosen,
  e.g. `grok-4.7`, where `usage.json` later names the billed one, `grok-4.7-build`).
- Each turn's end time also counts as activity, so a session whose `events.jsonl` is
  missing still shows.
- `turn_started.turn_number` (0-based) is not matched to `usage.json`'s 1-based
  `turnNumber`; events are not used for tokens at all.

### Live sessions and status
- A session is live when a `grok` process holds its `events.jsonl` open (Grok keeps it
  open for writing for the whole run). The installer's `grok` is a symlink to a versioned
  binary, so the kernel may name the process `grok` or after the target, cut to 16 bytes
  (`grok-1.0.88-maco`); both match. The loose match is safe because only processes
  holding a log under the Grok home count. Same libproc scan as Codex, at most every 5 s,
  limited to logs under the adapter's Grok home. `active_sessions.json` is not used: it
  read `[]` while sessions were running.
- Status of a live session: Waiting if its latest `permission_requested` has no later
  `permission_resolved`, `turn_started` or `turn_ended` and was made at least 1 s ago; else
  Active if its latest `turn_started` has no later `turn_ended`; else Idle. Grok logs a
  permission request for every tool call, auto-approved ones included: all 4,091 on the
  audit machine resolved within 6 ms, so the 1 s floor keeps them from showing as Waiting.
- A `grok` process holding several sessions' logs is shared, with the same rules as Codex
  (no resources, live only with activity within the last hour).
- Tailing resumes mid-file, so each log's busy and waiting state is kept across polls and
  re-learned from the earlier lines after a restart. Without an open log the generic
  transcript-age rule applies; a Grok session ends as Completed, never Failed.

### Cost
Grok's own per-turn charge, not an estimate: `costUsdTicks` / 1e10 (xAI bills in ticks of
US$1e-10, see docs.x.ai cost tracking). It replaces the price table for that event, so no
Grok rows are in `pricing.toml`. A model entry without `costUsdTicks` falls back to the
price table, where it is unpriced.

### Known gaps
- Sandbox `strict` and custom profiles run through Grok's daemon keep a separate store
  (`~/.grok/daemon/run/<name>`); its layout is unverified and it is not read.
- Plan limits are not read.
- Tokens and cost arrive when a turn ends: a long turn shows its model and activity but no
  new tokens until then.
- One permission request is tracked at a time; if parallel tool calls ever overlap their
  prompts, the first answer ends Waiting early.
- Discovery skips symlinks and each read re-checks just before opening; a file swapped
  for a symlink in between could still be followed.

## Qwen Code

Root: `$QWEN_RUNTIME_DIR` if set and non-empty, else `~/.qwen`. A missing root or
`projects/` folder is not an error; Qwen simply shows no sessions. A symlinked root is
followed; nothing below it is. Verified format:
Qwen Code 0.14.5.

### Source files and privacy
- Only `projects/<sanitised cwd>/chats/<session id>.jsonl` is opened: one append-only
  JSONL file per session. Symlinked files and folders are skipped, including on cached
  reads. No settings, credentials or other runtime files are opened.
- The session id is the file stem. The sanitised project folder cannot be decoded, so
  the project path comes from the first record's `cwd` (storage keeps a session's first path).
- Records are deserialized into metadata-only structs: `uuid`, `sessionId`, `timestamp`,
  `type`, `cwd`, `model` and `usageMetadata` token counts (`promptTokenCount`,
  `candidatesTokenCount`, `cachedContentTokenCount`). All content fields are skipped
  by serde; no line text is stored or logged. Malformed lines are skipped.
- Every record's timestamp counts as activity; the first timestamp starts the session.
  The model comes from the newest assistant record. Tailing uses the shared transcript
  reader and budgets, resumes at stored offsets and retries incomplete final lines.

### Token accounting
- One event per `assistant` record with `usageMetadata`, keyed by `<sessionId>:<uuid>`.
- Cache read = `cachedContentTokenCount`; input = `promptTokenCount` minus cached,
  saturating at zero; output = `candidatesTokenCount`; cache writes = zero.
- Candidates already include thoughts, so `thoughtsTokenCount` is not added.
  `totalTokenCount` is not used.
- `system` / `ui_telemetry` records repeat API responses and add no tokens.

### Live sessions and status
- No live sessions or process resources are reported. Qwen runs as `node`, and matching
  only its process name and working directory could claim an unrelated Node process.
- The core's transcript-age rule applies: active within 30 seconds, ended after 5 minutes
  of silence, as Completed. Qwen sessions never show Waiting or Failed.

### Cost
Unpriced: local sessions use Qwen OAuth (`qwen-oauth`) with model alias `coder-model`,
which has no list price. No charge or price is supplied; cost is unavailable, never $0.

### Known gaps
- No process, CPU, memory or orphan clean-up. Matching Qwen's Node argv is future work.
- Waiting on the user for more than 5 minutes shows as ended until another record arrives.
  Permission prompts are not distinguished.
- Subagent (`task` tool) tokens appear only in `ui_telemetry` and are not counted.
- A `runtimeBaseDir` set in Qwen's settings, rather than the environment, is not followed.
- Plan limits are not read.
- As with Grok, a component swapped for a symlink between its check and opening the file
  could still be followed.

## Gemini CLI

Format supplied from Gemini CLI 0.70's installed bundle; real-session reading is built,
not exercised (this Mac has no signed-in sessions).

### Source files and privacy
- Root: `$GEMINI_CLI_HOME/.gemini` when set and non-empty, else `~/.gemini`.
  A missing root or `tmp/` folder is an empty poll.
- Only `tmp/*/chats/*.jsonl`, `tmp/*/chats/*/*.jsonl` and `tmp/*/.project_root`
  are opened. The project marker's first 4096 bytes, trimmed, supply the path; missing
  or unreadable means no path. Symlinked roots are followed, nothing below them is,
  including on cached reads; final opens refuse symlinks as in the shared tailer.
- Append-only records name only `sessionId`, `startTime`, `id`, `timestamp`,
  `type`, `model` and token counts (`input`, `output`, `cached`, `thoughts`, `tool`).
  serde skips content; no line text is stored or logged. Malformed lines are skipped.
- Metadata supplies the session id (fallback: file stem) and start time. Every message
  timestamp is activity; the newest main-file Gemini message supplies the model. Files under
  `chats/<parent>/` contribute usage and activity to that parent session.
- Shared Tailer budgets and since window apply. Stored offsets resume incremental
  reads; incomplete final lines wait for the next poll. On restart, only the first
  line (at most 64 KiB) is read to restore the source session id.

### Token accounting
- One event per `gemini` message with non-null tokens, keyed by
  `gemini:<source session id>:<message id>`. The source session id is the subagent’s
  own id for subagent files.
  Re-appends are deduplicated within each batch; storage deduplicates ids across polls.
- Cache read = cached; input = input + tool − cached (saturating); output = output +
  thoughts; cache writes = zero. Gemini candidates exclude thoughts. Total is unused.
- `$set`, `$patch`, `$rewindTo`, user, info, warning and error records add no usage.

### Live sessions and cost
No live sessions or process resources: Gemini runs as `node`. Transcript-age status
is Active within 30 seconds and Completed after 5 minutes of silence; never Waiting
or Failed. Unpriced (OAuth free tier); cost is unavailable, never $0. No Gemini rows
are added to the price table.

### Known gaps
- Tokens queued when the last message already has tokens attach to the next `gemini`
  message and are lost if none follows. API calls the CLI does not record in the chat
  file are not seen.
- Legacy whole-session `.json` is skipped until Gemini converts it to JSONL on resume.
  `.unreadable-*` and `.tmp-*` files are ignored.
- No process match, CPU, memory or orphan cleanup. Silent permission prompts eventually
  show Completed; Waiting is never reported.
- API-key users remain unpriced; plan limits are not read.
- As with Qwen, a directory swapped to a symlink between its check and opening can
  still be followed.

## Antigravity CLI quota

**Usage → Antigravity CLI → Check quota** asks the installed CLI for the
remaining fraction and reset time of each five-hour and weekly model group.
Only a user action can start a check, and only one check runs at a time.
The CLI handles sign-in and can start configured helpers. The reading stays
in memory on the Mac. An absent reset time stays unknown.

### Mac release checks

- Include all assets in the 25 MiB installed size limit. Measure combined
  resident memory (RSS) for AgentPulse and its subprocesses. The idle limit
  is 150 MiB and the normal peak limit is 250 MiB.
- Only while an explicit Antigravity quota check is running, the combined
  peak limit is **475 MiB**, including `agy` and its helpers. The exception
  ends when the check finishes. It never applies to background collection
  or other providers. These are release checks, not runtime memory controls.
- Measure the first and repeated live checks. Verify that memory stabilizes
  after warm-up and that no helper in the check's process group remains two
  seconds after a successful check, failure, timeout or quit. A helper that
  moves to its own session or process group (`setsid`, `setpgid`) is out of
  reach: AgentPulse signals only the check's group and its unreaped leader,
  never a process it cannot tie to the check, so such a helper can outlive it.

## GitHub Copilot CLI

AgentPulse shows **shutdown history only**. A recent shutdown is already Completed
(`routine`) or Failed (`error`). The start and end give wall time. They cannot establish
active time, a running process, waiting, resources or an output rate. There are no
request charts, activity lanes, plan limits or dollar estimates for Copilot. Hiding
`copilot-cli` keeps collecting history and removes its contribution to widget totals.

### Evidence and coverage

- [GitHub's configuration reference](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-config-dir-reference)
  documents the session log and the `COPILOT_HOME` override.
- [CLI 0.0.422 release notes](https://github.com/github/copilot-cli/blob/49a60cb4d6059c23a7b1d78e3a436dda4abc21b3/changelog.md#L5701)
  introduced persisted end-of-session metrics. Public reports for
  [1.0.67](https://github.com/github/copilot-cli/issues/3994) and
  [1.0.89](https://github.com/github/copilot-cli/issues/5053) describe
  `session.shutdown` on disk and cases where a summary or index entry is missing.
- The [SDK persistence guide](https://github.com/microsoft/copilot-sdk/blob/82226c0df8d1eef20b38c42a00b46869c9f3e6cc/docs/features/session-persistence.md#L207-L251)
  describes opt-in rotation via `COPILOT_SESSION_EVENT_LOG_ROTATION_BYTES`.
  The writer archives the old journal and atomically replaces the head with a
  [predecessor link](https://github.com/microsoft/copilot-sdk/blob/82226c0df8d1eef20b38c42a00b46869c9f3e6cc/nodejs/src/generated/session-events.ts#L2394-L2427)
  followed by replay checkpoints. A missing predecessor ends the surviving chain.
  Static inspection of [CLI 1.0.129 for Linux x64](https://registry.npmjs.org/@github/copilot-linux-x64/-/copilot-linux-x64-1.0.129.tgz)
  (`session-events.schema.json` and `runtime.node` in the embedded package)
  confirmed version 1 and increasing `events.N.jsonl` numbers. The runtime parses
  positive decimal u64 numbers without leading zeros. The link selects the
  predecessor even when numbers have gaps.
- Static inspection of [GitHub's CLI 1.0.40 npm archive](https://registry.npmjs.org/@github/copilot/-/copilot-1.0.40.tgz)
  (`package/app.js`, SHA-256 of archive
  `cbe7c54a4893239424754800becbca0578e29c2439cc8594ae20ce77f289791f`)
  shows that `fromEvents` creates a fresh tracker using the original start time.
  The tracker consumes transient usage but ignores prior shutdown totals on replay.
  A resumed process can therefore report just its own segment. The creating
  `copilotVersion` cannot identify a later writer. The newer
  [checkpoint schema](https://github.com/microsoft/copilot-sdk/blob/82226c0df8d1eef20b38c42a00b46869c9f3e6cc/nodejs/src/generated/session-events.ts#L4564-L4637)
  supports restoring aggregate accounting. There is no assumed version cutoff.
- The [pinned event definitions](https://github.com/microsoft/copilot-sdk/blob/82226c0df8d1eef20b38c42a00b46869c9f3e6cc/nodejs/src/generated/session-events.ts#L4058-L4179)
  describe the shutdown envelope and [usage counters](https://github.com/microsoft/copilot-sdk/blob/82226c0df8d1eef20b38c42a00b46869c9f3e6cc/nodejs/src/generated/session-events.ts#L4336-L4359).
  [assistant.usage](https://github.com/microsoft/copilot-sdk/blob/82226c0df8d1eef20b38c42a00b46869c9f3e6cc/nodejs/src/generated/session-events.ts#L8361-L8376)
  is transient. No SDK subscription or CLI command is used.

Coverage is by record shape. Only synthetic fixtures were tested. No signed-in CLI
version was exercised, and GitHub does not guarantee a stable log schema across releases.

### Reading and counting

- Start at `session-state/<UUID>/events.jsonl` under an absolute `COPILOT_HOME`
  or the default `~/.copilot`. Relative overrides, custom session names and symlinks
  are skipped. macOS transcript opens use `O_NOFOLLOW_ANY`. Settings, credentials,
  lock files, workspace files, command history and the SQLite index are never opened.
  Separate editor logs and per-call-only streams are outside this adapter.
  A compatible log in the CLI root does not identify the client.
- Follow only a complete first-line `session.journal_link` for the same session
  (version 1, up to 8 KiB). Visit strictly decreasing numbered journals in that
  directory. Stop at a missing, ineligible or invalid predecessor. Detached
  archives are ignored. Previously committed usage remains if a file disappears.
- Each page opens up to 128 journals, and each poll advances at most 128
  cursors, including when many heads grow together. If the directory changes
  between pages, recheck the metadata of every journal already followed. If all
  are intact, continue. If one was deleted, moved or replaced, start again at the
  head so the history behind it stays detached. A new head also starts again.
  Up to 4,096 runs of consecutive archive numbers are tracked for this. A chain
  with more gaps starts again after every directory change, so constant changes
  can keep it and later sessions from finishing.
- Up to 4,096 fully read chains are remembered by directory and head, and are
  not opened again until either changes. In-place growth of an archive in such
  a chain is only noticed then or after a restart. Sessions beyond the limit are
  rechecked 128 journals per rescan. These rechecks do not report indexing by
  themselves, but finding an unread archive does until the current pass ends.
  A restart also reports indexing while it retraces existing chains.
- Recently modified heads are polled between rescans, whether or not their chain
  is remembered. A fully read head unchanged for 15 minutes waits for a rescan.
- Reserve 1 MiB of the shared 64 MiB budget for link checks. The byte budget
  is checked between files, so one large file can exceed it. Each journal has
  its own age check, file identity and cursor. On restart the first line can
  be read again even at EOF to recover the chain.
  Shutdown totals are cumulative, so when the archive with an earlier total is
  outside the age window, the first later total counts in full.
  Cursors belong to paths. If a head is rotated with unread records and passes
  the age window before the next poll, for example while AgentPulse is closed,
  those records are skipped. A later total normally recovers the amount.
- Only newline-terminated records advance the cursor. Drain lines
  over 1 MiB in chunks and ignore them. Skip malformed, future, ephemeral, forwarded
  and replay-checkpoint records. Check the clock when parsing each shutdown so a
  later file can finish during a poll. Skipped events cannot create activity.
- Keep only the directory UUID, shutdown event UUID, timestamp, `sessionStartTime`
  in milliseconds, exit kind and summed `modelMetrics.*.usage`. Ignore model names,
  context sizes, credits, errors, message contents and tool data. Each model must
  supply nonnegative 32-bit input, output, cache-read and cache-write counts.
  Subtract reads from inclusive input and report them separately. Writes stay in
  input because the summary gives no cache lifetime. Reasoning is part of output.
- Only positive summaries count. Migration 6 stores raw counters by directory UUID
  and event UUID. A shared shutdown UUID contributes usage once, attributed to
  the first directory seen. Each fork still gets its own baseline. Snapshots sort
  by timestamp then UUID. A late insert recalculates its delta and its next
  neighbor's delta in the same transaction as the cursor, including after restart.
- The first summary and any summary with a lower counter start a segment. Otherwise
  only the increase counts. This is a heuristic. A larger independent segment can
  look cumulative, and summing models to avoid retaining custom names can mask a
  reset. Corrected counters can look like a new segment. Missing shutdowns and
  partial histories also limit accuracy. Usage lands on the shutdown day. Unpriced
  event counts represent summaries. The last exit remains until another is recorded.

## Goose

AgentPulse reads shared Goose token history. A recent row labelled **Usage** shows
the last ledger time. Goose can resume it. No exit, live state, process identity,
runtime, rate, plan or request timeline is inferred. Goose stores optional
provider-reported or estimated costs. AgentPulse leaves all entries unpriced
and counts unpriced ledger records in aggregate usage notes. Goose never
contributes to live counts.

### Overlap with other agents

**One request can count twice across agents.** Goose v1.64.0 can invoke
[Claude Code](https://github.com/block/goose/blob/360f14ee4502bc815f57a632632dd516c983e816/crates/goose/src/providers/claude_code.rs#L311-L380)
or [Codex CLI](https://github.com/block/goose/blob/360f14ee4502bc815f57a632632dd516c983e816/crates/goose/src/providers/codex.rs#L125-L180).
If both the CLI and Goose record the same work, AgentPulse counts each source
independently. The ledger has no shared request ID. Matching by time or token
count could discard unrelated work. In a synthetic example, a 120-token Claude
response also recorded by Goose produced 240 tokens in combined totals.
Whether both stores receive records depends on the client and configuration.
No live provider was tested. Only the CLI entry can add to estimated cost
because Goose entries are unpriced.

Turn off **Goose** in **Settings → Agents** to remove all Goose rows and their
contribution to daily, widget and phone totals, including Goose-only usage.
The example then shows 120 tokens. Collection continues while hidden. Turning
Goose back on restores its history and returns the example total to 240.

### Source and privacy

[Goose's storage guide](https://goose-docs.ai/docs/guides/logs/) documents the
shared CLI and Desktop database and the SQLite migration in 1.10. The adapter
requires **schema 18** (`max(schema_version.version)`), verified against
[Goose v1.64.0](https://github.com/block/goose/releases/tag/v1.64.0).
[Migration 15](https://github.com/block/goose/blob/360f14ee4502bc815f57a632632dd516c983e816/crates/goose/src/session/session_manager.rs#L1715-L1759)
added the ledger. Earlier schemas and future versions are outside this contract.
An unsupported schema remains visible as an error. AgentPulse rechecks it
when the database changes or after one minute. Read failures retry on the
next poll. Neither failure advances the cursor.

- On macOS read `~/.local/share/goose/sessions/sessions.db` or use an absolute
  `XDG_DATA_HOME` in place of `~/.local/share`. An absolute
  [GOOSE_PATH_ROOT](https://github.com/block/goose/blob/360f14ee4502bc815f57a632632dd516c983e816/crates/goose/src/config/paths.rs#L8-L48)
  takes precedence and selects `data/sessions/sessions.db` below it. Detection
  checks for the regular file, independent of current schema or writer activity.
  Goose uses [etcetera’s XDG strategy](https://docs.rs/etcetera/0.11.0/etcetera/app_strategy/fn.choose_app_strategy.html) on macOS.
  Skip symlinks, hard links and parent traversal.
- Read only schema metadata and the
  [usage_ledger](https://github.com/block/goose/blob/360f14ee4502bc815f57a632632dd516c983e816/crates/goose/src/session/session_manager.rs#L1237-L1252).
  No queries against sessions or messages, no titles, paths, prompts, replies,
  tools, logs, command history or legacy JSONL. SQLite checks model presence,
  cost source and compaction flag. No model name, source string, dollar value
  or SQLite diagnostic is collected.
- [SQLite can create WAL sidecars even on a read-only open](https://sqlite.org/wal.html#read_only_databases).
  Use an escaped read-only [immutable URI](https://sqlite.org/uri.html#uriimmutable)
  with no lock waits. Defer while any WAL, shared-memory or journal file exists
  and discard results if the file identity, length, modification time or sidecar
  check changes. Usage may lag until all Goose clients close. Persistent sidecars
  can defer it indefinitely. This assumes normal local SQLite writes and filesystem
  timestamps. AgentPulse never checkpoints, repairs or copies the source.

### Accounting

- [The writer](https://github.com/block/goose/blob/360f14ee4502bc815f57a632632dd516c983e816/crates/goose/src/session/session_manager.rs#L2675-L2763)
  updates context and cumulative counters separately. Count only new ledger
  entries, including [compaction](https://github.com/block/goose/blob/360f14ee4502bc815f57a632632dd516c983e816/crates/goose/src/agents/state_machine/usage.rs#L52-L70),
  by their [created_timestamp](https://github.com/block/goose/blob/360f14ee4502bc815f57a632632dd516c983e816/crates/goose/src/session/session_manager.rs#L1050-L1085)
  in Unix seconds, grouped by local day. Accept a text model marker and a null,
  `estimated` or `provider_reported` cost source. Exclude `carried_forward`
  residuals. [Imports and copies](https://github.com/block/goose/blob/360f14ee4502bc815f57a632632dd516c983e816/crates/goose/src/session/session_manager.rs#L2853-L2957)
  can bring old context or totals. Only fresh ledger usage after a fork, resume or
  counter reset counts. Subagents with their own standard IDs count separately,
  without adding parent rollups. No client or session type is inferred.
- [Input includes cache reads and writes](https://github.com/block/goose/blob/360f14ee4502bc815f57a632632dd516c983e816/crates/oi-kit-provider-types/src/conversation/token_usage.rs#L106-L121).
  Require nonnegative integer input and output, a positive 32-bit sum and an
  equal total if supplied. Missing cache counts give no breakdown. Reject cache
  counts exceeding input. Split out reads once and keep writes in input because
  TTL is unknown. Skip malformed or future timestamps and custom session IDs.
- Backfill the ledger in pages of 512 raw rows ordered by autoincrement ID.
  Limit SQLite values to 64 KiB and request a 512 KiB page cache.
  Store the cursor with each batch. A replaced file or missing cursor row
  triggers replay. The event key combines the standard `YYYYMMDD_N` session
  ID, ledger second and row ID. Equal entries with distinct IDs can be real
  usage in the same second. Replays of the same key count once. Source deletion
  does not erase indexed history. In-place rewrites reusing IDs, reordered copies
  and indistinguishable custom numeric IDs cannot be reliably detected.

## OpenCode

Store: `$XDG_DATA_HOME/opencode/opencode.db`, else `~/.local/share/opencode/opencode.db`
(the XDG path on macOS too). A missing file is not an error; OpenCode simply shows no
sessions. The original layout was verified against OpenCode 1.19.3. The adapter
retries an empty store on the next poll. When `session_v2` exists it uses the
[OpenCode 2.6.7 layout](https://github.com/anomalyco/opencode/blob/v2.6.7/packages/core/src/session/sql.ts)
with `session_v2`, `session_message` and `session_part` in place of the three tables
below. It reads the role from `type` and model ID from `$.model.id`, only when that
is text. Some legacy stores already have `session_message`, so that table alone cannot
identify the layout. Mixed stores use only the newer tables. Previously indexed history
is retained.
- **Migration.** OpenCode copies legacy sessions into the new tables one at a time,
  keeping their IDs and times, and records `{"phase":"completed"}` under
  `migration.v1-v2` in `kv` when done (no legacy `session` table also counts as done).
  While it runs, the new tables are read with their own cursor and the legacy cursor
  stays where it was. The first read after completion uses a third cursor that starts
  at the legacy one, so sessions copied late are read; re-read responses keep their
  IDs and are not counted twice. A legacy cursor newer than every legacy message was
  moved by an earlier build that read the new tables under it; the store is then read
  from the start. Limits: sessions OpenCode imports from `opencode-next.db` keep their
  times, so imported usage older than the legacy cursor is not backfilled. A pre-release
  build of this support that read the new tables under the legacy key during a migration,
  before any new 2.x activity, can still skip sessions copied after that read.
- **Forks.** A fork (`fork_session_id` set) starts with copies of its parent's settled
  messages up to `fork_boundary`. Each copy keeps the parent message's `seq` and gets the
  ID `<fork event message ID>_<seq>`; OpenCode's own message IDs have no underscore after
  `msg_`, and the fork's own messages get later sequence numbers. A message in a fork whose
  ID ends in `_<its seq>` and whose `seq` is no later than the boundary message's is a copy
  and is skipped, whatever its times; the fork's own requests count. If the parent or its
  boundary message is gone, the ID and `seq` alone decide. OpenCode 2.0.0 to 2.6.7 all
  copy this way.
- **Compaction** is its own `compaction` message, not an assistant one, so its tokens
  and cost are not counted yet. A running one (`status` `running`) counts as an
  unfinished response for Busy when it is the session's newest assistant or compaction
  message by `seq`, as OpenCode orders them.

### Source and privacy
- One SQLite database in WAL mode, opened read-only (250 ms busy timeout, reopened after an
  error). OpenCode keeps it open while running.
- It also holds every prompt, reply, tool call and diff: `message.data`, `part.data` and the
  session's `title`, `summary_diffs`, `revert`, `permission` and `metadata`. None of these is
  ever selected. Every value is pulled inside SQLite with `json_extract` / `json_type`
  naming only `role`, `modelID` (2.x: `model.id`), `time.completed`, `tokens.*`, `cost` and,
  for a 2.x compaction, `status`, so content never leaves SQLite. Of `error` only whether it
  is set is read (`json_type IS NOT NULL`); of `part` only `time_updated`. Of 2.x `kv` only
  whether the `migration.v1-v2` value's `phase` is `completed`. A unit test checks that no
  query names a `data` column outside those functions.

| Table | Read | Use |
|---|---|---|
| `session` | `id`, `parent_id`, `directory`, `time_created`, `time_updated` | Root session, folder, live match |
| `message` | `id`, `session_id`, `time_created`, `time_updated`, the JSON fields above | Tokens, cost, model, activity, error |
| `part` | `session_id`, `time_updated` | Busy recency |
| `session_v2` (2.x) | as `session`, plus `fork_session_id` and `fork_boundary` `$.messageID` | As above; skips a fork's copied history |
| `session_message`, `session_part` (2.x) | as `message` and `part`, role from `type`, plus `seq` | As above; `seq` orders Busy and identifies fork copies |
| `kv` (2.x) | `value` `$.phase` of `migration.v1-v2` | Whether migration is complete |

### Token accounting
- One event per assistant message with `time.completed` set; event id is the message id,
  time is `time.completed`. Messages with no tokens are skipped.
- `tokens = {input, output, reasoning, cache: {read, write}}` are disjoint (where OpenCode
  records `total`, it equals their sum). Buckets: input = `input`; output = `output` +
  `reasoning` (reasoning is billed as output); cache read = `cache.read`; cache write
  (5 min) = `cache.write`.
- A subagent session (`parent_id` set) counts toward its root session, as in Codex. The
  session's folder is the root's `directory`; its model is the root's newest response's
  `modelID`; its error flag is whether that response has an `error`.
- Activity: every message's `time_created`, plus each `time.completed`.
- Incremental: the cursor is a `message.time_updated` watermark in ms (stored as the store
  path's offset, so the dump's "bytes read" figure is meaningless for OpenCode). A message
  updated later is read again under the same id and upserted. The first run reads messages
  updated since the backfill start. At most 5,000 messages per poll; an unchanged store
  (size and time of the database and its WAL) is not queried.

### Cost
OpenCode's own per-message `cost` replaces the price table when it is a number. Free and
local models record 0. A message without `cost` falls back to the price table.

### Live sessions and status
- Every `opencode` process (TUI and `opencode acp`) holds the one database open, so open
  files cannot tell sessions apart. The process's working folder does: at most every 5 s,
  libproc gives each `opencode` process's cwd (`PROC_PIDVNODEPATHINFO`, start time
  verified). Its session is the newest root session with `directory` equal to that folder
  and written to (session or message `time_updated`) since the process started. Two
  processes resolving to one session: the newer process keeps it.
- Status: Active when the session's newest response has no `time.completed` and no error
  and the session or one of its subagents wrote a message or part within the last 2 min;
  else Idle. An interrupted response stays unfinished for good, hence the recency rule.
  Never Waiting: permission prompts are not stored.

### Known gaps
- One session per process: `opencode serve` / `web` hosting several folders is not
  attributed, and a process whose folder differs from the session's `directory` is not
  matched.
- Sessions older than the backfill start are not read until they change.

## Usage charts

All from `usage_events`. Costs are stored at ingestion or recovered later when rates become available.

| Chart | Derivation |
|---|---|
| Daily estimated cost | `SUM(cost_usd)` per agent per local day (`date(ts/1000,'unixepoch','localtime')`), last 30 days. Days before an agent's first stored event are "no data", after it a day with no events is a measured $0. Unpriced events are counted and named, never added as $0 |
| Cache efficiency | Per day: cache read ÷ (input + cache writes + cache read), all agents. Net saved ≈ Σ cache-read tokens × (input rate − cache-read rate) − Σ cache-write tokens × (cache-write rate − input rate), per model and write bucket (5 m, 30 m, 1 h), at standard rates (long-context and fast requests differ), over 30 days. Events without a cost (model or tier unpriced) are skipped, as in the cost chart, and counted. Shown as no data while a day in the window has not been queried yet |
| Today's timeline | One lane per session with events since local midnight. Consecutive API responses at most 60 s apart (`ACTIVE_GAP_MS`) form a solid run; a lone event is a tick. Lanes use usage events only, so they are not the active-time figure. Each lane is labelled with its first request's local time |
| Session detail | Per event: context size = input + cache writes + cache reads, with the model's long-context threshold from the price table when it has one; cumulative estimated cost, unpriced events adding nothing and counted |

A day where AgentPulse was not running and whose transcripts were never read later shows
as $0, not as no data: the database cannot tell the two apart.

## Session status

Evaluated every collector tick by `agentpulse_core::resolve_status`:

1. Verified live process: status is the agent's own state. An alive process is never
   reported as Active unless the agent says it is busy.
2. No verified process: Active if the transcript changed within 30 s, Idle within 5 min,
   otherwise ended.
3. Ended: Failed if the newest main-conversation response was an API error, else Completed.

## Runtime

- **Wall clock**: first record to last record, or to now while the session is live.
- **Active execution (estimated)**: the sum of gaps between consecutive records, across the
  session's main and subagent transcripts, that are at most 60 s. A long tool call or a slow
  response with no intermediate records is undercounted; this is a floor, not an exact figure.

## Cost

`cost = Σ bucket_tokens × rate / 1e6`, per response, times 2.0 for fast mode and 1.1 for
US-only inference. Haiku 5.5 switches to its long-context rates when a request's prompt
exceeds 100,000 tokens. Rates are first-party API list prices; subscription plans and cloud
partners bill differently, which is why the figure is labelled an estimate.
On Mac, Usage and session detail show how many responses lack prices.
Overview, Sessions rows, the menu bar, the desktop strip and Mac widgets can
show a positive subtotal without indicating how many responses it omits.

The table lists the supported tiers. For example, Opus 5.6 supports Fast and
Sonnet 5.6 does not. On Mac, totals with both priced and unpriced records
show the priced subtotal and the count excluded. The desktop strip and
Mac widgets use `+?` and include the count in the accessibility label.
A priced zero with missing records is still a subtotal. All-unpriced totals
stay unavailable. Model and project breakdowns lack a priced count, so a
zero sum with missing records stays unavailable there.

At startup the collector checks up to 1,024 stored events per tick, through the
last row present at startup. It fills only missing prices using the active price
table and the saved Fast, US-only and unknown-tier flags. Restarting the check
leaves completed prices intact, including recorded zeroes.

Before schema version 7, Claude Code and Codex did not store these flags.
For those events a separate pass reads previously tracked transcripts under the
configured roots. It requires matching provider, response, session, model,
timestamp and token buckets. It checkpoints completed files with the updates
and leaves ingestion cursors, activity and token counts unchanged. Replay loads
up to 128 cursors at a time. Each tick handles up to 16 files with an 8 MiB
plain-text budget. A compressed rollout must verify as a unit and is limited to
32 MiB decoded. Unmatched events stay unpriced.

An event that carries the agent's own charge (Grok's `costUsdTicks`, OpenCode's `cost`) uses that figure
instead of the price table.

The price table was checked against Claude Code's own `cost-state` records: recomputing a
recorded Sonnet 5.5 figure gave the same value to seven decimal places.

### Known pricing and recovery limits

- A valid custom `pricing.toml` replaces the whole table, so missing rates stay
  missing. An invalid file makes the app use built-in rates. Fixing the file
  later does not change estimates already saved during recovery.
- If a previously priced response grows and the fuller record has an unknown
  model or tier, AgentPulse keeps the earlier, smaller cost. The response is
  still counted as priced, so totals can be low.
- A database lock can stop price recovery for all agents for the rest of the
  run. Saved events and completed batches remain intact. There is no automatic
  retry during that run. Once the lock clears, quit and reopen AgentPulse.
- If a folder error stops recovery for one agent, recovery continues for the
  others. An inaccessible subfolder may be skipped without a message in the
  app. Restore access, then quit and reopen AgentPulse to clear any error
  and retry recovery.
- A newly discovered path can be marked checked even when it contains old
  unpriced events. A moved rollout or a path forgotten during an upgrade
  from schema 1 can therefore miss replay on later launches.
- A plain transcript line over 8 MiB blocks recovery of that line and the rest
  of its file. On each launch the collector may reread the earlier part.

See [backup and restore steps](../README.md#before-upgrading-from-0019-or-earlier)
before opening the one-way schema 7 upgrade.

## Processes

- Table sampled with libproc calls (`proc_listallpids`, `proc_pidinfo`, `proc_pid_rusage`)
  only while at least one live session exists.
- CPU is percent of one core since the previous sample, summed over the agent's process
  tree, so it can exceed 100.
- Memory is resident set size summed over the tree. Shared pages are counted in each process
  that maps them, as in Activity Monitor's per-process figure.
- A process belongs to its nearest agent ancestor. Nested agents do not double count.

## GPU

- Whole Mac only: `IOServiceMatching("IOAccelerator")` → `IORegistryEntryCreateCFProperty(…,
  "PerformanceStatistics")` → `"Device Utilization %"`, the highest across accelerators that
  report it (a Mac with two GPUs lists both), rounded and clamped to 0–100.
  Public IOKit calls, read once per collector tick (about 0.05 ms a read on the
  development machine).
- The key is **not a documented contract**. Any missing node, key or unexpected type yields
  "unavailable", never 0.
- It is the GPU use of every process on the Mac. It is never attributed to an agent, and it
  says nothing about remote inference. The UI labels it "whole Mac".

## Token rate and animation

Output tokens are recorded when a response completes, so they arrive in bursts. The rate
shown is output tokens over the last 30 s divided by 30. The cat animator smooths it again
(about 2 s time constant) and applies hysteresis before changing gait. Cumulative totals are
never used as a speed.

A cat also sprints when its agent is Active and its process tree is busy: the same 2 s
smoothing of the tree's CPU, on above 100% of one core, off below 60%. Either the token
latch or the CPU latch makes it sprint; the run speed still follows the token rate. CPU
counts only while the agent is Active and restarts from zero each time, so an idle agent
with a busy background process does not sprint, and an unavailable CPU reading never
triggers it. The menu-bar cat uses the CPU summed over the Active agents that have a reading.

## Network

Without a paired phone, the update check is AgentPulse's only network request made on its
own: an HTTPS GET of
`https://api.github.com/repos/chengboonrong/agentpulse/releases?per_page=10` through an
ephemeral NSURLSession (no cookies or cache kept). Its headers are `User-Agent:
AgentPulse/<version>`, `Accept: application/vnd.github+json` and `Accept-Language: en` (so
the Mac's language is not sent), plus the standard `Accept-Encoding` that macOS adds; there
is no body. GitHub sees the IP address, as with any connection. The reply is the public
release list; AgentPulse reads each release's tag, page URL, notes, draft flag and date,
ignores drafts and releases whose page is not under
`https://github.com/chengboonrong/agentpulse/releases/` (or contains `..` or `%2e`), and
compares the newest version with its own. It runs every 2 hours while "Check for updates
automatically" is on (the default), at the next data refresh if a check became due while the
Mac slept, and whenever "Check Now" is clicked, on or off. A failed check keeps any update
already found. Nothing is downloaded or installed by itself: a newer release shows a notice.

[Antigravity CLI quota](#antigravity-cli-quota) makes no request of its own. Only clicking
**Check quota** runs the installed `agy --version` and `agy usage --json` (working folder `/`,
auto-update turned off, stdin and stderr on /dev/null, stdout capped at 64 KiB, 3 s and 15 s
timeouts, its process group killed afterwards). The CLI contacts Google with its own sign-in
and may start helpers configured for it. AgentPulse reads none of the CLI's credentials or
files and logs none of its output. It parses the reply in memory and keeps only each group's
name, window, remaining fraction and reset time.

Clicking "Install Update" (the notice or Settings) or the menu's "Update Available" item loads
Sparkle 2, which is not started before that click; for a release GitHub marks as a
pre-release, which Sparkle's feed never has, it opens the release's page instead. Sparkle then makes its own HTTPS requests through an NSURLSession with
cookies refused (`HTTPCookieStorage` accept policy "never"): a GET of
`https://github.com/chengboonrong/agentpulse/releases/latest/download/appcast.xml`, and, only
after the user confirms in Sparkle's window, a GET of the zip the appcast names
(`https://github.com/chengboonrong/agentpulse/releases/download/v<version>/AgentPulse-<version>.zip`).
GitHub redirects both to `release-assets.githubusercontent.com`. Headers: `User-Agent:
AgentPulse/<version>`, `Accept-Language: en`, the standard `Accept-Encoding`, and `Accept:
application/rss+xml,*/*;q=0.1` for the appcast or `Accept: */*` for the zip; no body. The
app's `Info.plist` turns off Sparkle's scheduled checks (`SUEnableAutomaticChecks`),
automatic installs (`SUAllowsAutomaticUpdates`) and system profiling (`SUSendProfileInfo`,
and `SUEnableSystemProfiling` so it is never offered), so it never checks by itself and
sends no profile; the appcast carries no release notes, so no notes page is fetched. Sparkle
refuses an appcast whose EdDSA signature does not match the app's `SUPublicEDKey`
(`SURequireSignedFeed`), checks the zip's EdDSA signature against that key before
extracting it (`SUVerifyUpdateBeforeExtraction`), then checks that the new app's code
signature is valid. A refused update shows Sparkle's error and the running version stays.

The phone link (docs/mobile.md) is opt-in and makes no request until a phone is being paired
or is paired. It talks only to the relay: the AgentPulse relay at `https://relay.snitco.com`
unless a relay address is set in Phones (in the sidebar), and then only that one; a pairing keeps
the relay it was made on. Over HTTPS (plain HTTP only for `localhost`), through NSURLSession
with `User-Agent: AgentPulse/<version>`, `Accept: application/json` and `Accept-Language:
en`. Requests: `POST /v1/pairings` to create a pairing (the relay key, if one is saved, only
here and only to the own relay); `GET
/v1/pairings/<id>/up` every 2 s while a QR code is shown, then after each publish and every
30 s; `PUT /v1/pairings/<id>/down` with the state when the widget payload changes (at most
every 10 s, else every 5 minutes); `DELETE /v1/pairings/<id>` when a pairing is removed,
cancelled, declined or its QR code expires. Bodies hold random
pairing ids, token hashes and ciphertext only: the state is the widget payload (live
sessions' folder names, counts, today's tokens and cost, the output rate, the cat)
and plan windows (label, usage percentage, reading time and reset time), sealed
with HPKE for that phone, so the relay sees its size and timing, not its content; the relay
sees the IP address, as with any connection. "Direct connection" (on by default) adds a
local-network listener while a phone is paired and has a state to receive: Bonjour
`_agentpulse._tcp`, instance "AgentPulse", TXT `v=1`, and over each connection the same
state messages and a heartbeat every 30 s, encrypted with keys from the pairing.
