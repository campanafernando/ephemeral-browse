# PUZZLE-HANDOFF-SPEC — visual/interactive challenge handoff to a human

> **Status (2026-12-17, F14 Lane C): binding design specification, docs only.** Consolidates
> Topic 7 of the operator dossier against the current integration tree at base `83fea04`
> (isolated full gate recorded GREEN **1460 passed / 0 failed / 2 ignored**; pilot **0.0.1**,
> acceptance = operator, **no GA**, **§12-6 open**, **M3 open**, **35/36 OFF**, **46/47 ON**,
> MCP protocol **v3**, no `//content`). It changes **no code, UI, extension, protocol, test or
> deploy**. The P0 `/ui/` shell is static/tokenless; **no data-bearing UI is implemented or
> authorized here** (gates Q2/OP-5, C13, UI/UX-03, OP-6 and others remain open).
>
> **Hard policy — human only:** Rowser never solves, bypasses, farms, automates or synthesizes a
> solution for a visual challenge/CAPTCHA. The human is the actor; Rowser only preserves the
> human's real crop, input and state transitions. There is no solver, no automated trajectory
> generator, no anti-detection behavior, no CAPTCHA recognition service. Tests use synthetic
> local fixtures (slider/drag puzzle) to verify transport fidelity, never to defeat a real challenge.
>
> **Reconciliation:** the dossier Topic 7 was written without code access (2026-12-16) and mixes
> implemented P1/P7 features, P0 research and future options. This spec separates **[E]**
> measured/verified, **[C]** code/test contract at `path:line`, and **[P]** proposal/planning;
> no metric is invented. Canonical docs start at [`README.md`](README.md); research notes stay
> dated in [`research/README.md`](research/README.md).

## 1. Scope, non-goals and invariant fences

- **In scope:** the human-in-the-loop handoff contract for interactive puzzles/CAPTCHAs:
  challenge families, faithful pointer/touch kinematics, coordinate mapping, current stream/crop
  limits, target transport/teardown/audit design, and acceptance criteria for a future viewer.
- **Out of scope / non-goals:** any solver/resolution automation; a new capture engine; a new
  browser control plane; a new service, volume, ingress or persisted frame; profile copy; remote/
  mobile UI before C13; data-bearing `/ui/` before Q2/OP-5 and the other operator gates; protocol
  v3 changes; new crates/libraries without trigger + bench + ADR.
- **Invariant fence:** 35/36 legacy tools OFF and 46/47 Rowser tools ON and MCP protocol v3 stay
  intact; no new `unsafe` outside `rowser-ffi`; no new production `unwrap`/`expect`/`todo!`/
  `unimplemented!`/`#[allow]`; no unbounded channels; no secret/page text/pixels in logs/audit;
  B10 is a **capture veto, not pixel redaction**; capability enforcement is default OFF in
  production and must never be claimed as active protection; frames stay in memory only.

## 2. Challenge taxonomy (closed metadata, human resolution)

The engine's closed `ChallengeKind` enum already carries the puzzle/anti-bot labels as metadata:
`captcha`, `slider`, `press_hold`, `interstitial` (factor class `Puzzle`), plus `generic` and the
legacy human-only `flare`; the full enum has 24 labels including identity/2FA/consent kinds
`rust/crates/rowser-stream/src/auth.rs:31-64` and `rust/crates/rowser-stream/src/auth.rs:143-172`.
Unknown labels are refused on declaration; the agent declares the kind and the engine does not
infer a login kind [`rust/crates/browse-relay/src/human_control.rs:1559-1568`]. A drag-piece image
puzzle (e.g. a jigsaw/photo piece) has **no dedicated enum label today**: it is declared as
`captcha` or `generic`; adding a label is an additive protocol decision, not a silent extension.

