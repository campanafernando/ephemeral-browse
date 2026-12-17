# Frontend minimal touch: stack, relay delivery, exception queue, secret-safe surfaces, Flare WS and Railway containment

> **Research note, 2026-12-17.** Consolidated from the seven F1 lanes of the `f11` swarm
> (`stack-matrix`, `ui-relay-serving`, `ux-tabs-queue`, `secret-safe-ui`, `flare-ws-protocol`,
> `auth-recovery-contract`, `railway-containment`) against integration snapshot `8999bc9`
> (code gate `9f14af6`: fmt/clippy/1.85-1.93 builds/tests/doc 0 failures, 1439 tests, 0 failed,
> 2 ignored, 14 real doc warnings). Read-only research: this note changes **no code, protocol,
> config, test or deploy**. Product state may age; canonical docs are
> [`../README.md`](../README.md) and the ones it indexes.
>
> **Product state:** pilot **0.0.1** (internal `0.4.0`), acceptance = **operator**, **no GA**,
> **§12-6 open**, **M3 open**, **Railway kept for now**, **35/36 OFF** and **46/47 ON**, MCP
> protocol **v3**, Flare WS protocol **v1**, CEF AX `Unsupported`. **No UI is implemented**
> ([`../V1-UI-UX.md`](../V1-UI-UX.md) is a spec) and this note does not implement one.
>
> **Evidence tags:** **[E]** measured/verified in tree or docs · **[C]** code/test contract
> verified at `path:line` · **[P]** planning/arithmetic/estimate/proposal · **[H]** hypothesis/
> case reference. A tag states the basis of a claim, not that this note re-measured it.

## 1. Purpose, scope, non-goals

- **Purpose:** one minimal-touch frontend specification for the consolidation wave and the
  operator decisions, carrying the seven F1 conclusions without pasting the lane reports.
- **Scope:** operator-facing UI (exception queue, secret cards, takeover view), the static
  shell served by the Rust relay, extension status pages, and the Flare WS/auth/recovery   contract the UI consumes.
- **Non-goals:** no engine/protocol change, no new service, no deploy, no UI implementation,
  no canonical doc edit. [`../V1-UI-UX.md`](../V1-UI-UX.md),   [`../HUMAN-CONTROL.md`](../HUMAN-CONTROL.md), [`../SECURITY.md`](../SECURITY.md) and   [`../V1-BACKLOG.md`](../V1-BACKLOG.md) stay unchanged until operator validation for   UI/UX-03, C13 and the stack.

## 2. What exists today (honest state map)

