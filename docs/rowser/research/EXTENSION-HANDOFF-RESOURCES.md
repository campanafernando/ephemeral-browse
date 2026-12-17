# Extension hosts, human handoff and resource guardrails

> **Research/evidence note (2026-12-17).** Dated, not canonical; consolidated from seven read-only
> Front 2 lanes of the F11 research swarm, no code/config/protocol/deploy changed. Refs are relative
> to the repo root at `8999bc9` (code gate `9f14af6`). Canonical docs start at [`../README.md`](../README.md).
> Tags: **[E]** measured/verified · **[C]** code/test contract at `path:line` · **[P]** planning/
> arithmetic/estimate · **[H]** hypothesis/case reference. No metric was invented.
## 1. Problem and non-goals

Rowser has three independent browser control planes, and "browser support" means different things
in each. Framing rules: (1) **extension host support ≠ Raptor engine support** (a Chromium-family
browser can host the MV3 extension while Raptors stay Chrome/Chromium-only); (2) **handoff is
routing/visibility, not session transfer** (no tab, cookie jar or context moves into the human
profile); (3) **full visualization is an anti-pattern** (the human needs the *paused* Raptor; N
streams cost CPU/AX latency for no decision value). Non-goals: no protocol change, no new browser
claim, no profile migration in the pilot, no CEF work, no implementation.
## 2. Preserved product state

Not re-litigated here. Pilot **0.0.1** · acceptance = **operator** · **no GA** · **35/36 OFF**,
**46/47 ON** · protocol **v3** · **§12-6 open** · **M3 open** · **Railway kept for now**.
Anti-claims this note must never break: UI client **spec only**; profile copy **crate only, not
wired**; `resolve_before_flare` **wiring absent** (OTP real mailbox = handoff); CEF **AX
Unsupported**; capability/lease enforcement **opt-in**; B10 is a capture guard, **not pixel
redaction**.
## 3. Control planes per family

| Family | Examples | Control plane | Discovery / pairing | Handoff surface | Stream |
|---|---|---|---|---|---|
| Chromium | Chrome, Brave, Edge, Vivaldi | MV3 extension + `chrome.debugger` per tab, protocol v3 | Extension dials `ws://host:port/extension`; pairing v3 (ECDH + HMAC proofs) | `pageStatus.set` card + notification + toolbar | Extension screencast + flare |
| Raptor (headless Chromium) | launched by relay | Direct loopback CDP (`--remote-debugging-port=0`, `0700` temp profile) | Relay spawns it; `driver:cdp:<raptor_id>` | In-tab card; `request_flare` lease | `rowser-stream` WS/JPEG |
| Firefox family | Firefox, Dev Edition, Nightly, Zen | Direct WebDriver BiDi (`browse-bidi`) | `profiles.ini` + profile lock + `WebDriverBiDiServer.json` → loopback `/session`; `MAX_DRIVERS = 8` | In-page `handoff_card` (isolated world) | None today (screenshot polling only) |
| CEF / `//content` | gated | none | none | none | none |

Invariants [C]: one relay; one extension per browser profile; one BiDi session per Firefox browser
(relay is the sole client and calls `session.end`); direct drivers loopback-only unless
`OPENCODE_BROWSER_ALLOW_REMOTE_DRIVERS=1`.

Firefox is already a real driver: launch/attach, dedicated or real profile, discovery, single
session, tab tools through the same `TabDriver` seam, and real-Firefox tests (minimum Firefox 129,
verified 159, conformance pin 160.0.1) [E]. The Chromium extension cannot be reused there:
`chrome.debugger` is not implemented in Firefox (bug 1316741), no `background.service_worker`, no
Firefox extension/native host/AMO identity exists in the tree [E]/[C]. Known BiDi gaps [C]: no
flare/human-control stream, no AX tree (`ax_snapshot`/`act` are CDP-only), no PDF, no `interrupt`,
no touch/media emulation, no screencast (recording polls screenshots, `MAX_COLLECTED` 25 MB);
headless handoff has no visible surface.
## 4. Extension ↔ relay bridge
### 4.1 Current v3 contract (shipped) [C]

- Transport: one hyper HTTP/1 listener on loopback; extension dials `ws://<host>:<port>/extension`.
  Port 19988 default, fallbacks 19990–19997, **19989 reserved** for Browser Control. WS origin
  allowlist (unpacked + store + `OPENCODE_BROWSER_EXTENSION_ORIGINS`); Host header checked for local
  peers; only `/extension` routed for non-local peers (`install --remote` binds `0.0.0.0`).
- Protocol **3**, minimum **3**, both sides; capabilities `tab-release`, `tab-windows`, `keep-open`,
  `tab-pages`, `net-quiet`; TS↔Rust parity enforced by `scripts/release-check.ts`.
