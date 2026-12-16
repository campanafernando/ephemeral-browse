# Rowser — Render/input transport and native HumanControl (research/decision note)

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> Research/design lane, 2026-12-15. It does not touch a live browser, relay `:19988`, panel, OpenBao nor
> `/root/.local/bin`. No invented measurements: every number below is marked as
> **[E]** evidence measured in this lane, **[C]** constant/limit read in the code, or **[P]** proposal/
> theory (explicit estimate, not a benchmark). Sources at the end.
>
> **Provenance of this copy (docs):** original session note `stream-research.md`
> (353 lines, 2026-12-15), copied into the repo on 2026-12-15 by lane `stream-docs`. The body below is the original; §9 is the
> post-prototype addendum. The `path:line` references were captured in the research worktree
> (base `rowse-phase0` @ `5d70108` + prototypes) and may drift a few lines in the prototype commit:
> current anchors at `1abf27f` are `browse-page/src/challenge.rs:299` (`detect`),
> `browse-page/src/hitl.rs:165` (`dip_clip`) and `browse-page/src/hitl.rs:381` (`fx/fy`).
> Prototype status and product contract: [`HUMAN-CONTROL.md`](../HUMAN-CONTROL.md).

## 0. What already exists (basis of the comparison)

| Piece | State | Source |
|---|---|---|
| Panel stream | `bridge/rust-forwarder` (**not** the relay): 1 WS per tab; DOWN frames as **text** `"<seq>:<base64-jpeg>"`; UP JSON input `tap, pointer, scroll, text, key, nav`; `Page.startScreencast` q80 1600×900; immediate CDP ack + `latest-only` queue of 4 and `drop-not-block`; crop by `Page.captureScreenshot{clip}` every **150 ms** | `.../bridge/rust-forwarder/src/main.rs:1-17,182-195,204-206,749,894-920,1008-1036` |
| Current stream auth | `X-Stream-Token`/`?t=` = `"<exp>:<hex hmac_sha256(PANEL_SECRET,"stream:<exp>:<tab>")>"`, window −5 s…+300 s, single-use cache 4096 | idem `:289-341` |
| Forwarder input | `pointer` down/move/up → `mousePressed/mouseMoved/mouseReleased` with ~8 px interpolation, ≤12 steps, 8 ms sleep | idem `:1228-1330` |
| Screencast in the engine | `browse-cdp` `Page.startScreencast{format:jpeg,quality,everyNthFrame:1}`, per-frame ack, `Page.captureScreenshot` fallback when Chrome stops painting (1.5 s grace, backoff up to 1 s, max 10 fps) | `browse-cdp/src/screencast.rs:19-98` |
| Input in the engine | `Input.dispatchMouseEvent` with `button/buttons` bitmask, `force` (pressure) and drag with `Input.setInterceptDrags` + steps | `browse-cdp/src/input.rs:11-32,173-234,236-316` |
| Flank | TZ/locale/UA/viewport via `Emulation.*`; **`deviceScaleFactor:1, mobile:false`**; proxy via `--proxy-server` | `browse-cdp/src/browser.rs:45-61,63-108,501-525` |
| Challenge/HITL in the engine | Per-vendor detectors + `rect_css`/frame; `hitl start/frame/click/resume`; crop with `dip_clip` folding DPR and page zoom; `resume` only releases when the challenge is gone | `browse-page/src/challenge.rs:141-233`; `browse-page/src/hitl.rs:163-175,218-296,300-374,380-429,480-534` |
| Flare (crate) | `flr1` HMAC single-use token, TTL 1–300 s, bind `(raptor_id,tab_id,origin,exp,jti)`; per-Raptor actor `Ready/Busy/PausedForHuman/Failed/Closed`; RAII tunnel; event per transition | `rowser-flare/src/token.rs:24-30,45-53`; `rowser-flare/src/pause.rs:28-36,184-238,500-573` |
| Flare (integrated) | `request_flare` = per-tab `handoff` (card on the page with Continue/Cancel) + internal token minted/verified in the same call, never exposed; **no transport/stream** | `browse-relay/src/rowse.rs:1314-1400`; `docs/rowser/TOOLS.md:416-463`; `INTEGRATION.md:170-183` |
| Recording | `recording` in the engine: screencast → MJPEG → MKV (no ffmpeg) or webm/mp4; channel `sync_channel(30)` with `try_send` and `dropped/coalesced` counters | `browse-capture/src/recording.rs:19-22,74-84,310`; `browse-capture/src/screencast.rs:24-100` |
| Architecture decision | Human action must be a **native engine actor** (same render/viewport/input/Flank/context/lease/pause), “take/return control”; transport is a detail | `ADDENDUM-browser-x-brand.md:163-180` |

