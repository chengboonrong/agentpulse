# Mobile app and relay

Status: built, except the Live Activity and push on Android. The apps pair through
the public relay at `relay.snitco.com` unless you set your own. Direction approved by the
owner on 2026-11-13: relay and push from the start.

## Goal

An iPhone app, its home-screen widgets and a Live Activity (Lock Screen and Dynamic
Island; not built yet) show what the Mac app shows in its own widget: live sessions, who needs you,
today's tokens and estimated cost, the output rate, plan limits and the cat. Data comes
from one or more Macs through a relay that cannot read it.

## Rules (owner)

- Off by default. The phone link sends nothing until the user starts pairing on the Phones screen.
- Metadata only: the widget payload (`widget.json` version 1, see
  `crates/agentpulse-app/src/widget_export.rs`). It already holds live sessions only,
  at most four, with the project's folder name and no paths, prompts or code.
  It also names the Mac app's version (`app_version`) and, when that Mac's update check
  found one, a newer release (`update`). The phone says when that Mac or the phone app
  needs an update.
- Session data, notification choices and alert text are end-to-end encrypted. The relay and
  its push gateway do see and store some other data; the details are under "Network" in the
  [telemetry spec](telemetry-spec.md#network). Requests carry the access tokens themselves,
  and the relay stores only their hashes. It stores the phone's Apple push tokens as they are.
  It sees which pushes are urgent, so it can tell that an agent is waiting, but not which one.
- The relay also sees the one-time pairing secret in the phone's hello, which it needs to
  check and then forgets; without the Mac's public key, which only the QR code carries, it
  cannot use it.
- Pairing by QR code. Every pairing has its own keys, is listed by device name and last
  seen time on both sides, and can be removed alone.
- Several Macs per phone, several phones per Mac.
- Self-hostable: the relay is one small open-source Worker; its address is a setting.

## Parts

| Part | Where | What |
|---|---|---|
| Link | `link/` (Swift package `AgentPulseLink`, CryptoKit and Network.framework), used by the Mac bridge and the iPhone app | Relay message sealing, the direct connection's handshake, framing, listener and client |
| Crypto, QR | `macos/LinkBridge/` (Swift, CoreImage), loaded by the Rust app as today | Keys in the Keychain, calls into `link/`, QR image |
| Mac client | `crates/agentpulse-app/src/phones/`, the Phones screen (in the sidebar), with relay and direct connection under "Connection" | Pairing, publishing, pushes, the paired list |
| Relay + push gateway | `relay/` (TypeScript, Cloudflare Worker + Durable Objects) | Mailboxes and APNs sends |
| iPhone app | `ios/` (SwiftUI, XcodeGen like `macos/`) | Scanning, the Macs, sessions, widgets, notifications |

The Mac's crypto lives in Swift so both ends run the same CryptoKit code and the Rust
workspace gains no crypto crates. Like the widget bridge, it is only present in the
bundle (`scripts/bundle.sh`); a plain `cargo run` shows "Phones need the app bundle".

## Cryptography

CryptoKit HPKE, ciphersuite `Curve25519_SHA256_ChachaPoly` (RFC 9180: DHKEM X25519
HKDF-SHA256, HKDF-SHA256, ChaCha20-Poly1305). macOS 14 and iOS 17 have it.

- Keys per pairing on both sides: the Mac makes a key pair when it shows a QR code, the
  phone makes one when it scans. Private keys stay in each device's Keychain (the
  phone's in the App Group's access group, so its widgets and Live Activity can decrypt).
  Removing a pairing deletes its keys.
- Every message is one HPKE single-shot seal: `enc (32 bytes) || ciphertext`, base64url.
- `info` = `"agentpulse/1 " + direction + " " + pairing id`, direction `down` (Mac to
  phone state), `up` (phone to Mac) or `alert` (Mac to phone notification), so a message
  can't be replayed in another direction or pairing.
