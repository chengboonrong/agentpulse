# Can AgentPulse tell when Codex needs approval?

2026-12-25 · [Issue #85](https://github.com/chengboonrong/agentpulse/issues/85)

**Keep live Codex sessions Active or Idle.** No tested version provides a reliable
passive signal for Waiting. On 0.180.0, an unanswered prompt and an ordinary 13-second
command had the same rollout record types and reviewer settings after 11 seconds.
Both had `threads.approval_mode = on-request` and `thread_turns.status = inProgress`.
The [10-second phone alert delay](../../mobile.md) cannot distinguish them.

## What Codex saves

The rollout persistence rules for [0.164.0][164], [0.171.0][171] and [0.180.0][180]
discard `ExecApprovalRequest`, `ApplyPatchApprovalRequest`, `RequestPermissions`,
`GuardianAssessment` and hook start/end events. They retain turn start, completion
and interruption. The optional `turn_context.approvals_reviewer` sets the review
route for a turn that might never ask for approval.

Each test ran `codex app-server --stdio` on macOS with a fresh home, `CODEX_HOME`
and working directory. A loopback Responses API stub requested `exec_command` with
`require_escalated` to print a synthetic word under `on-request` in a read-only
sandbox. A scripted client answered the human-facing request or interrupted the turn.
For `auto_review` the stub returned an allow decision to Codex's reviewer. The table
compares the live protocol and root rollout across all three versions. No hooks,
real sessions or hosted models were used.

| Case | Live app-server connection | Saved rollout |
|---|---|---|
| Human prompt | `waitingOnApproval` and `item/commandExecution/requestApproval` | Reviewer `user`, no pending request |
| Accept or decline | `serverRequest/resolved`, flag cleared, command completed or declined | No matching resolution event. Tool output and `task_complete` can follow |
| Automated review | `item/autoApprovalReview/started` then `completed`, no human request | Reviewer `auto_review`. On 0.180.0 a Guardian `raw_response_completed` appeared after review |
| Interrupt with prompt open | Turn ended as `interrupted` and thread became idle | `turn_aborted` without a preceding approval record |

In a separate 0.180.0 file-change denial, only the live client received
`item/fileChange/requestApproval`. The [app-server status][status] comes from
[in-memory counters][runtime]. AgentPulse tails rollouts and has no connection to
the client that owns each prompt. Reading commands, tool results or diagnostic
logs would exceed the [adapter's metadata boundary](../../telemetry-spec.md#codex-cli).

## Opt-in design only

The [PermissionRequest hook][hooks] runs [before Codex chooses a reviewer][routing].
Another hook can allow or deny the action before any prompt appears. A managed
checkpoint can require a person even under automatic review. The [hook input][schema]
has no request ID to pair with an answer. A slow tool can keep running long after
approval, so waiting for `PostToolUse` would leave a stale alert.

- Keep the integration off by default. Show the exact hook commands for the user
  to review and trust in Codex, with instructions to remove only those entries.
  The helper must never return an approval decision or block a turn on AgentPulse.
- For `PermissionRequest`, `Interrupt` and `Stop`, parse only the session ID, turn
  ID and event name from stdin. Forward just those fields to a private, same-user
  Unix socket. Discard tool input, paths, messages and output. Log no payloads,
  keep state in memory and drop events if offline.
- Treat `PermissionRequest` as a hint only. To enter `LiveState::Waiting`, require
  a trusted client that actually displays the human prompt to confirm it is open
  for the same live thread and turn. Have that client send only open/close status
  with an opaque request ID. Without that confirmation, including with hooks alone,
  keep the [usual Active/Idle rule](../../telemetry-spec.md#live-sessions-and-status).
- Remove each request on answer or dismissal. Clear the turn on interrupt, stop,
  turn completion or replacement. Discard stale or ambiguous state on disconnect,
  restart or loss of liveness. Only confirmed open requests can sustain Waiting
  through the existing phone alert delay.

The open question is whether a client can supply the full prompt lifecycle. If it
can, use it directly and omit redundant hooks. Before enabling alerts, test denial,
cancellation, disconnects, concurrent requests, stale events, a slow approved tool
and automated review lasting longer than the delay. No bridge or hook ships here.

[164]: https://github.com/openai/codex/blob/rust-v0.164.0/codex-rs/rollout/src/policy.rs#L127-L224
[171]: https://github.com/openai/codex/blob/rust-v0.171.0/codex-rs/rollout/src/policy.rs#L128-L227
[180]: https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/rollout/src/policy.rs#L141-L257
[status]: https://developers.openai.com/codex/app-server/#track-thread-status-changes
[runtime]: https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/app-server/src/thread_status.rs#L432-L456
[hooks]: https://developers.openai.com/codex/hooks/#permissionrequest
[routing]: https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/core/src/tools/approvals.rs#L624-L729
[schema]: https://github.com/openai/codex/blob/rust-v0.180.0/codex-rs/hooks/src/schema.rs#L320-L337
