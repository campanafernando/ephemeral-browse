# UI + extension handoff: consolidated next step (Topics 4 and 5)

> **Status (2026-12-17, F14 Lane C): docs-only consolidation against base `83fea04`.** Current
> isolated full gate is recorded GREEN **1460 passed / 0 failed / 2 ignored**; pilot **0.0.1**,
> acceptance = operator, **no GA**, **§12-6 open**, **M3 open**, **Railway kept for now**,
> **35/36 OFF**, **46/47 ON**, protocol **v3**, no `//content`. The human surface today is a
> **hardened P0 static preview shell** at `/ui/`; **no data-bearing UI is implemented or
> authorized** (UI/UX-03, C13, Q2/OP-5, OP-6, OP-3, OP-4, OP-10, OP-13 remain operator gates).
> This lane changes no UI/extension/code and runs no browser.
>
> **Already delivered — not redone here:** F11 research [`research/FRONTEND-MINIMAL-TOUCH.md`](research/FRONTEND-MINIMAL-TOUCH.md)
> and [`research/EXTENSION-HANDOFF-RESOURCES.md`](research/EXTENSION-HANDOFF-RESOURCES.md);
> F12 P0 static shell + extension decoupling [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md);
> F13 UI/web hardening [`UI-WEB-READINESS.md`](UI-WEB-READINESS.md); e3 mobile prep
> [`MOBILE-PREP.md`](MOBILE-PREP.md). Topic 7 is specified in
> [`PUZZLE-HANDOFF-SPEC.md`](PUZZLE-HANDOFF-SPEC.md).
>
> **Tags:** **[E]** measured/verified in tree or docs · **[C]** code/test contract at `path:line` ·
> **[P]** proposal/planning/arithmetic. No metric is invented. Dossier Topics 4/5 (2026-12-16,
> no code access) are stale where noted in §7; current code/docs win.

## 1. Current `/ui/` P0 static shell (measured)

### 1.1 Routes, auth and headers [C]/[E]

- **Tokenless static branch** after loopback peer → Host → Fetch-Site and **before** Bearer:
  `/ui` GET/HEAD → `308` to `/ui/`; `/ui/` and `/ui/index.html` → embedded index (`no-cache`,
  strong quoted SHA-256 ETag); `/ui/assets/*` exact-match embedded table (`public,
  max-age=31536000, immutable`, fixed MIME); misses → existing JSON `404 not-found` (`no-store`,
  no SPA fallback); non-GET/HEAD falls through to Bearer; query strings do not change the route key
  (`rust/crates/browse-relay/src/ui.rs:25-103`; `rust/crates/browse-relay/src/serve.rs:544-586`;
  [`UI-WEB-READINESS.md:22-41`](UI-WEB-READINESS.md); [`research/FRONTEND-P0-STATIC-SHELL.md:72-86`](research/FRONTEND-P0-STATIC-SHELL.md)).
- **Exact CSP on every UI-branch response** (200/304/308/404, GET and HEAD): `default-src 'none';
  script-src 'self'; style-src 'self'; img-src 'self' blob:; connect-src 'self' ws://127.0.0.1:*;
  font-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`;
  plus `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY`;
  no `Set-Cookie`, no `Content-Encoding` (`rust/crates/browse-relay/src/ui.rs:25,99-103`;
  `rust/crates/browse-relay/tests/ui.rs:64,219`; [`UI-WEB-READINESS.md:29-41`](UI-WEB-READINESS.md)).
- **Embed is deterministic and fail-closed:** sorted SHA-256 table, no timestamps; source maps,
  pairing file, hidden paths, non-allowlisted extensions and symlinks (including a symlinked
  `ui-dist` root) fail closed; fallback `ui-fallback/index.html` embeds with a warning when
  `ui-dist` is absent (`rust/crates/browse-relay/build.rs`; [`UI-WEB-READINESS.md:42-46`](UI-WEB-READINESS.md)).
- **Security boundary:** Bearer token authorizes the full tool API and **never enters the page**
  (HTML/JS/URL/cookie); `/ui/*` serves static bytes only; data access from a browser UI is
  unsolved and blocked on Q2/OP-5 (`rust/crates/browse-relay/src/serve.rs:614-617`;
  [`research/FRONTEND-MINIMAL-TOUCH.md:114`](research/FRONTEND-MINIMAL-TOUCH.md)).

### 1.2 Shell source, IA and honest previews [C]/[E]

- **Shell:** `ui/index.html` (source), `ui/src/main.ts` (router), `ui/src/tokens.css` (official
  tokens copy), `ui/src/shell.css`, official swarm PNGs 16/32; Vite 8 config `vite.ui.config.ts`,
  build output `ui-dist/` (gitignored, consumed by `rust/crates/browse-relay/build.rs`) and
  embedded; `bun run build:ui`
  ([`research/FRONTEND-P0-STATIC-SHELL.md:44-48`](research/FRONTEND-P0-STATIC-SHELL.md)).
- **Four destinations, hash routes only:** `Handoff` (default), `Hunts`, `Vault`, `Settings`;
  unknown hash → Handoff; skip link `#main` keeps the view and focuses the main landmark; focus
  moves to the active heading; desktop slim sidebar, mobile bottom nav ≤720 px, 44 px targets,
  reduced motion, `prefers-reduced-motion`, hidden-until-scripted readability
  (`ui/index.html:12-24,43,58,75`; `ui/src/main.ts:8-33`; [`UI-WEB-READINESS.md:50-54`](UI-WEB-READINESS.md)).
- **No data, no actions, no persistence:** static row states; each view contains an
  `Example only — static, not live` preview with disabled buttons and visible reasons; fictional
  `vault://browser/example/*` refs; `[hidden: N characters]` only as the documented result
  placeholder; B10 and OTP-parked copy; no counters/bars/timers; no storage/cookies/service worker/
  network calls (`ui/index.html:24-102`; `ui/src/main.ts:1-4`;
  [`research/FRONTEND-P0-STATIC-SHELL.md:48-59`](research/FRONTEND-P0-STATIC-SHELL.md)).
- **Settings honesty:** records pilot limits (OTP parked, profile copy not wired, capability
  enforcement default OFF, replay in memory, lease fencing opt-in advisory, no live counters,
  loopback-only UI, no embedded content engine, no CAPTCHA solver), open operator decisions, planned
  setup scope (no Mode 1/2 managed runtime; Native Messaging trigger-gated idea only) and
  read-only `rowser doctor` (`ui/index.html:75-99`).

