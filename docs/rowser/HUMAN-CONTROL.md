# Rowser — HumanControl (native human control) — product contract and reference

> **Real status (2026-12-15, post-merge/evolve/integration):** crate
> `rust/crates/rowser-stream` **merged into the integration @ `3cc43c1`** (relay wire
> `659309c`; it was P0 prototype `1abf27f` + P1 evolution `86833c0`, base `c523906`) and tool
> **`human_control` in relay/MCP in the Rowser profile**
> (`browse-relay/src/human_control.rs`). No deploy and no touching the live browser;
> **35 MCP tools and protocol v3 intact** on the legacy profile.
> What is in crate+relay: coalesced input pump with **p95 asserted ≤250 ms**
> (measured 54–71 ms), disconnect grace (`human_disconnected`/resume), multi-operator
> arbitration (`busy`; resume replaces), pixel-crop
> (`register_tab_cropped` + `Page.captureScreenshot{clip}`), `WebhookNotifier` + CLI
> `rowse-stream`/`contract_json`, token delivery **out-of-band**
> (`take_pending_token`/webhook — never in the tool output/audit/error) and loopback StreamServer.
> Post-p4-relay (`8304a9c`, see [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8):
> B10 wired in the stream (`FrameGate`), `protocol_send` gate closed at relay dispatch
> (allowlist; nested `execute`/`GuardedTabDriver` limit), `request_flare` unified with
> `HumanControl` (`FlareActor`), durable local 0600 `PauseJournal` for pauses.
> Post-p4-core (`00ddb3e`, §8.8 of the same doc): the gate also closed in the driver
> (`GuardedTabDriver::protocol_send`/`check_paused`) and in `RelayBrowser::check_lease` of the
> nested `execute`; `take_over` on a `Paused` lease with expired capability renews the single-use
> token (`view:"renewed"`/`token_renewed`, OOB delivery; the previous one is superseded);
> audit gained `auth_renewed`/`disconnect` and the terminal is reconciled. `PauseJournal`
> metadata-only. The real `browse-script` is not linked in relay tests (seam
> `check_lease` proven with real relay/Chrome).
> Honest limits remain in §13: token out-of-band without panel, lease/audit in memory
> (+ single-host journal), WS/JPEG without TLS (no WebRTC), OOPIF/IME/real touch not exercised.
> Evidence marked **[E]** measured, **[C]** read in the code or **[P]**
> proposed — the same criterion as the [`STREAM-RESEARCH.md`](research/STREAM-RESEARCH.md) note.
>
> **Decision source:** `ADDENDUM-browser-x-brand.md` §7, §7.1 and §7.2 (operator decision,
> 2026-12-15). Research/design and ADRs: [`STREAM-RESEARCH.md`](research/STREAM-RESEARCH.md). Engine and phase state:
> [`ARCHITECTURE.md`](ARCHITECTURE.md), [`ROADMAP.md`](ROADMAP.md),
> [`SECURITY.md`](SECURITY.md).

## 1. Decision: the human is a native actor of the engine

Human control (CAPTCHA/2FA/consent/manual control) is **not** an external transmission
("screencast/MJPEG from a separate forwarder"). It is a first-class actor of the session/Raptor, in the
same pipeline the agent already uses:

- same `TabDriver`/render/viewport, same CDP input (`Input.dispatch*`), same isolation
  (`BrowserContext`/Flank), same Flare pause and same lease;
- the API/UX speaks **"take over control"** (`take_over`) and **"return control"** (`release`);
- the transport (WS/JPEG today, WebRTC/local pipe in the future) is an **internal detail**, never
  a "video stream" on the public surface;
- `captcha-drag` of the mirror-forwarder (`browser-stream`/panel) is a **temporary bridge** until the
  native engine; the per-tab `handoff` remains the current fallback.

Design consequence: `HumanControl`/`SessionLease` live in the engine (crate `rowser-stream`
in this P0; destination `browse-core`/`browse-cdp`/`rowser` in the integration), with takeover/release,
faithful input and isolation between Raptors tests.

## 2. Observable states

Product chain (event per transition, `protocol: 1`):

```text
running → challenge_detected → handoff_requested → paused
        → human_active → verifying → resumed | failed | expired
```

| State | Meaning | Who acts | `agent_paused` |
|---|---|---|---|
| `running` | no challenge; pre-lease | agent | no |
| `challenge_detected` | challenge detected in the session/Raptor | agent (until requesting takeover) | no |
| `handoff_requested` | human credential minted; human not connected yet | agent/human | **yes** |
| `paused` | agent paused only in this lease | human | **yes** |
| `human_active` | human connected and driving | human | **yes** |
| `verifying` | control returned; challenge verification in progress | engine/agent | **yes** |
| `resumed` | control back to the agent (terminal) | agent | no |
| `failed` | revoked/human error (terminal) | — | no |
| `expired` | pause/token deadline passed (terminal) | — | no |

Prototype notes (verifiable in `rust/crates/rowser-stream/src/state.rs`):

- `begin_challenge` creates the lease already in `challenge_detected`; `running` is the pre-lease state of
  the enum, accepted by `take_over`.
- `take_over` emits `handoff_requested` and `paused` (two transitions) before returning the token.
- `authenticate` (auth or resume) marks `human_active` and returns the next resume ticket.
- `release` emits `verifying` and `resumed` and revokes all credentials of the challenge.
- siblings **do not** pause: the lease is per `(raptor_id, tab_id, origin)`; there is at most one
  non-terminal lease per that key (`begin_challenge` → `busy`).
- `verifying` in P0 is a state transition, not a real captcha verification; automatic verification
  (`challenge::detect`) is P1 integration.
- expiration has a **real timer in the server** since P1 evolution (`86833c0`); lazy checks
  (`expire_due()`/`state()`/…) still exist and the seconds clock can delay an event ~1 s,
  but the timer is authoritative (see §10).
- **disconnect (P1):** controller WS drop without release opens a grace (default 5 s).
  Resume within the grace continues `human_active` with a new rotating ticket; without resume the lease
  ends `failed` with outcome **`human_disconnected`**, credentials revoked and notifier fired.
- **multi-operator (P1):** a 2nd `auth` with an active controller receives `busy` **without spending**
  the token; `resume` is the sanctioned reconnection and explicitly **replaces** the controller (the
  old connection receives `substituted` and is closed).
- **capability renewal (p4-core, `00ddb3e`):** on a `Paused` lease without controller and with the
  `Auth` capability expired/absent, `take_over` issues a new single-use token (the previous one is
  superseded and never authenticates again) and audits `auth_renewed`; the pause deadline does **not**
  change. The renewed token remains OOB (`take_pending_token`/webhook), never in the tool output.
  Controller disconnect audits `disconnect` (`grace_started`/`human_disconnected`).

## 3. Credentials: single-use capability + rotating ticket

Code: `rust/crates/rowser-stream/src/token.rs`; issuance/use in `state.rs`.

| Item | P0 contract |
|---|---|
| Format | `rstr1.<payload-b64url>.<mac-b64url>`; HMAC-SHA256 domain-separated `rowser-stream-token-v1` |
| Bind | `(kind, raptor_id, tab_id, origin, challenge_id, exp_unix, jti)` — all compared at verification |
| TTL | auth: default **60 s**, clamp **1..300 s**; resume: default **120 s** (also clamped at mint) |
| Single-use | `jti` spent only on successful verification; wrong scope/kind/expired **does not** spend the token |
| Rotation | each successful `auth`/`resume` returns **a new** `resume_token`; the previous one dies on use |
| Renewal (p4-core) | `take_over` on a `Paused` lease without controller with expired `Auth` issues a new single-use token (1..300 s, `timeoutSeconds`) and **supersedes** the previous one, which never authenticates again even if not expired; audits `auth_renewed`; the pause deadline does not change; OOB delivery |
| Revocation | `release`/`revoke`/`fail`/`expire` revoke the challenge immediately; new authentications fail; `release` from the client ends the connection; the frame hub stops on `unregister`/`shutdown` |
| Rate-limit | > **5** failures per challenge in **10 s** → `rate_limited` before verifying |
| Delivery | token travels only in the `auth_ok`/`take_over` response; **never** in audit, event, error or log |
| Scope | Raptor + tab + origin + challenge; a server only authenticates a session it registered itself |

P0 **does not** use `rowser-flare`: that crate's bind does not carry `challenge_id` (evaluated and
discarded in the prototype). The design is the same (HMAC, single-use, TTL, replay cache, revocation);
unifying the two crates is a P1 item.