| Family | Typical mechanics | Closed kind(s) today | Handoff requirement | Current limitations |
|---|---|---|---|---|
| Slider / drag track | drag handle along a track to a position | `slider` | real `pointerdown` → N `pointermove` → `pointerup` inside the track; faithful interpolation; no teleport | synthetic E2E fixture only; real vendor challenges vary and remain human-only |
| Drag-piece / image puzzle | pick/drag a piece into a slot, jigsaw/photo alignment | `captcha` or `generic` (no dedicated label) | true 2D drag path, persistent motion, crop must include both piece and target | no visual solver; crop/ROI depends on DOM/AX target or explicit region; canvas pixels not interpreted |
| Sequential selection / canvas | ordered clicks/tiles/selection on canvas or image grid | `captcha` or `generic` | each real click/key forwarded in order; no auto-click; full canvas visible (crop must include the whole puzzle) | canvas/OOPIF content is not in AX; selector may resolve to iframe owner-chain only; no semantic understanding |
| Spatial rotation | rotate a 3D/2D object to a pose | `captcha` or `generic` | genuine pointer drag/wheel/key input; operator decides completion | no pose detection/solver; same OOPIF/crop limits |
| Press-and-hold | sustained pointer down before release | `press_hold` | forward real down/hold/up with the operator's timing; no synthetic auto-hold/auto-release | real device hold timing not measured; no anti-bot evasion |
| Checkbox / consent / passive context | tick box, accept/continue, consent or interstitial page | `consent`, `terms_acceptance`, `interstitial`, `generic` | metadata card + human click/key; explicit consequence/origin/scope/expiry; no silent accept | UI/data-bearing surface remains gated (UX-03/C13/Q2/OP-5); P0 shell only static previews |
| Multi-step challenge / auth flow | 1–8 ordered steps under one lease | `flow_steps` of the above closed kinds | one lease/token serves the flow; each step advances only on real evidence; timeout closes flow | OTP mailbox real handoff remains parked (`resolve_before_flare` wiring absent); see [`OTP.md`](OTP.md) |

Rules:

1. **Human resolves; Rowser relays.** No CAPTCHA solver, bypass, farm, soft-bypass, stealth or
   resolution service exists or may be added; no product copy may imply one
   [`LIMITATIONS.md:96-97`](LIMITATIONS.md); [`CAPACITY-AND-TRUST.md:114-119`](CAPACITY-AND-TRUST.md);
   [`V1-UI-UX.md:300-305`](V1-UI-UX.md).
2. **Classification is metadata, not understanding.** A challenge is identified by the closed kind
   (and optional detector/DOM target for the crop); the engine never interprets pixels to solve.
3. **Challenge frames are in-memory only.** No recording, screenshot file, HAR or log of challenge
   pixels; B10 refuses capture while a password is revealed and for the TOTP sensitive window
   (`≤30 s`) [`HUMAN-CONTROL.md:429-433`](HUMAN-CONTROL.md).
4. **OOPIF/iframe caveat.** Cross-origin iframe/canvas challenge behavior is not promised; the
   detector can follow an iframe owner-chain, but OOPIF coverage remains a measured limitation
   [`LIMITATIONS.md:51-52`](LIMITATIONS.md); [`STREAM-RESEARCH.md:302-305`](research/STREAM-RESEARCH.md);
   [`HUMAN-CONTROL.md:371-373`](HUMAN-CONTROL.md).

## 3. Kinematic and temporal requirements (faithful human input)

### 3.1 Pointer/touch sequence

- **Required sequence:** `pointerdown` on the challenge target → N genuine `pointermove` samples
  → `pointerup` (or `pointercancel`) on/inside the target. The viewer must forward the operator's
  events; it must not collapse a drag into one teleporting move, fabricate a path, auto-release a
  hold, or auto-click on completion. Coalescing is allowed only as a latency/backpressure measure
  and must preserve path order and the final point; the wire has an optional `coalesced` count
  `rust/crates/rowser-stream/src/protocol.rs:102-105`.
- **Implemented input pump [C]:** pointer down/move/up/cancel and wheel, key/text/IME, touch/pinch
  and focus reach the same `TabDriver` as the agent [`HUMAN-CONTROL.md:122-136`](HUMAN-CONTROL.md);
  move cadence 8 ms, drag interpolation step 16 px, bounded catch-up ≤6 dispatches, ordered
  down/up/cancel, `pointerup` flush bounded to 12 dispatches in batches of 4, and input never
  waits for a frame `rust/crates/rowser-stream/src/server.rs:80-95`;
  [`HUMAN-CONTROL.md:339-350`](HUMAN-CONTROL.md).