Consequence: the “current MJPEG/WS” is **one** transport (base64 text, no client ack, crop by poll).
The engine already has the capture/input/recording pieces, but does **not** have a human-control channel
(actor + lease + transport) connected to the relay — that is the gap this note solves.

---

## 1. Transport comparison

### 1.1 Options

| Dimension | **A. MJPEG/WS text (current)** | **B. Binary WS + ack/credit** | **C. Incremental JPEG/PNG (tiles/delta)** | **D. WebRTC (VP8/H264/AV1)** |
|---|---|---|---|---|
| Encode latency | JPEG per frame in Chrome; no codec queue **[C]** | idem A **[C]** | idem A + tile/clip cost **[C]** | continuous encode in Chrome + jitter buffer/ICE **[P]** |
| Delivery latency | 1 WS hop; client discards `seq<=last` **[C]** | 1 WS hop; explicit per-frame ack **[P]** | 1 WS hop; N tiles per logical frame **[P]** | ICE/DTLS/SRTP + NACK/PLI; ~1 setup RTT + jitter buffer **[P]** |
| Bandwidth | 15 KB/synthetic 1280×577 q80 frame at 60 fps = 876 KB/s **[E]** | equal to A, with credit to lower fps/quality **[P]** | smaller on pages with much static area; larger under full motion **[P]** | adaptive by congestion (BWE), tends to smaller bandwidth on video, worse on fine text **[P]** |
| Backpressure | ack is **CDP-side only**; queue of 4 + local drop; client drops by `seq` — no end-to-end credit **[C]** | credit window + client ack; producer blocks/coalesces **[P]** | idem B, per tile **[P]** | native (BWE + jitter buffer); no “frame ack” semantics for auditing **[P]** |
| Regional crop | one-shot `captureScreenshot{clip}`; measured p50 **46 ms** for 320×120 and **58 ms** for 1280×720 **[E]** → 150 ms poll ≈ 5–7 effective fps **[C+E]** | crop on the server (privacy) or on the client over a full frame (fluidity) **[P]** | tiles only from the region; partial update **[P]** | crop requires a separate track/renegotiation or client-side crop **[P]** |
| Multi-Raptor | 1 WS per tab; a per-session mux is possible, but with no per-stream credit → head-of-line **[P]** | 1 WS per lease with own credit; optional mux with per-stream credit **[P]** | idem B **[P]** | 1 PeerConnection per lease (ICE/TURN cost per Raptor) **[P]** |
| Auth | HMAC TTL ≤300 s + single-use cache **[C]** | short-TTL connect token + rotating resume ticket + capability **[P]** | idem B **[P]** | auth in signaling; ICE/DTLS protect media; TURN needs a credential **[P]** |
| Reconnection | new attach + new token; `seq` restarts per attach **[C]** | rotating ticket; resumes `seq`/credit with no new lease **[P]** | idem B **[P]** | ICE renegotiation; lease state lives outside the media **[P]** |
| Recording/audit | recording exists in the engine (MJPEG→MKV) **[C]** | optional recording at the same sink; audit metadata only **[P]** | idem B **[P]** | recording requires an extra SFU/recorder **[P]** |
| Complexity/ops | low; all loopback/UDS **[C]** | low-medium (binary framing + credit) **[P]** | medium (tiles, keyframe, visual damage) **[P]** | high (ICE/TURN, codecs, SDP, network tests) **[P]** |
| Local testability | high (WS + CDP) **[C]** | high **[P]** | medium **[P]** | low (needs a network/NAT harness) **[P]** |

### 1.2 This lane's local measurement **[E]**

Headless Chrome for Testing **159.0.8154.59**, loopback, temporary profile, synthetic pages
(animated canvas and text page), effective viewport **1280×577** (1280×720 window), immediate ack:

