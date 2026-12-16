# Rowser — Bridge & Minimal Human Intervention Architecture (research, 2026-12-15)

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> **Status:** parallel refinement of the operator research note
> "Bridge & Minimal Human Intervention Architecture in a Browser" against the real repo.
> Research/spec document — it implements **nothing**, adopts **no** new lib and
> **does not** open the Phase 6 gate. It does not edit the existing docs; it links them:
> [`RESEARCH-INTERVENTION-BRIDGE.md`](RESEARCH-INTERVENTION-BRIDGE.md) (wireframe/visual concept),
> [`PRODUCT-VISUAL.md`](../PRODUCT-VISUAL.md) (operation surface),
> [`HUMAN-CONTROL.md`](../HUMAN-CONTROL.md) (takeover/lease contract),
> [`SECURITY.md`](../SECURITY.md) (guardrails), [`CDP-LIMITS.md`](CDP-LIMITS.md) (`chrome.debugger`/relay limits),
> [`INTEGRATION.md`](../INTEGRATION.md) (real tools/flows behind the flag).
> Markers: **[E]** measured/read in this lane · **[C]** local code/doc ·
> **[P]** proposal/judgment (not a fact nor a measurement).
> No PII, no secret, no real handle — only placeholders.
>
> **Post-`p4-relay`/`p4-core` update (2026-12-15, @ `8304a9c`/`00ddb3e`):** the
> `protocol_send` gate in the relay dispatch and B10 in the stream **were closed in the relay**
> ([`FLARE-AUDIT-TUNNEL.md`](../FLARE-AUDIT-TUNNEL.md) §8; [`SECURITY.md`](../SECURITY.md) §8.4); the
> `p4-core` (`00ddb3e`, §8.8) also closed the gate in the driver (`GuardedTabDriver::protocol_send`/
> `check_paused`) and in the `check_lease` of the nested `execute`, renewed the expired capability in
> `Paused` (`view:"renewed"`/`token_renewed`, OOB supersede, pause deadline untouched) and
> reconciled the audit trails. The body below preserves the state in which the research was
> written; where it says "B10 not wired"/"raw gate pending", read **closed** (dispatch +
> driver/seam), with the remaining caveats: the real `execute` is not linked in the relay tests
> (`check_lease` seam proven), `foreground`/`bringToFront` do not go through `check_lease`,
> HMAC key/replay in memory, no external audit sink/single-host journal, and
> WebRTC/QUIC only ADR-2 remain open.

## 1. Preserved decision (operator research note)

Three statements structure everything below; this note preserves them and only verifies/refines them:

1. **Bridge role = human exception queue, not remote desktop.**
   Lean automated control; the panel exists only for human blockers
   (CAPTCHA challenges/sliders, sensitive secret/TOTP approvals).
   It must **not** become a continuous stream of all tabs nor a permanent supervision console.
2. **Handoff to the main browser via extension, on demand.**
   When the operator wants to see/navigate with human comfort, viewing/control
   goes to the user's conventional browser with the extension (`v0.4.0` in the operator note;
   real identity in the repo: §2.1).
3. **Warning against human supervision in large automations.**
   Full broadcast/supervision is **not recommended for massive automations**:
   I/O/stream bottleneck, state contamination and loss of isolation.
   Automation at scale runs background/headless; the human steps in for one-off cases.

References cited by the operator note (evaluated in §3–§4, **none adopted**):
`@opencode/browse` (MCP + Chromium extension, groups/background, tab lending,
handoff on login/2FA); CDP/BiDi bridges in Rust `chromium-bridge`, `cdp-browser-lite`,
`rustenium`; extension↔native Rust binary bridge via Chrome Native Messaging
(stdio, 4-byte length + JSON; `chrome_native_messaging` / example
`ajnewlands/chrome-ext`) and `firefox_webdriver` (Rust client-server + event-driven
WebExtension over WebSocket, without polling).
Note criteria: responsibility boundary; handoff semantics
before/during/after; queue observability (origin + wait time:
one-off blocker × systemic failure). Each criterion becomes a spec/checklist in §5–§8.