- Pairing: 8-char Crockford code (40 bits), PBKDF2-SHA256 100k, single-use, 10 min TTL (60 min
  bundled), ≤5 pending, discarded after 5 wrong attempts; ephemeral P-256 ECDH; token 32 random
  bytes (43 base64url) proven by HMAC over fresh nonces bound to `127.0.0.1:<port>/extension`; the
  token never travels on the wire.
- Bridge bounds: pre-auth 64 KiB / 10 s; post-auth 256 MiB relay / 255 MiB extension; outbound
  `mpsc` 256; command 30 s (15–300), ping 10 s, debugger 60 s, `awaitPromise` 300 s.
- MV3 lifecycle: SW terminated after 30 s idle; WS activity resets (Chrome 116+), active debugger
  keeps it alive (118+), alarm min 30 s (120+), `connectNative` keeps it alive (105+). Rowser
  answers with a 20 s `pong`, a 30 s reconnect alarm, jittered backoff (500 ms base, 15 s cap),
  storage-backed state and `DebuggerHub.restore()`.
### 4.2 Bridge alternatives [E]/[P]

| Dimension | (A) Native Messaging stdio host | (B) Loopback WS relay — **current** | (C) Debugger/CDP role |
|---|---|---|---|
| Payload ceiling | 1 MB host→Chrome, 64 MiB Chrome→host (would cap 255 MiB replies unless chunked) | 256 MiB relay / 255 MiB extension | bounded by bridge |
| Process model / remote | host is a Chrome child, one per port; remote browser not directly supported | relay is an independent singleton; survives restarts; `install --remote` supported | inside extension; same as B |
| Security / packaging | `nativeMessaging` permission, per-OS host manifest, no listening socket | loopback port + origin allowlist + HMAC pairing + bearer token; no packaging | `debugger` infobar, enterprise policy; no packaging |

Judgment: **keep (B)** for protocol v3. (A) is a trigger-gated alternative, not an upgrade: it
would need a protocol bump (the endpoint string is part of every proof), chunking, host-manifest
installers and a lifecycle decision (relay-as-host vs host-as-shim). (C) is the control substrate
the bridge carries, not an alternative to it. This matches the recorded decision "do not adopt
without trigger + ADR" ([`RESEARCH-BRIDGE-ARCHITECTURE.md`](RESEARCH-BRIDGE-ARCHITECTURE.md)).
### 4.3 Protocol v3 compatibility and rename rules [C]/[P]

Three independent version axes: product/release `0.4.0`; extension protocol `3`/min `3`; pairing
context `opencode-browser-pairing-v3` (legacy v2 context for the old 32-char shared code). A
product rename stays compatible with v3 **only if**: (1) the pairing context is preserved or
dual-accepted during a transition; (2) the endpoint binding `127.0.0.1:<port>/extension` is
preserved (a transport change → protocol v4); (3) the store item is not replaced (new listing =
migration; unpacked `afeaf…` and store `mfnic…` ids are contractual); (4) persisted storage keys
(`agentRelay*`) are migrated; (5) the 78 distinct `OPENCODE_BROWSER_*` env names keep working or get
an operational migration. No MV3 permission is part of the wire protocol, so adding/removing one
does not bump v3.
## 5. Browser-family support matrix and claim tiers

Claim tiers [P] on [E]/[C]/[H] evidence:

- **Chrome — Tier 1, the only measured family.** `CDP-LIMITS.md` harness is Chrome 159; debugger
  allowlist, warning infobar, flat sessions (Chrome 125+), enterprise `runtime_blocked_hosts` and
  `DeveloperToolsAvailability` are documented [E]; manifest floor `minimum_chrome_version: 125`
  [C] `public/manifest.json`.
- **Edge — Tier 2 candidate first.** Microsoft documents API compatibility including `debugger`,
  `tabGroups`, `scripting`, `storage`, `notifications` [E], and the manifest meets the port
  preconditions (no `update_url`, no "Chrome" in name/description) [C]. Open: whether pairing
  accepts the **Edge-catalog extension id** (different identifier domain from CWS `mfnic…`) or
  Edge ships unpacked/sideload-only [H].
- **Brave — Tier 2 candidate second, scoped claim.** CWS install works and Brave states MV3
  extensions "will work just as in Chrome" [E]; but **Shields is default-on** (blocking, ephemeral
  partitioned storage, fingerprint randomization), so the agent sees a different page than in
  Chrome; per-site Shields-down is an operator action [E]/[P]. Never instruct an agent to work
  around Shields.
- **Vivaldi — Tier 3 experimental.** Code carries two quirks (loading-tab attach never answers;
  `about:blank#` crash shared with Chrome) [C]; brand falls back to `"Chrome"` [C]
  `src/background/agent-relay/wire.ts`; whether the 125 floor maps to equivalent capabilities is
  **unknown** [H].