- After pairing, all directions use auth mode (sealed with the sender's private key,
  opened with its public key), so the phone knows its data came from that Mac.
- The phone's hello is the only base-mode message; it proves the QR was seen by
  carrying the pairing secret inside the ciphertext.
- Relay messages have no forward secrecy: whoever later steals a device's private key for
  a pairing can open that pairing's recorded relay messages. That is accepted for this
  metadata; removing a pairing deletes its keys. Direct connections (below) do have it.
- Encodings: the pairing id is its base64url text (22 characters) wherever it is part of a
  string (`info`, the verification code, URLs) and its 16 raw bytes on the direct
  connection's wire and in `h`. Keys and secrets are unpadded base64url in JSON and links.
  HPKE uses no additional data.
- The phone keeps one `seq` record per pairing in its App Group, shared by the app, the
  widgets and the Live Activity, so none of them accepts a state older than one already
  shown. The hello is `up` seq 0; the phone's later messages continue from 1.
- Every plaintext carries `seq`, a counter per pairing and direction; a receiver drops
  anything not newer than the last it accepted. The `alert` direction has its own seq
  per pairing, persisted by the Mac, independent of `down`; opening a notification
  never advances the app's or widgets' state seq.

## Messages

JSON objects with `seq` (a counter per pairing and direction, from 0) and `type`:

| Direction | `type` | Other fields |
|---|---|---|
| down | `state` | `payload`: the widget payload |
| down | `heartbeat` | `sentAtMs`; direct connections only, with the `seq` of the latest `state`, so it never advances a receiver's record |
| up | `seen` | `sentAtMs`; sent when the app opens, after pairing, and as the first frame of a direct connection |
| up | `notify` | `waiting`, `finished`, `failed`: booleans; latest notification choices, saved per pairing on the Mac |
| up | `unpair` | none; the Mac removes the pairing, and deletes it at the relay |
| alert | `alert` | `events`: array of objects with `kind` (`waiting`, `finished` or `failed`), `agent` (provider label), `project` (folder name) |

The phone payload includes the widget's optional `limit` and an optional `limits` array
of all reported plan windows for visible agents. Each entry contains just `label`,
`used_percent`, `as_of_ms` and an optional `resets_at_ms`. The Mac detail screen shows
the remaining percentage, marks expired readings and shows the time of readings over an hour old.
Older Macs omit the fields. Closing the Mac window keeps collection and sync running
until the app quits or the Mac sleeps.

Sprint runners use the existing `cat.rows` and `cat.palette` for a still image. The
optional `cat.runner` identifies the selected variant. When animation is enabled,
the phone payload also includes `cat.frames` and `cat.frame_ms` for local playback.
The same palette applies to all frames. Older clients can still display `cat.rows`.

The phone's pairing hello is the one message without `type`; it is described below.
The phone sends the same `notify` choices to each paired Mac. Until one arrives, that
pairing receives no alerts. Choices and alert contents travel only inside ciphertext.
The relay sees the push type, the `urgent` flag (true only when an agent is waiting) and the
ciphertext length.

The phone includes `alert` on every `PUT push-tokens`, which replaces all tokens.
It PUTs tokens before sending `notify`, so an event cannot disable alerts with a 409.
If the extension receives an alert whose seq is not newer than the last seen, it shows
the fixed fallback text instead of replaying old content.

### Removing a pairing

Removing or declining a pairing disables it locally first. The apps drop its cached
state and encryption keys. They keep the mailbox ID, relay address and token for
`DELETE /v1/pairings/{id}` in the Keychain or Android Keystore-backed storage,
along with a retry deadline. The Mac keeps a disabled lookup handle in `phones.json`.
The phone removes the entry from `pairings.json`. You can pair again immediately.
The new pairing uses a different mailbox.