- **Known fidelity limits [C]:** on an extreme coarse client the `up` flush can batch the last
  part of the path (final point exact, monotonic, no backward teleport); `getCoalescedEvents()` is
  not used; browser-coalesced samples are counted only via the optional `coalesced` field; real OS
  IME composition and real touch/pinch devices are contract/fake-tested, not device-tested
  [`HUMAN-CONTROL.md:339-350`](HUMAN-CONTROL.md); [`HUMAN-CONTROL.md:371-373`](HUMAN-CONTROL.md).
- **Test contract [C]:** the real-Chrome synthetic slider E2E requires `pointerdown`, ≥8 moves
  over ≥80 ms and `pointerup` inside the track; observed runs used 13 moves over ~110–150 ms
  [`HUMAN-CONTROL.md:318-324`](HUMAN-CONTROL.md). The quality plan's synthetic fixture targets
  `pointerdown`, ≥20 moves at 8–16 ms, final position ±2 px and largest jump ≤24 px
  [`STREAM-RESEARCH.md:288-292`](research/STREAM-RESEARCH.md). These are **transport fixtures**,
  not a benchmark for passing any vendor CAPTCHA.

### 3.2 Coordinate chain and `deviceScaleFactor`

- **Single truth [C]:** client point in crop-display space → ratio 0..1 → CSS crop
  (`x + rx·w`, `y + ry·h`) → viewport CSS px (CDP/DIP); device px = CSS · DPR · page zoom is frame
  metadata only [`HUMAN-CONTROL.md:141-158`](HUMAN-CONTROL.md);
  `rust/crates/rowser-stream/src/coords.rs:6-80`.
- **Client never computes DPR.** The engine Flank fixes `deviceScaleFactor: 1, mobile: false`
  today, so the live chain is identity; `ViewMapping` already carries `dpr`/`page_zoom`,
  `css_to_device`, and crop capture uses `capture_clip` with `scale = min(dpr, 2)/(dpr·zoom)`
  [`HUMAN-CONTROL.md:151-156`](HUMAN-CONTROL.md);
  `rust/crates/rowser-stream/src/crop.rs:142-195`.
  A future Flank DPR change must keep the server-side fold, not teach the client DPR math.
- **Mapping follows the last acked frame [C]:** a new crop generation changes input mapping only
  after the client acks/confirms that frame; crop updates freeze between `pointerdown` and
  `pointerup`, a pending target commits only on `up`, and `cancel` discards it
  `rust/crates/rowser-stream/src/crop.rs:287-369`;
  [`HUMAN-CONTROL.md:453-458`](HUMAN-CONTROL.md).
- **Clamping:** a point outside the crop clamps into the crop today (research proposed refusal;
  decision left to a later revision) [`HUMAN-CONTROL.md:157-159`](HUMAN-CONTROL.md);
  `rust/crates/rowser-stream/src/coords.rs:59-70`.
  Never let a stray input drive outside the leased crop.

### 3.3 Touch, mobile and latency honesty

- **Touch/pinch contract exists** (`touch` with N points; `pointer_type:"touch"` enables touch
  emulation) [`HUMAN-CONTROL.md:135-136`](HUMAN-CONTROL.md); real mobile/touch latency and
  OS-level touch are **not measured**; mobile/PWA UI is blocked on C13
  [`UI-WEB-READINESS.md:108-118`](UI-WEB-READINESS.md);
  [`research/FRONTEND-MINIMAL-TOUCH.md:159`](research/FRONTEND-MINIMAL-TOUCH.md).
- **Measured local input→paint [E]:** p95 **54.2 / 59.1 / 70.5 ms** in three real E2E rounds
  (gate ≤250 ms); **66.9 ms** in the stress lane [`HUMAN-CONTROL.md:318-331`](HUMAN-CONTROL.md);
  [`CAPACITY-AND-TRUST.md:60`](CAPACITY-AND-TRUST.md). First frame ≈44 ms after auth
  [`HUMAN-CONTROL.md:323`](HUMAN-CONTROL.md). The ≤250 ms target is a **local loopback** result;
  remote/mobile RTT is unmeasured and must not be promised.
- **Planning only [P]:** a sub-100 ms remote target is not a current claim; WebRTC/QUIC is gated
  by ADR-2 trigger (§5.3). Any mobile latency claim requires measurement on the named device/network.

## 4. Current stream, crop and HITL limits (code evidence)

### 4.1 Transport and control contract [C]