- **Raptor engine stays Chrome/Chromium-only.** Brave/Edge/Vivaldi binaries are not in the default
  search list [C] `rust/crates/browse-cdp/src/browser.rs`; using them via `OPENCODE_BROWSER_CHROME`
  is unmeasured and (Brave) would import Shields into every Raptor [H]/[P].

Cross-family truths: tab-session refusal semantics travel with Chromium, not the brand; enterprise
policies can kill both planes independently (`ExtensionSettings.runtime_blocked_hosts`,
`blocked_permissions:["debugger"]`, `DeveloperToolsAvailability=2`, `RemoteDebuggingAllowed=0`).

**Smoke checklist before any tier claim** [P] (disposable profile, record version + Chromium
milestone): install unpacked and store build, pair, record brand/milestone; attach/navigate probes
(`about:blank#x` crash, loading-tab Vivaldi, two tabs, second debugger refusal); flat-session OOPIF,
screencast active vs background, SW idle/restart recovery, `tabGroups`, notifications; enterprise
policies (`runtime_blocked_hosts`, `blocked_permissions:["debugger"]`,
`DeveloperToolsAvailability=2`, `RemoteDebuggingAllowed=0`) → typed failures, no fallback;
per-family extras (Brave Shields diff, Edge catalog id, Vivaldi milestone, `file://` wording).
## 6. Selective handoff
### 6.1 Routing, not transfer; the visibility gap [C]

No code path moves a tab, cookie jar or browser context from a Raptor into the human profile:
`imprint_save` refuses extension/profile tabs, `imprint_clone` spawns new Raptors, and the extension
cannot create browser contexts (`Target.createBrowserContext` → `Not allowed`). "Only the needed tab
goes to the human" therefore means **exactly one tab is exposed** (view + input + metadata); the
session never moves. But a Raptor is headless, the card has no window, `request_flare` does not open
the StreamServer, the stream has no UI and is loopback-only, and the extension cannot see Raptor
tabs: a paused Raptor is effectively invisible to a remote human unless a local stream client is
attached. Entry points: `request_flare`/`handoff` on Raptor (card only), `human_control request`
(loopback WS + OOB token, no viewer UI), `handoff` on extension tab (**works today**), recovery
(`status`/`take_over`/`release`, agent-side only).
### 6.2 Channel model and isolation matrix [C]/[P]

| Channel | What crosses | Isolation kept | Works today | Work |
|---|---|---|---|---|
| **C1** card in the human's own tab | message + human's own input | human profile only | **yes** | none |
| **C2** stream viewer (HumanControl) | JPEG frames + input + metadata | **both**: human profile ↔ Raptor profile; real session kept | crate/relay only, loopback WS, no viewer | M–L |
| **C3** open origin in human browser (`tabs new`) | a URL | none (human profile) | primitive exists | S (policy/UX) |
| **C4** headed relaunch / profile migration | whole Raptor profile on a display | Raptor profile only | no | L |
| **C4b** profile copy | filesystem profile copy | Raptor profile (copy) | crate only, unwired | L |

Only **C2** keeps both isolations and the real session. C3 is the only channel working today with
zero new work but does not complete the Raptor's challenge (and breaks proxy `407` reachability).
C4/C4b are migrations with a much larger credential surface; the pilot should not ship migration
as "handoff".
### 6.3 No-collision keys and residual risks [C]

Keys that prevent collision: tab id `(browser_key, local_tab_id)` in `TabIdMap` (extension `<1e9`,
synthetic `≥1e9`, direct `≥3e9`); browser identity `driver:cdp:<raptor_id>` (unique process +
profile + proxy); lease `(raptor, tab, origin)` with one non-terminal lease and `busy` on a second;
controller by `challenge_id` (one controller, second auth `busy` without spending the token,
`resume` substitutes); capability full bind + `jti` (single-use, replay cache, rate limit, wrong
scope does not spend); secret registry `(raptor_id, tab_id)`; pause journal metadata-only `0600`.

Residual: crash leaves a temp profile; caches/leases/registry are memory-only (restart loses
resume); no per-person identity; two swarm tabs in the human profile collide by construction.
### 6.4 Target design: C2 viewer in two transport stages [P]

- **Stage 1 (same host):** extension page connects to the loopback WS; invitation (challenge id, ws
  url, one-time viewer code) arrives over the paired extension link. **Stage 2 (remote):** multiplex
  the stream over that WS (additive messages; one authenticated path, no new ingress) before TLS.