A note shows while the relay is pending. An offline device cannot tell the other
device to stop until it reconnects. The Mac retries while running and the phones
retry in the foreground, starting at 30 seconds and doubling up to one hour.
Restarts keep the deadline. A 204 confirms deletion. A 401 means the mailbox is
absent or the token is no longer accepted, including after a lost successful
reply. Both end the retry and clear the saved credential. Other responses,
including an unknown route (404), keep the request pending. A separate warning
indicates that local cleanup still needs to finish.

Older phones can still send `unpair`. Older Macs stop publishing when the mailbox
disappears. Only updated clients retry their own removals. Downgrading pauses
retries and an older app may show a disabled or blank row if interrupted during
cleanup. That row has no usable pairing. Reopen the updated app to finish. If
secure storage refuses changes, deleting the original keys must also wait until
access returns. An unreadable pairing file blocks replacement. On the Mac a
malformed file is preserved as `phones.json.bad-<timestamp>` before pairing again.

## Pairing

1. The Mac (Phones, "Pair a Phone") makes a pairing:
   - id: 16 random bytes, base64url;
   - its key pair;
   - a pairing secret, 32 random bytes;
   - its relay token, 32 random bytes.
   It registers the pairing at the relay with the SHA-256 of the secret and of its token,
   then shows a QR code of
   `agentpulse://pair?v=1&r=<relay URL>&id=<id>&k=<Mac public key>&s=<secret>&n=<Mac name>`.
   The code expires after 10 minutes.
2. The phone scans it (or opens the link; in the simulator, pastes it) and shows the Mac's
   name and the relay's host, asking before it goes on, since a link can come from
   anywhere. Names are at most 64 characters after removing control and bidirectional
   formatting characters.
3. On yes, the phone makes its key pair and relay token, and posts a hello sealed to the
   Mac's key: `{seq, secret, phoneKey, phoneName, sentAtMs}`, with the SHA-256 of its
   token. The relay accepts one hello per pairing, checks the secret's hash, stores the
   phone's token hash and forgets the secret's.
4. The Mac opens the hello and checks the secret. Both screens then show the same
   six-digit code: the first 4 bytes, big-endian, of SHA-256 over the UTF-8 text
   `"agentpulse/1 code " + id` followed by the Mac's and the phone's raw 32-byte public
   keys, modulo 1,000,000, with leading zeros. The Mac asks "Pair with <phone name>?
   Check that your phone shows 123 456." After confirmation the Mac waits for a new
   collector snapshot before publishing to this phone.
   Declining deletes the pairing. The code stops someone who glimpsed the QR code from
   pairing in the phone's place: their hello carries their own key, so their code
   differs, and the phone shows "Someone else answered this code" when its own hello
   gets 409.

## Relay API

Base URL from the Phones screen. Requests marked Mac, phone or either below carry that device's
access token as `Authorization: Bearer <token>`. The relay hashes it to check it and stores only
SHA-256 hashes of access tokens. Requests from the Mac also carry its app version, as
`User-Agent: AgentPulse/<version>`; the phone apps set no `User-Agent`. One Durable Object per
pairing id.

| Request | Token | Does |
|---|---|---|
| `POST /v1/pairings` `{id, macTokenHash, secretHash}` | none, or the relay's `RELAY_KEY` if it sets one | Creates a pairing that expires unless a hello comes within 10 minutes |
| `POST /v1/pairings/{id}/hello` `{secret, phoneTokenHash, message}` | none; the secret in the body is checked | One hello per pairing |
| `PUT /v1/pairings/{id}/down` `{seq, message}` | Mac | Replaces the latest state (one slot, at most 16 KB); `seq` is stored unencrypted beside it |
| `GET /v1/pairings/{id}/down` | phone | Latest state; `If-None-Match: <seq>` returns 304 |
| `POST /v1/pairings/{id}/up` `{message}` | phone | Queues a message for the Mac (at most 32 queued) |
| `GET /v1/pairings/{id}/up` | Mac | Returns and deletes queued messages, the hello first |
| `PUT /v1/pairings/{id}/push-tokens` `{activity?, start?, alert?, environment}` | phone | Apple push tokens for the Live Activity and notifications |
| `POST /v1/pairings/{id}/push` `{event: "update" \| "start" \| "end" \| "alert", message, urgent}` | Mac | Sends a Live Activity or alert push |
| `DELETE /v1/pairings/{id}` | either | Removes the pairing and everything stored for it |