| Scenario | Result |
|---|---|
| Screencast q80, animated page, 3 s | **180 frames = 60 fps**; mean **14.6 KB**/frame (max 15.3); **876 KB/s**; gap p50 **17 ms**, p95 **24 ms** |
| Screencast q60, same page | 59.7 fps; 12.1 KB/frame; 723 KB/s; gap p95 26 ms |
| Screencast q80, static page, 3 s | **1 frame** in 3 s (screencast is damage-driven); that frame 124.3 KB |
| `Page.captureScreenshot` clip 320×120 q70 | p50 **46.35 ms**, p95 **52.97 ms**, max 72.1; 1.7 KB/frame |
| `Page.captureScreenshot` clip 1280×720 q70 | p50 **57.92 ms**, p95 **67.33 ms**, max 72.34; 14.8 KB/frame |
| `Input.dispatchMouseEvent` (mouseMoved) round-trip | p50 **16.64 ms**, p95 **18.48 ms**, max 19.78 |

Honest readings:
- The screencast sustains **60 fps** on loopback when there is damage; the crop bottleneck is **not size**
  (320×120 costs almost the same as 1280×720): it is the compositor's capture pass. A 150 ms poll
  with a ~46 ms serial capture gives **≤5–7 fps** — bad for drag feedback.
- 14.6 KB/frame is **synthetic flat-color content**; real pages with photos/text should sit
  well above — **[P]** estimate 40–120 KB/frame at 1280×720 q70, hence 1.2–3.6 MB/s at 30 fps.
  Not measured; measure with a real corpus before sizing mobile bandwidth.
- The input round-trip (16.6 ms p50) is comfortably inside the 150–250 ms target; the real budget is
  **network RTT + encode + compositor**, not local CDP.

### 1.3 Recommendation

**B evolved from A**: **binary** WebSocket with a frame header + **client ack +
credit window**, JPEG as the initial codec, periodic keyframe, `latest-only` coalescence per
lease, and **server-side crop by default** (privacy) with a “full frame + client crop” mode
when fluidity matters more than pixel secrecy. WebRTC only with a measured trigger (§7, ADR-2).

Why:
1. **Measured**: A already delivers 60 fps/15 KB per frame on loopback; what is missing is ack/credit and fast crop
   — not a new codec. Switching to WebRTC now pays ICE/TURN/SDP without solving the
   real problem (drag feedback and crop privacy).
2. **Product requirement**: crop is a privacy boundary (the human must not see the whole tab);
   `captureScreenshot{clip}` is already the engine's path (`hitl frame`, `browse-page/src/hitl.rs:336-347`),
   but it has a ~46 ms floor **[E]**; the transport needs **both modes**, not one codec.
3. **Compatibility**: keeps protocol v3/35 tools intact (`INTEGRATION.md:12-25`) and reuses
   `ScreencastOptions`/`Subscription` (`browse-core/src/driver.rs:864-877`) and the recording sink
   (`browse-capture/src/recording.rs`).
4. **WebRTC gives no frame ack** nor audit semantics; and the p95 ≤150–250 ms local target is
   network-dominated. It stays behind `trait Transport` so as not to close the door.

---

## 2. Native HumanControl/SessionLease (decision §7.2)

### 2.1 Position in the architecture

```
Raptor (process/context, Flank, lease) ── actor HumanControl (1 per session)
   ├─ RenderSurface  (screencast/clip of the SAME TabDriver)  ── Transport (binary WS today)
   ├─ InputSink      (Input.dispatch* of the SAME driver; pointer/keys/IME/touch)
   ├─ ChallengeProbe (browse-page::challenge detect/verify)
   ├─ FlareGate      (rowser-flare token + pause state)
   └─ Audit/Events   (metadata; no pixels/values)
```

- One actor per **session/Raptor** (not per Pack): `PausedForHuman` already exists as a per-Raptor state
  (`rowser-flare/src/pause.rs:28-36,500-573`) and the 3-Raptor test proves siblings continuing
  (`ARCHITECTURE.md:207-224`). `HumanControl` **is** that actor extended, not a parallel channel.
- Same pipeline: the stream reads the Raptor's `TabDriver` (the same one `click`/`screenshot` use);
  input enters through the same driver's `InputSink` (`browse-cdp/src/input.rs`); Flank/context/lease
  do not change; the pause is Flare's (it does not drop state, `ADDENDUM:167-177`).
- Public surface: **“take control”/“return control”** (`take_over`/`release`), never
  “video stream”. Transport is an internal detail (`ADDENDUM:171-174`).