## 4. Complete native input

Implementation: `src/inject.rs` (CDP) + `src/server.rs` (wire) + `src/coords.rs` (mapping).
All input reaches the **same driver** as the agent; the human path does not use `GatedTab`.

| Input | Wire (JSON text) | CDP mapping | P0 |
|---|---|---|---|
| pointer down/move/up/cancel | `{"type":"pointer","phase":"down|move|up|cancel","x","y","client_width","client_height","button","buttons","modifiers","click_count"}` | `mousePressed/mouseMoved/mouseReleased` via `TabDriver::pointer`; `down` emits a move first to position hover | **yes** |
| drag | same sequence `down` → `move`… → `up` | interpolation of up to **16 px** per step at ~**8 ms** + CDP dispatch time; `cancel` releases at the last point | **yes** |
| hover | `move` without button | latest-only coalescing ≥ **8 ms** | **yes** |
| wheel | `{"type":"pointer","phase":"wheel","delta_x","delta_y"}` | `PointerEvent::Wheel` | **yes** |
| keyboard | `{"type":"key","down","key","code","text","modifiers"}` | `KeyEvent` (VK/code/text/modifiers) | **yes** |
| text/IME | `{"type":"text","text"}` / `{"type":"ime","text","selection_start","selection_end"}` | `insert_text` / `Input.imeSetComposition` (fallback `insert_text`) | **yes** (contract/fake; real OS composition not tested) |
| touch/pinch | `{"type":"touch","phase","points":[{x,y,id}]}`; `pointer_type:"touch"` for 1 point | `Input.dispatchTouchEvent` with N points; mouse fallback for 1 point | **yes** (contract/fake; real device not tested) |
| focus | `{"type":"focus"}` + focus on auth | `Page.bringToFront` | **yes** |