Limits:
- 1 write and 4 reads a second per pairing, side and route, so a Mac's `PUT down` and
  `push` in the same second both pass, and the phone's app and widgets can read together;
- 60 regular and 12 urgent pushes an hour per pairing, counted apart;
- pairings idle for 30 days are removed; "last active" is stored at most hourly, so most
  reads cost no storage writes.

For a public relay, the deployer can set `RELAY_KEY` (creating pairings then needs it)
and bind a rate limiter on create and hello, keyed on the client's IPv4 address or IPv6 /64; see `relay/README.md`. Without them
anyone can create pairings, which expire after 10 minutes unanswered.
`GET /v1/health` returns the relay's version.

## Push gateway

Part of the same Worker, holding the APNs key as Worker secrets (`APNS_KEY_P8`,
`APNS_KEY_ID`, `APNS_TEAM_ID`, `APNS_TOPIC`). For a push it signs an ES256 JWT with
WebCrypto and posts to `api.push.apple.com` (or the sandbox for development tokens),
using the push type for the event. Live Activity pushes use type `liveactivity`, with content state `{"m": "<message>"}`. The Live Activity's views
decrypt `m` when they draw, with the key the App Group shares. Priority 10 only when
`urgent` (an agent starts waiting for you), else 5. A relay without APNs secrets still
relays; its `push` answers 501. A `start` push carries a fixed alert, because Apple
requires one when a push starts a Live Activity (ActivityKit, "Starting and updating
Live Activities with ActivityKit push notifications"), and the unencrypted pairing id in its
attributes.

For `event: "alert"`, the gateway uses the `alert` token, `apns-push-type: alert`
and `apns-topic: <APNS_TOPIC>`. Its body is:

```json
{"aps":{"alert":{"title":"AgentPulse","body":"An agent needs your attention"},
"mutable-content":1,"sound":"default"},"m":"<message>"}
```

The phone's Notification Service Extension opens `m` and writes the text; the fixed
text is the fallback if decryption fails. Priority is 10 when `urgent`, else 5.
Alerts and Live Activity pushes share the hourly limits. Missing tokens return 409;
APNs 410, or 400 with `BadDeviceToken` or `DeviceTokenNotForTopic`, removes only the
token used and returns 410. Other APNs failures return 502 with `{error, reason}`.
Alerts set `apns-expiration` to now + 300 seconds (Unix seconds). Live Activity
pushes send no `apns-expiration`.

The phone syncs `notify` on foreground, on a choice change, after pairing, and
after a direct connection opens. When choices are on, it sends its alert token
with `PUT push-tokens` (which replaces all tokens) before `notify`.
This re-enables alerts after token changes or relay errors disabled them. Alerts
carry no pairing id; the Notification Service Extension tries each paired Mac's
key until one opens the message.

## Direct connection (same network)

When the phone and a paired Mac are on the same network, the app talks to the Mac
directly: faster than the relay, and still working when the relay is down. Away from it,
the relay. Idea borrowed from Orca's direct LAN path; Orca's code is not used.
Reference for the phone app's pages: [Orca Docs, Mobile companion](https://orca.dev/docs/mobile),
mapped page by page in #38.

- Discovery: the Mac advertises Bonjour service `_agentpulse._tcp` with the instance
  name "AgentPulse" and TXT `v=1` only, so the network learns nothing about pairings.
  The phone tries each AgentPulse service it finds; a Mac that doesn't know the
  pairing closes the connection without a reply.
- The Mac listens only while at least one pairing is confirmed and "Direct connection"
  (Phones, under "Connection", on by default) is on. At most 8 connections across all pairings, counting
  ones still in the handshake, which gets 5 s from accept to the Mac's reply. A device on
  the network can hold those slots; phones then fall back to the relay, which is
  accepted.
- Permissions: `NSLocalNetworkUsageDescription` and `NSBonjourServices`
  (`_agentpulse._tcp`) in both apps' `Info.plist`.

Handshake (TCP, every message length-prefixed: 4-byte big-endian length, then bytes):

1. Phone to Mac: `"APL1"`, a fresh ephemeral X25519 public key `ep` (32 bytes), and a
   16-byte tag: the first 16 bytes of HMAC-SHA256(key: `k`, message: `ep`), where
   `k = HKDF-SHA256(DH(sp, sm), info: "agentpulse/1 link id " + id, 32 bytes)`. The
   pairing id itself never crosses the network, so a device that advertises
   `_agentpulse._tcp` learns nothing that identifies or tracks the phone.
2. The Mac computes the tag for each confirmed pairing and uses the one that matches;
   with none, it closes without a reply. It sends its fresh ephemeral public key `em`
   (32 bytes).
3. Both compute, with the pairing's static keys `sm` (Mac) and `sp` (phone):
   - `ikm = DH(ep, em) || DH(ep, sm) || DH(sp, em) || DH(sp, sm)` (Noise KK's
     ee, es, se, ss);
   - `h = SHA-256("agentpulse/1 link" || id || sm || sp || ep || em)`;
   - `down = HKDF-SHA256(ikm, salt: h, info: "down", 32 bytes)`, and `up` likewise.
   One key per direction, so neither side's frames can be reflected back to it.
4. Frames: 4-byte big-endian length (at most 65,536), then ChaCha20-Poly1305 with that
   direction's key, nonce = 4 zero bytes || an 8-byte big-endian counter starting at 0,
   and the length prefix as associated data. Each side counts its own frames; any frame
   that fails to open, or arrives out of order, closes the connection.
5. The Mac's first frame is the latest state; the phone's first frame is a `seen`
   message (see Messages). The first direct frame may repeat the last accepted seq; a
   phone treats an equal-seq state as alive, not new. A peer without the pairing's
   private key cannot derive the keys, so neither side counts the connection as live
   until it has opened the other's first frame: the phone within 5 s of connecting, the
   Mac within the same 5 s handshake window, after which the slot is closed.

Forward secrecy: the ephemeral keys and both frame keys live only for the connection,
so a private key stolen later does not open recorded direct traffic.

Direct frames carry the message JSON itself: the frame keys already encrypt it, so it
is not HPKE-sealed a second time. Frames are opaque bytes to the link layer. The Mac sends the
state when it changes and a heartbeat every 30 s; the phone closes a connection that is
silent for 90 s and goes back to the relay. The Mac keeps publishing to the relay while
a phone is connected directly, because the phone may leave the network and Live Activity
pushes only go through the relay. Widgets use the relay only.

## Mac client

- The Phones screen: "Pair a Phone" (QR sheet with a countdown), the paired phones
  with last seen time and whether they are connected directly, and Remove per phone;
  under "Connection", relay address (empty uses the AgentPulse relay,
  `https://relay.snitco.com`, see `relay/README.md`, "Public relay") and "Direct connection"
  (on by default).
- The direct listener (see above), sending the same state messages to connected phones.
- Publishing, per confirmed pairing: the widget payload, sealed, `PUT down` when it
  changed (ignoring `generatedAtMs`) and at most every 10 s. Every 5 minutes it re-sends
  the state with a fresh `generatedAtMs` instead of a heartbeat, because the relay keeps
  one slot and a heartbeat there would replace the state. Reads `up` after every publish
  and every 30 s, and every 2 s while a pairing's QR code is shown.
- The direct listener starts once there is a state to send, so a phone's first frame is
  always a state.
- An own relay that sets `RELAY_KEY`: the Phones screen takes the key, kept in the Keychain and sent
  only when creating a pairing on that relay, never to the AgentPulse relay.
- Live Activity pushes are not sent yet; they are part of build step 4.
- Notifications track each provider and session id. A new status must hold for 10 s
  of snapshot time before firing, once per stretch:
  - `waiting`: enters Waiting from any other status; urgent.
  - `finished`: Active becomes Idle or Completed. Idle and Completed share a stretch.
    Waiting to Idle does not count.
  - `failed`: a live status becomes Failed.
  A short status blip cancels the pending hold; returning starts a new 10 s hold.
  Returning within 10 s to a stretch that already fired keeps it fired (Idle and
  Completed count as the same status). A snapshot gap over 30 s restarts every 10 s
  hold at wake, so sleep can't trigger an alert the moment the lid opens; a stretch's
  start and fired flag stay, so a long turn across the gap still counts as a turn, not a
  blip. First-seen sessions only record their state. Missing sessions are forgotten; returning sessions are first-seen again.
  Hidden agents do not notify. Qwen Code and Gemini CLI use transcript age, so each 30 s
  pause can produce `finished` after the hold.
- Each batch sends one sealed `alert` per confirmed pairing with allowed events:
  `{"seq": n, "type": "alert", "events": [{"kind", "agent", "project"}, …]}`.
  Each alert includes the first 8 allowed events, waiting ones first; `"more": n` reports the number
  dropped and is omitted when none were dropped. The agent is the provider label
  and the project is only the folder name.
  The Mac persists the pairing's alert seq before sealing. Empty filtered batches
  spend no seq. `urgent` is true only if the filtered batch contains `waiting`.
  Pushes always use the relay, even when connected directly.
  A 409, 410 or 501 disables alerts until the pairing's next `notify`.
  A 429, 502 or no answer drops that batch. A pairing in relay backoff is skipped
  without spending a seq. There is no retry queue.
- Last seen: when the phone's last `up` message arrived (the phone sends one when it
  opens).
