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

Prompts, replies, tool output and file contents are never read into AgentPulse, stored or sent.

## GitHub Copilot CLI

Shutdown history only: completed and failed sessions, and the tokens added since the previous
shutdown summary, counted on the shutdown day. A resumed session that restarts its counters
can be undercounted, and a corrected counter can count again. There is no live state, request
timing or cost. Based on synthetic records; no signed-in CLI was tested.

## Goose

Token history only, from the shared CLI and Desktop ledger (schema 18, verified against
v1.64.0). Entries stay unpriced. It may appear only after Goose closes. When Goose runs Claude
Code or Codex, both tools can record the same work and it counts twice. Turning Goose off in
**Settings → Agents** removes its share from every total; collection continues.

## Known pricing and recovery limits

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
- **Phones**: nothing until you pair one. Then encrypted widget data goes through the relay
  (`relay.snitco.com`, or your own), which sees sizes and times but no content, and, with
  **Direct connection** on, straight to a phone on the same network.