Golden rule: **the client never computes DPR**. It sends coordinates relative to the crop
display (0..client_width/height) and the server resolves.

## 5. Coordinate chain (single truth)

```text
client point (crop display, 0..client_width × 0..client_height)
  → ratio 0..1 (clamp in P0)
  → CSS crop: x = crop.x + rx·crop.width, y = crop.y + ry·crop.height
  → viewport CSS px → Input.dispatch* (CDP uses CSS/DIP)
  → device px = css · dpr · page_zoom   (frame metadata only)
```

- `register_tab` serves the **whole viewport** (screencast); `register_tab_cropped` (P1,
  `86833c0`) captures only the region with `Page.captureScreenshot{clip}` and maps input to the crop.
  `crop` also goes in the header in both. There is no dynamic viewport resize.
- The engine Flank fixes `deviceScaleFactor: 1, mobile: false`
  (`browse-cdp/src/browser.rs:519`), so today the chain is identity; `ViewMapping` already carries
  `dpr`/`page_zoom` and `css_to_device` for when Flank evolves.
- Zoom/fullscreen on the client is a **view** transformation; the point sent is always normalized to
  the crop. P0 clamps a point outside the area; the research contract proposed refusing 0..1 outside the
  range — decision left for P1.
- The existing base already proves the DPR/zoom fold in `hitl` (`dip_clip` and click by `fx/fy` in
  `browse-page/src/hitl.rs`); P0 reuses the same rationale.

## 6. Regional crop and zoom (P0 × P1)

| Piece | P0 (`1abf27f`) | P1 (`86833c0`) |
|---|---|---|
| Crop | **metadata** (`FrameHeader.crop` + `ViewMapping`) and input limited to the region | `register_tab_cropped` captures with `clip` on the server and maps input to the crop |
| Zoom/fullscreen | client-side transformation | client-side transformation (server-side regional zoom remains backlog) |
| Frame | full viewport (screencast 20 fps q70; screenshot fallback 200 ms) | full screencast × crop per `captureScreenshot{clip}` (~100 ms/10 fps configurable; compositor floor ~46 ms **[E]**, not continuous video) |
| Privacy | human sees the whole viewport in P0 | crop available; `view=crop` as product default remains a pending decision |

The crop is best-effort in fps (screenshot poll): for video smoothness use the full
screencast; for privacy/region use the crop. Floor measurement is in the lane report and in the
E2E `e2e_crop_capture_region_and_input_mapping` (real JPEG frame, crop header and pointer
mapped to the quadrant center).

## 7. Internal API and WS v1

### 7.1 Public surface (internal)

Source: `src/lib.rs`; the API speaks only takeover/release.

| Type | Role |
|---|---|
| `HumanControl` | leases, states, tokens, status broadcast, audit; `begin_challenge`, `take_over`, `take_over_for`, `authenticate`, `release`, `revoke`, `fail`, `expire_due`, `state`, `ensure_agent_allowed`, `subscribe`, `audit` |
| `GatedTab` | agent `TabDriver` with writes refused (`Refused("paused_for_human")`) while the lease pauses; reads pass; siblings intact |
| `StreamServer` | loopback bind `127.0.0.1:0`; `serve_on`; `register_tab` (real CDP screencast) / `register_tab_cropped` (screenshot with `clip`) / `register` (manual hub for test); `shutdown` |
| `FrameHub` | latest-only hub (`watch`), monotonic `seq`, `spawn_for_tab` (screencast + fallback), `spawn_for_tab_cropped`, `stop` |
| `HandoffNotifier`/`WebhookNotifier` | metadata-only `HandoffEvent` event; optional HTTP webhook with HMAC-SHA256 (`X-Rowser-Signature`), timeout and best-effort failure |
| `ViewMapping`/`Crop` | CSS crop, viewport, DPR/zoom; `client_to_css`, `css_to_client`, `css_to_device` |
| `TokenService` | mint/verify/revoke, replay cache, rate-limit |
| `TabInjector`/`InputInjector` | real CDP injection; the trait allows a deterministic fake in tests |

### 7.2 WS v1 (transport detail)

- First text frame: `{"protocol":1,"type":"auth"|"resume","token":…}` (+ optional claims
  `raptor_id`, `tab_id`, `origin`, `challenge_id`; a claim diverging from the bind is refused **without**
  spending the token). Auth timeout: 5 s.
- `auth_ok`: `{protocol, type, challenge_id, raptor_id, tab_id, origin, state, resume_token,
  resume_expires_unix}` — the rotating ticket travels **only** here.
- Server→client: text `status`/`error`/`pong`; binary
  `[u32 BE header_len][FrameHeader JSON][JPEG]`.
- `FrameHeader`: `protocol`, `type:"frame"`, `seq`, `at_unix_ms`, `viewport_width/height`,
  `device_width/height?`, `device_pixel_ratio`, `crop`, `fallback`.