- **Loopback WS v1 + JPEG:** bind `127.0.0.1:0` (ephemeral, no TLS); binary frame
  `[u32 BE header_len][FrameHeader JSON][JPEG bytes]`, header cap 64 KiB
  `rust/crates/rowser-stream/src/protocol.rs:6-16`;
  `rust/crates/rowser-stream/src/protocol.rs:171`;
  first auth/resume text frame within **5 s**; `auth_ok` carries a rotating resume ticket; token
  never appears in status/audit/error/log [`HUMAN-CONTROL.md:194-222`](HUMAN-CONTROL.md);
  `rust/crates/rowser-stream/src/server.rs:65-81`.
- **Backpressure and crop/frame coalescing:** latest-only `watch` hub coalesces intermediate
  frames; crop updates coalesce through the follow cadence/hysteresis/freeze/stale state (§4.2),
  not a FIFO queue; ack window **8** past the last ack; outbound queue **32** with `try_send`
  drop-not-block; counters
  `frames_sent`/`dropped_frames`/`coalesced_frames`/`status_dropped`; input has its own coalesced
  pump and never blocks on frames [`HUMAN-CONTROL.md:207-208`](HUMAN-CONTROL.md);
  `rust/crates/rowser-stream/src/server.rs:79-95`;
  [`research/FRONTEND-MINIMAL-TOUCH.md:268-279`](research/FRONTEND-MINIMAL-TOUCH.md).
- **Inbound bound:** WS messages/frames from a human client are capped at **1 MiB** before and
  after auth `rust/crates/rowser-stream/src/server.rs:68-75`;
  shutdown waits up to 2 s then aborts cooperatively `rust/crates/rowser-stream/src/server.rs:79`.
- **`rstr1` capability [C]:** HMAC-SHA256 domain-separated, bound to
  `(kind, raptor_id, tab_id, origin, challenge_id, exp_unix, jti)`, single-use on successful
  verification, wrong scope/kind/expiry does not spend it; auth TTL default **60 s**, clamp
  **1..300 s**, resume default **120 s**; pause default **600 s** (clamp 1..3600 s); disconnect
  grace **5 s**; >**5** failures per challenge in **10 s** → `rate_limited`; delivery is
  out-of-band only (internal `take_pending_token`/metadata webhook), never in tool output
  `rust/crates/rowser-stream/src/token.rs:24-29`;
  `rust/crates/rowser-stream/src/token.rs:180-250`;
  `rust/crates/rowser-stream/src/state.rs:21-26`;
  [`HUMAN-CONTROL.md:105-116`](HUMAN-CONTROL.md);
  `rust/crates/browse-relay/src/human_control.rs:543-560`.
- **Multi-operator / recovery [C]:** one controller per lease; a second `auth` gets `busy`
  without spending the token; `resume` replaces the controller (old one gets `substituted`);
  a dropped controller gets the 5 s grace then `failed/human_disconnected`; `release` is terminal
  (`verifying → resumed`); tokens/leases/replay cache are in memory, `PauseJournal` is metadata-only
  local `0600` for reaping; renewal on `take_over` when a paused lease has an expired capability
  supersedes the old token without moving the pause deadline
  [`HUMAN-CONTROL.md:89-99`](HUMAN-CONTROL.md);
  [`HUMAN-CONTROL.md:213-218`](HUMAN-CONTROL.md);
  [`FLARE-AUDIT-TUNNEL.md:218-230`](FLARE-AUDIT-TUNNEL.md);
  [`FLARE-AUDIT-TUNNEL.md:300-318`](FLARE-AUDIT-TUNNEL.md).
- **HITL pause gates [C]:** agent tools that drive a paused tab are refused at relay dispatch and
  driver/protocol gate (allowlist `human_control`, `tabs`, `status`, `lease`, `destroy_raptor`);
  `foreground`/`bringToFront` inside a script do not pass through `check_lease` (pre-existing
  residual; does not drive the page); real `execute` is linked in a separate E2E proof, not in
  relay tests [`FLARE-AUDIT-TUNNEL.md:199-216`](FLARE-AUDIT-TUNNEL.md);
  [`FLARE-AUDIT-TUNNEL.md:330-348`](FLARE-AUDIT-TUNNEL.md).