- Viewer: dedicated extension page/window (a side panel would need a new `sidePanel` permission),
  showing the **relay-attested origin**, challenge kind, short Raptor id, full-view toggle,
  **Return control** / **Cancel**, `aria-live`, crop by default. One active viewer per human,
  metadata-only FIFO queue; never auto-open N windows. A short-lived single-use **viewer grant** is
  delivered; `rstr1` stays in the relay. Input via the existing injector; no clipboard/upload/
  passkey in v1.
- Flow: challenge → `request_flare`/`human_control request` → Raptor scope + B10 pre-check → lease
  `challenge_detected` → `take_over` (capability OOB) → `handoff_requested → paused` → one
  `HandoffRoute{C2}` + `ViewerGrant` → viewer authenticates → `human_active` → stream registered →
  frames/input → human finishes → `verifying → resumed` → revoke/unregister → agent continues.
- Invariants: no route without a live lease; one route names exactly one tab; a capability verifies
  only its exact scope and a cross-scope attempt never spends the `jti`; no token/cookie/page text/
  typed text in any output/audit/journal/viewer URL; Raptor and human profiles never cross; one
  non-terminal lease per `(raptor, tab, origin)`; proxy credentials stay in the Raptor driver; B10
  gates every frame; teardown idempotent; journal metadata-only and reaped by deadline.

Data fragments (design only) [P]: `HandoffRoute {route_id, challenge_id, channel, reason, viewer?,
created_at, ended_at?, outcome?}`; `ViewerGrant {grant_id, challenge_id, link_key, window_id?,
capability:{kind:"viewer", exp_unix, jti_hash}, view:{mode, rect?, generation, image_scale},
ack_window: 8}`.
### 6.5 Failure, abort and recovery [C]/[P]

Human never connects or wrong capability: stays `paused`, rate limit 5/10 s, `take_over` renews
(pause may expire at 600 s). Viewer WS drop: `human_active` → 5 s grace → `failed`/
`human_disconnected`, resume within grace else re-request. Second operator gets `busy` without
spending the token; `resume` substitutes. Human release → `verifying → resumed`; pause timeout →
`expired`. Navigation to another origin is **not detected today**. Raptor crash/relay restart →
`cancelled`/lost state; temp profile may remain; journal reaps to deadline. B10 refuses frames;
popups/second tabs are not covered.
## 7. Handoff security: the trust boundary
### 7.1 Two topologies, never conflated [C]