## 2. Verification against the real repo

### 2.1 Extension versions and identity [C]/[E]

| Piece | Value measured in this lane | Source |
|---|---|---|
| Rust workspace | `0.4.0` | `rust/Cargo.toml:21` (`[workspace.package] version`) |
| Root npm/TS package | name `rowser`, `0.4.0` | `package.json:3-4` |
| Extension (manifest) | name **`OpenCode Browse`**, `version: 0.4.0`, MV3, `minimum_chrome_version: 125` | `public/manifest.json:2-6` |
| Declared upstream base | `ephemeral-browse` fork with upstream `anomalyco/browse` **v0.4.0** merged | `docs/rowser/ARCHITECTURE.md:3` |
| Extension protocol | **v3** (`EXTENSION_PROTOCOL_VERSION = 3`, minimum = maximum) | `rust/crates/browse-relay/src/protocol.rs:17-18` |
| Default surface | 35 MCP tools, Rowser flag OFF intact | `HUMAN-CONTROL.md:6-8`, `INTEGRATION.md:58` |

**Honest corrections to the operator note:**

- The number `0.4.0` matches in all three places **[E]**, but the extension in the repo
  **is still called "OpenCode Browse"** — there was no rename to "Rowser extension"
  (same correction C1 as in [`RESEARCH-INTERVENTION-BRIDGE.md`](RESEARCH-INTERVENTION-BRIDGE.md) §3).
- I do **not** claim byte-for-byte parity with the published `@opencode/browse` package:
  this lane did not consult the upstream registry; what is locally verifiable is
  manifest `0.4.0` + declared v0.4.0 base merged **[C]**. "Same versions"
  ≠ "binaries identical to upstream" — the fork has its own `browse-*`/`rowser-*` crates.
- Protocol v3 ≠ version `0.4.0`: they are distinct axes (wire vs release).

### 2.2 What exists today (real primitives) [C]

| Primitive | Where | Role in the bridge |
|---|---|---|
| `browse-cdp` (own driver, browser-level) | `rust/crates/browse-cdp/` | Launch/process-per-Raptor (`launch_raptor`, `browser.rs:175`), deep CDP; it is **not** `chromium-bridge`/`cdp-browser-lite` |
| `browse-bidi` | `rust/crates/browse-bidi/` | Existing WebDriver BiDi (conformance), not `rustenium` |
| Protocol v3 extension + loopback HTTP/WS relay | `src/background/agent-relay/*`, `browse-relay/src/protocol.rs` | Operator browser tabs, groups (`tabs`/`tabGroups`), lending (`lent`), v3 pairing (`PAIRING_SCHEME`, ECDH+HMAC in `pairing.rs`) |
| `handoff` (extension) | `browse-relay/src/tools.rs:600` | Pause on a lent tab with a message to the user (login/2FA in the main browser) |
| `request_flare` | relay, via current `handoff` | CAPTCHA/Flare pause with an internal token (`INTEGRATION.md:321`) |
| `human_control` | `browse-relay/src/human_control.rs`, behind the flag | Native takeover **only on a Raptor tab**: `request/take_over/release/status`; OOB token (§6) |
| `rowser-stream` (`HumanControl`, `GatedTab`) | `rust/crates/rowser-stream/src/{state,gate,server}.rs` | Single-use lease, WS/JPEG loopback, crop, metadata-only audit |
| `rowser-vault` + `vault_fill`/`vault_totp` | `rust/crates/rowser-vault/`, `browse-page` | Blind fill `vault://…`, single-use TOTP RFC 6238, zeroized `SecretValue` |
| `spawn_raptor`/`hunt`/`destroy_raptor` | relay + `browse-cdp` | Autonomous headless execution per process (§5a) |
| Crates in the workspace | 15 directories under `rust/crates/*` (14 `browse-*`/`rowser-*` + `browse`) | `members = ["crates/*"]`, `rust/Cargo.toml:3` |