### 1.3 Measured budget and hardening delta [E]

`bun run build:ui` evidence (`UI-WEB-READINESS.md:72-88`):

| Metric | F12 | F13 hardened | Ceiling [P] (OP-3 unsigned) |
|---|---:|---:|---:|
| index | 8,163 B | **8,051 B** | ≤8 KiB (141 B headroom) |
| CSS | 7,474 B | 7,474 B | ≤32 KiB |
| JS | 473 B | 533 B | ≤200 KiB |
| icons (2 PNG) | 2,290 B | 2,290 B | ≤16 KiB |
| total raw | 18,400 B | **18,348 B** | ≤256 KiB |

- **Fixed in F13:** skip-link `#main` router bug; real post-build HTML minification; validator/embed
  parity (hidden paths, pairing case, symlinks, fail-closed); `X-Frame-Options: DENY`; focused
  contract tests (`rust/crates/browse-relay/tests/ui.rs` 13 pass with built and fallback embed;
  `bun test` focused UI 36 pass; `release:check` 0) [`UI-WEB-READINESS.md:48-70,90-106`](UI-WEB-READINESS.md).
- **Residuals:** browser/CSP-console/zero-request run, keyboard/viewport/dark/reduced-motion
  screenshots, contrast/axe, public HTTPS smoke and real release-binary smoke are **not proven**
  here; pre-UI JSON 403/503 responses do not carry UI headers; PWA/service worker conflicts with
  P0 CSP/no-persistence and C13 [`UI-WEB-READINESS.md:108-126`](UI-WEB-READINESS.md).

### 1.4 Tabs/context model: four different "tabs"

Do not conflate them [`research/FRONTEND-MINIMAL-TOUCH.md:122-133`](research/FRONTEND-MINIMAL-TOUCH.md):

| Name | Reality | Notes |
|---|---|---|
| T1 browser tab | real `tab_id` on a driver | extension tabs have `(browser_key, local_tab_id)`; Raptor tabs are per-process |
| T2 Raptor process | real `raptor_id` with own Chromium/profile | ~153 tasks, 231–381 MB PSS; 4 safe measured |
| T3 Hunt | real scheduler batch | provenance `hunt_id`; optional `tabGroups` label on extension tabs |
| T4 product view tab | prototype only | hash routes in P0; no SPA fallback |

`BrowserContext` grouping is **not realizable** on the human surface (process-per-Raptor; no
context pool in relay/extension). Honest hierarchy for the future data UI: L0 product view
(Hunt | Swarm | Handoff | Vault | Metrics, ≤5) → L1 Hunt (`hunt_id`) → L2 Raptor process
(`raptor_id`) → L3 Tab (`tab_id`) → L4 Lease/origin/challenge (queue item); **state is an
orthogonal facet**, not a level, so a card never moves under the cursor when its lease changes
bucket; regroup only at the edge [`research/FRONTEND-MINIMAL-TOUCH.md:122-135`](research/FRONTEND-MINIMAL-TOUCH.md).
Current P0 uses 4 destinations (`Handoff/Hunts/Vault/Settings`); the 5-item product nav remains
an OP-10/nav operator decision `ui/index.html:15-20`; [`V1-UI-UX.md:44-60`](V1-UI-UX.md).

## 2. Topic 4 consolidated: minimal-touch UI, tab organization, progressive disclosure

### 2.1 Minimal-touch budget and principles

- Thesis: **a small exception queue over metadata, not a cockpit, not a remote desktop, not a new
  service** [`research/FRONTEND-MINIMAL-TOUCH.md:46-48`](research/FRONTEND-MINIMAL-TOUCH.md).
- The ten [`V1-UI-UX.md:23-39`](V1-UI-UX.md) principles stay: calm by default, intent first, one
  active item, metadata only, no number without telemetry, exception queue not remote desktop,
  progressive disclosure, honest copy, accessible floor, one accent.
- Proposed budget [P]: 1 screen at rest ("Nothing waiting for you"), 0 mandatory interactions,
  ≤1 expanded card, ≤5 top-level destinations (+ Settings), ≤6 compact rows before overflow,
  exactly 1 notification per burst, ≤1 live crop [`research/FRONTEND-MINIMAL-TOUCH.md:48`](research/FRONTEND-MINIMAL-TOUCH.md).
- Stack recommendation (not reopened here): keep SolidJS 1.x + Vite 8 + Kobalte subset for
  extension status pages; no `@opencode/ui`; injected page card stays vanilla IIFE in a closed
  shadow root; P0 shell remains framework-free HTML/CSS; data-bearing shell when gates open reuses
  the same stack, never a second framework [`research/FRONTEND-MINIMAL-TOUCH.md:50-81`](research/FRONTEND-MINIMAL-TOUCH.md).
  OP-3 budget sign-off remains open.

### 2.2 Queue, buckets and calm screens [P based on C state]

- **Queue = derived read model** over existing lease fields (`challenge_id, raptor_id, tab_id,
  origin, challenge_kind, state, created_unix, expires_unix, outcome?`): depth = non-terminal
  count, wait = `now − created_unix`, urgency = `expires_unix` ascending, group = `raptor_id` (or
  `hunt_id` when provenance joined); no new engine field first. If derivation fails, new fields are
  an engine decision — do not reuse `wait_ms` [`research/FRONTEND-MINIMAL-TOUCH.md:135`](research/FRONTEND-MINIMAL-TOUCH.md).
- **Buckets:** Needs you (expanded, exactly one) = `handoff_requested`, `paused`, `human_active`,
  `verifying`; Waiting (compact) = `challenge_detected` or non-active queued states; Processing =
  transient on confirm, actions disabled; Done (recent, collapsed, never reactivate) = `resumed`,
  `failed`, `expired`. `running` is not a queue item; disconnect within grace stays in Needs you
  with a reconnecting banner; active pinned until terminal; promotion visible, no silent
  auto-advance beyond one; multi-operator shows "Another operator has this" from
  `busy`/`substituted` [`research/FRONTEND-MINIMAL-TOUCH.md:137-144`](research/FRONTEND-MINIMAL-TOUCH.md).