### 2.2 Observable states

```
running ──challenge_detected──► paused (handoff_requested)
   ▲                                   │ take_over
   │                                   ▼
   │                              human_active ──release/confirm──► verifying
   │                                   │                              │
   └──────────── resumed ◄─────────────┴────────── ok ───────────────┘
                                        │ failure/timeout
                                        ▼
                                 failed | expired   (fallback: current handoff)
```

- `challenge_detected` comes from `challenge::detect` (`browse-page/src/challenge.rs:141-233,300-338`);
  `verifying` reuses `challenge::detect(Duration::ZERO)` and the `cleared` rule of `hitl resume`
  (`hitl.rs:480-534`).
- Events per transition (`handoff.state`) with `lease_id, raptor_id, tab, origin, challenge.kind,
  state, at, reason` — no pixels, no values, no token (`FlareEvent` pattern, `pause.rs:184-238`).
- Configurable timeouts: `request_ttl` (default 120 s, range 30–900), `token_ttl` (default 60 s,
  max 300 s — `token.rs:24-30`), `human_idle` (default 180 s), `verifying` (default 10 s),
  `hard_cap` (default 600 s — equal to `request_flare`, `rowse.rs:1358-1366`).
- Resumption: automatic when `verifying` gives `cleared`; an explicit operator confirmation is optional
  (`release{confirm:"resume"}`) for sensitive flows (2FA/payment). Timeout → `expired` +
  fallback to the current `handoff`; cancellation → `failed` (without dropping siblings).
- While the human acts, the **agent does not lock**: the agent call receives `handoff_requested`
  and continues with `await_state`/event polling; other Raptors and the Raptor itself (outside the handoff tab)
  continue, as already happens in the per-tab `handoff` (`rowse.rs:1390-1399`).

### 2.3 API (internal and product)

- Internal: `HumanControl::request(lease)`, `take_over(lease, token)`, `release(lease, outcome)`,
  `state(lease)`; `SessionLease` carries `raptor_id`, `tab_id`, `origin`, `owner`, `fencing`
  (lease/fencing already exists per tab, `SECURITY.md:29-35`).
- MCP: `request_flare` continues (compat, `TOOLS.md:416-463`); a new tool behind the flag
  `human_control {action: request|take_over|release|status, tab|raptor_id, ttl_s}`.
- SDK/browser: `browser.handoff.request()`, `.takeOver()`, `.release()`, `on("handoff.state")`.

---

## 3. Complete input and coordinates

### 3.1 Events

| Input | Mapping | Note |
|---|---|---|
| pointer down/move/up | `mousePressed/mouseMoved/mouseReleased` with `button` + `buttons` bitmask (1/2/4/8/16) and `clickCount` | `input.rs:11-32,188-223`; `force` 0.5 pressed / 0 released avoids a synthetic-event tell (`:184-186,202-204,220-221`) |
| drag | down → interpolated move (~8–16 ms per step; ≥1 step per segment) → up; `Input.setInterceptDrags` when the target is an HTML5 drag | forwarder: ~8 px/≤12 steps/8 ms (`main.rs:182-195,1228-1262`); engine: explicit steps (`input.rs:236-316`) |
| coalescence | the client sends at most 1 move every ~8–16 ms and keeps the last point; the server applies the last per window | **[P]**; today the panel sends ~30–60 ms and the forwarder interpolates (`CONTRACT.md:1-20`) |
| wheel | `mouseWheel` with `deltaX/deltaY` and the cursor point | `input.rs:224-231`; forwarder `main.rs:1291-1300` |
| keyboard | `keyDown/keyUp/rawKeyDown` with Windows VK, `code`, `text`/`unmodifiedText`, `location`, `autoRepeat`, `isKeypad`; mac commands (`selectAll/copy/undo/...`) | `input.rs:34-161` |
| IME/composition | `Input.imeSetComposition` for pre-editing and `Input.insertText` on commit; do **not** echo the composition buffer in an event/log | **[P]** (today only `insertText`, `main.rs:1302-1312`); composition needs `compositionstart/update/end` |
| touch/pinch | `Input.dispatchTouchEvent` (`touchStart/Move/End`) + two points for pinch; pointer fallback for mouse | **[P]**; does not exist in the current forwarder |
| focus | `Page.bringToFront` on attach (done, `main.rs:970`) and re-focus before the keyboard; `Emulation.setFocusEmulationEnabled` for headless | **[P]** partial |