### 2.3 What does **not** exist today [E]/[C]

| Note/concept claim | Reality | refs |
|---|---|---|
| Native Messaging extension↔Rust | **Not used.** Manifest without the `nativeMessaging` permission; no `connectNative`/`nativeMessaging` in `src/`/`rust/crates/` (grep empty, §References/Method) | `public/manifest.json:29-42` |
| Crates `chromium-bridge`, `cdp-browser-lite`, `rustenium`, `firefox_webdriver`, `chrome_native_messaging` | **Absent** from the workspace and from `Cargo.lock` (grep by name = empty); not evaluated in [`RUST-ENGINES.md`](RUST-ENGINES.md) (which covers `chromiumoxide`/`chromey`/`thirtyfour`/`fantoccini` as protocol clients) | `rust/Cargo.toml`, `rust/Cargo.lock` |
| Redirect "full broadcast of all tabs → main browser" | **Gap C3** (operator decision): today it is takeover per Raptor/tab (`rowser-stream`) or a lent tab via the extension — there is no "all tabs" in one click | `RESEARCH-INTERVENTION-BRIDGE.md` §3-C3, §9 |
| Persistent bridge UI queue | No UI exists; lease/audit in memory, OOB token via hook/webhook (§6, §7) | `HUMAN-CONTROL.md` §13 |
| `Target.createBrowserContext` in the relay/extension | Refused by Chrome (`-32000 Not allowed`); isolation = process-per-Raptor | [`CDP-LIMITS.md`](CDP-LIMITS.md) §2–§4 |

## 3. Screening of the cited bridges (engines/protocols) [P]

Screening inherited from [`RUST-ENGINES.md`](RUST-ENGINES.md) §4 and
[`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md): **parity** (CDP/BiDi/AX/input on the
pinned Chromium), **license**, **cost** (build/CI/maintenance/supply), **no engine swap
without a trigger**, **P6-03 gate untouched** (`//content` only with 3 triggers +
1.5–2 FTE C++ + operator decision; `ROADMAP.md:25,243`). Without a local bench, no
promotion — same rule as "no new lib without trigger/ADR".

| Cited candidate | What it is [operator note] | Local verification [E] | Judgment by the screen [P] |
|---|---|---|---|
| `chromium-bridge` | Rust CLI over CDP (tabs/navigate/eval/AXTree/snapshots/network) | Outside the workspace/lock; no mention in `RUST-ENGINES.md` | Direct overlap with our own `browse-cdp` (browser-level, AX/`backendNodeId`, screencast). Swapping = rewrite with no engine gain; license/maintenance **not verified** in this lane. **Watchlist, not a dependency** |
| `cdp-browser-lite` | Chromium/Chrome instance lifecycle + tab multiplexing over CDP | Outside the workspace/lock | Multiplexing tabs into one process conflicts with the proven process-per-Raptor decision (profile/proxy/egress isolation, `CDP-LIMITS.md` §4). It would only make sense behind a spike with measured parity — **do not pursue** |
| `rustenium` | Rust WebDriver BiDi + CDP abstraction (Chrome/Firefox) | Outside the workspace/lock; `browse-bidi`/`browse-conformance` already exist | Useful only as a BiDi conformance reference; replacing a proven driver with a new abstraction violates "do not swap without a trigger". **Reference** |
| `firefox_webdriver` | Rust + WebExtension over event-driven WebSocket, without polling | Outside the workspace/lock; the relay already has `browse-relay/src/firefox.rs` + its own tests | Event-driven without polling aligns with the design (extension observes via events), but the cited client is not the current driver and Firefox is not a production target for phases 0–5. **Design reference** |
| `chrome_native_messaging` (+ `ajnewlands/chrome-ext`) | Rust service over stdio (length-prefix + JSON), multi-session queue/bus | Outside the lock; manifest without `nativeMessaging` | See §4: install cost per OS/manifest/updates with no proven gain over relay+pairing. **Do not adopt without trigger/ADR** |

