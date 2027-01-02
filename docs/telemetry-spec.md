# What AgentPulse reads, and how sure each number is

| Value | Class | Source |
|---|---|---|
| Tokens, model, session start and last activity | Measured | The agent's own records |
| Busy, idle or waiting | Measured | Claude Code's session registry; for Codex, Grok and OpenCode, their running processes and records. Codex and OpenCode never show waiting |
| CPU and memory | Measured | The process tree, from macOS. Shared pages count in each process |
| Cost | Estimated | Tokens × API list prices. Grok's and OpenCode's own recorded charges are used instead where present |
| Claude Code's session cost | Measured | Its own record, shown beside the estimate and never added to totals |
| Plan limits | Measured | Codex's records; Claude Code's status line, if you install the command in the README |
| Active time | Estimated | Gaps of at most 60 s between records. A floor: long silent tool calls are missed |
| Status with no live signal (Qwen Code, Gemini CLI, ended sessions) | Estimated | Active within 30 s of the last record, idle within 5 min, then ended |
| GPU | Measured, whole Mac | An undocumented macOS key. Never per agent |

Prompts, replies, tool output and file contents are never kept, stored or sent. Reading a log
may load whole lines into memory; AgentPulse keeps only the metadata it needs and discards the rest.

For every agent below except Goose, the first run reads what changed since local midnight or in
the last 24 hours, whichever is earlier, and the files of live Claude Code, Codex and Grok sessions.
Anything older is read once it changes. Repeated records are counted once, by the agent's own IDs.

## Claude Code

- **Reads:** transcripts, including subagents', and the session registry in `~/.claude`
  (or `$CLAUDE_CONFIG_DIR`).
- **Counts:** one entry per API response. If it was logged more than once, the larger count wins.
  Input, output, cache reads and cache writes are separate; thinking is part of output. Subagents
  count toward their session.
- **Limits:** small background calls that Claude Code leaves out of its transcripts are missing from
  the tokens and the estimate. A live session silent for over 24 hours can show zero tokens if its
  registry file has no start time.

## Codex

- **Reads:** session logs in `~/.codex` (or `$CODEX_HOME`), including compressed archives.
- **Counts:** one entry per response. Cached input is taken out of input. Subagents count toward
  their root session.
- **Limits:** Codex doesn't say how long a cache write lasts, so the estimate assumes 30 minutes. It
  records no approval requests or verified failures, so it never shows waiting or failed. A process
  running several sessions gives none of them its CPU or memory.

## Grok

- **Reads:** only `usage.json` and `events.jsonl` in each session folder in `~/.grok` (or `$GROK_HOME`).
- **Counts:** one entry per turn and model. Cached input is taken out of input; reasoning is part of
  output. The cost is Grok's own charge.
- **Limits:** tokens and cost appear when a turn ends.

## Qwen Code

- **Reads:** chat logs in `~/.qwen` (or `$QWEN_RUNTIME_DIR`).
- **Counts:** one entry per reply. Cached input is taken out of input; thinking is part of output.
- **Limits:** no live signal, CPU or memory, and no cost unless the model is in the price table
  (built-in or your `pricing.toml`). A long pause looks idle, then ended. Tokens that
  appear only in its telemetry records, such as subagents', are not counted.

## Gemini CLI

- **Reads:** chat logs and project markers in `~/.gemini` (or `.gemini` in `$GEMINI_CLI_HOME`).
- **Counts:** one entry per reply. Tool tokens are added to input and cached input is taken out;
  thinking is added to output. Subagents count toward their session.
- **Limits:** no live signal, CPU or memory, and no cost unless the model is in the price table
  (built-in or your `pricing.toml`). A long pause looks idle, then ended. Calls that
  Gemini CLI does not log are missing.

## OpenCode

- **Reads:** selected fields of its database, `opencode.db`, in `~/.local/share/opencode` (or
  `opencode` in `$XDG_DATA_HOME`), read-only.