- Client→server: `ack{seq}`, `pointer`, `key`, `text`, `ime`, `touch`, `focus`, `ping`,
  `release`.
- Backpressure: ack window **8**, output queue **32**, `watch` latest-only, `try_send` →
  discard frame, never blocks the hub; input never waits for a frame.
- Errors: text `{"protocol":1,"type":"error","code":"…"}` with stable codes
  (`auth_failed`, `rate_limited`, `busy`, `expired`, `revoked`, `invalid_transition`,
  `not_found`, `bad_request`, `paused_for_human`, `substituted`, `internal`); generic
  `Display`, without token. Numeric close codes (`44xx`) from the research contract remain backlog.
- `busy` (P1): 2nd `auth` with active controller, checked before `verify` and rechecked after
  (race), without spending the token. `resume` replaces the controller; the old connection receives
  `error/substituted` on the next message and is closed.
- Disconnect (P1): no resume within the grace → `failed/human_disconnected` + revocation; the
  `StatusEvent` (`protocol:1`, ids/state/timestamp/outcome) and the audit record the fact without
  content.
- `protocol::contract_json()` publishes the v1 schema (transport, auth, messages, pointer
  phases, frame/ack, states, codes and limits); the `rowse-stream` CLI exposes
  `protocol`/`states`/`--version`.
- Connection is loopback (no TLS); remote exposure requires the integration's transport/ingress.

## 8. Product surface: SDK, CLI, events and webhook

| Piece | State in crate+relay (`3cc43c1`) | Product target |
|---|---|---|
| SDK | does not exist | `browser.handoff.request()`, `.takeOver()`, `.release()`, `on("handoff.state")` |
| CLI | `rowse-stream` (`--version`, `protocol`, `states`, `--help`) | `rowser handoff request|status|release --raptor …` |
| MCP | tool `human_control {action: request|take_over|release|status}` registered in the Rowser profile (`browse-relay/src/human_control.rs`, merge `659309c`/`3cc43c1`); `request_flare` remains compatible | `plain`/`all` surface; operator panel/UI (token delivery out-of-band via `take_pending_token`/webhook) |
| Events | `StatusEvent` `protocol:1` on the broadcast + forwarding to the challenge client; `contract_json` | SSE stream/webhook + versioned events (`contract:1`) |
| Webhook | optional `WebhookNotifier` (HMAC-SHA256, metadata only, best-effort) | `handoff.requested` / `handoff.resolved` signed on the product channel |
| Notification | crate webhook | panel/Telegram/email as channels, without sensitive content |
| UI | does not exist | "Rowser needs you" card, "You are in control" banner, return button |

Nothing above changes the default surface: without the flag, **35 MCP tools with Labs off / 36
registered** and protocol v3 remain.

## 9. UX, visual states, mobile and accessibility

Product specification (P1; P0 has no UI):

| State | Surface |
|---|---|
| `running` | nothing visible |
| `challenge_detected` | discreet badge "challenge detected" |
| `handoff_requested` | card "Rowser needs you" + **Take control** button |
| `human_active` | fixed banner **"You are in control"**, focus border, **Return control** button, `ESC` returns |
| `verifying` | "verifying…" with non-blocking spinner |
| `resumed` | toast "Control returned to the agent" |
| `expired`/`failed` | "Session expired — the agent continues with the default handoff" + stable reason |

- **Mobile/touch:** tap and pinch; return button always reachable; nothing depends on hover.
- **Accessibility:** visible focus, contrast ≥ 4.5:1, `aria-live="polite"` on transitions,
  `Tab`/`Enter`/`ESC` shortcuts, screen reader receives **state + instruction** (never pixels),
  respect for `prefers-reduced-motion`. A pixel canvas requires a parallel DOM layer of
  status/controls.
- **Feedback:** clear indicator of "you are in control" and "control returned"; no captcha/code/password
  text is echoed in the UI, in an event or in a log.

## 10. Errors, timeout, disconnect and fallback

| Situation | P0 | P1 (`86833c0`) |
|---|---|---|
| Pause timeout | default **600 s** (clamp 1..3600); expires on the next `expire_due`/API | authoritative real timer + `expired` event |
| Token timeout | auth default **60 s** (clamp 1..300); `expired` at verification | same (metrics remain backlog) |
| Human disconnects | WS closes and forwarders die; lease **stays `human_active`** until release/expiration | default grace **5 s** (clamp 10 ms..1 h): resume within it continues `human_active`; no resume → `failed/human_disconnected`, credentials revoked, notifier |
| Release | `verifying → resumed`, credentials revoked | optional confirmation for 2FA/payment |
| Revocation/error | `failed` with static outcome (`revoked`, `human_error`, …) | same + webhook |
| Fallback | current per-tab `handoff` still exists, is **not** called automatically by the crate | automatic fallback on `failed`/`expired`, same outcome `resumed/timeout/cancelled` |
| Agent during handoff | siblings continue; writes on the paused lease are refused | same, with explicit queue/resumption |

The agent **does not hang**: the call receives the state/event and can continue with other Raptors; the
paused Raptor resumes on release/expiration.

## 11. Security and privacy