| Fact | Detail | Tag |
|---|---|---|
| No product UI | `V1-UI-UX.md` is a spec; Hunt/Swarm/Handoff/Vault/Metrics UI = `None`; mobile/PWA = `[P]` | [E] [`../V1-UI-UX.md`](../V1-UI-UX.md), [`../LIMITATIONS.md`](../LIMITATIONS.md) |
| Real human surfaces | Extension status pages (`welcome`/`onboarding`/`settings`), injected page-status card, handoff notifications, relay-drawn in-tab handoff card. None is the product console. | [E/C] `vite.config.ts`, `src/content/page-status.ts`, `rust/crates/browse-relay/src/handoff_card.rs` |
| Stack in tree | SolidJS 1.x + `@opencode/ui` 2.4.3 + Kobalte, Vite 8.2.2 (Rolldown) + `vite-plugin-solid` 2.11.15; MV3, no remote code | [E] `package.json:25-32`, `vite.config.ts:12-38` |
| Relay | JSON-only, loopback, Bearer-gated HTTP API (`/`, `/version`, `/tools`, `/instructions`, `/tools/call`, `/tools/cancel`, `/extension/*`, `/drivers/*`, `/tabs/show`, `/shutdown`); no static route; `/` is the version probe and must not become HTML; no TLS; no `/healthz`/`/readyz` | [C] `rust/crates/browse-relay/src/serve.rs:315-321,542-605,642-763`, `origins.rs:21-84` |
| Stream | Loopback WS v1 + JPEG only: `[u32 BE header_len][FrameHeader JSON][JPEG]`, ack window 8, outbound queue 32, latest-only `watch`, drop-not-block; auth timeout 5 s; token TTL 60 s (1..300), resume 120 s, pause 600 s (1..3600), disconnect grace 5 s; rate limit >5 failures/10 s | [C] `rust/crates/rowser-stream/src/server.rs:65-85,140-151,626-639`, `token.rs:24-29`, `state.rs:21-26` |
| Measured stream | Input→paint p95 **54.2 / 59.1 / 70.5 ms** (target ≤250 ms, gate 64.9 ms); first frame ≈44 ms; capture floor **~46 ms**; full screencast **59.9 fps**; crop 400×200 **~9.3 fps**; crop interval floor 50 ms, fps clamp 1..30 | [E/C] [`../HUMAN-CONTROL.md`](../HUMAN-CONTROL.md), [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md), [`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) |
| Lease machine | 9 `LeaseState`s, expiry timer, single-use tokens, per-lease controller, multi-operator `busy`/`substituted`, audit cap 10k in memory, `PauseJournal` v2 metadata-only 0600 | [C] `rust/crates/rowser-stream/src/state.rs`, [`../HUMAN-CONTROL.md`](../HUMAN-CONTROL.md) |
| Secret path | `fill_secret`/`vault_fill`, `vault_totp`; result shape `[hidden: N characters]`; capability HMAC v1 single-use but **production default OFF**; B10 vetoes capture while password revealed; audit closed-field | [E/C] [`../SECURITY.md`](../SECURITY.md), `rust/crates/browse-page/src/secret.rs`, `rust/crates/rowser-vault/src/fill.rs` |
| Capacity | 4 Raptors safely measured (wave 6 failed 2/6 at `pids.current` 957/1000); admission clamp 1..8 (defaults 8/8/8); `PackLimits` 16 Raptors / 32 contexts / 128 CDP in flight | [C/E] [`../LIMITATIONS.md`](../LIMITATIONS.md), [`CAPACITY-ADMISSION.md`](CAPACITY-ADMISSION.md), `rust/crates/rowser-pack/src/limits.rs:82-96` |
| Railway baseline (2026-12-16) | Current **$16.38**, estimated **$40.43 > hard 30** (soft 15 exceeded); memory 85% of spend; `opencode` 8.00/8 GB max (last 7.79); 10 services, 9 always-on, 3/10 healthchecks; `opencode-data` API 93.8% vs container `df` 56% (2.1G free; `df` is truth); backups 40 tarballs (3.7G), never delete | [E] [`RESEARCH-INFRA-HOSTING.md`](RESEARCH-INFRA-HOSTING.md), [`../V1-BACKLOG.md`](../V1-BACKLOG.md) |

**Pending / parked (never drawn as done):** `resolve_before_flare` relay wiring absent (`OtpResolverProvider` always `otp_resolver_unavailable`) · real OTP mailbox = human `handoff` · durable replay opt-in only (in-memory default, FIFO eviction, no cross-process lock) · profile-copy crate-only · capability enforcement default OFF · OpenBao resolver opt-in · consumed recovery code in `browser/github/totp_secret` (operator must replace/clear) · no token-delivery panel · UI client spec only. [E] [`../OTP.md`](../OTP.md), [`../LIMITATIONS.md`](../LIMITATIONS.md), [`../SECURITY.md`](../SECURITY.md), [`../V1-BACKLOG.md`](../V1-BACKLOG.md)

## 3. Principles and minimal-touch budget

The ten `V1-UI-UX.md` principles stay; the thesis is one sentence: **a small exception queue over metadata, not a cockpit, not a remote desktop, not a new service.** [E/P] Budget [P]: 1 screen at rest (“Nothing waiting for you”), 0 mandatory interactions, ≤1 expanded card, ≤5 top-level destinations (+ Settings), ≤6 compact rows before overflow, exactly 1 notification per burst, ≤1 live crop.

## 4. Stack decision

**Recommendation: “Solid minimal core”** [E/P] — keep **SolidJS 1.x + Vite 8 + Kobalte**; replace **`@opencode/ui`** with a Rowser-owned thin component/token layer; keep the injected content card a **vanilla IIFE in a closed shadow root**; no SSR for V1; serve static built assets from the relay (§5). Rationale: zero framework migration (1,539 lines of status pages + tests stay), Kobalte keeps WCAG 2.2 AA primitives, fine-grained reactivity fits WS updates, and the biggest weight/decoupling win (dropping `@opencode/ui`) is orthogonal to the framework.

| Option | Framework payload (published, gz) | A11y kit | Toolchain vs current | Migration | WS/JPEG fit | Verdict |
|---|---|---|---|---|---|---|
| **Solid 1.x (current)** | **8.44 kB** [E] | **Kobalte** 67.57 kB pkg, tree-shakes [E/H] | **none** [E] | **zero** [E] | good [P] | **Recommended** |
| Svelte 5 | 11.86 kB [E] | Bits UI 2.24 MB unpacked [E] | new plugin+compiler, Vite 8 unverified [P] | full rewrite [P] | good [P] | If framework reopened |
| Preact + htm/signals | 4.85 + 0.74 + 3.31 [E] | no first-party kit [H] | new preset plugin [P] | full rewrite [P] | adequate; isolate frame path [P] | Smallest VDOM |
| Web Components / Lit | 0 / 6.02 [E] | none, manual ARIA [H] | Vite only [E] | full rewrite [P] | good [P] | Cross-origin encapsulation |
| Vanilla HTML/TS | 0 (+744 B htm) [E] | none [H] | Vite only [E] | full rewrite [P] | best direct DOM [P] | Tiny surfaces / injected card |
| Static SSR from relay | 0 framework JS [E] | manual [H] | new Rust template crate+route [E] | high, splits codebase [P] | HTML ok, WS islands still JS [P] | Not for V1 |

**`@opencode/ui` weight:** 8,152,495 B unpacked, 1,762 files, heavy transitive deps (`katex`, `marked`, `@pierre/diffs`, …); published entries: Solid 8,435 B gz, Preact 4,847 B, Svelte 11,858 B, Lit 6,024 B, htm 744 B, signals 3,309 B; Kobalte whole package 67,574 B gz. [E] (bundlephobia/npm, accessed 2026-12-17)

**Stack contract** [E/P]:

1. `solid-js@1.9.x`, `vite@8.2.2`, `vite-plugin-solid@2.11.x`, `@kobalte/core@0.13.x`
   (tree-shaken per component or vendored subset). **No `@opencode/ui`.**
2. Rowser-owned components at `src/status/components/` + `src/status/tokens.css` from
   `docs/rowser/assets/v1/tokens.css` and [`../BRAND.md`](../BRAND.md); no new design-system    package.
3. A11y: Kobalte for dialog/menu/tabs/tooltip/select/switch where used; 44 px targets; 3 px
   focus ring; `aria-live` for queue state; never color alone; no secret in accessible names.    [E target / P implementation]
4. Content script stays a dependency-free vanilla IIFE in a closed shadow root. [E]
5. Solid stays 1.x while Kobalte peer range is `^1.9.8`; Solid 2 (2026-11-16) is a separate
   operator decision. [E]
6. Performance: frame updates bypass reactive state (direct `img`/`canvas` writes), pointer
   events via direct listeners, no per-frame allocations; first real build sets the budget.
7. P0 shell: static framework-free HTML/CSS (may be vanilla TS), no Kobalte. The data-bearing
   shell, when Q2 lands, reuses Solid + Kobalte subset, never a second framework. [P]

**Kobalte policy (X1):** the serving lane rejects it under zero-bloat; the stack lane keeps it for a11y. It is an existing root dependency: allowed only as tree-shaken per-component imports in operator-facing app code, **never** in the P0 shell, and only if the signed budget is met by measurement; else fall back to native `<details>`/platform controls. [E/P]

## 5. Delivery and build (relay-served UI)

The only model satisfying no-extra-service / no-volume-writes / binary-only tarballs / atomic versioning is **embedding the Vite `ui-dist` in the relay binary** via a zero-dependency **`build.rs` + `include_bytes!` table** (over `include_dir!`/`rust-embed`/disk files). Attach at **`/ui/`** (never `/`), in `answer()` after the Fetch-Site gate and **before** the Bearer check, as a **tokenless static branch** that grants no API access; data routes keep Bearer unchanged. [C/P]

| Route | Method | Auth | Response |
|---|---|---|---|
| `/ui` | GET/HEAD | loopback + Host + Fetch-Site only | `308` → `/ui/` |
| `/ui/` | GET/HEAD | same | `200` index HTML (`no-cache`, strong ETag) or `304` |
| `/ui/assets/<name>-<hash>.<ext>` (allowlisted) | GET/HEAD | same | `200` (`public, max-age=31536000, immutable`, ETag) or `304`; fixed MIME table |
| `/ui/*` miss | GET/HEAD | same | existing JSON `404 not-found` (no SPA fallback) |
| `/ui/*` | other | Bearer gate as today | existing JSON `404` |
| existing routes (`/`, `/version`, `/extension`, API) | — | unchanged | unchanged |

- **Embedded table:** `UiFile { path, bytes: include_bytes!(…), etag }` generated in
  `OUT_DIR/ui_assets.rs` by `browse-relay/build.rs`, sorted, no timestamps. Real build when   `ui-dist/index.html` exists; else committed `ui-fallback/index.html`   (`data-ui-fallback="1"`) + `cargo:warning` (cargo-only builds never fail).   `cargo:rerun-if-changed` on both dirs; allowlisted extensions   `.html .js .css .png .svg .json .webmanifest`; hard `build.rs` panic on a present `.map` or   `relay-pairing.json`; over-budget → warning in dev, hard fail in `release-check.ts`;   lookup is exact-match against the table, so `..`, backslashes and encodings just miss   (`404`), no filesystem at request time. [C/P]
- **Build order:** new root script `bun run build:ui` → `vite build -c vite.ui.config.ts`
  (`base:"/ui/"`, `outDir: rust/crates/browse-relay/ui-dist`, minify, no sourcemaps,   `modulePreload:false`, hashed `assets/[name]-[hash]`, caller-provided stamp) emits   `ui-build.json {build, version, files, totalBytes}` (evidence only, not served). CI runs   it **before** `cargo zigbuild`; `release-check.ts` asserts version == release version,   `totalBytes` ≤ budget, no `.map`/pairing file, and every hashed asset referenced by   `index.html` is listed; `binary-size.ts --update` records the first baseline **with** UI;   `rust/script/release.sh` header says run `build:ui` first. [P]
- **Caching:** index HTML `no-cache` + strong ETag; hashed assets immutable; all API/status/
  auth/ref-bearing responses `no-store` (unchanged) (X2).
- **Headers** on `/ui/*`:

```text
Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self';
  img-src 'self' blob:; connect-src 'self' ws://127.0.0.1:*; font-src 'none';
  object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'
X-Content-Type-Options: nosniff
Referrer-Policy: no-referrer
```

No `Set-Cookie`; no `Content-Encoding` in P0 (X4: gzip/brotli only if C13 approves a remote TLS edge, as a new measured decision); no service worker, Cache Storage, `localStorage`, `sessionStorage` or IndexedDB in P0 (only the HTTP cache for immutable assets); rollback = binary swap back. CSP notes (X3): system font stack only, `form-action 'none'`, WS JPEG via in-memory blob URLs (**no `data:`**), stream binds an ephemeral loopback port (tighten `connect-src` when known), `no-referrer` stricter than `same-origin`.

**Security boundary:** the Bearer token authorizes the full tool API (including `vault_fill` and `/shutdown`) and **must never enter the UI** (HTML/JS/URL/cookie). `/ui/*` serves static bytes only; data access from a browser UI is unsolved and blocked on Q2/OP-5. `Sec-Fetch-Site` absent is allowed by the gate, so loopback + Host validation remain the load-bearing anti-rebinding checks. [C]

**Bundle budget:** `index ≤8 KiB, CSS ≤32 KiB, JS ≤200 KiB, icons ≤16 KiB, total ≤256 KiB raw` is a **[P] proposed ceiling for operator sign-off** (X5), ratcheted from the first real build. No number is a measurement: no real UI build exists.

## 6. IA and exception queue

**Exception queue first, read-only Swarm overview second, cockpit rejected.** The human is an exception actor in the lease machine; a cockpit needs C3/C11/C12/C15 primitives that do not exist; one WS per lease with ack 8/queue 32 and a ~46 ms capture floor; a wall of live views competes with Raptors on a host where 4 is measured-safe; pixel exposure and automation bias grow; “exception queue, not remote desktop” is the recorded anti-pattern. [C/E/P]

**Four “tab” objects are not conflated:** T1 browser tab (real), T2 Raptor process (real), T3 Hunt (real scheduler batch), T4 product view tab (prototype only). `BrowserContext` grouping is **not realizable** on the human surface (process-per-Raptor; no context pool in relay/extension). Honest hierarchy with **state as an orthogonal facet** [C]:

```text
L0 Product view   Hunt | Swarm | Handoff | Vault | Metrics   (≤5)
L1 Hunt           hunt_id (provenance; tab group label when set)
L2 Raptor process raptor_id (own Chromium)
L3 Tab            tab_id
L4 Lease/origin   (raptor, tab, origin, challenge_id) → one queue item
Facet (not level) LeaseState bucket (needs you / waiting / done)
```

State is a facet, not a level: a lease changes bucket while staying the same card; regrouping by state would move the item under the operator's cursor. Regroup only at the edge. [C/P]

**Queue = derived read model** over existing lease fields (`challenge_id, raptor_id, tab_id, origin, challenge_kind, state, created_unix, expires_unix, outcome?`): depth = non-terminal count; wait = `now − created_unix`; urgency = `expires_unix` ascending; group = `raptor_id` (or `hunt_id` when provenance joined). No new engine field first. [C/P]

| Bucket | Lease states | Card | Actions |
|---|---|---|---|
| Needs you (active) | `handoff_requested`, `paused`, `human_active`, `verifying` | Expanded, exactly one | Per state |
| Waiting | `challenge_detected`, non-active `handoff_requested`/`paused` | Compact row | Deferred, not primary |
| Processing | transient on confirm | Actions disabled | None |
| Done (recent) | `resumed`, `failed`, `expired` | Collapsed history | None (never reactivate) |

Per-state: `running` not a queue item; `challenge_detected` “Needs your attention”, no token yet; `handoff_requested`/`paused` “Waiting for you”, take over/renew, show expiry; `human_active` fixed “You're in control” banner, return control, ESC; `verifying` disabled; `resumed` close + visible promotion; `failed` closed outcome only; `expired` new request only if the job asks again. Recovery is not a fifth bucket; a disconnect within the 5 s grace stays in Needs you with a reconnecting banner. [C] Active is pinned until terminal; waiting sorted by `expires_unix`, tie `created_unix`; promotion visible, no silent auto-advance beyond one; waiting grouped by `raptor_id`; multi-operator “Another operator has this” from `busy`/`substituted`. [C/P]

**Progressive disclosure** [P]:

| Tier | Fields | Rule |
|---|---|---|
| T0 always | plain state, challenge-kind label, origin `scheme://host`, scope, expiry (absolute + coarse remaining), `vault://` ref, B10 reason, “only this process is paused” | Never hide origin/scope/expiry/consequence/ref/B10 |
| T1 Details | challenge_id, raptor_id, tab/targetId, flow/step metadata, raw timestamps, outcome, audit lines, stream counters, `ws_url` (loopback), PackLimits/ResourceSnapshot | Closed metadata, monospace, truncated ids, no hover-only |
| T2 operator detail (Raptor card) | hunt_id, session_id, `flank.proxyRef` (ref text + “configured”), imprint_id, window/browser, lastUsed | Identifiers, not secrets; not on the decision card |
| T3 never | secret value, TOTP/OTP code or seed, QR/setup key, takeover/resume/capability token, password cleartext, page text, detector signal, typed text, cookies, HAR, stored frames | Structural: audit structs have no field for them |

Mechanics: native `<details>/<summary>`, one per card, no state across items, `aria-expanded`, no secret in accessible names, hashes/ids truncated to prefix + `…`. [P]

**Copy:** deterministic closed templates only. Canonical keys `lease.*`, `challenge.*`, `vault.fill_succeeded`, `vault.unavailable`, `totp.applied` from [`../V1-UI-UX.md`](../V1-UI-UX.md) §8 plus `secret.review.title`, `secret.review.consequence`, `secret.confirm`, `secret.decline`, `secret.done`, `secret.unavailable`, `totp.approve`, `totp.done`, `totp.needs_replacement`, `b10.paused`, `handoff.waiting`, `handoff.you_control`, `handoff.returned`, `handoff.expired`, `otp.parked`, `factor.needs_human`, `factor.rejected`. Every sentence is a template fed only by closed metadata — never page text, LLM free text or a value. [P]

**Anti-fatigue:** one notification per burst (“N things waiting”); quiet hours schedule the notice, never the expiry; one critical break-silence near expiry with a closed reason; declared cap; operator policy decides knobs. Existing webhook events: `handoff.requested|active|resolved|failed|expired|disconnected` + `handoff.reconnecting`; the deployed webhook is **unsigned** (no HMAC key) and plain HTTP → untrusted hint. [C] Mobile/ PWA stays spec until C13 (offline shell cache conflicts with P0 no-persistence); contrast is computed but not checker-verified, axe on the rendered prototype still open. [E/P]

## 7. Secret-safe surfaces

**Invariant: the frontend is a metadata renderer and an authorizer, never a secret carrier.** Corollaries: blind fill is a two-party act (“Approve” authorizes one single-use server fill, not “paste this value”); Review = metadata review; length only as the server string; ref is confidential-but-renderable; B10 is a **capture veto, not redaction** (pixels are never redacted by design); single-use everywhere; closed vocabularies only. [E for server contract / P for UI rule]

**Allowlist — data the UI may hold:**

| Field | Render | Persist |
|---|---|---|
| `ref` (`vault://<app>/<name>`), `origin` | text (mono) | in-memory only; never localStorage/URL/telemetry |
| closed enums (`challenge_kind`, `relay_kind`, `outcome`, `reason`, labels) | template | allowed (no secret) |
| ids (`raptor_id`, tab label, `flow_id`, `step_index`) | truncated/placeholder in captures | metadata |
| `expires_unix` / remaining | relative only if clock is real, else wall time | allowed |
| `[hidden: N characters]` | **verbatim** | never persist/analyze |
| `stale`, `generation`, `view` | status chip | transient |
| **Forbidden** | value, seed, TOTP/OTP/recovery code, takeover/resume token, capability/JWT, raw `jti`, page text, typed text, cookie, URL with credentials, frame pixels as “evidence” | never |

(`jti_hash`, 16 hex, may appear in audit details only — correlation, not auth.) [P/E]

**Secret/TOTP card state machine:**

```text
queued ──promote──▶ active ──Approve──▶ processing ──▶ done (applied once)
  ▲                    ├──Decline/Not now──────────▶ declined (recorded)
  │                    ├──expiry (lease/token)─────▶ expired ──(job re-requests)──▶ queued(new)
  │                    └──B10 (password revealed)──▶ capture_paused ──re-mask──▶ active
  └──────────────────── (re-request is a NEW item; never reactivate)
```

Forbidden: revealing a value “to check”; approving a non-active item by shortcut; silent skip; treating expiry as partial success. Takeover card mirrors the lease machine; on disconnect it shows “reconnecting…” then `failed/human_disconnected`, never a stuck “you are in control”. [C/P]

**Per-flow presentation** [E/P]:

- `fill_secret`/`vault_fill`: ref, origin, scope, expiry, consequence; **Confirm blind fill**
  / Decline; results map closed reasons only (`vault.fill_succeeded` → “Credential applied   without showing the value”; `vault.unavailable`/`vault_forbidden`/`vault_not_found`/   `vault_bad_response` → closed label). `[hidden: N characters]` verbatim.
- `vault_totp`: `challenge_kind=2fa`, ref, origin, scope, expiry, “Approve one-time code
  fill”; never code/seed/QR; consumed ref class → `totp.needs_replacement`, approve disabled.
- Auth P1: `checking → applied (needs_human | rejected(reason) | unavailable(reason) |
  expired)`, closed-enum driven; evidence never page text or screenshots, at most the closed   label in Details; `FactorBrowser` lifts only `check_paused` for the single factor call.
- OTP: **parked** until `resolve_before_flare` is wired: `otp.parked`, no functional toggle.
  When wired, success is invisible (resolved → burned → filled server-side; Flare never   opens); failure opens the normal card with a closed `FlareReason`.
- Flare/takeover: B10 in-stream → crop viewport shows “capture paused — password visible”
  placeholder with re-mask instruction, not a frozen frame presented as live.

**Frontend security baseline** [P]: CSP as §5; no remote scripts/fonts/trackers; service worker (when it exists) caches the static shell only, never ref-bearing responses; no copy buttons for codes/secrets/tokens; `navigator.clipboard` write forbidden on secret surfaces; nonces single-use, short-TTL, scope-bound, never in URLs; error reporting closed-reason only; all server strings rendered as text nodes, never `innerHTML` with ref/origin/label data. (External: OWASP CSP Cheat Sheet, accessed 2026-12-17.)

**Acceptance checks for a future UI** (pass conditions abridged):

| # | Check | Pass condition |
|---|---|---|
| A1 | Canary sweep | Canary secret/TOTP via the real relay path appears in none of: DOM text/attributes, web storage, Cache Storage, clipboard readback, console/error output, UI network requests, screenshot text layer, HAR |
| A2 | B10 veto | Revealed password (and TOTP ≤30 s): snapshot/screenshot/recording/HAR/eval disabled, `b10.paused` shown, no pixels, re-mask resumes without reload |
| A3 | Approve ≠ reveal | No element/menu/shortcut/AT path reveals a value/seed/code/token; no “show” toggle exists |
| A4 | One-active invariant | Only the active card's primary action enabled; activating a waiting item structurally impossible; promotion visible |
| A5 | Expiry honesty | Expired → closed reason, no “reactivate”; renewal shows new expiry metadata with the token absent from DOM/network/storage |
| A6 | Accessibility leak | SR transcript has state+instruction only; no canary/page text/pixel description; keyboard-only approve/decline/release; ESC release works |
| A7 | CSP/headers | Match §5 or stricter; no cross-origin loads; `frame-ancestors 'none'`; `no-store` on ref-bearing; inline script count 0 |
| A8 | Offline | Relay killed → banner, actions disabled, no local approval queue; reconnect does not auto-submit a stale approval |
| A9 | Consumed-code state | Consumed ref class shows `totp.needs_replacement`, approve disabled |
| A10 | Parked honesty | OTP row shows `otp.parked`, cannot be toggled on |
| A11 | Audit mirror | Every secret action produces exactly the closed-field server audit line (key shape only) |
| A12 | Double-submit | Rapid double Confirm produces exactly one fill |

## 8. Flare WS / auth / recovery contract

### 8.1 Wire (protocol v1)

Loopback `ws://127.0.0.1:<ephemeral>/`, no TLS, no Origin check. The first client frame within **5 s** must be text JSON `auth` or `resume` with `token` (+ optional scope claims that must equal the token bind; omitted `protocol` is accepted in code but clients must send `protocol:1`). Success → `auth_ok`, lease `human_active`. One controller per lease; `auth` while controlled → `busy`; `resume` replaces the controller (old gets `substituted` on its next text message). A dropped controller gets a 5 s grace → `failed/human_disconnected` unless resumed. [C]

**Token semantics (`rstr1.<payload>.<mac>`, HMAC-SHA256 domain-separated)** [C]:

| Property | Behavior |
|---|---|
| Bind | `(kind, raptor_id, tab_id, origin, challenge_id, exp_unix, jti)` |
| Kinds | `auth` (first connection) / `resume` (reconnect ticket); not interchangeable |
| Single-use | `jti` spent only after fully successful verify; failed attempts do not spend |
| Rotation | every successful `auth`/`resume` mints exactly one new resume ticket and spends the presented one |
| Renewal | a new `Auth` supersedes the old (`auth_current`); `take_over` renews on `Paused` with expired capability without moving the pause deadline |
| Delivery | never in tool output/status/audit/error/log; queued OOB (`take_pending_token` hook or metadata-only webhook) |

**Client → server** (snake_case, unknown fields ignored): `auth|resume {token, raptor_id?, tab_id?, origin?, challenge_id?}`, `ack {seq}`, `ping`, `release`, `pointer {phase: down|move|up|cancel|wheel, x, y, client_width?, client_height?, button?, buttons?, modifiers?, click_count?, pointer_type?, delta_x?, delta_y?, coalesced?}`, `key {down, key, code, text?, modifiers?}`, `text {text}`, `ime {text, selection_start?, selection_end?}`, `touch {phase, points[{x,y,id?}], client_width?, client_height?}`, `focus`.

**Server → client:**

```ts
type LeaseState = "running" | "challenge_detected" | "handoff_requested" | "paused" |
  "human_active" | "verifying" | "resumed" | "failed" | "expired";
type AuthOk = { protocol: 1; type: "auth_ok"; challenge_id; raptor_id; tab_id; origin;
  state: LeaseState; resume_token; resume_expires_unix };
type Status = { protocol: 1; type: "status"; challenge_id; raptor_id; tab_id; origin;
  state: LeaseState; at_unix; outcome?; frames_sent?; dropped_frames?; coalesced_frames? };
type ServerError = { protocol: 1; type: "error"; code };   // no message/detail
type Pong = { protocol: 1; type: "pong" };
// binary: [u32 BE header_len][FrameHeader JSON][JPEG], header cap 64 KiB
type FrameHeader = { protocol: 1; type: "frame"; seq; at_unix_ms; viewport_width;
  viewport_height; device_width?; device_height?; device_pixel_ratio;
  crop {x,y,width,height}; fallback; view: "crop"|"full"; generation; capture_ms; age_ms;
  image_scale; stale; crop_source?: "detector"|"dom"|"ax"|"owner_chain" };
```

**Mapping and crop** [C]: client coords in crop-display space → clamped ratio → crop CSS px → CDP CSS/DIP; the client never computes DPR; input uses the mapping of the **last acked** frame; pointer moves latest-only (8 ms pump, interpolated, ≤6 dispatches), down/up/cancel ordered, up flushes a bounded path ending exactly at the up point; wheel/touch/key/text/ime/focus forwarded as documented. Crop in CSS px; padding clamped 8–24 (default 12); follow cadence clamped 250–500 ms (relay 300 ms); hysteresis >2 CSS px; generation monotonic; frozen between pointer down/up with pending samples committed on up; missing target keeps the last rect and sets `stale=true` (3 misses → hub stop); capture scale `min(dpr,2)`.

### 8.2 Reconnect / idempotency

Implemented [C]: R1 only `auth`/`resume` open a session (no anonymous attach) · R2 one controller per lease, `auth` busy while held, `resume` replaces · R3 each successful auth/resume returns one fresh ticket and spends the presented one · R4 tokens kind- and scope-bound, wrong-scope claims rejected before spending · R5 `seq` monotonic per hub and survives reconnects; client discards `seq <= last displayed/acked` · R6 ack is advisory (soft window + mapping activation + crop confirm), not retransmission · R7 down/up/cancel ordered, move coalesced, no fabricated trajectory · R8 drop without release → grace → resume keeps `human_active`, else terminal `failed/human_disconnected` · R9 `release` is terminal (credentials revoked, WS ends) · R10 frames/typed text in memory only.

Recommended for the future UI [P] (not implemented): U1 resume ticket is a bearer credential — memory only, never persisted/logged, one reconnect in flight · U2 adopt `state` + `resume_expires_unix`, reconnect/renew before expiry (not re-minted while connected, P-1) · U3 reconnect only while `now < resume_expires_unix` and non-terminal, backoff capped inside the 5 s grace · U4 stop on `expired|revoked|substituted|rate_limited|busy` or terminal, never retry a spent ticket · U5 discard stale `seq`, show `stale`, never remap mid-drag · U6 ack every displayed frame or accept coalescing (without acks input stays on the initial mapping) · U7 resync = `auth_ok.state` + future status events (no WS snapshot request today; use MCP `human_control status`) · U8 render closed metadata only, never a token, typed text or page content.

### 8.3 Backpressure under a slow client

| Condition | Mechanism | Counter | Outcome |
|---|---|---|---|
| Client slower than producer | `watch` latest-only hub | `coalesced_frames` | intermediates skipped, newest kept |
| Client stops acking | ack window 8 past last ack | `coalesced_frames` | frames beyond window dropped |
| Socket stalled | 32-slot queue `try_send` | `dropped_frames` | frame refused; hub/input never block |
| Status texts | same queue | `status_dropped` | status lost, lease unaffected |
| Input flood | separate pump/channel | `input_coalesced` | moves coalesce; down/up ordered |
| Writer gone | `try_send` error | `dropped_frames` | counted, no panic |

The 8 < 32 split is deliberate: “not acking” (coalesced) vs “socket slow” (dropped). [C]

### 8.4 Error-code drift and auth/recovery actions

Three sources drift today [C]: `StreamError::code()` = `auth_failed, rate_limited, busy, expired, revoked, invalid_transition, not_found, bad_request, paused_for_human, capture_refused, internal`; the WS also sends literal `substituted`; `contract_json()` documents the 10 minus `capture_refused`/`substituted`; [`../HUMAN-CONTROL.md`](../HUMAN-CONTROL.md) documents 10 + `substituted` (not `capture_refused`). Close codes: no application codes; `Close(None)` normally, `1001` on shutdown; numeric `44xx` remain backlog. Proposed UI mapping [P]: invalid/expired → no retry, request new; `busy` → open status; `paused_for_human` → expected, not an error; `capture_refused` → “hidden for your security”; `substituted` → close this view; `internal` → retry once then report.

**Lease machine (implemented)** [C]:

```text
(none) --request/begin--> challenge_detected --take_over--> handoff_requested --> paused
paused --ws auth--> human_active --ws resume--> human_active (new controller; old: "substituted")
human_active --disconnect--> human_active (grace 5 s) --no resume--> failed(human_disconnected)
paused|human_active|... --release--> verifying --> resumed              (terminal)
any non-terminal --fail/revoke--> failed                               (terminal)
any non-terminal --deadline--> expired                                (terminal)
paused --take_over (capability expired, no controller)--> paused (token renewed; no state event)
```

Flow machine: `begin_flow → detected`; `take_over → awaiting_factor`; `advance_step → next awaiting_factor | verifying`; `release → succeeded`; `fail → failed`; deadline → `expired`. One lease/token serves all steps.

**Action idempotency** [C]:

| UI action | Repeat behavior | UI rule |
|---|---|---|
| `status` | idempotent read-only (+ reconcile/reap side effects) | safe to poll; use after reconnect |
| `request` | not idempotent; duplicate → `busy` | on `busy` switch to status/take_over; never a parallel card |
| `take_over` | returns existing view; renews expired capability once; `busy` if controller active | treat as “ensure usable capability”; `token_renewed` informational |
| `release` | second → `invalid_transition` | map to “already released”; refresh status |
| `apply` | not idempotent; same TOTP step/recovery ref → `replayed` | operation key = `challenge_id + step_index + secret_ref`; never auto-retry |
| WS `auth` | second with controller → `busy` (token not spent) | single controller |
| WS `resume` | replaces controller; old gets `substituted` | one screen resumes; show “moved to another screen” |
| WS `release` | ends connection, resolves lease | disable after send |

**Closed labels (render only these)** [C]: `ChallengeKind` 24 (`password, username, sso_redirect, totp, hotp, recovery_code, passkey, security_key, sms_otp, email_otp, magic_link, push_approval, sudo_step_up, device_verification, consent, terms_acceptance, captcha, slider, press_hold, interstitial, secret_fill_approval, totp_approval, generic, flare`); `LeaseState` 9; `FlowState` 7; `StepState` 7; `RelayKind` 17; `ProviderKind` 5 (`vault_totp, recovery_code, vault_secret_fill, human_relay, otp_resolver`); `FactorOutcome` 5 (`factor_accepted, needs_human, factor_rejected, factor_unavailable, factor_expired`); `HandoffReason` 6; `RejectReason` 11; `UnavailableReason` 11; `FactorError` 9; OTP `FlareReason` 8 (`no_code, timeout, unavailable, auth_refused, protocol, malformed, reused, misconfigured`); audit `event` set (`start, take_over, auth, resume_auth, auth_renewed, release, revoke, fail, expire, disconnect, auth_failed, flow, step`).

**Proposed UI schema [P]** (extends existing fields; no new secret field):

```json
// event auth_state (extends StatusEvent; protocol 1)
{ "protocol": 1, "type": "auth_state", "seq": 42, "challenge_id": "q3f9...", "raptor_id": "raptor-1",
  "tab_id": "12", "origin": "https://example.com", "state": "paused", "agent_paused": true,
  "flow_id": "flow-abc", "step_index": 0, "step_kind": "totp", "flow_state": "awaiting_factor",
  "expires_unix": 1766000000, "outcome": null, "relay": "totp", "handoff_reason": "provider_needs_human",
  "token_delivery": "out_of_band", "at_unix": 1765999940 }
```

A normalized `auth_result` mirrors tool outputs (`ok, action, challenge_id, state, flow_id, step_index, step_kind, flow_state, selection, provider, outcome, evidence[], advanced, token_delivery, error`). `seq` is a proposed monotonic per-challenge counter (does not exist today) to drop stale events; `idempotency_key` is client-side only (engine has no dedup); `error = {code, retryable, detail?}` with a static detail (never page text/ref value/seed/code).

**OOB token delivery** [C facts]: capability `rstr1` HMAC-SHA256 domain-separated, bound, single-use, TTL default 60 s (1..300); the tool never returns it; it sits in the relay `pending` map, taken once by `take_pending_token` (internal panel/notifier/test hook) or announced metadata-only by webhook; renewal supersedes; the webhook is unsigned and plain HTTP with 2 s timeout and no retry. Proposed delivery record [P] `{protocol:1, type:"auth_token_delivery", challenge_id, channel:"panel", delivery_id, delivered_at_unix, expires_unix, supersedes}` may travel on the bus; **the token may not** — it travels only over an authenticated encrypted channel to the operator client, memory-only, single-use.

**Audit trails (no secrets)** [C]: `HumanControl::AuditRecord {at_unix, challenge_id, raptor_id, tab_id, origin, event, outcome}` memory 10k; Flare `EventLog` fixed fields; `PauseJournal` ids/origin/kind/ttl/deadline (+flow metadata) atomic 0600; `VaultAuditRecord` closed fields incl. truncated hashes; `HandoffEvent` webhook fields; `StatusEvent` fields; `apply` output closed fields. Join keys `challenge_id`, `flow_id`/`step_index`, `raptor_id`/`tab_id`; hashes are correlation, not authentication.

**Honest display rules:** show origin/scope/kind/expiry/ref name, never a value/seed/code/token; OTP steps are human steps until wiring; TOTP/recovery single-use is process-local unless replay envs are set; `apply` results are one-shot (freeze on outcome, no optimistic success, no auto-retry); after `invalid_transition`/`busy`/`substituted` re-read `status`; keep pending badges for OTP mailbox, durable replay, next recovery code, profile copy, token connector. [C/P]

## 9. Railway containment

| Mode | Phase-1 rule | New service/volume | Gate |
|---|---|---|---|
| **A. Default (now)** | UI stays spec-only; no Rowser frontend/WS/HTTP deployed on Railway; relay `:19988` untouched, loopback-only | none | none |
| **B. Dev-only pilot** | Only in an operator-approved window: static shell + authenticated same-origin WS bridge on an **existing** service/ingress; zero new persistence; bounds below; rollback = previous SUCCESS deployment | **0 services, 0 volumes** | cost/hard-limit decision, ingress/auth/C13, deploy window |
| **C. Product V1** | Single x86_64 host with relay co-located; Railway not in product cost | target host only | provider/plan/price, DNS/TLS/auth |

**Operating contract:** zero new persistent bytes (tickets, nonces, counters, frame pointers, metrics in memory; no recordings/screenshots/frame dumps/access logs/new volumes; never write `/config`); static assets cache-first with immutable hashing, API/status/auth/WS `no-store`; event-driven push with ≥5 s visible-only poll fallback and ETag/304; binary WS frames, crop-only default, latest-only/ack 8/queue 32/drop-not-block with counters; bounded reconnect 2 s → ×2 → 8 s cap, reset after first frame, stop when hidden/offline, no immediate retry on 401/403/expired/revoked; relay stays loopback, TLS at authenticated edge, route allowlist never proxies `/tools*`, `/instructions`, `/extension*`, `/drivers*`, `/tabs/show`, `/shutdown`. [C/P]

| Area | Baseline | Phase-1 threshold [P] |
|---|---|---|
| Railway cost | $16.38 current; $40.43 est.; soft 15; hard 30; memory 85% of spend; 10 services; 6 volumes; 9 always-on | 0 new services/volumes/always-on; any plan/limit change = operator gate |
| Root disk | `df /root` 4.6G total / 2.5G used / 2.1G free = 56% (API 93.8% stale); browse tree 391,301 B; relay.log 284,870 B | frontend/WS/HTTP writes = 0 B; relay log ≤1 MB + 1 MB `.log.1`; review alarm if browse tree > 782,602 B (2×); prune = gate |
| Memory | `opencode` 8.00/8 GB max (last 7.79, ~0.21 GB headroom); browser-stream 8.0 MB; browser 1579.6 MB | no frontend in `opencode`; dev pilot RSS delta <64 MB and no limit breach, before/after recorded |
| Relay network | loopback default; non-loopback 404 except `/extension`; no TLS; no health routes | 0 new public listeners on `:19988`; 0 generic proxies; any ingress/domain/TLS/auth = gate |
| Polling/backoff | PWA poll 5000 ms; reconnect 2000→8000 ms; auth 5 s; grace 5 s; token 60 s; >5 failures/10 s | event-driven; poll ≥5 s visible-only; reconnect 2 s ×2 cap 8 s; suspend hidden/offline |
| Frame rate/bandwidth | full 59.9 fps; crop ~9.3 fps; capture floor ~46 ms; fps clamp 1..30, interval floor 50 ms | crop-only default; full explicit; binary frames; proposed UI defaults fps ≤10, quality ≤80; no capture without a visible client |
| Capacity | 4 Raptors safe; admission 4–8, queue 8 | frontend does not raise admission; >4 streams needs dedicated-host measurement |
| Logs/audit | closed-field relay log, rotate 1 MB, 0600; audit 10k memory | no token/query/page text/pixels; no new durable store; retention = gate |

**Operator gates** [E/C]: Railway cost/hard limit; any Railway mutation; volume prune; DB VACUUM (~165 MB est.); receiver retention 2500→48; OpenBao audit/rotation + HUP; healthcheck enablement; deploy `f8-hardening-ops` @ `69dcb84`; live relay/profile/tokens; public ingress/domain/TLS/auth; privacy/retention policy; UI enablement/C11–C15/screenshot policy; workflow scope/publish; backups (never delete).

## 10. Operator decisions

| ID | Decision | Recommended default | Blocks |
|---|---|---|---|
| **OP-1 UI/UX-03** | High-impact policy: closed enum per Hunt/Pack vs origin+action allowlist | Closed enum per Hunt/Pack + explicit confirm card | Confirmation surface; product copy |
| **OP-2 C13** | Hostname/auth/tenancy; loopback vs remote; Vault/Metrics in desktop v1 | Loopback-only for pilot; remote deferred; 5 nav | Any remote/mobile UI; WS data access; CSP `connect-src` |
| **OP-3 Stack** | Accept Solid minimal core, drop `@opencode/ui`, Kobalte subset, budget ≤256 KiB raw [P] | Accept; measure first build | Component work; release-check budget gate |
| **OP-4 Visual/vector** | Swarm mark is JPEG raster derivatives only; vector + tokens owner | Keep raster at intended sizes; commission vector separately | Launch art, icons, PWA maskable |
| **OP-5 Data access (Q2)** | How the UI reads state without the full Bearer token in the page: scoped read-only session vs extension-hosted page vs pairing exchange | Extension-hosted page or scoped read-only session; never embed the token | Any data-bearing UI (P0 shows nothing live) |
| **OP-6 Token delivery** | OOB connector (panel/CLI) for takeover capabilities; webhook only a refresh hint | Minimal authenticated panel/CLI fetch | Takeover usability |
| **OP-7 OTP wiring** | Wire `resolve_before_flare`; real mailbox remains `handoff` | Keep parked and labeled; separate lane | OTP auto-fill claims |
| **OP-8 Vault hygiene** | Replace/clear the consumed recovery code at `browser/github/totp_secret` | Real base32 setup key or clear | TOTP card for that ref |
| **OP-9 Security defaults** | Durable replay store and secret registry on by default? | Keep in-memory default; document restart windows; revisit with threat model | UI copy on single-use persistence |
| **OP-10 Product copy** | Nav scope, C3 banner, i18n default, anti-fatigue knobs, screenshot policy, C11/C12/C15 telemetry | 5 nav; retire C3 until decided; EN default + PT-BR templates; no fake numbers | Queue copy, notifications |
| **OP-11 Railway** | Cost/hard-limit decision; any mutation; dev pilot approval | No deploy; UI spec-only; decide cost first | Mode B pilot |
| **OP-12 Release gate** | Placeholder-never-ships assert + binary-size baseline with UI | Land the assert with the CI bun step | Official binaries serving “UI not built” |
| **OP-13 Protocol gaps** | Fix error-code table, final release status, resume re-mint before a UI client ships | Fix the closed contract first; keep v1 otherwise | Client reconnect correctness |

## 11. Risks and open questions

Consolidated and deduplicated; severity is the source lane's; nothing is resolved here.

**Protocol gaps (fix before a UI client ships):** P-1 resume ticket only minted at auth/resume, TTL 120 s, no re-mint while connected → old connection cannot resume after a drop (grace 5 s) · P-2 no frame replay/keyframe on connect/reconnect (1 frame in 3 s measured on a static page) · P-3 `contract_json()` omits `capture_refused`/`substituted`, `substituted` is not a `StreamError`, docs list a third set · P-4 after expiry/failure the next message is `substituted`, not `expired`/`revoked` · P-5 `release` has no explicit reply; final status best-effort · P-6 after `resume` supersedes A, A keeps receiving frames until its next text message · P-7 no Origin check/TLS at WS handshake (loopback-only), no per-lease input rate limit, 44xx close codes backlog, rate limit keyed on unauthenticated challenge id · P-8 `StatusEvent` has no `seq`, no flow fields, non-replay broadcast (1024) → late/WS-only client misses events and step changes · P-9 `apply` non-atomic (fill succeeds but tool errors if step advance races release) · P-10 `human_control` failures are free English strings · P-11 `handoff_requested`/`paused` emitted back-to-back and `take_over` renewal emits no status → treat state as a level, not an edge · P-12 `protocol` optional in code but mandatory in docs, camelCase silently ignored, `coalesced` client helper absent · P-13 step-level `verifying`/`cancelled` enums exist but are never set.

**Security residuals:** S-1 OTP relay wiring absent, `OtpResolverProvider` always unavailable → “auto OTP” UI would be a false claim · S-2 capability enforcement default OFF → UI must not claim HMAC protection · S-3 registry/replay in memory: restart reopens scrub/replay windows; durable replay opt-in, FIFO eviction, no cross-process lock · S-4 consumed recovery code stored as `totp_secret` for GitHub → needs `totp.needs_replacement` + remediation · S-5 B10 protects only revealed passwords; `demonstrate` redacts only `type=password`; HITL crops miss filled `type=text` secrets; pixels never redacted · S-6 `values()` still materializes plaintext `String` copies; UI must never request registry contents beyond `[hidden:N]` · S-7 webhook unsigned, plain HTTP, fire-and-forget → untrusted metadata · S-8 no product delivery connector for takeover capability · S-9 durable registry/replay default is an open operator decision that changes UI copy.

**Product/decision blockers:** Q-1 C13 undecided → remote UI, mobile, WS data access and CSP origins blocked; P0 loopback-only · Q-2 browser data access without the full Bearer token in the page is unsolved; static shell shows nothing live · Q-3 UI/UX-03 policy is not a business gate · Q-4 no `BrowserContext` grouping; Hunt grouping needs `group=hunt_id` at spawn or a new field (operator decision) · Q-5 queue derived from leases; if derivation fails, new fields need an engine decision (do not reuse `wait_ms`) · Q-6 admission allows 8 while 4 is measured-safe; show `ResourceSnapshot`, never imply 8 healthy · Q-7 a11y verification pending (contrast computed, not checker-verified; axe open) · Q-8 mobile/PWA spec until C13; offline shell cache conflicts with P0 no-persistence · Q-9 no SPA fallback under `/ui/` in P0 (hash-based IA or a rule change) · Q-10 `buildId` can differ from `version` via env → one shared stamp source · Q-11 placeholder could ship if CI ordering regresses; the assert must land with the CI step · Q-12 bundle budget unsigned · Q-13 brand mark raster-only.

**Measurement gaps:** `@opencode/ui` and Kobalte tree-shaking unmeasured [H] · Vite 8/ Rolldown compat for non-Solid plugins unverified [P] · client memory qualitative [P] · egress only $0.56 cost, no GB baseline [E] · no real UI build exists, so every bundle number is a published package-entry size, not an app bundle [E].

**Railway/hosting risks:** loopback-proxy privilege bypass (Host/Fetch-Site are not auth) [H] · legacy `browser-stream ?t=` query token can leak into logs [E/H] · live edge not hardened (unbounded CDP channel; `69dcb84` not deployed) [C/E] · `opencode` memory headroom ~0.21 GB [E] · `browser-volume:/config` has no backup [E] · `/readyz` GET wakes the edge [C] · cost trajectory above hard limit [E] · no retention/privacy policy beyond in-memory audit caps [E].

## 12. Anti-claims (must not be promised)

No UI is implemented · no GA · no `//content` · no OTP auto-fill (wiring absent) · no real mailbox support · no durable single-use across restarts by default · no capability enforcement in prod by default · no profile copy · no CEF AX support · no M3 pass · no §12-6 closure · no Railway migration/cancel · no remote access in P0 (loopback only) · no token in the page · no fake counters/bars/timers (C11/C12/C15 absent) · no captcha solver · no secret value ever in the UI. [E]

## 13. Evidence index

**Anchor docs (this snapshot):** [`../V1-UI-UX.md`](../V1-UI-UX.md) (spec-only status, principles, components/brand, queue/takeover, challenge/TOTP/secret cards, copy/a11y/mobile, honest map + operator decisions) · [`../V1-BACKLOG.md`](../V1-BACKLOG.md) (capacity, auth/OTP/ P1 residues, packaging, Railway/OpenCode ops, operator decisions) · [`../HUMAN-CONTROL.md`](../HUMAN-CONTROL.md) (lease/queue states, tokens/TTLs, WS v1, surface, security/audit, limits, auth engine) · [`../SECURITY.md`](../SECURITY.md) (blind fill, capability, B10, audit/gaps, OTP, HumanControl tokens, residues) · [`../OTP.md`](../OTP.md) · [`../VAULT-AUDIT.md`](../VAULT-AUDIT.md) · [`../LIMITATIONS.md`](../LIMITATIONS.md) · [`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) · [`../ARCHITECTURE.md`](../ARCHITECTURE.md) · [`../FLARE-AUDIT-TUNNEL.md`](../FLARE-AUDIT-TUNNEL.md) · [`../QUICKSTART.md`](../QUICKSTART.md) · [`../BRAND.md`](../BRAND.md).

**Research cross-references:** [`RESEARCH-WORKFLOW-LEARNER-UX.md`](RESEARCH-WORKFLOW-LEARNER-UX.md) · [`RESEARCH-INTERVENTION-BRIDGE.md`](RESEARCH-INTERVENTION-BRIDGE.md) · [`RESEARCH-BRIDGE-ARCHITECTURE.md`](RESEARCH-BRIDGE-ARCHITECTURE.md) · [`OPENCODE-DECOUPLING.md`](OPENCODE-DECOUPLING.md) · [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md) · [`CAPACITY-ADMISSION.md`](CAPACITY-ADMISSION.md) · [`OTP-TLS.md`](OTP-TLS.md) · [`RESEARCH-INFRA-HOSTING.md`](RESEARCH-INFRA-HOSTING.md) · [`README.md`](README.md).

**Code anchors (same snapshot):** `rust/crates/browse-relay/src/{serve,origins,protocol, paths,log,human_control,handoff_card}.rs` · `rust/crates/rowser-stream/src/{protocol, server,coords,crop,token,state,auth,inject,error,gate,notify}.rs` · `rust/crates/browse-page/src/{secret,rowse}.rs` · `rust/crates/rowser-vault/src/{fill,replay, audit,totp}.rs`, `otp/mod.rs` · `rust/crates/rowser-pack/src/limits.rs` · `package.json:25-32` · `vite.config.ts:12-38` · `vite.content.config.ts` · `src/status/*.tsx` · `src/content/page-status.ts` · `src/background/handoff-notice.ts` · `public/manifest.json` · `scripts/{package,release-check,binary-size,npm-package}.ts` · `binary-size-baseline.json` · `rust/script/release.sh` · `.github/workflows/{ci,perf}.yml`.

**External (read-only), accessed 2026-12-17:** bundlephobia size API for `preact`, `@preact/signals`, `htm`, `solid-js`, `svelte`, `lit`, `@kobalte/core`; npm registry for `@opencode/ui@2.4.3` and `bits-ui`; docs.rs for `include_dir` and `rust-embed`; OWASP Content Security Policy Cheat Sheet; `krausest.github.io/js-framework-benchmark`; `solidjs.com`; `svelte.dev` docs.

**Provenance:** consolidated from the seven F1 lane reports of the `f11` swarm (2026-12-17) plus the front-1 synthesis report; lane reports hold the full evidence for each claim and are not linked here because they live outside this repository.