- **Calm/low-noise:** deterministic closed copy templates fed only by closed metadata (never page
  text, LLM free text or a value); no fake numbers/counters/progress; one notification per burst;
  expiry is never hidden by quiet hours; one critical break-silence near expiry with a closed
  reason; declared cap; operator policy decides knobs
  [`research/FRONTEND-MINIMAL-TOUCH.md:146-159`](research/FRONTEND-MINIMAL-TOUCH.md);
  [`V1-UI-UX.md:329-357`](V1-UI-UX.md). Existing webhook is unsigned plain HTTP (untrusted hint),
  so a UI must not treat it as authority [`research/FRONTEND-MINIMAL-TOUCH.md:159`](research/FRONTEND-MINIMAL-TOUCH.md).

### 2.3 Progressive disclosure and secret-safe surfaces

- **Tiers:** T0 always — plain state, closed challenge-kind label, origin `scheme://host`, scope,
  expiry (absolute + coarse remaining), `vault://` ref, B10 reason, "only this process is paused";
  T1 Details — ids, flow/step metadata, raw timestamps, outcome, audit lines, stream counters,
  loopback `ws_url`, PackLimits/ResourceSnapshot; T2 operator detail — hunt/session ids, proxy ref
  as text + "configured", imprint id, window/browser, last used; T3 **never** — secret value,
  TOTP/OTP code or seed, QR/setup key, takeover/resume/capability token, password cleartext, page
  text, detector signal, typed text, cookies, HAR, stored frames
  ([`research/FRONTEND-MINIMAL-TOUCH.md:146-155`](research/FRONTEND-MINIMAL-TOUCH.md)).
- **Mechanics:** native `<details>/<summary>`, one per card, no cross-item state, `aria-expanded`,
  no secret in accessible names, ids/hashes truncated; all server strings rendered as text nodes,
  never `innerHTML` with ref/origin/label data
  [`research/FRONTEND-MINIMAL-TOUCH.md:153-155,204`](research/FRONTEND-MINIMAL-TOUCH.md).
- **Secret cards (design):** blind fill approval = two-party authorization of one single-use
  server fill, never "paste/show this value"; `[hidden: N characters]` verbatim; consumed TOTP ref
  shows `totp.needs_replacement`; OTP parked until `resolve_before_flare` is wired; B10 shows
  "capture paused — password visible" not a frozen frame; no copy buttons for codes/secrets/tokens
  and no clipboard write on secret surfaces [`research/FRONTEND-MINIMAL-TOUCH.md:161-221`](research/FRONTEND-MINIMAL-TOUCH.md);
  [`V1-UI-UX.md:310-327`](V1-UI-UX.md). The P0 shell already previews these honestly as static
  examples (`ui/index.html:36-39,65-72`).

### 2.4 Contract with Flare / `rstr1` / WS / crop / doctor

- **Flare WS v1 [C]:** loopback `ws://127.0.0.1:<ephemeral>/`, no TLS/no Origin check; first
  frame `auth|resume` with token within 5 s; `auth_ok` returns `state` + `resume_token` +
  `resume_expires_unix`; one controller per lease; `busy` for a second `auth` without spending the
  token; `resume` replaces and old gets `substituted`; 5 s disconnect grace then
  `failed/human_disconnected`; `release` terminal → `verifying` → `resumed`; text status/error/pong
  and binary frames; error strings are static codes
  [`HUMAN-CONTROL.md:194-222`](HUMAN-CONTROL.md); [`research/FRONTEND-MINIMAL-TOUCH.md:223-266`](research/FRONTEND-MINIMAL-TOUCH.md).
- **Token delivery [C]:** `rstr1` single-use HMAC, TTL default 60 s (1..300), bound to kind/id/
  origin/challenge, OOB only (internal `take_pending_token` or metadata webhook); renewal on paused
  lease supersedes old token without moving pause deadline; **no product token panel/connector
  exists yet** (OP-6) `rust/crates/rowser-stream/src/token.rs:24-29`;
  `rust/crates/browse-relay/src/human_control.rs:464-468`;
  [`FLARE-AUDIT-TUNNEL.md:300-310`](FLARE-AUDIT-TUNNEL.md);
  [`research/FRONTEND-MINIMAL-TOUCH.md:327`](research/FRONTEND-MINIMAL-TOUCH.md).
- **Reconnect/recovery rules for a future client [P]:** resume ticket is a bearer credential —
  memory only, never persisted/logged/URL; adopt `state` + `resume_expires_unix`; reconnect only
  before expiry and while non-terminal; stop on `expired|revoked|substituted|rate_limited|busy` or
  terminal; discard `seq <= last` and never remap mid-drag; ack every displayed frame or accept
  coalescing; resync via `auth_ok.state` + future status (no WS snapshot request today; MCP
  `human_control status` exists); render metadata only
  [`research/FRONTEND-MINIMAL-TOUCH.md:266`](research/FRONTEND-MINIMAL-TOUCH.md).
  Known protocol gaps P-1..P-13 (resume ticket re-mint while connected, error-code drift, no frame
  replay/keyframe, missing WS Origin/TLS, StatusEvent no `seq`/flow fields, etc.) must be fixed or
  explicitly accepted before a UI client ships; OP-13 tracks them
  [`research/FRONTEND-MINIMAL-TOUCH.md:374-386`](research/FRONTEND-MINIMAL-TOUCH.md).
- **Crop/stream contract:** consume `FrameHeader` (`view, generation, crop, dpr, image_scale,
  stale, crop_source, capture_ms, age_ms`) and ack-driven mapping; crop-only default, full view
  explicit; freeze mapping during drag; B10 refusal shows "hidden for your security" and never
  pixels [`HUMAN-CONTROL.md:436-467`](HUMAN-CONTROL.md);
  [`research/FRONTEND-MINIMAL-TOUCH.md:254-260`](research/FRONTEND-MINIMAL-TOUCH.md);
  [`PUZZLE-HANDOFF-SPEC.md`](PUZZLE-HANDOFF-SPEC.md) §4.
- **Doctor contract [C]:** `rowser doctor [--json]` is read-only (version, profile, paths/
  permissions, Chrome, relay probe, extension/protocol, update config; writes nothing, never
  starts/stops relay or launches Chrome; exit 1 on failed check) [`LIMITATIONS.md:115-118`](LIMITATIONS.md);
  `ui/index.html:97-98`. A future data UI may show doctor output as metadata only; no secret value
  or config dump.