**A. HumanControl takeover of a Raptor** (pixels only; Raptor process/profile isolated; `rstr1`
token; pause gate with `check_lease`) vs **B. legacy per-tab `handoff`/`request_flare` on a
human-browser tab** (the user's real profile; no `rstr1`; a card wait, not a lease). Moving a design
from A to B degrades guarantees: the human profile holds cookies, a password manager, passkeys and
other extensions. Token contract [C]: `rstr1` single-use HMAC, TTL 1–300 s (default 60), pause
timeout 600 s default (clamp 1–3600), >5 auth failures/10 s → `rate_limited`, 5 s disconnect grace,
out-of-band delivery only.
### 7.2 Threat catalogue summary [E]/[C]/[P]

| Group | Threat | What handoff must not weaken |
|---|---|---|
| Secrets / clipboard | secret reaches model/log; lands in human-profile DOM; paste/autofill | keep blind `vault://` path, `{hidden: N}`, registry scrub; **no `fill_secret`/`vault_fill`/`vault_totp` in a human-lent/active tab** (currently refused: lent tabs have `TabOptions::default()` → no allowed origins); forbid agent clipboard read/write, no secret copy buttons, no auto-paste |
| Egress / scope | proxy `407` credential; cookie/session leakage out of the human browser | `proxyRef` fail-closed, never inline; handoff must not reuse the Raptor proxy binding; cookies only for tab page hosts; never `ALLOW_ALL_*`; state the "lend = read/write consent for this tab/origin" scope |
| Origin / tokens | spoofing / TOCTOU / wrong tab; token leakage/replay | pause the tab during handoff (lease, not just a card); re-verify committed URL/origin on return; show origin in card/notification; lent tab has no allowlist today [H]; OOB-only `rstr1`, TTL clamps, single-use, rotation, revocation, rate limits, never in tool output/card/chat |
| Capture / audit | B10 violation; log leaks | no capture/recording/stream of the human's manual phase beyond B10; never claim pixel redaction; metadata-only closed fields in every handoff event/journal; `jti_hash` is correlation, never auth |
| Consent / revoke / abuse | consent bypass / social engineering; kill switch; rate limits | explicit per-tab consent; fixed anti-phishing copy + origin; template the agent-supplied message; one revoke path covering lease + token + pending UI + notification; global stop = toolbar take-back + extension disconnect + relay release/destroy; per-tab/per-human handoff rate limit and card frequency cap |
| Surface | CSP / integrity | keep MV3 default CSP, no remote code/`unsafe-eval`, card via `textContent` + closed shadow root, minimal permissions |
### 7.3 Requirements checklist: existing vs new [E]/[C]/[P]

- **Existing (verified):** per-tab consent by click and card; Raptor-only `human_control`
  (`raptor_id`/`origin` from the tab); secrets need a non-empty exact-origin allowlist, human-lent
  tabs fail closed; navigation allowlist on agent tabs and handoff reattach; no clipboard tools;
  closed audit fields; immediate release/revoke/expire, `destroy_raptor` cancels leases, toolbar
  take-back, token rate limit, TTL clamps; MV3 default CSP.
- **New (handoff spec):** origin + fixed anti-phishing line and templated message; explicit scope
  `{tab, raptor_id?, origin, challenge_kind, timeoutSeconds}` with overlap refused; "no secret fill
  into a human-lent tab" rule plus test; origin allowlist on lend; no clipboard/auto-paste/autofill;
  B10 on the captured human tab; metadata-only audit shape; one kill-switch matrix for A and B;
  per-tab/per-human rate limit and card frequency cap; durable journal; CSP for any future web UI.
### 7.4 Contracts that must not regress [E]

[`../SECURITY.md`](../SECURITY.md) §1–§5, §8; [`../VAULT-AUDIT.md`](../VAULT-AUDIT.md) G1–G7;
[`../FLARE-AUDIT-TUNNEL.md`](../FLARE-AUDIT-TUNNEL.md) §8.2–§8.8;
[`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) §5; [`OPENCODE-DECOUPLING.md`](OPENCODE-DECOUPLING.md)
§4.1; [`../OTP.md`](../OTP.md) (real mailbox = human gate). Delivered-but-open stays open: capability
enforcement default off, lease advisory, B10 a capture guard, registry memory-only, `execute` P0-R3
qualified, `foreground`/`bringToFront` bypass `check_lease` [E].
## 8. Resource alerts and guardrails
### 8.1 Measured anchors (the only numbers this design may use)

| Anchor | Value | Tag |
|---|---|---|
| Host cgroup | 8 GB memory guard / 8 CPUs, shared `pids.max=1000` | [E]/[C] |
| Raptor PSS | p50 ~231–245 MB, p95 ~372–381 MB; ~153 tasks/Raptor | [C] |
| Measured safe concurrency | **4 Raptors** (waves 1/1 and 4/4 clean, 0 leftovers) | [C] |
| Arithmetic pid ceiling | ~6 (`1000 ÷ 153`), **not** a capacity number | [C]/[P] |
| Wave-6 failure | **2/6** Raptors failed at sampled `pids.current 957/1000` (reproduced as 1/6) | [C] |
| Memory-only / planning capacity | 22 Raptors memory-only; 15 (8 GB) / 35 (16 GB) with 400 MB guard + 2 GB reserve; >100 never demonstrated | [C] |
| AX latency under contention | 741–868 ms p95 with **no** visualization running (M3 open) | [C] |
### 8.2 Four budgets, not one [C]

Raptor processes (pid cgroup binds first, memory second), human-browser tabs (same cgroup in this
deployment + the user's browser), live streams (capture + encode inside a Raptor + a rendering tab),
human attention (one active item). A single "swarm size" number would hide which budget is
saturated; alerts must name the budget.

Why full visualization is the anti-pattern [C]/[P]: every Raptor already costs ~153 tasks and
231–381 MB; 4 is measured safe and 6 already failed; N streams' cost on AX latency was never
measured [H]. Default: **exception-only**, zero or one live stream reused, never one per Raptor.
### 8.3 Objective signals available today [C]/[E]

In code: `PackLimiters::snapshot()` (`{active, waiting, peak, max}`),
`AdmissionController::snapshot()` (`{in_flight, waiters, peak, max_in_flight, max_waiters}`), relay
tab registry summaries, HumanControl lease states, `StreamMetrics`, tunnel registry (tests). On the
host but not read by the product: cgroup `pids.*`, `memory.*`, `cpu.max` (read only by tests);
`/proc` only in benches. Wiring gap: these snapshots are **not exposed by `status`** today
(`rust/crates/browse-relay/src/tools.rs` has no resources block).
### 8.4 Thresholds (condensed arithmetic on measured anchors) [P]

`SAFE=4`, `T=153`, `G=400 MB`, `R=2048 MB`. Levels: I info, W warn, C confirm, B block.

| ID | Trigger | Level |
|---|---|---|
| R1–R4 | `raptors.in_flight ≥ 1` / `= 4` / request sets 5 / sets ≥6 | I / W / C (default no) / B |
| R5/R6 | `pids_current ≥ pids_max − 2T` (≥694 @1000) / `≥ pids_max − T` (≥847) | W / B |
| R7/R8 | `mem_current ≥ mem_max − R − 2G` (≥5152 MB @8000) / `≥ mem_max − R − G` (≥5552) | W / B |
| R9/U1 | `loadavg_1m > cpu_max` / `raptors.waiters ≥ 1` | I (never a block) / I |
| T1–T3 | `tabs.agent ≥ 4` / opening `n>1` tabs at once / `tabs.agent ≥ 8` | W / C / B |
| T4–T6 | handoff pending + opening another tab / `tabs.lent ≥ 1` / handoff tab idle | W / I / I |
| S1–S3 | `streams.live ≥ 2` / `≥ 4` / `≥ 1` with no pending handoff | W / B / C |
| H1/H2 | `handoffs.pending ≥ 2` / active lease <60 s remaining | I / W |

Aggregation: any B wins, else C, else W, else I; each budget keeps its own level so copy can say
which resource is tight.
### 8.5 Guardrail matrix, snapshot and batch gate [P]

- G1 hunt concurrency (accept ≤4, confirm 5, refuse ≥6) · G2 global Raptor budget · G3 pid
  pressure · G4 memory pressure · G5 human tab count (warn ≥4, refuse ≥8) · G6 batch tab opening ·
  G7 live streams (0–1 default, 2–3 confirm, refuse ≥4) · G8 exception-only view · G9 handoff queue
  (one active) · G10 display honesty (`unknown` when telemetry absent) · G11 idle-cleanup
  visibility · G12 operator override via relay env only
  (`OPENCODE_BROWSER_HUNT_MAX_RAPTORS|MAX_INFLIGHT|MAX_QUEUE`, `OPENCODE_BROWSER_IDLE_TAB_TTL_MS`).
- Resources snapshot (metadata-only): `resources {raptors, contexts, cdp, tabs, streams, handoffs,
  host, levels[]}` with counts/closed enums, `source` per number, missing = `null` + `"unknown"`
  (never 0), `level ∈ ok|info|warn|confirm|block|unknown`. Batch gate: typed refusal
  `{code:"batch_confirmation_required", requested: n, cap: 8, alternative:"one_target_tab"}`;
  re-ask with `confirm:{tabs:n}`; never split silently, never open in background.
- Configuration finding [C]/[P]: the code default `MAX_HUNT_INFLIGHT = 8` is above the measured
  safe 4; recommended operator setting on this host class: `OPENCODE_BROWSER_HUNT_MAX_INFLIGHT=4`.

Forbidden copy (never): `64 slots`, `65%`, `0m42s`, `0 Flares`, `Pack ready`, `>100 Raptors`,
`//content`, "GA", any aggregate-progress percentage [C] [`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md),
[`../V1-UI-UX.md`](../V1-UI-UX.md).
## 9. Imprint and profile-copy limits
### 9.1 Imprint [C]/[E]

Capture (direct Raptor tab only): cookies (CHIPS-aware, expired dropped, optional origin filter) +
localStorage/sessionStorage from the isolated world; snapshot `{version, origins, cookies,
local_storage, session_storage, capture}` with `indexedDB {included:false,
reason:"not_implemented", explicit_partial:true}` and `partial:true` always. ChaCha20-Poly1305,
random nonce, AAD `{imprint_id}|{origin}|1` (+ metadata digest); envelope holds ciphertext + sha256 +
metadata only, validated fail-closed. Store memory-only unless `OPENCODE_BROWSER_IMPRINT_KEY` is
set, then atomic `0600` files in a `0700` dir, 256-imprint cap. Caps: 8 MiB ciphertext, 10 000
entries, 2 MiB web-storage payload. Clone: fresh Raptor(s) per clone (own process/profile), cookies
before navigation, storage after load, caps/scope checked before spawn, best-effort verification,
1..8 clones.
### 9.2 Profile copy [C]/[E]

`copy_profile_dir_limited(src, dst, max_bytes)` copies a whole Chrome `user-data-dir` **with the
browser stopped**: fail-closed validation (no root symlink, no symlink/special file in the tree,
Chrome singleton locks refused and re-checked before rename, destination absent, no overlap), temp
dir `0700`/files `0600`, per-file + directory fsync, rename into place, streaming cap (default
2 GiB, configurable/`None`), depth 128, 64 KiB buffer; report only `{files, directories, bytes}`.
Measured: 9 tests pass; real-Chrome roundtrip 138 files/76 dirs/2 403 216 B and 137/76/1 492 532 B
with cookies + localStorage present after relaunch [E]. It is a filesystem snapshot, not a session
migration: no AEAD of its own, no manifest, no audit, no lifecycle.
### 9.3 Why it is not wired [E]/[C]

Needs a stopped browser the relay does not own (Raptor profiles are destroyed, not parked), has no
agreed tool surface, does not fit `imprint_clone` (whole credential directory vs injected cookies/
storage), has no owner-side lifecycle for the destination, and rests on a TOCTOU "stopped"
heuristic with unproven portability (same host/user, keyring, Windows/macOS unmeasured).
### 9.4 What handoff can and cannot promise [E]/[C]

Can: same live session on the same `TabDriver` (human sees the same page, per-tab pause, siblings
run); on Raptor tabs the HumanControl lease with `rstr1` OOB; on extension tabs the human's own lent
tab; a `0700` isolated Raptor profile. Cannot: any magic profile cloning or state transfer to the
human profile, IndexedDB/Cache/service-worker state, durability of the Raptor profile after the
session, cross-machine reuse without keyring material, silent partial success.

Pilot recommendation [E]/[P]: (1) default = stream via Flare (live takeover; the only path that
solves captcha/2FA/passkey without copying state); (2) fallback = open URL / lent extension tab;
(3) only when coverage suffices = imprint export/import with explicit limits; (4) **not in the
pilot** = profile copy (crate-only; if ever demanded: explicit tool, stopped browser, same
host/user, decided cap, count-only audit, deletion owner; never inside `imprint_clone` or handoff).
## 10. Implemented vs needed

| Area | Implemented today [E]/[C] | Needed next [P] | Gate |
|---|---|---|---|
| Chromium bridge (v3, pairing, WS, MV3 lifecycle) + Chrome host | yes, measured (Tier 1) | keep; rename migration rules only if the product renames | operator |
| Native Messaging | no (trigger-gated) | ADR + bench + protocol v4 if ever triggered | operator |
| Edge/Brave/Vivaldi extension host + Edge catalog id | vendor docs only / quirks; no id decision | per-family smoke (§5) before any tier claim; accept Edge id or document unpacked-only | **operator** |
| Firefox BiDi driver + flare-lite | driver yes, tested; flare-lite no | visual handoff for headless; AX/PDF/`interrupt`/media/touch parity; flare-lite design + measured fps/latency if a pilot gate exists | **operator** |
| Handoff C2 viewer + C3 URL fallback | stream crate + relay only, loopback, no UI; C3 primitive exists | viewer UI, grant delivery, remote transport; explicit confirmation + cap policy | **operator** |
| Profile copy / migration (C4/C4b) | crate only, unwired | suspend-keeping-profile lifecycle, headed mode, display | **operator** |
| Handoff pause gate (`check_lease`) | yes in relay/driver/nested execute | close `foreground`/`bringToFront` gap; real `execute` linked in relay tests | engineering |
| Capability/lease enforcement + kill switch | opt-in, advisory; separate mechanisms | operator decision on default; one documented matrix covering A and B | **operator** |
| Handoff card anti-phishing | origin in notification; agent free-text message | fixed warning line, templated message, origin in card | engineering |
| Resource snapshot + tab/stream caps | no `resources` block; no hard cap/batch gate | `resources` metadata block; caps G5–G7 + typed `batch_confirmation_required` | engineering |
| Admission default 8 vs safe 4 + OTP mailbox | code default 8; OTP crate-level, webhook unsigned | operator env `…MAX_INFLIGHT=4`; `resolve_before_flare` wiring (real mailbox stays handoff) | **operator** |
### 10.1 Operator decisions flagged by this consolidation

| # | Decision | Recommendation [P] |
|---|---|---|
| D-1/2 | Handoff viewer for Raptor tabs (C2/C1/C3) and viewer transport (extension-WS multiplex / TLS ingress) | C2 as target, C1 for extension tabs, C3 only with explicit confirmation; extension multiplex first (reuses pairing), measure before numbers |
| D-3/4/5 | Firefox headless handoff (visible-window / flare-lite / defer), variant scope, AX parity as gate | visible-window for pilot, flare-lite only with a pilot gate; operator picks variants (pin stays 160.0.1); AX is `Unsupported` today |
| D-6/7/8 | Edge support shape, Brave claim wording, Vivaldi tier | Decide Edge id vs unpacked-only before claiming; Brave scoped after smoke; keep Vivaldi experimental |
| D-9 | Managed-fleet story: documented policy page / out of pilot scope | out of pilot scope unless requested |
| D-10 | Capability/lease enforcement default: keep opt-in / turn on | operator decision; do not claim default-on |
| D-11 | Profile-copy product: wire or remove | keep crate-only for 0.0.1; decide later |
| D-12 | Admission default on this host class: code default 8 / env 4 | set `…MAX_INFLIGHT=4` |
| D-13 | Native Messaging: not now / ADR + bench | not now (no measured trigger) |
| D-14 | Remote extension plaintext `ws://` (`install --remote`): require `wss`/tailnet / accept | require an encrypted transport for remote pairing |
## 11. Open questions and evidence index
### 11.1 Highest-severity open questions

1. **Trust-domain jump Raptor → human profile**: lent tabs run with `TabOptions::default()` (no
   origin allowlist, open navigation) though secret fill fails closed. Require an allowlist? [H]
2. **Capability enforcement default off / lease advisory** [E]; the handoff spec must state it.
3. **Origin trust in a stream viewer**: pixels, no address bar, origin bound only at lease begin [H].
4. **Capability delivery to the human**: no product channel to the human's browser today
   (`take_pending_token` internal; webhook metadata-only) [C].
5. **Remote stream/auth**: loopback, no TLS; any exposure needs TLS + auth + operator identity [C].
6. **Fork drift**: Brave/Edge/Vivaldi Chromium bases differ; Chrome-159 refusals/keepalives are
   expected, not verified, per fork [H]. Mitigation: per-family smoke, never copy Chrome numbers.
7. Medium issues (broad permissions vs enterprise policies, B10 gaps, no single kill switch, lent
   tabs not counted by hunt admission, [P] caps, OTP webhook signature, …) are detailed in the
   source lane reports.

Non-security gates that stay open (do not misstate as solved): M3 (no 500 ms O2 pass), §12-6 (CEF
spike only, AX `Unsupported`), Railway kept for now, UI client spec only, workflow publishing
blocked by missing `workflow` scope [E].
### 11.2 Repo evidence (snapshot `8999bc9`; gate `9f14af6` = 1439 passed / 0 failed / 2 ignored, 14 real doc warnings)

- Bridge/extension: `public/manifest.json`; `src/agent-relay/protocol.ts`;
  `src/background/agent-relay/{agent-relay.ts,wire,handshake,discovery,commands,debugger}.ts`;
  `src/background/{debugger-hub,pairing,toolbar-notice,tab-cleanup}.ts`.
- Relay: `rust/crates/browse-relay/src/{protocol,pairing,handshake,serve,origins,link,port,browser,tools,rowse,human_control,presentation,handoff_card,extension,relay,tabs,guardrails,settings,domain,drivers,firefox}.rs`.
- Engine/other: `browse-bidi/src/{lib,transport,tab,capture}.rs` + `tests/firefox.rs`;
  `browse-cdp/src/browser.rs`; `browse-page/src/secret.rs`; `rowser-stream/src/{server,state,token}.rs`;
  `rowser-imprint/src/*`; `rowser-pack/src/{limits,admission}.rs`; `rowser-flare/src/journal.rs`.
- Repo docs: [`../ARCHITECTURE.md`](../ARCHITECTURE.md), [`../SECURITY.md`](../SECURITY.md),
  [`../HUMAN-CONTROL.md`](../HUMAN-CONTROL.md), [`../FLARE-AUDIT-TUNNEL.md`](../FLARE-AUDIT-TUNNEL.md),
  [`../VAULT-AUDIT.md`](../VAULT-AUDIT.md), [`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md),
  [`../LIMITATIONS.md`](../LIMITATIONS.md), [`../OTP.md`](../OTP.md), [`../IMPRINT.md`](../IMPRINT.md),
  [`../V1-UI-UX.md`](../V1-UI-UX.md), [`../MCP.md`](../MCP.md), [`../INTEGRATION.md`](../INTEGRATION.md),
  [`RESEARCH-BRIDGE-ARCHITECTURE.md`](RESEARCH-BRIDGE-ARCHITECTURE.md),
  [`CDP-LIMITS.md`](CDP-LIMITS.md), [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md).
### 11.3 External sources (all accessed 2026-12-17)

- Chrome: <https://developer.chrome.com/docs/extensions/develop/concepts/service-workers/lifecycle>,
  <https://developer.chrome.com/docs/extensions/develop/concepts/native-messaging>,
  <https://developer.chrome.com/docs/extensions/reference/api/debugger>,
  <https://developer.chrome.com/blog/debugger-enterprise-policy-restrictions>.
- Brave: <https://brave.com/learn/using-chrome-extensions-in-brave/>, <https://brave.com/shields/>.
  Edge: <https://learn.microsoft.com/en-us/microsoft-edge/extensions/developer-guide/api-support>.
  Vivaldi: <https://help.vivaldi.com/desktop/appearance-customization/extensions/>.
- Mozilla/Firefox: <https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/Chrome_incompatibilities>,
  <https://fxdx.dev/deprecating-cdp-support-in-firefox-embracing-the-future-with-webdriver-bidi/>,
  <https://w3c.github.io/webdriver-bidi/>, <https://firefox-source-docs.mozilla.org/remote/Security.html>.