### 3.2 Coordinate chain (a single truth)

```
client rect (CSS px on the human's screen)
  → crop (x,y,w,h of the lease, CSS px)            [server]
  → viewport CSS px (Chrome layout viewport)
  → DIP clip (folded dpr × pageZoom; scale = 1/(dpr·zoom))   [hitl.rs:163-175]
  → Input.dispatchMouseEvent{x,y} in viewport CSS px        [input.rs:173-234]
```

- `hitl` already proves the DPR/zoom folding: `dip_clip` + `scale` + reported `width/height`
  (`hitl.rs:336-360`) and the test `dip_conversion_folds_dpr_and_page_zoom` (`:561-579`).
- The Flank applies `deviceScaleFactor:1, mobile:false` (`browser.rs:511-520`): with DPR forced to 1 the
  chain is the identity, but **if the Flank gains DPR > 1** `dip_clip` remains correct (it uses the
  viewport's DPR, not the Flank's). Rule: the client **never** computes DPR; it sends a 0..1 fraction of the
  crop and the server resolves it (`crop_tap_to_page`, `main.rs:252-261`; `hitl click` uses `fx/fy`,
  `hitl.rs:380-419`).
- Zoom/fullscreen on the client = view-only transformation; the sent point is always normalized
  to the crop. Outside 0..1 → refusal, never a silent clamp (`main.rs:254-257`).