- **Data access without Bearer [C/P]:** unsolved and gated by Q2/OP-5: a scoped read-only session
  or extension-hosted page, never embedding the full Bearer token in the page
  [`research/FRONTEND-MINIMAL-TOUCH.md:114,364`](research/FRONTEND-MINIMAL-TOUCH.md). F12's
  read-only Rust-frontend exploration recommends: derive the read-only queue/resource projection
  in-process in the relay from existing `LeaseView` fields (no engine field), Phase 1 visible-only
  polling ≥5 s `no-store` with a scoped short-lived read-only session; SSE/WS and SSR only with a
  measured trigger + bench + ADR [`research/FRONTEND-P0-STATIC-SHELL.md:158-163`](research/FRONTEND-P0-STATIC-SHELL.md).
  No `resources` block exists in `status`/tools at base `83fea04` (verified absent in
  `rust/crates/browse-relay/src/tools.rs`, `rowse.rs`, `serve.rs`, `human_control.rs`).

## 3. Topic 5 consolidated: extension integration, selective handoff, resource guardrails

### 3.1 Control planes and browser-family matrix

- **Three independent planes** — extension host support ≠ Raptor engine support; handoff is
  routing/visibility, not session transfer; full visualization is an anti-pattern
  [`research/EXTENSION-HANDOFF-RESOURCES.md:10-16,27-32`](research/EXTENSION-HANDOFF-RESOURCES.md):

| Family | Control plane | Handoff surface | Stream |
|---|---|---|---|
| Chromium (Chrome, Brave, Edge, Vivaldi) | MV3 extension + `chrome.debugger` per tab, protocol v3, pairing v3 ECDH+HMAC | page-status card + notification + toolbar | extension screencast + flare |
| Raptor (headless Chromium) | direct loopback CDP per relay-spawned process | in-tab card; `request_flare`/HumanControl lease | `rowser-stream` loopback WS/JPEG |
| Firefox family | direct WebDriver BiDi (`browse-bidi`), profile discovery, single session, `MAX_DRIVERS=8` | in-page `handoff_card` isolated world | none today; screenshot polling only |
| CEF/`//content` | gated, no runtime | none | none |

- **Claim tiers [E/C/P]:**
  - **Chrome — Tier 1, only measured family.** `CDP-LIMITS.md` harness Chrome 159; manifest floor
    `minimum_chrome_version: 125` (`public/manifest.json:6`); Chrome 159 refusals/keepalives are
    expected, not verified per fork.
  - **Edge — Tier 2 candidate.** Vendor documents API compatibility and manifest meets port
    preconditions, but whether pairing accepts the Edge-catalog extension id or Edge is
    unpacked/sideload-only is open.
  - **Brave — Tier 2 scoped.** CWS install works; **Shields is default-on** (blocking, ephemeral
    partitioned storage, fingerprint randomization), so the agent sees a different page than in
    Chrome; per-site Shields-down is an operator action; never instruct an agent to work around
    Shields.
  - **Vivaldi — Tier 3 experimental.** Two code quirks (loading-tab attach never answers;
    `about:blank#` crash shared with Chrome); brand falls back to `"Chrome"`; milestone mapping
    unknown.
  - **Firefox — real driver, not extension host.** Minimum Firefox 129, verified 159, conformance
    pin 160.0.1; Chromium extension cannot be reused (`chrome.debugger` not implemented in
    Firefox, bug 1316741; no `background.service_worker`; no Firefox extension/native-host/AMO
    identity in tree). Known BiDi gaps: no flare/human-control stream, no AX tree
    (`ax_snapshot`/`act` CDP-only), no PDF, no `interrupt`, no touch/media emulation, no screencast
    (recording polls screenshots, `MAX_COLLECTED` 25 MB); headless handoff has no visible surface
    [`research/EXTENSION-HANDOFF-RESOURCES.md:38-45,53-63`](research/EXTENSION-HANDOFF-RESOURCES.md).
  - Smoke checklist before any tier claim is mandatory (install unpacked/store, pair, probe
    attach/navigate/loading-tab/two-tabs/second-debugger refusal, flat-session OOPIF, screencast
    active/background, SW idle/restart, `tabGroups`, notifications, enterprise policies, per-family
    extras) [`research/EXTENSION-HANDOFF-RESOURCES.md:119-125`](research/EXTENSION-HANDOFF-RESOURCES.md).
- **Raptor engine stays Chrome/Chromium-only;** Brave/Edge/Vivaldi binaries are not in the default
  search list and using them via env is unmeasured (Brave would import Shields into every Raptor)
  [`research/EXTENSION-HANDOFF-RESOURCES.md:111-117`](research/EXTENSION-HANDOFF-RESOURCES.md).

### 3.2 Extension ↔ relay bridge (current, protocol v3)

- **Transport [C]:** one loopback HTTP/1 listener; extension dials `ws://<host>:<port>/extension`
  (default 19988, fallbacks 19990–19997, **19989 reserved**); WS origin allowlist (unpacked/store/
  env) + Host check for local peers; non-local peers route only `/extension` (`install --remote`
  binds 0.0.0.0) `rust/crates/browse-relay/src/serve.rs:549-558`;
  [`research/EXTENSION-HANDOFF-RESOURCES.md:47-64`](research/EXTENSION-HANDOFF-RESOURCES.md).
- **Protocol v3:** min 3 both sides; capabilities `tab-release`, `tab-windows`, `keep-open`,
  `tab-pages`, `net-quiet`; TS↔Rust parity enforced by release-check
  (`src/agent-relay/protocol.ts:1-20`; `src/background/agent-relay/handshake.ts:256-261`;
  [`research/EXTENSION-HANDOFF-RESOURCES.md:53-64`](research/EXTENSION-HANDOFF-RESOURCES.md)).
- **Pairing [C]:** 8-char Crockford code (40 bits), PBKDF2-SHA256 100k, single-use, 10 min TTL
  (60 min bundled), ≤5 pending, discarded after 5 wrong attempts; ephemeral P-256 ECDH; 32-byte
  token (43 base64url) proven by HMAC over fresh nonces bound to `127.0.0.1:<port>/extension`;
  token never travels on the wire [`research/EXTENSION-HANDOFF-RESOURCES.md:55-58`](research/EXTENSION-HANDOFF-RESOURCES.md).