- Network use stays in the README and telemetry spec, beside the update check.

## iPhone app (iOS 17+)

- Macs list (each: name, last update, agents), a Mac's view (counts, sessions, today,
  cat), Pair (camera scanner with VisionKit; paste field in the simulator), Remove.
- Settings: rename a Mac (kept on this phone only), remove it, and switch direct
  connections on the same network off or on. No Live Activity switch until it exists.
- While open: a direct connection to each paired Mac on the same network, else fetches
  `down` every 10 s; widgets (small, medium) fetch in their timeline
  provider and show "as of".
- Foreground freshness (iOS and Android): only a state fetch transport failure
  (`URLError` on iOS, `IOException` on Android) makes the cached snapshot
  **unreachable**. HTTP errors (including relay 429/5xx), decryption errors and
  failures in other operations do not. Successful state fetches and direct state
  messages clear the per-pairing transport flag. An open direct connection is
  **fresh**. A removed pairing is never unreachable and shows its removal error
  instead of a freshness notice; its counts still say "Last known" once old.
  Otherwise a snapshot age of at most **10 minutes** is **fresh**; older is
  **macQuiet**: “<name> last updated <relative>. It may be asleep or offline.”
  The Rust direct listener sends state on changes and resends it every five minutes;
  the collector supplies fresh `generated_at` values even when idle. It also sends
  heartbeats every 30 seconds. Both phone views treat an open direct connection as
  reachable and fresh, including between state messages.
  The Mac detail and Macs list mark cached counts as “Last known” and show the
  snapshot's relative age beside them; both re-evaluate every 30 seconds.
  Debug fixtures `mac-stale` and `mac-unreachable` show a 42-minute-old snapshot with
  a nonzero Needs you count, respectively without and with a state-fetch transport error.