- **B10 in the stream [C]:** relay injects `BrowsePageFrameGate` calling
  `browse_page::refuse_if_password_revealed` before capture (crop/poll) and before publishing
  native screencast frames; refusal is `capture_refused`, generic display, no value/HTML; in
  native screencast Chrome may already have composed internally, so the gate limits publication,
  not composition; pixels are never redacted [`FLARE-AUDIT-TUNNEL.md:166-180`](FLARE-AUDIT-TUNNEL.md);
  `rust/crates/browse-relay/src/human_control.rs:603-623`.

### 4.2 Crop and capture limits [C]/[E]

- **No native crop in `Page.startScreencast`.** Full mode (`register_tab`) uses CDP screencast
  (20 fps, q70 in code) over the whole viewport; cropped mode (`register_tab_cropped`) polls
  `Page.captureScreenshot{clip}` with quality/fps clamped (`fps` 1..30, interval floor 50 ms;
  relay `request` registers q70/10 fps; `rust/crates/browse-cdp/src/screencast.rs`) via
  `rust/crates/rowser-stream/src/server.rs:178-191`;
  `rust/crates/rowser-stream/src/server.rs:271-326`;
  `rust/crates/rowser-stream/src/server.rs:704-739`;
  `rust/crates/browse-relay/src/human_control.rs:1286-1297`;
  [`HUMAN-CONTROL.md:163-175`](HUMAN-CONTROL.md).
- **Measured crop floor [E]:** `Page.captureScreenshot{clip}` p50 **46.35 ms** for 320×120 and
  **57.92 ms** for 1280×720 (p95 52.97/67.33 ms); a 150 ms poll gives ≤5–7 effective fps; the
  current crop stream measures ~9.3 fps for 400×200, while the full screencast measures 59.9 fps
  [`research/STREAM-RESEARCH.md:58-80`](research/STREAM-RESEARCH.md);
  [`CAPACITY-AND-TRUST.md:61`](CAPACITY-AND-TRUST.md). Capture size is not the bottleneck; the
  compositor pass is [`research/STREAM-RESEARCH.md:72-75`](research/STREAM-RESEARCH.md).
- **Element-bound crop [C]:** optional `selector` + `padding` (clamped 8–24 CSS px, default 12)
  resolves the challenge target through detector/DOM/AX/owner-chain fallbacks and fails closed if
  unresolved; follow interval ~300 ms (clamped 250–500 ms), hysteresis >2 CSS px, freeze during
  `pointerdown`→`pointerup`, stale state keeps the last rect (never switches region), and 3
  consecutive missing samples or a terminal lease stop the follow/stream; optional viewport
  `region` crop also exists `rust/crates/rowser-stream/src/crop.rs:14-23`;
  `rust/crates/rowser-stream/src/crop.rs:287-369`;
  `rust/crates/browse-relay/src/human_control.rs:1188-1255`;
  `rust/crates/browse-relay/src/human_control.rs:1559-1590`.
- **Crop/envelope details [C]:** `FrameHeader` carries `view` (crop/full), `generation`,
  `capture_ms`, `age_ms`, `image_scale`, `stale`, `crop`, `crop_source` and DPR; capture scale is
  `min(dpr,2)` image px per CSS px; crop metadata and input mapping change only after acked frame
  generation [`HUMAN-CONTROL.md:447-458`](HUMAN-CONTROL.md);
  `rust/crates/rowser-stream/src/protocol.rs:118-154`;
  `rust/crates/rowser-stream/src/crop.rs:142-195`.
- **JPEG/MJPEG/base64 honesty:** the current stream is **binary WS with JPEG**, not base64 text;
  the legacy mirror-forwarder sent base64 JPEG text (`"<seq>:<base64-jpeg>"`) and is not the
  active transport [`research/STREAM-RESEARCH.md:20-35`](research/STREAM-RESEARCH.md);
  [`HUMAN-CONTROL.md:201-203`](HUMAN-CONTROL.md). JPEG is encoded per frame in the browser; no
  MJPEG container or video codec is used in `rowser-stream`. Measured synthetic payloads:
  14.6 KB/frame q80 at 60 fps = 876 KB/s, 12.1 KB/frame q60 = 723 KB/s; a static page produced one
  124.3 KB frame in 3 s; a real-page 40–120 KB/frame at 1280×720 q70 is a **[P]** estimate, not a
  measurement [`research/STREAM-RESEARCH.md:63-80`](research/STREAM-RESEARCH.md). No bandwidth
  promise without a real corpus measurement; frames live only in memory.