- **No secret in the control transport:** token, ticket, typed text, cookies and frames
  never enter audit, event, error or log. `IssuedToken`/`StreamKey` have redacted `Debug` and
  `zeroize`; errors use static codes.
- **Minimal scope:** lease/token per Raptor + tab + origin + challenge; cross-scope is refused
  (including crossed claims in auth) without spending `jti`; the server only accepts a session registered in it.
- **Revocation and rate-limit:** release/revoke/expire/fail revoke immediately; > 5 failures/10 s per
  challenge → `rate_limited`.
- **Sensitive fields:** `type=password` renders masked by the browser; **B10** (revealed
  password blocks capture) is a relay gate and was integrated into the stream in p4-relay
  (`8304a9c`, `FrameGate` consulted before capture in poll/crop and before publication in the
  native screencast; `stream_b10` real Chrome). In the native screencast Chrome has already composed
  the frame internally — the gate limits publication, not composition; pixel is not redacted.
- **Frames are pixels, not DOM:** do not serialize cookies/URLs with credentials; the relay's
  anti-egress registry/scrub continue to apply outside the crate.
- **Network:** loopback bind `127.0.0.1:0`, ephemeral port, no TLS; nothing exposed to the network. The
  `human_control` tool only accepts a Raptor tab (never extension/profile) and checks `raptor_id`/`origin`
  against the tab.
- **Audit:** `AuditRecord {at_unix, challenge_id, raptor_id, tab_id, origin, event, outcome}`
  (cap 10k, in memory), events `start|take_over|auth|resume_auth|auth_renewed|release|revoke|
  fail|expire|disconnect|auth_failed`; without content. The flare `EventLog` has 7 fixed fields
  (`raptor_id,hunt_id,origin,ttl_seconds,event,outcome,at_unix_ms`) and `PauseJournal` stores only
  ids/origin/kind/ttl/deadline (metadata-only, 0600). Token renewal does not move the pause
  deadline and the renewed token does not enter any track.

## 12. Tests and evidence (P1 `86833c0`, merge `659309c`/`3cc43c1`)

Commands (cwd `rust/`, own `CARGO_TARGET_DIR`, Chrome for Testing 159 via
`OPENCODE_BROWSER_CHROME`):

```bash
cargo test -p rowser-stream --locked -- --test-threads=1 --nocapture
cargo clippy -p rowser-stream --all-targets --locked -- -D warnings
cargo fmt -p rowser-stream -- --check
```

Measured result **[E]**:

| Front | Evidence |
|---|---|
| Unit (lib) | 18 tests (token, coords, protocol, notify) |
| `tests/human_control.rs` | 8 tests: state machine/takeover/release/sibling; timeout/revoke; single-use tokens/TTL/scope/rate-limit; fake transport with frames, input, reconnect and secret sentinel outside the audit; coalesced pump; disconnect grace; multi-operator arbitration; notifier |
| `tests/e2e_slider.rs` | 2 tests with **real headless Raptors**: slider (2 Raptors; requires `pointerdown`, ≥ 8 moves ≥ 80 ms, `pointerup` in the track) and regional crop |
| `tests/cli.rs` | 1 test of the 4 CLI modes |
| Observed E2E | A: 13 moves, span ≈ 110–150 ms, `__verified=true`; B untouched until its own drag; release returns `resumed` and `GatedTab` accepts pointer again |
| Cross-scope | token A with B's claims → `error/auth_failed`; token A remains valid afterwards |
| First frame | ≈ **44 ms** after auth (2 Raptors, loopback) |
| Input→paint latency | **p95 asserted ≤250 ms** in the E2E; 3 final rounds: **70.5 / 59.1 / 54.2 ms** (gate 64.9 ms), 13 moves, span 110–150 ms |
| Clippy/fmt | 0 warnings; fmt clean |

**Honest reading of latency:** before the evolution p95 was **337 ms**, dominated by
`pointerup`s waiting on the interpolation queue. The coalesced pump (last target, deadline cadence,
`down/up/cancel` between steps, flush budgeted on `up`) dropped p95 to **54–71 ms**;
the margin to the 250 ms gate is ~3.5×. In a very loaded container the 1st move sample after
`down` can reach ~60–70 ms. The meter is the real E2E, not a synthetic benchmark.