- Notifications: one set of choices for all Macs, stored as JSON in the phone's
  `notifyChoices` UserDefaults. Waiting and failed default on; finished defaults off.
  Settings shows the effective choices. Unless permission is authorized, provisional
  or ephemeral, switches are off and disabled and the Settings summary says "Off".
  When permission is not determined, the page says "Allow notifications to get alerts
  from your Macs." and offers "Allow Notifications", requesting alert and sound
  permission, then refreshing status and syncing. Request errors appear on this page.
  Switches only store choices. Denied permission links to the app's notification settings.
- Effective choices are all off unless permission is authorized, provisional or
  ephemeral. The phone syncs them on each foreground, on a choice change, after
  pairing a Mac, and after a direct connection opens. When any is on it registers
  for remote notifications and sends nothing until the token callback (delivered
  on every registration); each Mac then gets `PUT push-tokens` before `notify`.
  After a direct connection opens, only that pairing is synced through the relay,
  using the known token, so its `notify` seq is above the direct `seen`. Removed
  pairings and Macs that have yet to send an authenticated state are skipped.
  When all effective choices are off, only `notify` is sent
  immediately, without registration. The PUT includes the lowercase hex alert token.
  Debug builds use `development`; TestFlight and App Store builds use `production`,
  because export rewrites `aps-environment`. The `development` value in the app
  entitlements file is intended. A Release build run from Xcode must not be used
  to test alerts: development signing gives it a sandbox token while the app sends
  `production`.