### 4.3 Measured vs planning summary

| Claim | Value | Class |
|---|---|---|
| Local input→paint p95 (real E2E, 3 rounds) | 54.2 / 59.1 / 70.5 ms (gate ≤250 ms) | **[E]** [`HUMAN-CONTROL.md:324-331`](HUMAN-CONTROL.md) |
| Stress-lane input→paint p95 | 66.9 ms | **[E]** [`CAPACITY-AND-TRUST.md:60`](CAPACITY-AND-TRUST.md) |
| First frame after auth | ≈44 ms | **[E]** [`HUMAN-CONTROL.md:323`](HUMAN-CONTROL.md) |
| `Page.captureScreenshot{clip}` p50 | 46.35 ms (320×120), 57.92 ms (1280×720) | **[E]** [`research/STREAM-RESEARCH.md:68-70`](research/STREAM-RESEARCH.md) |
| Full screencast / crop 400×200 | 59.9 fps / ~9.3 fps | **[E]** [`CAPACITY-AND-TRUST.md:61`](CAPACITY-AND-TRUST.md) |
| Crypto/limits (auth TTL 60 s 1..300, pause 600 s, grace 5 s, rate 5/10 s, ack 8, queue 32, header 64 KiB, input 1 MiB) | code constants | **[C]** §4.1–4.2 |
| Remote/mobile latency; real-page JPEG MB/s; WebRTC sub-100 ms | not measured | **[P]** only, no claim |

## 5. Target design pillars (proposal; nothing below is implemented in this lane)

### 5.1 ROI detection and margin

- Start from the element-bound crop already implemented (`selector` + `padding` 8–24 px default
  12, detector/DOM/AX/owner-chain fallback, fail-closed on unresolved) and the optional viewport
  `region` for canvas/OOPIF targets without a stable DOM node. The ROI must contain the **whole
  interactive surface**: slider track + handle + target markers; drag-piece piece + target slot;
  sequential selection grid; rotation wheel/box; consent checkbox + label. A crop that hides part
  of the puzzle corrupts human input and is a defect, not a feature.
- Preserve follow/hysteresis/freeze/stale/3-miss stop semantics. Any expansion (e.g. auto-margin,
  multi-rect union) needs a measured UX failure first, then a small change with tests; never infer
  a solution or hit point from pixels.
- Manual fallback: when detection fails or the page is canvas/OOPIF, the operator can select/confirm
  a viewport region (existing `region` contract) before streaming; no silent wrong-region stream.

### 5.2 Rust-side crop (`rayon`/zero-copy) — candidate only

- Today cropping happens inside Chrome (`Page.captureScreenshot{clip}` / Clip JSON); there is no
  Rust pixel pipeline `rust/crates/rowser-stream/src/server.rs:271-326`;
  `rust/crates/rowser-stream/src/crop.rs:142-195`.
- Rust-side crop/parallelism (`rayon`, `bytes::Bytes`/buffer reuse, zero-copy) is a **candidate
  only**, not a deliverable. Trigger: a measured capture/encode/transport bottleneck (e.g. real
  multi-lease crop p95 above the local target or CPU/alloc pressure) under a named benchmark.
  Gate: trigger + benchmark + ADR + no new library without that evidence; no new `unsafe`; keep
  protocol v3 and B10 gate ordering. No speculative abstraction or dependency now.

### 5.3 Transport tiers (short-term vs gated later)

| Tier | Design | Status |
|---|---|---|
| **T0 (now)** | binary WS + FrameHeader + JPEG; latest-only `watch`; ack window 8; outbound queue 32; drop-not-block (`try_send`); input in a separate coalesced pump (8 ms / 16 px / bounded flush) that never waits on frames | **implemented** [C] §4.1 |
| **T0 hardening (candidate)** | if measurement proves queue head-of-line/fairness loss, evaluate explicit drop-oldest/credit policy; today semantics are latest-only coalescing + socket drop-not-block, not FIFO drop-oldest; keep counters/ack semantics and bounded queues | **[P]** trigger + bench required |
| **T1 (later)** | WebRTC/QUIC only if ADR-2 trigger fires: (i) measured p95 on a real network >250 ms with binary WS, or (ii) mobile bandwidth > budget on a real corpus, or (iii) a continuous-video requirement | **not started; gated** [`research/STREAM-RESEARCH.md:319-342`](research/STREAM-RESEARCH.md); [`FLARE-AUDIT-TUNNEL.md:131`](FLARE-AUDIT-TUNNEL.md) |