- **Bounds/lifecycle [C]:** pre-auth 64 KiB/10 s; post-auth 256 MiB relay / 255 MiB extension;
  outbound mpsc 256; command 30 s (15–300), ping 10 s, debugger 60 s, `awaitPromise` 300 s; MV3 SW
  terminates after 30 s idle, WS activity resets (Chrome 116+), active debugger keeps alive (118+),
  alarm min 30 s (120+), `connectNative` keeps alive (105+); Rowser answers 20 s `pong`, 30 s
  reconnect alarm, jittered backoff (500 ms base, 15 s cap), storage-backed state and
  `DebuggerHub.restore()` [`research/EXTENSION-HANDOFF-RESOURCES.md:59-64`](research/EXTENSION-HANDOFF-RESOURCES.md).
- **Native Messaging scope [P/C]:** stdio host has 1 MB host→Chrome / 64 MiB Chrome→host payload
  ceilings (would cap 255 MiB replies unless chunked), is one host per port, remote browser not
  directly supported, needs `nativeMessaging` permission/per-OS host manifests; judgment: **keep
  loopback WS (B) for protocol v3**; Native Messaging is a trigger-gated alternative requiring
  protocol v4, chunking, installers and lifecycle decision; no measured trigger now; do not adopt
  without trigger + ADR [`research/EXTENSION-HANDOFF-RESOURCES.md:65-77`](research/EXTENSION-HANDOFF-RESOURCES.md).
- **Rename/version rules [C]:** three axes — product `0.4.0`, extension protocol `3`, pairing
  context `opencode-browser-pairing-v3`; rename stays v3-compatible only if pairing context is
  preserved/dual-accepted, endpoint binding `127.0.0.1:<port>/extension` is preserved (transport
  change → protocol v4), store item ids are not replaced (unpacked/store ids contractual),
  persisted storage keys are migrated, and env names keep working or have an operational migration
  [`research/EXTENSION-HANDOFF-RESOURCES.md:78-88`](research/EXTENSION-HANDOFF-RESOURCES.md).
- **Extension UI decoupling [E]:** `@opencode/ui` removed from status pages; Rowser-owned
  components (`src/status/components/`) and tokens (`src/status/tokens.css`) built on
  Solid + Kobalte subset; `dist/` raw 536,248 → **319,236 B** (−40.5%); release zip 157,349 →
  **129,201 B** (−17.9%); manifest key/permissions/version and content script unchanged; status
  pages (`onboarding.html`, `settings.html`, toolbar notice, injected page-status card) are not the
  product console [`research/FRONTEND-P0-STATIC-SHELL.md:60-63,105-120`](research/FRONTEND-P0-STATIC-SHELL.md);
  `src/status/settings.tsx:1-6`; `src/background/index.ts:1-3`.
- **Manifest facts at base [C]:** MV3; name still "OpenCode Browse"; version 0.4.0; minimum Chrome
  125; key present; icons 16/32/192 swarm; options page `settings.html`; permissions `debugger,
  tabs, tabGroups, storage, alarms, webNavigation, webRequest, scripting, notifications`;
  `host_permissions <all_urls>` (`public/manifest.json:1-41`). Enterprise policies
  (`runtime_blocked_hosts`, `blocked_permissions:["debugger"]`, `DeveloperToolsAvailability=2`,
  `RemoteDebuggingAllowed=0`) can kill planes independently and must produce typed failures with
  no fallback [`research/EXTENSION-HANDOFF-RESOURCES.md:115-117`](research/EXTENSION-HANDOFF-RESOURCES.md).

### 3.3 Selective handoff per tab/context [C]/[P]

- **Routing, not transfer [C]:** no code moves a tab, cookie jar or browser context from a Raptor
  to the human profile (`imprint_save` refuses extension/profile tabs, `imprint_clone` spawns new
  Raptors, extension cannot create browser contexts). "Only the needed tab" means **exactly one
  tab is exposed** (view + input + metadata); session never moves. A paused Raptor is effectively
  invisible to a remote human today (headless card has no window; `request_flare` does not open
  `StreamServer`; stream has no UI and is loopback-only; extension cannot see Raptor tabs)
  [`research/EXTENSION-HANDOFF-RESOURCES.md:128-138`](research/EXTENSION-HANDOFF-RESOURCES.md).
- **Channels:** C1 card in the human's own tab (works today; profile-only), C2 stream viewer
  (only channel that keeps both isolations and the real session; crate/relay loopback WS only, no
  viewer), C3 open origin in human browser (`tabs new`; primitive exists but does not complete the
  Raptor challenge and breaks proxy 407 reachability), C4 headed relaunch, C4b profile copy
  (crate-only, unwired). Pilot recommendation: default = C2 live takeover; fallback = C3/lent
  extension tab only with explicit confirmation; Imprint export/import only when coverage suffices;
  profile copy not in pilot [`research/EXTENSION-HANDOFF-RESOURCES.md:139-163,333-345`](research/EXTENSION-HANDOFF-RESOURCES.md).
- **Target C2 viewer design [P]:** Stage 1 same-host extension page connects to loopback WS;
  invitation (challenge id, ws url, one-time viewer code) arrives over the paired extension link;
  Stage 2 remote multiplexes the stream over that WS (additive messages; one authenticated path,
  no new ingress) before TLS. Dedicated extension page/window (side panel would need a new
  `sidePanel` permission); shows relay-attested origin, challenge kind, short Raptor id,
  full-view toggle, Return control/Cancel, `aria-live`, crop by default; one active viewer per
  human; metadata-only FIFO queue; never auto-open N windows; short-lived single-use `ViewerGrant`;
  `rstr1` stays in the relay; input via existing injector; no clipboard/upload/passkey in v1;
  no route without a live lease; one route names exactly one tab; cross-scope attempt never
  spends `jti`; no token/cookie/page text/typed text in output/audit/journal/viewer URL; Raptor
  and human profiles never cross; one non-terminal lease per `(raptor, tab, origin)`; proxy
  credentials stay in Raptor driver; B10 gates every frame; teardown idempotent; journal
  metadata-only and reaped [`research/EXTENSION-HANDOFF-RESOURCES.md:164-188`](research/EXTENSION-HANDOFF-RESOURCES.md).