- The notification service extension shares the App Group and Keychain with the app
  and widgets. It tries `m` against each stored Mac's key using direction `alert`
  and that pairing's id. The first open wins; only a valid `alert` with a newer seq
  is shown, with `alertSeq` checked and saved under the store's lock. Unknown keys,
  old or replayed seqs, malformed messages, errors and extension timeout keep the
  relay's fixed fallback content.
- Alert text: a single waiting event says "<agent> is waiting" / "<project> needs
  your answer."; finished says "<agent> finished" / "<project> is ready for your
  next prompt."; failed says "<agent> failed" / "<project> stopped with an error."
  Several events say "<n> agents need you" if any is waiting, otherwise "<n> agents
  updated", with a line per event ("<project>: waiting", "finished" or "failed"),
  followed by "and <more> more" when present. The title count is
  `events.count + (more ?? 0)`. The Mac name is the subtitle only when more than
  one Mac is paired. The pairing id is the thread identifier.
  Choices and alert text are end-to-end encrypted; the relay and Apple see
  that an alert was sent and its priority, which is high only when an agent is waiting.
- The Live Activity (not built yet): started from the app, or by push when an agent starts; ended by
  push or after 8 hours (the system's limit).
- Reuses `macos/Shared/Payload.swift` and the cat drawing from `CatView.swift`.
- iPad (issue #35): the same app and widgets. At regular width, three columns (Macs, the
  selected Mac, the selected session); at compact width, the iPhone flow. All four
  orientations on iPad; portrait and landscape on iPhone.
- Android: see "Android app".

## Android app

Built, except push. Issue #40 took over #35's Android half (a tablet
layout needs an app first). Building, fixtures and tests: [android/README.md](../android/README.md). The Mac and the relay stay as they are: an Android phone
speaks the same protocol as the iPhone app, so a Mac pairs it like any phone.

- `android/`: Kotlin, Jetpack Compose, Gradle. Minimum SDK 26 (Android 8), shipped on
  the Play Store (owner, 2026-11-18).
- Crypto, done: `android/link` (Kotlin/JVM) seals and opens with `tink-android`'s HPKE:
  auth mode through `HpkeContext`, which is in Tink's `internal` package, so the
  version is pinned; the hello through the public base-mode `HpkeEncrypt`. Tink falls
  back to pure-Java X25519 and ChaCha20-Poly1305 where Android 8 has none. Each side
  writes test vectors (`link/Tests/vectors/swift.json`, `kotlin.json`: `down`, `up`, the
  hello, the six-digit code) and both test suites open both.