- No sub-100 ms WebRTC claim exists; WebRTC adds ICE/DTLS/SRTP/SDP/TURN cost and has no frame-ack
  audit semantics, so it stays behind the transport seam and needs an ADR and operator gate.
- **Dedicated pointer channel:** keep input independent of frame delivery; the existing coalesced
  input pump with ordered down/up/cancel is the baseline. A separate socket/channel or higher-rate
  mode is only justified by a measured input-latency failure, with bounded channels and tests.

### 5.4 ROI, teardown, bounds, audit and secret invariants

- **Immediate teardown on completion [C goal]:** on `release`/`cancel`/`timeout`/`fail`/`expire`,
  revoke credentials, close the WS, stop the frame hub, stop crop follow, clear pending token,
  remove the journal entry, emit closed terminal status, and let the agent resume only after the
  terminal transition; teardown must be idempotent and bounded (shutdown grace 2 s). Existing
  pieces: `release` → `verifying` → `resumed` revokes credentials
  `rust/crates/rowser-stream/src/state.rs:669-708`;
  crop follow exits on terminal/hub stop or 3 misses
  `rust/crates/browse-relay/src/human_control.rs:1218-1255`;
  RAII tunnel/journal removal [`FLARE-AUDIT-TUNNEL.md:48-64`](FLARE-AUDIT-TUNNEL.md);
  [`FLARE-AUDIT-TUNNEL.md:218-230`](FLARE-AUDIT-TUNNEL.md). Crash/SIGKILL is not covered by RAII;
  journal reaps to deadline; a live lease is not resumable after restart (in-memory key).
- **Bounds:** one non-terminal lease per `(raptor_id, tab_id, origin)`; one controller; auth timeout
  5 s; input message cap 1 MiB; frame header cap 64 KiB; outbound queue 32; ack window 8; pause
  600 s clamp 1..3600 s; token 60 s clamp 1..300 s; resume 120 s; grace 5 s; rate limit 5/10 s;
  audit cap 10k in memory. No unbounded channel; no stored frames.
- **Audit/secret invariants:** closed-field audit (`challenge_id`, `raptor_id`, `tab_id`, `origin`,
  event, outcome, timestamps) with no value/seed/code/token/page text/pixel; `PauseJournal`
  metadata-only `0600`; frames in memory only; B10 is a capture veto and never claimed as pixel
  redaction; `rstr1` is OOB-only, never in DOM/URL/log/tool output; token/lease/audit are in memory
  (restart loses state); capability/lease enforcement default OFF in production; `[hidden: N
  characters]` is the only secret-fill result shape
  [`HUMAN-CONTROL.md:278-300`](HUMAN-CONTROL.md); [`SECURITY.md`](SECURITY.md).

## 6. Implementation phases, gates and acceptance

### Phase 0 — existing evidence (do not redo)