- **Current entry points [C]:** `request_flare` on a Raptor tab uses `run_flare` (HumanControl
  lease + in-tab card; does not open stream), legacy `run_handoff` only for non-Raptor/extension
  tab (`rust/crates/browse-relay/src/rowse.rs:2933-2998`); `human_control` tool accepts
  `request|take_over|release|status|apply` and only Raptor tabs from `spawn_raptor`
  (`rust/crates/browse-relay/src/human_control.rs:1554-1595`, `479-503`); extension-tab `handoff`
  works today (card + notification + toolbar); `human_control` view is loopback WS + OOB token,
  no viewer UI; recovery is agent-side only
  [`research/EXTENSION-HANDOFF-RESOURCES.md:131-138`](research/EXTENSION-HANDOFF-RESOURCES.md).
- **Trust boundary A vs B [C]:** A = HumanControl takeover of a Raptor (pixels only; Raptor
  process/profile isolated; `rstr1`; pause gate); B = legacy per-tab `handoff`/`request_flare` on
  a human-browser tab (user's real profile; no `rstr1`; card wait, not lease). Moving A→B degrades
  guarantees. Existing protections: per-tab consent, secrets require exact-origin allowlist,
  human-lent tabs fail closed for secret fill, no clipboard tools, closed audit, immediate revoke,
  toolbar take-back, MV3 CSP. New handoff requirements (not implemented): origin + fixed
  anti-phishing line + templated message, explicit scope with overlap refused, "no secret fill
  into human-lent tab" test, lend origin allowlist, B10 on captured human tab, one kill-switch
  matrix for A and B, per-tab/per-human rate limit and card frequency cap, durable journal, CSP
  for future web UI [`research/EXTENSION-HANDOFF-RESOURCES.md:198-237`](research/EXTENSION-HANDOFF-RESOURCES.md).
  Residuals: capability enforcement default off/advisory, `foreground`/`bringToFront` bypass
  `check_lease`, navigation to another origin not detected, two swarm tabs in human profile
  collide by construction [`research/EXTENSION-HANDOFF-RESOURCES.md:153-163,195-197,230-237`](research/EXTENSION-HANDOFF-RESOURCES.md).

### 3.4 Explicit RAM/process/resource alert and guardrails for parallel swarms [P]

**Measured anchors only (never invent numbers):**

| Anchor | Value | Class/source |
|---|---|---|
| Host cgroup | 8 GB memory guard / 8 CPUs, shared `pids.max=1000` | [E/C] [`EXTENSION-HANDOFF-RESOURCES.md:241-243`](research/EXTENSION-HANDOFF-RESOURCES.md) |
| Raptor PSS | p50 ~231–245 MB; p95 ~372–381 MB; ~153 tasks/Raptor | [C] [`CAPACITY-AND-TRUST.md:26-30`](CAPACITY-AND-TRUST.md) |
| Safely measured concurrency | **4 Raptors** (waves 1/1 and 4/4 clean, 0 leftovers) | [C] [`CAPACITY-AND-TRUST.md:36`](CAPACITY-AND-TRUST.md) |
| Wave-6 failure | **2/6** failed at sampled `pids.current 957/1000` (reproduced 1/6) | [C] [`CAPACITY-AND-TRUST.md:37`](CAPACITY-AND-TRUST.md) |
| Arithmetic pid ceiling | ~6 (`1000 ÷ 153`) — **not** a capacity number | [C]/[P] [`CAPACITY-AND-TRUST.md:37`](CAPACITY-AND-TRUST.md) |
| Memory-only / planning | 22 Raptors memory-only (8 GB); 15 (8 GB) / 35 (16 GB) with 400 MB guard + 2 GB reserve; >100 never demonstrated | [C]/[P] [`CAPACITY-AND-TRUST.md:38-39,197-206`](CAPACITY-AND-TRUST.md) |
| AX latency under contention | 741–868 ms p95 debug with no visualization running (M3 open) | [C] [`LIMITATIONS.md:53-60`](LIMITATIONS.md) |
| Admission default | code default 8/8/8; measured-safe 4; recommend operator `OPENCODE_BROWSER_HUNT_MAX_INFLIGHT=4` | [C]/[P] [`LIMITATIONS.md:26-29`](LIMITATIONS.md); [`research/CAPACITY-ADMISSION.md`](research/CAPACITY-ADMISSION.md); [`research/EXTENSION-HANDOFF-RESOURCES.md:298-299`](research/EXTENSION-HANDOFF-RESOURCES.md) |

**Four budgets, not one [C/P]:** Raptor processes (pid cgroup binds first, memory second),
human-browser tabs (same cgroup in this deployment + user's browser), live streams (capture +
encode inside Raptor + rendering tab), human attention (one active item). A single "swarm size"
number hides which budget is saturated; alerts must name the budget. Full visualization is the
anti-pattern: every Raptor already costs ~153 tasks and 231–381 MB; 4 is measured safe and 6
failed; N streams' cost on AX latency was never measured. Default: exception-only, **zero or one
live stream reused, never one per Raptor**
[`research/EXTENSION-HANDOFF-RESOURCES.md:250-259`](research/EXTENSION-HANDOFF-RESOURCES.md).

**Signals available today [C]:** `PackLimiters::snapshot()` (`active, waiting, peak, max`),
`AdmissionController::snapshot()` (`in_flight, waiters, peak, max_in_flight, max_waiters`), relay
tab registry summaries, HumanControl lease states, `StreamMetrics`, tunnel registry (tests).
Known wiring gap: these snapshots are **not exposed by `status`** at base `83fea04` (no
`resources` block in `rust/crates/browse-relay/src/tools.rs` / `rowse.rs` / `serve.rs`); cgroup
`pids.*`/`memory.*`/`cpu.max` are read only by tests and `/proc` only in benches
[`research/EXTENSION-HANDOFF-RESOURCES.md:260-267`](research/EXTENSION-HANDOFF-RESOURCES.md).

**Proposed thresholds (arithmetic on measured anchors; not implemented) [P]:**
`SAFE=4`, `T=153`, `G=400 MB`, `R=2048 MB`. Levels: I info, W warn, C confirm, B block.

| ID | Trigger | Level |
|---|---|---|
| R1–R4 | raptors in flight ≥1 / =4 / request sets 5 / sets ≥6 | I / W / C (default no) / B |
| R5–R6 | `pids.current ≥ pids.max − 2T` (≥694 @1000) / `≥ pids.max − T` (≥847) | W / B |
| R7–R8 | memory current ≥ `mem_max − R − 2G` (≥5152 MB @8000) / `≥ mem_max − R − G` (≥5552) | W / B |
| R9/U1 | `loadavg_1m > cpu_max` / raptors waiters ≥1 | I (never block) / I |
| T1–T3 | agent tabs ≥4 / opening `n>1` tabs at once / agent tabs ≥8 | W / C / B |
| T4–T6 | handoff pending + opening another tab / lent tabs ≥1 / handoff tab idle | W / I / I |
| S1–S3 | live streams ≥2 / ≥4 / ≥1 with no pending handoff | W / B / C |
| H1–H2 | pending handoffs ≥2 / active lease <60 s remaining | I / W |

Aggregation: any B wins, else C, else W, else I; each budget keeps its own level so copy can say
which resource is tight [`research/EXTENSION-HANDOFF-RESOURCES.md:268-284`](research/EXTENSION-HANDOFF-RESOURCES.md).

**Guardrails and explicit warning [P]:** G1 hunt concurrency (accept ≤4, confirm 5, refuse ≥6);
G2 global Raptor budget; G3 pid pressure; G4 memory pressure; G5 human tab count (warn ≥4, refuse
≥8); G6 batch tab opening; G7 live streams (0–1 default, 2–3 confirm, refuse ≥4); G8 exception-only
view; G9 handoff queue (one active); G10 display honesty (`unknown` when telemetry absent, never
0); G11 idle-cleanup visibility; G12 operator override via relay env only
(`OPENCODE_BROWSER_HUNT_MAX_RAPTORS|MAX_INFLIGHT|MAX_QUEUE`, `OPENCODE_BROWSER_IDLE_TAB_TTL_MS`).
A future UI/resource alert should surface a metadata-only snapshot `resources {raptors, contexts,
cdp, tabs, streams, handoffs, host, levels[]}` where each number carries `source`, missing = `null`
+ `"unknown"`, `level ∈ ok|info|warn|confirm|block|unknown`; batch tab opening gets a typed refusal
`{code:"batch_confirmation_required", requested:n, cap:8, alternative:"one_target_tab"}`, re-ask
with `confirm:{tabs:n}`, never split silently, never open in background
[`research/EXTENSION-HANDOFF-RESOURCES.md:285-303`](research/EXTENSION-HANDOFF-RESOURCES.md).
Forbidden copy: `64 slots`, `65%`, `0m42s`, `0 Flares`, `Pack ready`, `>100 Raptors`,
`//content`, GA, any aggregate-progress percentage [`CAPACITY-AND-TRUST.md:137-156`](CAPACITY-AND-TRUST.md);
[`research/EXTENSION-HANDOFF-RESOURCES.md:301-303`](research/EXTENSION-HANDOFF-RESOURCES.md).
No code in this lane implements the snapshot, thresholds, batch gate or alert; no fake numbers.

### 3.5 Imprint/profile-copy boundary [C]

- Imprint is the only supported state-carrying primitive: direct Raptor tab cookies/storage
  (CHIPS-aware, expired dropped, optional origin filter), ChaCha20-Poly1305, memory-only unless
  key env set then atomic `0600` files in `0700` dir, 256 cap, caps 8 MiB ciphertext / 10k entries /
  2 MiB storage, clone spawns fresh Raptors 1..8, IndexedDB explicit partial; profile copy is
  crate-only, unwired, stopped-browser filesystem snapshot with TOCTOU/portability limits; do not
  promise session migration to the human profile [`research/EXTENSION-HANDOFF-RESOURCES.md:304-345`](research/EXTENSION-HANDOFF-RESOURCES.md);
  [`IMPRINT.md`](IMPRINT.md).

## 4. What is done vs next (triggers and gates)

| Area | Done today [E/C] | Next [P] | Trigger / gate |
|---|---|---|---|
| P0 `/ui/` shell | static tokenless 4-route shell, CSP/headers/ETag/embed, minified 8,051 B index, 18,348 B total, 13 Rust UI tests + focused bun tests, `release:check` | keep; no data UI | data UI blocked on Q2/OP-5, C13, UI/UX-03, OP-6 (and OP-10/OP-13) |
| UI hardening | skip-link, XFO, parity/symlink checks, tests | browser CSP/console/a11y/axe proof | dedicated E2E/staging window + operator gate |
| PWA/mobile | e3 mobile prep docs/templates only; no manifest/SW/Cache Storage in P0 | conditional TWA/PWA | C13/TLS/auth/OP-3/OP-4; P0 CSP/no-persistence conflicts |
| Extension decoupling | `@opencode/ui` removed, Rowser components/tokens, dist/zip reduced, manifest key/permissions unchanged | rename migration rules if operator renames | operator decision; preserve pairing v3/endpoint/store ids |
| Chromium bridge | MV3 protocol v3, pairing v3, loopback WS, bounds/lifecycle | Edge/Brave/Vivaldi smoke before tier claims | operator + per-family smoke |
| Firefox BiDi | driver + tests + in-page card; gaps no flare stream/AX/PDF/interrupt/touch | headless visual handoff option (visible-window vs flare-lite vs defer), AX parity gate | operator decision; no extension reuse |
| Selective handoff | C1 extension card works; Raptor lease/stream crate+relay loopback; C3 primitive; C4b crate-only | C2 viewer two-stage design, ViewerGrant, dedicated viewer page, trust requirements §3.3 | **operator gates** C13/Q2/OP-5/OP-6/UX-03/protocol gaps; panel/CLI token delivery |
| Resource guardrails | snapshots exist in admission/tabs/stream metrics; no `resources` block in `status` | metadata-only `resources` snapshot, thresholds, batch gate, alert copy | engine/relay change with trigger+tests+ADRs; operator decision on admission default 4 |
| Native Messaging | not adopted (loopback WS kept) | ADR + bench + protocol v4 if ever triggered | no measured trigger now |
| Profile copy | crate only, unwired | keep crate-only for 0.0.1 or decide later | operator decision |

## 5. Open gates and non-claims

- **Operator gates (unchanged, never auto-approved):** UI/UX-03 high-impact policy; C13 hostname/
  auth/tenancy/remote/mobile/PWA/TLS; Q2/OP-5 data access without Bearer in page; OP-6 OOB token
  delivery; OP-3 stack/budget; OP-4 vector/high-res brand; OP-7 OTP wiring; OP-8 vault hygiene;
  OP-9 replay/registry defaults; OP-10 copy/nav/i18n/screenshot policy/C11–C15; OP-11 Railway
  cost/mutations; OP-12 release gate/binary baseline; OP-13 protocol gaps; §12-6 CEF amendment;
  M3; formal acceptance/GA; workflow scope/publish/signing; browser E2E host reaching loopback
  (`UI-WEB-READINESS.md:108-126`; [`LIMITATIONS.md`](LIMITATIONS.md)).
- **Non-claims:** no data-bearing UI; no live actions/token in `/ui/`; no remote/mobile UI/PWA; no
  new browser/extension host claims beyond the measured matrix; no Edge/Brave/Vivaldi tier claim
  without smoke; no Native Messaging; no profile copy/migration; no OTP auto-fill; no capability
  enforcement default-on; no fake metrics/percentages/timers; no CAPTCHA solver/bypass; no GA.

## 6. Verification notes for this lane

- Docs-only edits: only `docs/rowser/UI-EXT-HANDOFF-NEXT.md` and
  `docs/rowser/PUZZLE-HANDOFF-SPEC.md`; no code/UI/extension edits; no browser/Chrome/tools.browse;
  no relay/service/profile touched; no secret/PII; all relative links resolve in-tree.
- Current code anchors were checked read-only at base `83fea04`; dated research docs remain marked
  as dated where used, and measured vs planning numbers are tagged **[E]/[C]/[P]** throughout.

## 7. Dossier reconciliation (Topics 4/5/7)

| Dossier item (2026-12-16, stale) | Current state at base `83fea04` | Evidence |
|---|---|---|
| `/ui/` web shipped broadly; data UI soon | only hardened **P0 static/tokenless shell**; data UI blocked on gates; no live data/actions/storage | [`UI-WEB-READINESS.md`](UI-WEB-READINESS.md); [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md); `ui/index.html:23-102` |
| Frontend stack undecided / `@opencode/ui` coupling | extension status pages decoupled from `@opencode/ui` (Rowser components/tokens); dist −40.5%, zip −17.9%; P0 shell static; stack recommendation documented | [`research/FRONTEND-P0-STATIC-SHELL.md:105-120`](research/FRONTEND-P0-STATIC-SHELL.md); [`research/FRONTEND-MINIMAL-TOUCH.md:50-81`](research/FRONTEND-MINIMAL-TOUCH.md) |
| Tabs/queue/progressive disclosure to research | F11 research exists (exception queue, 4 tab objects, T0–T3 tiers, copy/reconnect contract); still design-only | [`research/FRONTEND-MINIMAL-TOUCH.md:118-331`](research/FRONTEND-MINIMAL-TOUCH.md) |
| Extension integration + RAM guardrails to research | F11 research exists (Chrome/Brave/Edge/Vivaldi/Firefox matrix, v3 bridge, Native Messaging scope, selective handoff channels, resource budgets/thresholds); guardrail snapshot/alert not implemented | [`research/EXTENSION-HANDOFF-RESOURCES.md`](research/EXTENSION-HANDOFF-RESOURCES.md) |
| `PUZZLE-HANDOFF-SPEC.md` yet to be written | now specified in this repo as binding design spec (human-only, taxonomy, kinematics, limits, pillars, phases/acceptance); no code/bypass | [`PUZZLE-HANDOFF-SPEC.md`](PUZZLE-HANDOFF-SPEC.md) |
| Flare stream "smooth" / crop / WebRTC expectation | current WS/JPEG binary with ack 8/queue 32/latest-only, crop via `captureScreenshot{clip}` ~46 ms floor, measured input→paint p95 54–71 ms local; WebRTC not started, ADR-2 trigger only; no sub-100 ms claim | [`HUMAN-CONTROL.md:163-175,318-331`](HUMAN-CONTROL.md); [`research/STREAM-RESEARCH.md:319-342`](research/STREAM-RESEARCH.md) |
| Extension "Chrome/Brave/Firefox BiDi" unified | Chrome Tier 1 measured; Brave/Edge/Vivaldi extension hosts unverified/smoke-gated; Firefox is BiDi driver without Chromium extension, gaps remain | [`research/EXTENSION-HANDOFF-RESOURCES.md:89-125`](research/EXTENSION-HANDOFF-RESOURCES.md) |

## 8. References

- UI/UX and shell: [`V1-UI-UX.md`](V1-UI-UX.md) · [`V1-LAUNCH-VISUAL.md`](V1-LAUNCH-VISUAL.md) ·
  [`UI-WEB-READINESS.md`](UI-WEB-READINESS.md) ·
  [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md) ·
  [`research/FRONTEND-MINIMAL-TOUCH.md`](research/FRONTEND-MINIMAL-TOUCH.md) ·
  [`MOBILE-PREP.md`](MOBILE-PREP.md) · [`assets/v1/prototype.html`](assets/v1/prototype.html).
- Extension/handoff/resources: [`research/EXTENSION-HANDOFF-RESOURCES.md`](research/EXTENSION-HANDOFF-RESOURCES.md) ·
  [`research/RESEARCH-BRIDGE-ARCHITECTURE.md`](research/RESEARCH-BRIDGE-ARCHITECTURE.md) ·
  [`research/RESEARCH-INTERVENTION-BRIDGE.md`](research/RESEARCH-INTERVENTION-BRIDGE.md) ·
  [`research/OPENCODE-DECOUPLING.md`](research/OPENCODE-DECOUPLING.md) ·
  [`research/CDP-LIMITS.md`](research/CDP-LIMITS.md).
- HITL/puzzle/capacity: [`PUZZLE-HANDOFF-SPEC.md`](PUZZLE-HANDOFF-SPEC.md) ·
  [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) · [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) ·
  [`SECURITY.md`](SECURITY.md) · [`LIMITATIONS.md`](LIMITATIONS.md) ·
  [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md) ·
  [`research/CAPACITY-ADMISSION.md`](research/CAPACITY-ADMISSION.md) ·
  [`research/STREAM-RESEARCH.md`](research/STREAM-RESEARCH.md) · [`IMPRINT.md`](IMPRINT.md) ·
  [`OTP.md`](OTP.md) · [`research/OPERATOR-PROMPTS-0-12.md`](research/OPERATOR-PROMPTS-0-12.md) ·
  [`README.md`](README.md).