**Post-p4-core (`00ddb3e`, real Chrome where the test asks):** `browse-relay --test human_control`
**4 passed** (+1 TTL renewal), `protocol_send_gate` **1**, `nested_execute_gate` **1**
(new), `flare_unified` **2** (+1 reconciliation), `durable_reaper` **2**, `rowse_e2e` **1**;
`rowser-stream --lib` **21** (+1 capability supersede) and `rowser-flare` **46**; workspace
clippy `-D warnings` **0**. Detail in [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8.8.

## 13. Limitations and P1 roadmap

Honest post-merge limitations (all verifiable in code/tests; the Rowser profile did not remove these limits):

- `up` flush has a budget of 12 dispatches: on an extreme coarse client the last ~2/3
  of the path can be traversed in batches (the renderer may coalesce into 1 frame); the
  final point is always exact and the path is monotonic, without backward teleport.
- ~1 s race between the timer (ms) and lazy checks that convert the clock to seconds.
- Controllers/grace in memory: restart loses state.
- Crop is a `captureScreenshot` poll (floor ~46 ms): not continuous video; full screencast is
  `view=full` mode. DPR>1 in crop is metadata only today (Flank forces `deviceScaleFactor 1`).
- `.getCoalescedEvents` is not used; move counting is of the top-level event.
- Transport only WS/JPEG; no WebRTC/QUIC, recording/replay or dynamic viewport resize.
- No SDK/web/mobile UI or accessibility; no pixel masking of revealed password (B10
  wired in the stream limits capture/publication; pixel is not redacted).
- Post-p4-relay (`8304a9c`) and post-p4-core (`00ddb3e`): `GatedTab::protocol_send` checks the
  lease; relay dispatch refuses tools that drive the tab during the pause (allowlist
  `human_control`/`tabs`/`status`/`lease`/`destroy_raptor`); `protocol_driver` refuses raw CDP;
  `browse-core`'s `GuardedTabDriver::protocol_send`/`check_paused` refuses writes and raw CDP; and
  `RelayBrowser::check_lease` applies the same gate to nested `execute` (`nested_execute_gate`,
  real Chrome). **Limits:** the real `execute` is not linked in relay tests (`browse-script`
  is not a dev-dep of `browse-relay`; the `check_lease` seam is proven) and `foreground`/`bringToFront`
  inside a script do not pass through `check_lease` (pre-existing, does not drive the page) — lease pause ≠ total agent sandbox.
- TTL token × pause: mitigated by on-demand renewal in `take_over` (p4-core); the knobs
  remain separate (token 60 s default × pause 600 s) and renewal is not automatic on connect.
- Token delivery is out-of-band: without an integrated panel, the operator depends on the metadata
  webhook or the internal `take_pending_token` hook (the tool never returns the capability).
- Token/lease/audit in memory: restart loses replay cache and leases; HMAC key belongs to the caller
  (rotation/OpenBao is future integration). Post-p4-relay, `PauseJournal` persists minimal pause
  metadata (`challenge_id`/ids/origin/kind/ttl/deadline, atomic 0600; no token/secret) to reap
  after expiration across restart — local/single-host file, no distributed clock; a live lease
  is not resumable after restart without the in-memory key.
- OOPIF/captcha in cross-origin iframe not exercised; native HTML5 drag
  (`Input.setInterceptDrags`) not used; real OS IME composition and touch/pinch on a real
  device not tested.
- `verifying` does not reuse `challenge::detect`; the `handoff` fallback is not triggered by the crate.

Detailed P1 backlog (IDs, acceptance, risks) in [`ROADMAP.md`](ROADMAP.md) §14; security in
[`SECURITY.md`](SECURITY.md) §8. Suggested order: latency/coalescing → measured pixel-crop →
disconnect/reconnect → SDK/events/webhook → mobile/a11y → relay/MCP integration.

## 14. Phase 7 P0 — auth/2FA engine + smooth crop (2026-12-16)

> Lane `p7-auth-captcha-handoff`, base `11028a5`; **no new tool** (OFF 35/36 and ON 46/47
> preserved; MCP protocol v3 intact). Implementation + tests; the rest detailed below
> remains honest P1/P2.

### 14.1 Auth/2FA/handoff engine (`rowser-stream/src/auth.rs`, `state.rs`, `browse-relay/src/human_control.rs`)

- **Closed `ChallengeKind`** (`snake_case`, 22 kinds of the taxonomy + `generic` and the legacy
  `flare`; legacy alias `2fa` → `generic`): enum in the `human_control` schema and validated in the
  engine/lease (`StreamError::BadRequest` for unknown; never silently becomes `generic`).
  `ChallengeKind` says what the page asks for; `FactorProvider` who satisfies it.
- **`AuthFlow`/`Step` metadata in the lease** (`flow_id`, `step_index`, `step_kind`, `flow_state`,
  `flow` with `#[serde(default)]`; v1 keeps reading): `human_control request` accepts
  optional `flow_steps` (1..8), `flow_id`, `stepTimeoutSeconds`; `begin_flow_at` creates **one
  lease/token for the whole flow** (`challenge_kind` = initial step; following steps in
  `step_kind`), `advance_step_at` advances a step in the same lease, per-step deadline is the lease
  deadline (timeout expires flow+step), release/fail/expire close the flow, duplicate `begin`
  is `busy`, terminal is idempotent/clean. `FlareActor::advance_step_at` updates the journal.
- **Tolerant `PauseJournal` v2**: `JournalEntry` gained `schema` (v1 default), optional `flow_id`,
  `step_index`, `step_kind` (`serde(default)`, `skip_serializing_if`); a v1 entry keeps loading and v2 keeps
  metadata; `load` is tolerant per entry (one damaged/new entry does not discard the valid ones);
  no token/seed/code/value/page field. Rollback: v1 does not know the new fields (reads v1; v2 with
  flow may be discarded by the old binary — metadata only, no secret; register P1 if downgrade with
  active flow matters).
- **Internal `FactorProvider`** (`async_trait`, no new Tool): `VaultTotpProvider` (Rowser
  flag + seed ref + capability/origin/tab/field-hash/lease/quota; TOTP 6/30/SHA-1 default;
  single-use replay per 30 s step in memory with truncated digest), `RecoveryCodeProvider`
  (single-use blind fill per ref), `VaultSecretFillProvider` (password/username/sudo), `HumanRelayProvider`
  (passkey/security key/SMS/push/device verification/consent/puzzles/generic — always
  `NeedsHuman`, never a vault secret), `OtpResolverProvider` (email_otp/magic_link; automatic
  only with a configured resolver; IMAP TLS 993 transport delivered 2026-12-16, real mailbox =
  handoff). Real access to the
  `vault_totp`/`fill_secret`/OTP paths stays behind the `FactorBackend` trait (internal seam);
  relay/driver execution inside the multi-step flow was delivered with limits in `p8-auth-p1`
  (see 14.4).
- **Static policy** (`select_factor`/`static_policy`): automatic only with an `Automatic` provider
  + binding (origin/tab/field-hash) + capability + lease + quota + feature; any
  doubt → closed `Selection::Handoff { relay, reason }`. The agent declares the kind; there is no
  login detector.
- **Multi-signal closed evidence**: `FactorOutcome::Applied` requires ≥2 distinct signals
  (`left_challenge_url`, `challenge_element_gone`, `authenticated_marker`, `no_factor_error`);
  provider/engine apply `validate_evidence`/`validate_outcome` fail-closed (insufficient/duplicated
  evidence → `Rejected`/closed error), never re-read seed/code/value.
- **Single-use / replay**: in-memory cache (`ReplayCache`, truncated SHA-256 digest + step,
  bounded) for TOTP and recovery code; persistence across restarts is **opt-in since
  `p8-auth-p1`** (durable metadata-only store via `OPENCODE_BROWSER_TOTP_REPLAY_PATH` /
  `OPENCODE_BROWSER_OTP_REPLAY_PATH`; without them in-memory, same contract as
  `rowser-vault::ReplayCache`). The code/seed/value never enters cache/audit/journal/error.
- **B10 for TOTP code in a text field**: after automatic `vault_totp` fill, the tab enters a
  sensitive window of at most **30 s** (or navigation/submit via URL change/generation of the
  main frame, or `browse_page::clear_sensitive_fill(ctx, tab)`); the public guard
  `refuse_if_password_revealed`/`FrameGate`/`hitl::frame` refuses capture with a static message
  without code/seed/ref, and expires on its own. `vault_totp` remains a Rowser-profile tool; rollback to legacy
  keeps 35/36 and hides the tool.

### 14.2 Smooth crop + input + stream (`rowser-stream/src/{crop.rs,server.rs,protocol.rs,coords.rs}`, `browse-page/src/challenge.rs`)

- **Crop tied to the element**: `human_control request` accepts `selector` (optional) + optional
  `padding` (clamp 8–24 CSS px; default 12). `challenge::target_crop` resolves the target via the
  detector (includes iframe/owner-chain) with `DOM.getBoxModel`/AX fallbacks
  (`DOM.describeNode` + `Accessibility.getPartialAXTree` + box model) and fails closed (`None`)
  when invalid/outside the viewport; `target_crop_for_tab` is the relay seam. The relay resolves the
  crop before starting the stream (failure = closed error, without showing the wrong region) and follows
  every ~300 ms (range 250–500 ms); **freeze** between `pointerdown` and `pointerup` (a change stays
  pending and is only applied on `up`, with a new `generation`); target gone = last rect marked
  `stale` (never another region); 3 consecutive missing samples or terminal end the hub/stream.
- **Capture/header**: `FrameHeader` gained `view` (`crop`/`full`, unitary), `generation`,
  `capture_ms`, `age_ms`, `image_scale`, `stale` and `crop_source?` (besides `crop`, `dpr`).
  Crop `Page.captureScreenshot` now folds page zoom into the DIP clip and uses
  `scale = min(dpr,2)/(dpr·zoom)` → `min(dpr,2)` image px per CSS px (`capture_clip`).
  WS binary/latest-only/ack window 8/queue 32/bounded backpressure kept; frames only in
  memory (zero file/log); `Page.captureScreenshot` runs only if `FrameGate` allows.
- **Input**: free 2D drag with `down/move/up/cancel` phases; latest-only coalescing and exact
  flush on `up` kept; optional `coalesced` on the wire counts coalesced samples; fraction→crop
  CSS→viewport CSS mapping uses **the crop of the last acked frame** (a new frame only changes the
  mapping after `ack`; freeze+protected mapping grid); `pointer_type:"touch"` and explicit touch
  enable `Emulation.setTouchEmulationEnabled`; optimistic cursor
  (`crop::OptimisticCursor`) is visual only (no dispatch method), reconciled by the frame.
- **Metrics/histograms** (`StreamMetrics` additive, metadata-only): `frames_sent`,
  `dropped_frames`, `coalesced_frames`, `status_dropped` +
  `frame_age_p95_ms`, `capture_p95_ms`, `input_dispatch_p95_ms`, `frame_bytes_avg`, `fps_x10`,
  `input_coalesced` (1 ms bounded histograms in memory).
- **Fixture/test**: own synthetic loopback fixture (drag puzzle) in
  `rowser-stream/tests/e2e_crop_smooth.rs` with pinned headless Chrome (`--test-threads=1`):
  header/generation/capture_ms/age_ms/image_scale/stale/source, crop=non-region, follow/freeze,
  2D drag verified on the page, mapping only after ack (deviation ≤2 CSS px), metrics, zero frames on
  disk (empty scratch directory). No real captcha, no bypass/solver.

### 14.3 P0 tests of this lane

- `rowser-stream`: lib 33 (auth 7, crop 5, coords/protocol/server/token/notify) + `p0_auth_crop`
  5 + `e2e_crop_smooth` 1 (real Chrome) + `e2e_slider` 2 + `human_control` 8 + `cli` 1 +
  `stream_drop_metrics` 1.
- `rowser-flare`: lib 6 includes tolerant journal v1/v2 + existing suites (`pause`,
  `token`, `audit`, `tunnel`, `flare_concurrency`).
- `browse-page`: lib 118 (secret 44 includes sensitive B10 TOTP; challenge 12 includes padding/
  fallback/owner-chain) + `hitl` metadata.
- `browse-relay`: `auth_flow_p0` 1 (journal v2 via actor), `human_control` 4, `flare_unified` 2,
  `flare_acceptance` 4, `durable_reaper` 2, `rowse_tools` 22, `rowse_e2e` 1, `spawn_raptor` 4,
  `stream_b10` 1, `pf_baseline` 8, `browse` `mcp_protocol` 10 (counts 35/36 OFF and 46/47 ON).
  Detail in the lane report.

### 14.4 Honest residues (P1/P2; legacy profile as rollback)

- Real `FactorBackend` execution (calling `vault_totp`/`fill_secret`/OTP resolver inside the
  automatic flow and collecting real page evidence): **DELIVERED with limits (2026-12-16,
  `p8-auth-p1`)** via `RelayToolInvoker` + `DriverEvidenceSource` and the `apply` action, and
  the **automatic P1 path is now exercised end-to-end with the Rowser profile ON**
  (`f8-auth-e2e` `bd10287`, `factor_p1_e2e.rs`: real registry, `vault_totp`/`fill_secret`/
  `apply`, `factor_accepted`, `advanced=true`, ≥2 closed boolean signals, replay rejected, no
  ref/seed/code in output/audit/journal, no orphans; the flag-OFF child remains `handoff`).
  The OTP mailbox still hands off and the pre-checks are conservative (registry reachable /
  resolver present). The existing `vault_totp`/`fill_secret`/`request_flare` tools remain intact.
- Durable replay across restarts (TOTP/recovery/OTP): **PARTIAL (2026-12-16, `p8-auth-p1`)**;
  opt-in metadata-only store in `rowser-vault` via `OPENCODE_BROWSER_TOTP_REPLAY_PATH` /
  `OPENCODE_BROWSER_OTP_REPLAY_PATH`. Without the envs the cache is memory only; FIFO eviction
  can re-allow an old code and there is no cross-process lock.
- Real `OtpResolverProvider` mailbox (signed webhook, credential, public-server trust):
  **P1**. The IMAP **TLS 993** transport is delivered (2026-12-16, `f8-otp-tls` `0bac305`);
  the real mailbox is still `handoff` ([`OTP.md`](OTP.md)).
- Client/UI: `getCoalescedEvents()` in the browser/PWA and rendered optimistic cursor are **P1**
  (there is no web client of this crate in this lane; the `coalesced` field and the visual type already
  accept the contract). Per-Raptor queue/OOB panel also P1/P2.
- Journal downgrade with active v2 flow may discard the metadata entry in the old binary
  (`deny_unknown_fields`); no secret lost; formal migration/downgrade remains documented.
- Follow on event (MutationObserver) and WebP/PNG/WebRTC/rayon capture remain outside P0
  (no bench/ADR; WebRTC only with ADR-2 trigger).
- Rollback: `--profile legacy` / `ROWSER_PROFILE=legacy` returns to 35/36 MCP tools and hides
  `human_control`/`vault_totp`; the new fields are optional (`serde(default)`); journal v1 remains readable.

## 15. Links

- [`STREAM-RESEARCH.md`](research/STREAM-RESEARCH.md) — comparative research, measurements and ADRs 1–6.
- [`ARCHITECTURE.md`](ARCHITECTURE.md) — §7.2 decision and crate position in the engine.
- [`SECURITY.md`](SECURITY.md) — token/audit/B10/scope and limits.
- [`ROADMAP.md`](ROADMAP.md) — phase 7 (P0 done in prototype; P1).
- [`TOOLS.md`](TOOLS.md) §7 — current `request_flare` (per-tab handoff, compatibility).
- [`INTEGRATION.md`](INTEGRATION.md) — profile selection and the legacy surface intact.