- **Counts:** one entry per finished reply. Reasoning is added to output. Subagents count toward
  their root session. In 2.x, history copied into a fork is skipped. The cost is OpenCode's own
  figure where it has one.
- **Limits:** in 2.x, the tokens and cost of summarizing a long session are not counted. Each
  OpenCode process shows at most one session.

## GitHub Copilot CLI

Shutdown history only: completed and failed sessions, and the tokens added since the previous
shutdown summary, counted on the shutdown day. A resumed session that restarts its counters
can be undercounted, and a corrected counter can count again. There is no live state, request
timing or cost. Based on synthetic records; no signed-in CLI was tested.

## Goose

Token history only, from the shared CLI and Desktop ledger (schema 18, verified against v1.64.0).
The first run reads the whole ledger, however old. Entries stay unpriced. It may appear only
after Goose closes. When Goose runs Claude Code or Codex, both tools can record the same work and
it counts twice. Turning Goose off in **Settings → Agents** removes its share from every total;
collection continues.

## Known pricing and recovery limits

- Estimates use API list prices. They do not reflect what a subscription plan charges.
- A valid custom `pricing.toml` replaces the whole table, so missing rates stay missing. An
  invalid file makes the app use built-in rates. Fixing the file later does not change
  estimates already saved.
- If a priced response grows and the fuller record has an unknown model or tier, the earlier,
  smaller cost stays, so totals can be low.
- A database lock can stop price recovery for the rest of the run. Saved data stays. Quit and
  reopen AgentPulse once the lock clears.
- A folder error stops recovery for that agent only. An inaccessible subfolder may be skipped
  without a message.
- A moved Codex rollout, or a path forgotten when upgrading from schema 1, can miss recovery.
- A transcript line over 8 MiB blocks recovery of that line and the rest of its file.

See [backup and restore steps](../README.md#before-upgrading-from-0019-or-earlier) before the
one-way schema 7 upgrade.

## Network

- **Update check**: every 2 hours while it is on, and on **Check Now**, a GET of this
  project's public release list on `api.github.com`. No cookies, no body, no data about you.
- **Install Update**: only on your click, Sparkle fetches the signed feed and, once you
  confirm, the signed zip from this project's GitHub releases.
- **Check quota** (Antigravity): only on your click, runs your installed `agy`, which contacts
  Google with its own sign-in. AgentPulse reads none of its credentials.
- **Phones**: nothing until you start pairing one; showing the QR code registers the pairing with
  the relay. Once paired, encrypted widget data goes through the relay
  (`relay.snitco.com`, or your own) and, with **Direct connection** on, straight to a phone on
  the same network. The relay cannot read the data. It does handle:
  - **Stored per pairing:** a random pairing ID, hashes of both devices' access tokens and, until
    the phone answers, of the setup secret; the latest encrypted state with its unencrypted
    sequence number, and queued encrypted replies; when the pairing was created and last used;
    and, if the phone registers for Apple notifications, its push tokens, their environment, and
    the time and urgency of recent pushes. Old push times stay until the next push.
  - **Seen in requests:** IP addresses, which limit new pairings and which Cloudflare may log; the
    pairing ID, access tokens and setup secret themselves; the relay key, if you saved one for your
    own relay, when a pairing is created; the Mac app's version, in its `User-Agent`; the sequence
    number of the last state the phone has; message sizes and times; and the type and urgency of
    each push. The phone apps set no `User-Agent`; what iOS or Android adds is not covered here.
  - **Sent to Apple for a push:** the push token, the iPhone app's bundle ID, the push type,
    priority and expiry, fixed text, the encrypted details and the relay's own signed Apple
    credential. The relay can also send Live Activity pushes, which no app uses yet: they carry
    the event and time, and a start carries the pairing ID.

  A pairing is deleted when you remove it and the relay receives the request, after 30 days
  without use, or after 10 minutes if no phone answers.