- Sliders: hCaptcha/reCAPTCHA/Turnstile use continuous dragging on the handle (some with PerimeterX “press & hold”
  (`challenge.rs:157`); Arkose/FunCaptcha varies (image/audio). Rule: down on the
  element, ≥N moves spaced 8–16 ms, non-constant velocity, up **on** the target; no
  teleport (1 giant move = failure). There is no “passes the captcha” benchmark — validate with a synthetic slider
  and, in the product, with the operator (§6).

---

## 4. Security, scope and capability

| Requirement | Design |
|---|---|
| Connection token | single-use, short TTL (30–60 s), domain-separated HMAC `flr1` with bind `(lease_id, raptor_id, tab_id, origin, challenge, capability, exp, jti)` — an extension of the current `FlareBind` (`token.rs:45-53,157-181`) |
| Capability | header `X-Handoff-Capability` (HMAC) scoped to `take_over`/`input`/`frame`; minted at the panel/relay, replay cache at the verifier (same pattern as capability v1, `SECURITY.md:19-27`) |
| Reconnection | rotating `session_ticket` (not the connect token) signed with the same keyring; accepts 1 reconnection per rotation; an old ticket dies on use (avoids replay after a drop) **[P]** |
| Revocation | `release`/timeout/`destroy_raptor` close the tunnel immediately (RAII `Tunnel`, `pause.rs:90-115,553`) and revoke the lease; in-flight frame/input are discarded by `seq`/lease |
| Rate-limit | per lease: max 120 input msg/s, 60 frame fps, 10 connect attempts/min; excess = close 4408 with no detail |
| Scope | the lease is per **Raptor/tab/origin**; nothing of a whole profile; the origin is compared byte-by-byte (`token.rs:261-263`) |
| No secrets in stream/log | frames are pixels (not DOM); never serialize cookies/tokens/URLs with credentials; the anti-egress registry and scrub continue (`SECURITY.md:36-56`); a revealed `password` blocks capture (B10, `SECURITY.md:50-56`) |
| Masked fields | `type=password` renders dots by default; with “show password” on, B10 refuses screenshot/recording/stream (`hitl.rs:300-301`); the IME buffer is never echoed |
| Audit | 1 JSON line per lease: `ts, lease_id, raptor_id, tab, origin, challenge_vendor/kind, state, outcome, who (session/operator id), ttl, bytes_frames, dropped, latency_ms_p50/p95` — **no** pixels, values, tokens, codes |
| Recording | off by default; opt-in reuses `browse-capture` (MJPEG→MKV/webm), with declared `dropped/coalesced` and retention; never records a revealed field |
| Fallback | if transport/lease fails: the current per-tab `handoff` card (`handoff_card.rs`) — the same `resumed/timeout/cancelled` outcome (`rowse.rs:1314-1322`) |
| Notification | HMAC-signed webhook `handoff.requested`/`handoff.resolved` with metadata; Telegram/panel as channels, no content |

---

## 5. Versioned v1 contract

### 5.1 Challenge types (closed enum, extensible by version)

`cloudflare` (`turnstile|interstitial|block`), `hcaptcha`, `recaptcha` (`v2|v3|enterprise`),
`arkose` (FunCaptcha), `perimeterx` (`press_hold`), `datadome`, `akamai`, `imperva`, `aws-waf`,
`generic`; `kind ∈ {interactive, non-interactive, block}`. Real base: `challenge.rs:141-233`
(arkose **not** detected today — P1 item).

### 5.2 Summarized REST/WS

```jsonc
// POST /v1/handoff   (capability: handoff:request)
{ "raptor_id": "r-7f3a", "tab": 12, "origin": "https://example.com",
  "reason": "captcha|2fa|consent|manual",
  "challenge": { "vendor": "hcaptcha", "kind": "interactive",
                 "selector": ".h-captcha iframe", "rect_css": {"x":40,"y":300,"width":320,"height":120} },
  "ttl_s": 120, "view": "crop|full" }
// 201
{ "lease_id": "hl-1", "token": "…", "ws": "wss://…/v1/handoff/ws?lease=hl-1",
  "expires_at": "…", "view": {"mode":"crop","rect_css":{…}}, "state": "handoff_requested" }
```

```text
WS binary (frame):  magic u8=1 | flags u8 (keyframe|crop|full) | seq u32 | ts_ms u32
                     | x u16 | y u16 | w u16 | h u16 | jpeg…
WS text (control): {"type":"ack","seq":N,"credit":K}
                     {"type":"input","ev":"pointer|key|wheel|touch|ime", …}
                     {"type":"state","state":"human_active","at":"…"}
                     {"type":"crop","rect":{…}}  {"type":"full"}  {"type":"release","outcome":"resume"}
```

- `ack` advances the window (credit): with no ack the producer coalesces to the last frame and stops
  emitting when credit runs out (`drop-not-block`, like the forwarder's queue of 4, `main.rs:749,903-909`).
- State events (also via SSE/webhook): `handoff.state` with the fields of §2.2.
- Errors: `4401` invalid token, `4403` scope/capability (or `reason:"revoked"` on immediate revocation
  ), `4404` nonexistent lease, `4408` rate-limit, `4409` expired lease, `4410`
  replaced by another operator; body `{code, message, retryable}` with no internal detail. A human
  who disconnected without release → `verifying`/`expired` with `reason:"disconnected"` and a fallback card,
  never an orphan lease.
- SDK: `browser.handoff.request()/takeOver()/release()/on("handoff.state")`; CLI
  `rowser handoff request|status|release --raptor …`; MCP `human_control` (§2.3).
- Versioning: `v1` in the path and `contract:1` in the events; new optional fields; the vendor enum
  grows without breaking (unknown → `generic`).

### 5.3 UX/visual states

`running` (nothing visible) → `challenge_detected` (“challenge detected” badge) →
`handoff_requested` (“Rowser needs you” card + **Take control** button) →
`human_active` (fixed **“You are in control”** banner, focus border, **Return
control** button, ESC = return) → `verifying` (“verifying…”, non-blocking spinner) →
`resumed` (“Control returned to the agent”) | `expired`/`failed` (“Session expired — the agent
continues with the standard handoff”). Accessibility: visible focus, contrast ≥4.5:1, `aria-live="polite"`
for transitions, shortcuts (Tab/Enter/ESC), a screen reader receives state + instruction (not pixels),
respect for `prefers-reduced-motion`; mobile: touch/pinch, a release button always reachable,
with no hover dependence.

---

## 6. Quality plan

| Front | Test | Criterion |
|---|---|---|
| Synthetic hCaptcha slider | fixture page with a slider + path verification (`pointerdown`, ≥20 `pointermove` at 8–16 ms, `pointerup` on the target) | `input` event on the handle, final position ±2 px, no teleport (largest jump ≤ 24 px), `resumed` |
| Network chaos | local proxy with latency/jitter/loss; drop the WS mid-drag | reconnection with a rotating ticket, `seq`/credit resumed, no duplicated frame, a single lease |
| Backpressure | a slow client that does not ack; 2 min of animation | bounded memory, coalesced frames, `dropped` counter > 0, input never blocked by a frame |
| Concurrency | 8 Raptors, 2 operators, 2 simultaneous leases | each lease sees only its crop; siblings complete; no state leak between leases |
| Token/scope | single-use, expired, wrong Raptor/tab/origin, revoked, replay | 4401/4403/4409; a wrong token does not spend the `jti` (`token.rs:255-265` pattern) |
| Leak | scan of logs/events/frames; clipboard/paste; revealed password | 0 occurrences of value/token/cookie; B10 refuses capture; the host clipboard is not mirrored |
| Latency | client-measured input→paint, p50/p95 | **p95 ≤150–250 ms on a local network** (ADDENDUM:145-147 target); today loopback input p50 16.6 ms **[E]**, headroom for RTT |
| Regression | 35 tools/v3 default intact | byte-by-byte parity of the flagless surface (`INTEGRATION.md:12-25,198-211`) |

Risks/limits: (a) capture floor **~46 ms** per `captureScreenshot` **[E]** limits crop to
~15–20 fps even with a pipeline; measure concurrent pipelining before promising crop fluidity;
(b) real pages weigh more than the fixture — measure a corpus; (c) `Page.startScreencast` in headless mode
may vary by Chrome version (pin 159, `ROADMAP.md:205`); (d) captcha OOPIF/iframe: the detector and click
already cover a child iframe (`challenge.rs:260-293`), but a synthetic captcha frame
may sit outside the main AX/screenshot; (e) IME/touch do not exist today — they are
new work, not a flag; (f) the accessibility of a pixel canvas requires parallel DOM UI.

### Phases

- **P0 (minimal validatable prototype, behind a flag, no deploy)**: binary WS + ack/credit + crop
  by `captureScreenshot{clip}` + pointer/keys + single-use lease/token + states + E2E of the synthetic slider
  + `handoff` fallback. Acceptance: local p95 ≤250 ms, continuous drag, siblings continue,
  zero secret in logs.
- **P1 (product)**: rotating reconnection, webhook/notification, mobile/touch/pinch, IME/composition,
  accessibility, opt-in recording, multi-operator, metrics, `arkose` detection, and a WebRTC decision
  **only** with a measurement that disproves P0 (ADR-2). None of this touches a live relay until the gate.

---

## 7. Recorded decisions (short ADRs)

- **ADR-1 — Human action is a native actor (operator decision, 2026-12-15, ADDENDUM §7.2).**
  `HumanControl`/`SessionLease` inside the engine (browse-core/browse-cdp/rowser), the same pipeline
  render/viewport/input/Flank/context/Flare lease/pause; UX/API says “take/return control”;
  transport is a detail. The mirror-forwarder's `captcha-drag` is **only a temporary bridge** until P0.
- **ADR-2 — v1 transport = binary WS JPEG + ack/credit; WebRTC deferred with a trigger.**
  Adopt B (§1.3). Re-evaluate WebRTC only if (i) a measured p95 on a real network > 250 ms with B, or
  (ii) mobile bandwidth > budget on a real corpus, or (iii) a continuous-video requirement. `trait
  Transport` keeps the door open; no codec/ICE in P0.
- **ADR-3 — Token/lease.** Single-use connect token TTL 30–60 s (max 300 s, the
  `rowser-flare` pattern), bind `(lease, raptor, tab, origin, challenge, capability)`, a rotating
  reconnection ticket, immediate revocation, metadata-only auditing. Reuses `FlareIssuer/Verifier`, invents no
  new crypto.
- **ADR-4 — States and resumption.** `running → challenge_detected → paused/handoff_requested →
  human_active → verifying → resumed | failed/expired`; automatic `verifying` with
  `challenge::detect`, optional confirmation for sensitive flows; timeout → fallback card;
  siblings never pause.
- **ADR-5 — Crop is a privacy and fluidity boundary.** Default `view=crop` (server-side clip,
  ~15–20 fps measured); `view=full` (60 fps screencast measured, client-side crop) only with an explicit lease
  and B10 on. Never transmit a whole tab by default.
- **ADR-6 — Recording/audit.** Audit = per-lease metadata (start/end/outcome/who/
  when/which Raptor/which origin), with no pixels nor values; opt-in recording reuses
  `browse-capture` (MJPEG→MKV), with declared retention and scrub; never records a revealed field.

---

## 8. Sources

- `ADDENDUM-browser-x-brand.md:108-180` (§7, 7.1, 7.2) — mandatory source.
- `docs/rowser/ARCHITECTURE.md:22-32,71,88-100,182-186,226-246`; `SECURITY.md:19-35,36-56,61-65,84-98,100-140`;
  `TOOLS.md:33-53,416-463`; `INTEGRATION.md:10-25,79-122,140-183,198-211,252-263`; `ROADMAP.md:54-70,103-114,189-199,205`.
- Code: `browse-cdp/src/{screencast.rs,input.rs,browser.rs}`; `browse-core/src/driver.rs:864-877`;
  `browse-page/src/{hitl.rs,challenge.rs}`; `browse-relay/src/rowse.rs:1311-1400`; `rowse.rs` tools;
  `rowser-flare/src/{token.rs,pause.rs}`; `browse-capture/src/{screencast.rs,recording.rs}`;
  `browse-relay/src/handoff_card.rs`.
- Current forwarder: `ephemeral-opencode/bridge/rust-forwarder/src/main.rs` (lines cited above).
- Local measurement **[E]**: `/tmp/opencode/rowser-stream-research/measure.mjs` (Chrome for Testing
  159.0.8154.59, loopback, temporary profile, synthetic pages; 2026-12-15).
- Prototypes: `/tmp/opencode/rowser-phase1` (context/proxy) @ `680b95d`;
  `/tmp/opencode/rowser-flare` (phase 4, token/actor) @ `15fed49`;
  `/tmp/opencode/rowser-totp` (phase 5, `rowser-vault`) @ `52631ed`. The names
  `rowser-phase4`/`rowser-phase5-totp` do **not** exist on disk.
- Stopgap status: `ephemeral-opencode` @ `424bc56` (`feat(browser): drag on the stream`),
  clean tree, **not deployed**; contract in `rowser-20261215/captcha-drag/CONTRACT.md`.

## 9. Post-prototype addendum (2026-12-15, lane `stream-docs`)

The P0 designed in §6 was built in lane `stream-proto` and closed in **`1abf27f`**
(branch `rowser-stream`, crate `rust/crates/rowser-stream`; base `c523906`). What changed relative
to the plan, with evidence:

- **Done:** states + `HumanControl`/`SessionLease`; single-use/TTL/scope `rstr1` token with
  a rotating ticket; binary WS with `ack`/window and a latest-only hub; complete input (pointer/interpolated drag,
  wheel, keyboard/text, IME, touch/pinch, focus); crop→CSS→DPR mapping;
  `GatedTab`; metadata-only audit; E2E with a synthetic slider and **2 real headless Raptors**.
- **Measured:** 12 unit + 4 `human_control` + 1 `e2e_slider`; clippy 0; first frame ≈ 44 ms;
  drag A with 25 moves/span ≈ 419 ms; **p95 = 337.2 ms** — the product target ≤ 150–250 ms
  was **not** met in P0 (dominated by `pointerup` awaiting the interpolation queue).
- **Still out:** server-side pixel-crop (P0 sends a full-viewport frame; crop is metadata),
  WebRTC/QUIC, recording/replay, SDK/CLI/webhook/notification, UI/mobile/a11y, B10/pixel masking,
  relay/MCP integration and multi-operator arbitration. Detail and backlog in
  [`HUMAN-CONTROL.md`](../HUMAN-CONTROL.md) §13 and [`ROADMAP.md`](../ROADMAP.md) §14.
- **Status correction:** §8 records `captcha-drag` as “not deployed” (true at the
  time of the research). The state measured on 2026-12-15 records the deployment of `browser-stream`
  (`19f46ab6`) and of `opencode-thin-api` (`67f56310`) as a **temporary bridge**; the native engine
  remains undeployed.
- **Superseded (final merge @ `3cc43c1`):** the P1 evolution (`86833c0`) and the integration
  (`659309c`) closed the p95 (assert ≤250 ms, measured 54–71 ms), server-side pixel-crop,
  disconnect grace/multi-operator, webhook/CLI and the `human_control` tool behind the
  relay flag. Remaining out: WebRTC/QUIC (trigger only), recording/replay,
  full UI/mobile/a11y, wired B10, a `protocol_send` gate in the relay dispatch and
  token/lease durability. The text above remains as a dated portrait of P0.