None of the five changes the verdict of `RUST-ENGINES.md` §1.1 ("do not swap the
production engine now"): protocol clients do not reduce CDP tell nor RSS, and
control-plane/vault/lease remain our own code anyway **[P]**.

## 4. Native Messaging vs current local HTTP/WS relay [P]

| Dimension | Native Messaging (proposed) | Current relay [C] |
|---|---|---|
| Transport | native host stdio: 32-bit integer (native order) length + JSON per message; 1 host per extension | Loopback HTTP/WS + v3 pairing (short single-use code → ECDH → per-profile token, HMAC per nonce; `pairing.rs:19,97-131`) |
| Installation | **Host manifest per OS**: JSON file + (on Windows) registry key; paths vary per OS/user | Relay already installed/run by the CLI; the extension loads the pairing file — no OS registry |
| Updates | Native binary + manifest must be updated/reinstalled on each machine; downgrade/rollback is the installer's job | Updating relay/extension does not touch the OS registry |
| Authentication | `allowed_origins` in the manifest binds the extension, but **does not** replace session auth: any local process with the manifest… in practice any listed extension talks to the host; pairing/HMAC would have to be reinvented inside the native protocol | Pairing/HMAC already exists and is proven; `:19988`-style token out of scope for this note |
| Multi-session/queue | stdio host is 1 pipe per extension connection: multi-session queue/bus is **our design** to build and prove (the cited crate is framing, not the queue) | Relay already multiplexes sessions/tabs/Raptors with lease/audit |
| Attack surface | New binary listening as a privileged host from the extension's point of view; framing error = dead host; debugging/logs outside the relay | Loopback surface already audited (guardrails, read-only, B10 in `SECURITY.md`) |
| Firefox | Different manifest and semantics (needs the host written separately) | `firefox.rs` already handles the Firefox path in the relay |

**Recommendation [P]: do not adopt Native Messaging without trigger + ADR.**
Acceptable trigger = a measured relay limitation (e.g. latency/feedback that loopback
cannot sustain, or a distribution requirement that forbids a local port) **with a bench**
against the current relay on the same harness. Until then, the 4-byte + JSON framing is
a transport detail — and the product decision (§1.1) is precisely that
transport is an internal detail, never the surface. Adopting the crate without the trigger
would swap a proven pairing for an unproven per-OS installation.

## 5. Responsibility boundary (contract)

| | (a) Autonomous / headless execution | (b) Human exception queue | (c) Full human inspection (main browser) |
|---|---|---|---|
| **Who runs where** | Headless Raptor, 1 Chromium process per Raptor (`spawn_raptor`/`launch_raptor`, unique temporary `--user-data-dir` profile with 0700) | Same Raptor tab paused by lease; secrets via blind `vault_fill`/`vault_totp` | Operator browser via protocol v3 extension (lent tabs, groups) |
| **Surface** | Agent tools (`ax_snapshot`, `act`, navigation, `hunt`) | `request_flare`, `human_control`, `vault_totp`/`vault_fill` approvals (metadata/ref only), OOB token, B10 | `handoff` per lent tab + panel/extension; **no** promise of "all tabs" (gap C3) |
| **Isolation** | Process + profile + proxy/egress per Raptor; siblings do not pause | Lease per `(raptor_id, tab_id, origin)`; 1 non-terminal lease per key (`busy`) | Operator profile; **nothing** from the Raptor migrates here (§6) |
| **Secret on screen** | Never (value only in a zeroized `SecretValue`) | Never: approve = authorize single-use blind fill; code/seed/token never rendered | Never: revealed field ⇒ B10 blocks capture (§6) |
| **Scale** | It is the scale path (background) | One-off by design (1 active at a time in the concept UI) | One-off supervision; **not recommended for large automations** (§1.3) |
| **Implementation state** | Exists (phases 0–5) | Exists in the engine; the visual UI/queue is a concept (`RESEARCH-INTERVENTION-BRIDGE.md`) | Extension/lending exists; "full broadcast" redirect is **gap C3** |

Boundary rule [P]: (b) never becomes disguised (a) (the human does not trigger new
automation through the bridge) and (c) is never a prerequisite of (a)/(b) — dropping (c)
must not bring down any Raptor.

## 6. Handoff semantics — spec before/during/after

### 6.1 State machine (Raptor lease) [C]

```text
running → challenge_detected → handoff_requested → paused
        → human_active → verifying → resumed | failed | expired
```

Source: [`HUMAN-CONTROL.md`](../HUMAN-CONTROL.md) §2 (`rowser-stream/src/state.rs`).
`agent_paused=true` from `handoff_requested` to `verifying`. Transitions:
`begin_challenge` creates in `challenge_detected` (`busy` if there is already a non-terminal lease
on the same `(raptor_id, tab_id, origin)`); `take_over` emits `handoff_requested`+`paused`;
`authenticate`/`resume` → `human_active` with a rotating ticket; `release` →
`verifying`+`resumed` and revokes credentials; authoritative expiration timer (P1).

### 6.2 Before / during / after [C]+[P]

| Dimension | Before (agent drives) | During (human takes over) | After (hands back) |
|---|---|---|---|
| **Tab ownership** | Agent via `TabDriver`; siblings free | `GatedTab` refuses agent writes (`Refused("paused_for_human")`); the human injects into the **same driver** (`Input.dispatch*`), not via `GatedTab` | `release` revokes the challenge; `GatedTab` accepts again; old refs **must not** be reused (`act` revalidates the snapshot) |
| **Honest limit of the gate** | — | `GatedTab` covers the semantic `TabDriver` surface; the raw `protocol_send` path in the relay dispatch **is not yet closed by the lease** (H7-09 partial, `SECURITY.md` §8) — pause ≠ full sandbox | Closing the raw path is a prerequisite to promise "agent frozen" (§8) |
| **Credential** | None in transit | Token `rstr1.<payload>.<mac>` single-use HMAC, bound to `(kind, raptor, tab, origin, challenge, exp, jti)`; auth TTL default 60 s (clamp 1..300), resume 120 s | `release/revoke/fail/expire` revokes immediately; `jti` spent only on a good verify; >5 failures/10 s → `rate_limited` |
| **Token delivery** | — | **Out-of-band** (`take_pending_token`/webhook): never in output/audit/error/bridge DOM | No integrated panel today — known gap, do not work around it by exposing the token in the tool |
| **Cookies/profile** | Temporary Raptor profile (unique `--user-data-dir`) | **Nothing changes profile**: the human drives the pixels of the same tab/process. Cookies/storage belong to the Raptor profile, not the main browser | Nothing is exported automatically to the operator profile |
| **Main browser (extension)** | Operator's own tabs; the extension only lends a named tab (`lent`) when the agent opens/uses it | `handoff` (extension) shows a message on the lent tab; Raptor tab and lent tab are separate worlds | Lent tab goes back to the operator (lent ≠ closed); Raptor tab stays in the Raptor process |
| **Disconnection** | — | Default grace 5 s (clamp 10 ms..1 h): resume within it stays `human_active` with a new ticket; no resume → `failed/human_disconnected` + revocation | 2nd `auth` with an active controller → `busy` without spending the token; `resume` explicitly substitutes (`substituted`) |
| **Expiration/cancellation** | Default pause 600 s (clamp 1..3600; `request_flare` same) | Server timer expires → terminal `expired`; expired = **new request**, never "reactivate" the token | Terminal outcomes: `resumed`, `timeout`, `cancelled`, `failed/*`, `expired/*` per `HUMAN-CONTROL.md` §10 |
| **Secret/B10** | Blind single-use `vault_fill`/`vault_totp` (TOTP 30 s window) | Password `type=password` masked by the browser; **B10**: revealed field ⇒ zero snapshot/screenshot/recording/HAR/eval of the tab. B10 is a relay gate and is **not** wired in the crate stream — the integration must consult B10 before frame/record; pixels are not redacted | Secret never appears in audit/error/log at any of the three times |
| **Auditing** | `start` | `take_over`, `auth`, `resume_auth`, `auth_failed` | `release`, `revoke`, `fail`, `expire` — metadata only (§7) |

### 6.3 Explicitly **not supported** today [C]

- Moving a Raptor tab (process/profile/cookies/session) to the main browser,
  or vice versa. There is no cookie, storage, IndexedDB or session migration between
  the two worlds — "profile separation" is precisely the anti-contamination measure (§1.3).
- "Full broadcast of all tabs" in one button (gap C3): takeover per
  Raptor/tab exists (WS/JPEG loopback, no TLS) as does per-tab lending via the extension.
- Background tab screencast through the extension (0 frames without a visible tab,
  `CDP-LIMITS.md` §2) — continuous supervision of hidden tabs is not a viable path
  through the extension; it reinforces the scale warning.
- Persistent queue across restarts: lease/token/audit in memory (a restart loses the
  replay cache and leases; `HUMAN-CONTROL.md` §13).

## 7. Queue observability (metadata-only)

### 7.1 Proposed model [P] × real fields [C]

Target model per queue item: `process` (raptor/hunt), `context/session`,
`raptor_id`, `tab_id`, `origin`, `challenge_kind`, `enqueued_at`, `expires_at`,
`wait_ms`, `state`, `outcome` — **without** token, text, seed or value.

| Model field [P] | Real state [C] | Where |
|---|---|---|
| `raptor_id` / `tab_id` / `origin` / `challenge_kind` | ✅ `LeaseView`/`StatusEvent`/`AuditRecord` | `rowser-stream/src/state.rs:100-154` |
| `state` / `outcome` | ✅ lease enum + static outcome; events `start\|take_over\|auth\|resume_auth\|release\|revoke\|fail\|expire\|auth_failed` | `AuditRecord.event/outcome` |
| `enqueued_at` | ✅ `created_unix` (seconds) in the lease; `at_unix_ms` (ms) in flare | `LeaseView.created_unix`, `FlareEvent.at_unix_ms` |
| `expires_at` | ✅ `expires_unix` (seconds) | `LeaseView.expires_unix` |
| `session_id` / `hunt_id` | ⚠️ Partial: `hunt_id` in flare and in the vault; **absent** from the stream `AuditRecord` (= `(raptor,tab,origin,challenge)` is the key) | `rowser-flare/src/audit.rs:64-69`, `rowser-vault/src/audit.rs:168-177` |
| vault ids (P5-10) | ✅ `VaultAuditRecord`: closed event, `raptor/session/hunt/imprint`, truncated `tab_hash`/`jti_hash`, closed `reason` — **no timestamp** and no free field (by design) | `rowser-vault/src/audit.rs:1-13,168-177` |
| `wait_ms` (queue wait) | ❌ **Gap.** The existing `wait_ms()` is something else: timeout (env, default 15 s) waiting for the challenge to clear (`browse-page/src/challenge.rs:253-256`) — **do not reuse the name** for queue wait without distinguishing it | — |
| aging / queue depth | ❌ **Gap.** No pending counter nor oldest-age exposed; `human_control status` returns leases/audit, not queue aggregates | `browse-relay/src/human_control.rs:342-359` |
| "systemic blockage" alert | ❌ **Gap.** No threshold, no aggregation by origin/`challenge_kind`, no expiration rate | — |
| stream telemetry | ✅ `StreamMetrics {frames_sent, dropped_frames, coalesced_frames, status_dropped}` (server aggregate, not per lease) | `rowser-stream/src/server.rs:222-231` |
| `EventLog` (flare) | ✅ closed `FlareEvent`: `raptor_id`, `hunt_id?`, `origin?`, `ttl_seconds?`, kind→outcome, `at_unix_ms` | `rowser-flare/src/audit.rs:62-135` |

**Reading:** the metadata-only raw material already exists and is closed by design
(no field for a value — it cannot leak by accident via the API). What is missing is
**derivation**: `wait_ms = now − enqueued_at` per lease, depth/
oldest, and aggregation by `(origin, challenge_kind)` — all computable from
`LeaseView`+`AuditRecord` without a new sensitive field **[P]**.

### 7.2 Proposed thresholds (one-off × systemic) [P — calibrate with the operator]

None of the thresholds below is implemented; they are a starting point for a decision,
not an armed alarm:

| Signal | One-off (expected) | Systemic (suspect) |
|---|---|---|
| `wait_ms` of the oldest item | human challenge resolves in minutes | > e.g. 50% of the pause TTL (default 600 s) with a growing queue |
| Depth (non-terminal leases awaiting a human) | 1–few, from distinct Raptors | monotonic growth or concentration on one origin/`challenge_kind` |
| `expired`/`failed` rate | rare | repeated on the same origin (challenge not solvable through the current channel) |
| `dropped_frames`/`coalesced_frames` (stream) | sporadic under flood | sustained ⇒ I/O bottleneck of the human channel ⇒ reinforces §1.3 (do not scale supervision) |

## 8. Go/no-go checklist for a future implementation [P]

Implementing the visual bridge/queue only proceeds if **all** the "go" items are true;
any "no-go" keeps the current design (engine + `human_control` without UI):

- [ ] **C3 decision recorded**: the "all tabs" redirect is implemented or retired
      (banner out). Without a decision, the banner is born disabled/labeled as a gap.
- [ ] **Bridge auth defined**: who approves on behalf of which operator; OOB token
      delivery with a panel without leaking to output/log; `busy`/`substituted` preserved.
- [x] **Raw gate closed**: `protocol_send` (and relay write tools) refused
      during the lease — close H7-09 partial before promising "agent paused".
      > Post-`p4-relay` (`8304a9c`): closed **in dispatch** (`GatedTab::protocol_send`,
      > `protocol_driver`, minimal allowlist; test `protocol_send_gate`). Post-`p4-core`
      > (`00ddb3e`): also closed in `GuardedTabDriver::protocol_send`/`check_paused` and in
      > `RelayBrowser::check_lease` of the nested `execute` (`nested_execute_gate` real Chrome).
      > Caveat: the real `execute` is not linked in the relay tests and `foreground`/`bringToFront`
      > do not go through `check_lease` (pre-existing, does not drive the page).
- [x] **B10 wired in the stream**: no capture with a revealed field; test with a visible password
      (done in lane `p4-relay`, `8304a9c`: `FrameGate` + `stream_b10` on real Chrome; Chrome's
      internal composition is not prevented, only the frame publication).
- [ ] **Minimal observability**: `wait_ms`/aging/depth derived from
      `LeaseView`+`AuditRecord` (no new sensitive field); §7.2 thresholds accepted
      or explicitly deferred by the operator.
- [ ] **Persistence decided**: in-memory queue/audit accepted (with restart loss
      documented) or a persistent design approved — without persisting token/value.
- [ ] **Native Messaging**: only with a measured trigger + ADR + bench vs relay (§4);
      no trigger = do not adopt (neither the crate nor any new lib from this document).
- [ ] **Cited engines/bridges**: no new dependency without a spike in the §3 screen
      (parity/license/cost) and the P6-03 gate respected — Phase 6 stays gated.
- [ ] **Extension rename** ("OpenCode Browse" → product name) decided
      separately; do not confuse it with the `0.4.0` version or with this document.
- [ ] **Scale**: §1.3 warning text present and not hideable wherever there is
      any supervision surface; no continuous stream as default.

## 9. Risks, limitations and pending operator decisions

### 9.1 Risks/limitations [C]/[P]

- **State contamination** if (c) is implemented as a profile bridge:
  mixing Raptor cookies/session with the operator profile destroys the
  proven isolation (process-per-Raptor) and the egress model. Spec §6
  forbids that migration precisely for this reason.
- **Supervision bottleneck**: a continuous stream of N Raptors multiplies
  frame I/O/CPU; `StreamMetrics` already counts drops — mass supervision
  degrades the intervention channel that should be one-off.
- **Agent not fully sandboxed during the lease** (raw gate pending) — risk of
  concurrent writes while the human drives, until the §8 item is closed.
  > Post-`p4-relay` (`8304a9c`): dispatch refuses page tools during the lease;
  > the residual risk is nested `execute` + `GuardedTabDriver` (core).
- **Restart loses in-memory leases/replay-cache/audit**; a persistent queue without
  a design leaks the risk of persisting what can never be persisted (token/value).
- **Cited crates not verified upstream in this lane** (license, maintenance,
  parity): any statement about them beyond "absent from the lock" is a hypothesis.

### 9.2 Pending decisions (inherits §9 of `RESEARCH-INTERVENTION-BRIDGE.md` + new ones)

1. **Extension rename** to a product name (today "OpenCode Browse", manifest `0.4.0`) — C1.
2. **Full broadcast redirect** (gap C3): implement or retire the banner.
3. **Tabs viewer** of all tabs on a single surface (scope/auth/streaming).
4. **Bridge auth** (who approves) + **OOB token delivery with a panel**.
5. **Persistent queue vs. memory** and audit retention.
6. **(new) Native Messaging**: trigger/ADR or archive the idea (§4).
7. **(new) Observability thresholds** (§7.2): calibrate one-off × systemic or
   accept operating without a derived alert.
8. **(new) Fate of the cited bridges** (§3): watchlist only, or a named one-off
   spike (with the screen) — default: watchlist.

## References

Local (not edited by this lane): [`RESEARCH-INTERVENTION-BRIDGE.md`](RESEARCH-INTERVENTION-BRIDGE.md),
[`PRODUCT-VISUAL.md`](../PRODUCT-VISUAL.md), [`HUMAN-CONTROL.md`](../HUMAN-CONTROL.md),
[`SECURITY.md`](../SECURITY.md), [`CDP-LIMITS.md`](CDP-LIMITS.md), [`INTEGRATION.md`](../INTEGRATION.md),
[`RUST-ENGINES.md`](RUST-ENGINES.md), [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md).

Method/verification of this lane [E]: reading of `rust/Cargo.toml`, `rust/Cargo.lock`,
`package.json`, `public/manifest.json`; grep for
`chromium-bridge|cdp-browser-lite|rustenium|firefox_webdriver|chrome_native_messaging|nativeMessaging|connectNative`
in `Cargo.toml`/`Cargo.lock`/`manifest.json`/`src/`/`rust/crates/` (empty);
structure of `AuditRecord`/`LeaseView`/`StatusEvent` (`rowser-stream/src/state.rs`),
`VaultAuditRecord` (`rowser-vault/src/audit.rs`), `FlareEvent`/`EventLog`
(`rowser-flare/src/audit.rs`), `StreamMetrics` (`rowser-stream/src/server.rs`),
`wait_ms()` (`browse-page/src/challenge.rs`), `EXTENSION_PROTOCOL_VERSION`
(`browse-relay/src/protocol.rs`) and the crates present in `rust/crates/`.
No external source was consulted for the cited crates — upstream absence
is a declared limitation, not evidence of quality (§9.1).

## Next step

The operator decides the §9.2 items (starting with gap C3 and the raw gate of §8);
only then prototype the visual queue on top of the existing `human_control`/`request_flare`/
`vault_fill`/`vault_totp`. Until then, this document is the boundary spec — not a promise of UI,
Native Messaging or a new engine.