Real-Chrome synthetic slider E2E (2 Raptors), regional crop E2E, crop/follow/freeze/stale/ack-mapping
tests, B10 stream gate, unified Flare/HumanControl lease, token renewal/reconciliation, driver and
nested-execute pause gates. See [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) §12/§14 and
[`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8.

### Phase 1 — future human viewer (blocked on operator gates)

Blocked on: C13 (hostname/auth/tenancy, remote/mobile), Q2/OP-5 (how a UI reads state without the
full Bearer token in the page), OP-6 (out-of-band token delivery), UI/UX-03 (high-impact policy),
OP-10 (copy/nav/i18n), OP-13 (protocol gaps) and the P0 static-shell decision. A first viewer must
consume the existing Flare WS/crop contract (no new transport) and stay metadata-only outside the
in-memory frame view. Candidate read-model/API additions (e.g. a viewer grant, dedicated viewer
page) are design only until those gates decide.

**Acceptance for a future viewer (pass conditions; no bypass):**

1. **Kinematics:** operator drag of a synthetic fixture forwards `pointerdown` → N `pointermove`
   → `pointerup` with no teleport, final point within ±2 CSS px, ordered down/up, cancel releases;
   no auto-solve/auto-click/synthetic path.
2. **DPR/coords:** client sends crop-relative coords only; server maps 1:1 through crop CSS to
   viewport CSS; mapping changes only after acked frame generation; freeze mid-drag holds mapping.
3. **ROI:** crop includes the whole challenge surface with legal padding; unresolved selector fails
   closed before streaming; missing target sets stale/keeps last rect, stops after 3 misses.
4. **Backpressure:** slow client coalesces/drops without blocking input or hub; counters visible
   from real metadata only; bounded memory.
5. **Teardown:** release/timeout/fail/expire revokes token, closes WS, stops hub/crop follow, removes
   journal, emits terminal state, idempotent; reconnect within grace works and stale ticket never
   retries.
6. **Secrets/B10:** canary sweep finds no token/value/seed/code/page text in DOM/URL/storage/log/
   audit; revealed password pauses capture with closed `capture_refused`/`b10.paused` copy and
   resumes on re-mask; no pixel redaction claim.
7. **Accessibility/honesty:** state+instruction via DOM/`aria-live`; screen reader never needs
   pixels; no fake fps/latency/counter; no CAPTCHA solver claim; no data-bearing UI before gates.
8. **Compatibility:** 35/36 OFF, 46/47 ON, protocol v3 unchanged; no new unsafe/unwrap/allow;
   no new crate without trigger + bench + ADR; no extra service/volume/persisted frame.

### Phase 2 — optional acceleration (trigger-gated)

Rust crop/rayon/zero-copy or WebRTC/QUIC only when the triggers in §5.2/§5.3 are measured; each
requires benchmark + ADR + operator gate and must keep the same audit/B10/lease invariants.

## 7. Explicit non-claims and data gates

- **No CAPTCHA solving/bypass/automation:** the product relays a human's genuine input; no solver,
  farm, stealth, anti-detection or automated trajectory. Do not claim "passes CAPTCHA", "solves
  puzzles", sub-100 ms networking, mobile latency, or bandwidth without measured evidence.
- **No data-bearing UI:** the `/ui/` P0 shell is static and tokenless; product/data UI, remote/mobile,
  PWA/service worker and live API/WS calls from the page are blocked on the operator gates above.
- **No new claims from this spec:** it is a binding target/acceptance document, not a delivery
  report; nothing in §5–§6 is implemented by this lane.
- **Residuals that stay open:** OOPIF/cross-origin iframe coverage, real OS IME/touch device
  testing, `getCoalescedEvents`, `foreground`/`bringToFront` lease gap, in-memory leases/tokens/
  audit restart loss, OTP mailbox real handoff, capability default OFF, profile copy unwired.

## 8. References

- Challenge/HITL contract: [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) ·
  [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) · [`SECURITY.md`](SECURITY.md) ·
  [`OTP.md`](OTP.md) · [`LIMITATIONS.md`](LIMITATIONS.md).
- Stream/transport research: [`research/STREAM-RESEARCH.md`](research/STREAM-RESEARCH.md) ·
  [`research/CDP-LIMITS.md`](research/CDP-LIMITS.md) ·
  [`research/RESEARCH-INTERVENTION-BRIDGE.md`](research/RESEARCH-INTERVENTION-BRIDGE.md).
- UI/UX spec and shell: [`V1-UI-UX.md`](V1-UI-UX.md) ·
  [`research/FRONTEND-MINIMAL-TOUCH.md`](research/FRONTEND-MINIMAL-TOUCH.md) ·
  [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md) ·
  [`UI-WEB-READINESS.md`](UI-WEB-READINESS.md) ·
  [`research/EXTENSION-HANDOFF-RESOURCES.md`](research/EXTENSION-HANDOFF-RESOURCES.md).
- Capacity/trust: [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md) ·
  [`research/CAPACITY-ADMISSION.md`](research/CAPACITY-ADMISSION.md).
- Companion consolidation: [`UI-EXT-HANDOFF-NEXT.md`](UI-EXT-HANDOFF-NEXT.md) ·
  [`README.md`](README.md).