- Relay client, done: `android/link`'s `PhoneClient` (the pairing link, the hello,
  `GET down`, `POST up`, removing) and `PhoneStore` (`pairings.json` with the `seq`
  records, shared by the app and its widgets in one process, so no App Group).
  `scripts/e2e-android.sh` runs it as the phone (`./gradlew :link:phoneSim`) against the
  Mac side of `scripts/e2e-phones.sh` and a local relay.
- Keys, done: each pairing's private key and relay token behind `PhoneStore`'s
  `SecretStore`; in the app AES-GCM under one Android Keystore key, the pairing id as
  associated data. No backup (`allowBackup="false"`): the key can't be restored.
- Pairing, done: Pair opens on the camera, CameraX frames read by ZXing's decoder (no
  Play services needed); the link can be pasted instead, and is when there's no camera
  or it isn't allowed. The app opens `agentpulse://pair` links too.
- Screens, done (`android/app`), as on iPhone, with Material 3's adaptive list-detail
  panes: below 600 dp the Macs, then a Mac, then a session, one at a time; from 600 dp
  (tablets in portrait, unfolded foldables, phones in landscape) two panes, the Macs and
  the selected Mac (the first until one is chosen), or the Mac and its selected session;
  from 1200 dp (tablets in landscape) all three. The same fixtures as iPhone, checked by
  `android/e2e` on a phone and a tablet emulator. `scripts/e2e-android-app.sh` pairs the
  real app on an emulator with the Mac through a local relay, and removes it.
- Direct connection, done: `android/link`'s `LinkClient` (the handshake and frames in
  "Direct connection", over a blocking socket, on Tink's X25519, HKDF and
  ChaCha20-Poly1305) and `PhoneClient.connect`; the app finds Macs with NSD (DNS-SD,
  `_agentpulse._tcp`, TXT `v=1`) while in the foreground, tries each, and polls the relay
  for a Mac it can't reach. `scripts/e2e-android.sh` and `scripts/e2e-android-app.sh` connect
  to the Mac's listener; NSD itself needs a real device (an emulator's can't see the
  host's services). Android 17's local network permission applies once the app targets
  API 37; it targets 36.
- Widget, done: Glance, small and medium, the first paired Mac as on iPhone (the cat,
  agents, today's cost, "as of"; the medium adds up to three sessions and today's
  tokens), stale after 75 minutes. A WorkManager job fetches `down` through the relay
  every 15 minutes, and once when the app goes to the background, then redraws it;
  nothing is fetched while no widget is placed. Unlike iPhone's timeline, it turns stale
  only when that job runs, which Doze can hold back; below Android 12 its corners are
  square. Not yet: the plan limit bar and session timers (Glance has no ticking text).
- Push and a Live Activity counterpart (an ongoing notification) need FCM in the push
  gateway, a relay change; not in the first version.

Order: test vectors and the crypto port; relay client and pairing against the local
relay; phone and tablet screens with `e2e`; direct connection; widgets.

## Build order

1. This document, then the relay with its tests (local, `wrangler` and Vitest pinned).
   Then `link/`: relay sealing, the direct handshake, framing, listener and client,
   tested with `swift test` over loopback.
2. Crypto bridge and the Mac client against a locally run relay. Done:
   `scripts/e2e-phones.sh` pairs, publishes and unpairs through it with a simulated phone.
3. iPhone app and widgets, in the simulator against the local relay. Done:
   `scripts/e2e-ios.sh` pairs the app with the Mac through it and connects directly.
4. Live Activity and push. Notifications on iPhone are done. The relay accepts Live Activity
   pushes, but neither the Mac nor the iPhone app uses them yet.
