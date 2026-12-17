# Rowser — consolidated measured state (phases 0–12, 2026-12-17)

> **Status:** pilot **0.0.1** (inherited internal numbering `0.4.0`), in evolution and to be
> tested; **pilot ≠ GA**. Formal acceptance is the **operator's** (never declared by an agent);
> **§12-6 remains open**; **M3 remains open**; **Railway is kept for now** as the
> development/operator environment; MCP counts are **35/36 OFF** and **46/47 ON**; protocol
> **v3**; **no `//content`**. This document is the dated consolidation of measured state
> across phases 0–12. It cites the canonical docs and dated research notes for detail; it does
> not replace the per-topic docs and does not approve any operator gate.

## 1. Current gate and repository state (measured 2026-12-17)

| Item | Measured |
|---|---|
| F12 code gate | **@ `a0ed51e`** (isolated, no parallel Chrome, `chrome_processes=0`): **F 0 / G1 0 / G2 0 / DOC 0**; G2 **1449 passed / 0 failed / 2 ignored** (137 `test result:` lines; +10 vs 1439 baseline; ignored unchanged: `screencast::tests::measure_base64_decode`, `tests::memory_after_big_results`); DOC 14 pre-existing real warnings (0 new from `ui.rs`/`build.rs`); counts **35/36 OFF** and **46/47 ON** and protocol **v3** verified by existing tests |
| Fallback-only relay UI tests | `browse-relay --test ui` with `ui-dist` absent: **10/10 passed** |
| TypeScript checks | `bun install --frozen-lockfile`, `typecheck`, `build`, `build:ui` exit 0; `ui-shell` + `status-brand` tests **36 pass / 0 fail** (680 expects); `release:check` 0 (UI shell 18,400 B; zip/tarball checks pass); `folder-shape` 0 errors/0 warnings |
| Pre-existing TS failures | `bun test ./test`: 233 pass / 8 fail, all pre-existing: 7 `publish-cws` tests need `jq` (absent) and 1 `file-size` test reflects the repo ceiling with 10 existing Rust errors; no new failures from F12 files |
| Docs / scans | F12 `verify_docs` 0: broken links, temporary-path refs, PII hits, bad assets all empty (at gate: top_md 26 / all_md 66 after the F12 research note); G-scan of 3,766 added lines: no secret/PII, no new production `unsafe`/`unwrap`/`expect`/`todo!`/`unimplemented!`/`#[allow]`, no unbounded channel, no new library beyond `@opencode/ui` removal |
| Integration tree | local `rowser-integration` branch includes the F12 code commits and post-gate docs commits (frontend implementation note, operator prompts 0–12, phases 0–12 consolidation); code gate **@ `a0ed51e`** (docs-only after gate) |
| Published remotes | **operator-authorized F12 deploy (2026-12-17):** fast-forward published to `ephemeral-co/rowser` private `main` (mirror `personal/rowser`) and `ephemeral-co/rowser-mcp` public fork `dev`; backups + G-scan done; `.github/workflows/{ci,release,perf}.yml` fixed in tree but **not published** (operator `workflow` scope gate) |
| Hygiene | Chrome 0 before/after gate; live relay `:19988` pid 558 untouched; `/root` 56% (~2.0G free); backups untouched; repo deploy = operator-authorized fast-forward publish only (no live service/Railway deploy; workflows unpublished) |

The gate evidence is summarized in
[`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md) §6. The
previous full gate was @ `9f14af6` (2026-12-16): 1439 passed / 0 failed / 2 ignored, DOC 0
(14 real warnings).

## 2. Phases 0–12 — measured outcome

Phases 0–7 are the executable roadmap phases; phases 8–9 are the 2026-12-16 continuation
(grouped as `8/9` in [`ROADMAP.md`](ROADMAP.md) and listed separately here); phases 10–12 are
the clean handoff/marco zero, F11 research and F12 frontend work. Every phase preserves pilot
**0.0.1**, formal acceptance = **operator**, **§12-6 open**, no GA, counts **35/36 OFF** and
**46/47 ON**, protocol **v3**, no `//content`.

| Phase | Date | Measured outcome | Evidence |
|---|---|---|---|
| **0** | 2026-12-15 | `rowser` CLI/package, alias, brand/docs, isolated updater and 9-tool contract; P0-R3 (`execute`/`evaluate` secret guard) and P0-R4 (Edition 2024 + workspace lints) done; legacy surface **35/36** preserved. **Not declared closed:** P0-R1 merged PR and P0-R2 org gate are parked operator gates. | [`ROADMAP.md`](ROADMAP.md) §3/§12; [`LIMITATIONS.md`](LIMITATIONS.md) |
| **1** | 2026-12-15 | Isolated Raptor process-per-Raptor + Flank; 2 Raptors without shared cookie/storage; egress/bypass/WebRTC measured via closed tool; **407 authenticated** HTTP + HTTPS `CONNECT`; 1 h soak measured (requested=3600 s, elapsed=3600.17 s, RSS slope −0.1 kB/s, fds 10→10, threads 6→6, zombies 0→0); `spawn_raptor`/`hunt` registered; workspace gate 1094/0/2 @ `9bef366`. §12-1 met technically with reservations (public egress/public STUN/formal DNS leak not measured; HTTPS CONNECT page needs insecure flag with stub cert; 100 browser-contexts measured browser-level inside Raptor; >100/host not demonstrated); formal acceptance = operator. | [`ROADMAP.md`](ROADMAP.md) §12; [`research/EGRESS-MEASUREMENTS.md`](research/EGRESS-MEASUREMENTS.md); [`research/CDP-LIMITS.md`](research/CDP-LIMITS.md) |
| **2** | 2026-12-15 | Encrypted Imprint + clone: `rowser-imprint` crate (45 tests including profile-copy) wired into relay; CHIPS/cookies, isolated-world storage, XChaCha20-Poly1305 envelope with AAD, atomic ciphertext-only store, clone ≥2 logged-in isolated Raptors, caps → `ResourceExhausted`; IndexedDB explicit **`PartialCapture`** (real IDB not captured); 100-clone soak RSS 29,976→30,320 kB (+1.1%), fds 15→15; gate 1171/0/2 @ `3e09994`. Profile-copy is crate-only (not wired); key via env only (no KMS/rotation). Formal acceptance = operator. | [`IMPRINT.md`](IMPRINT.md); [`research/IMPRINT-PROFILE-COPY.md`](research/IMPRINT-PROFILE-COPY.md) |
| **3** | 2026-12-15 | AX perception: `ax_snapshot` (`compact`/`aria`/`ax`) without emitting `value`, `act` by `ref`/`backendNodeId` with anti-TOCTOU; corpus of 12 real pages median **92.30%** fewer tokens (`o200k_base` provisional; 4/12 pages below 80% documented); round-trip **58/58 = 100%**; p95 **375 ms** O2 (final gate rerun 462 ms; debug 613 ms); pruning proptest 300 trees; password/secret never plaintext; `mode:"aria"` byte-identical; SoM on demand with B10 before capture; gate 1218/0/2 @ `803902f`. OOPIF documented limitation; LA-P1-03 real tokenizer pending; formal acceptance = operator. | [`PERCEPTION.md`](PERCEPTION.md); [`SOM.md`](SOM.md); [`research/PERCEPTION-TOKENS.md`](research/PERCEPTION-TOKENS.md) |
| **4** | 2026-12-15 | Flare HITL per Raptor: `rowser-flare` tunnel/audit/concurrency/TTL + relay; single-use TTL tokens; pause closed at dispatch and in guarded/nested paths; 4 formal acceptance tests (Hunt of 3 with A paused, B/C complete and A resumes; token replay/expired/wrong-origin rejected; tunnel destroyed on resolve/timeout/drop; audit complete without secret/code); gate 1228/0/2 @ `bfc1628`. Reservations: real `execute` not linked in relay tests; key/replay in memory; local single-host journal; WebRTC/QUIC not started (ADR-2 only); formal acceptance = operator; not declared closed. | [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md); [`ROADMAP.md`](ROADMAP.md) §12 |
| **5** | 2026-12-15 | Vault + TOTP: OpenBao KV2 resolver (fake loopback only; no real OpenBao/TLS measured; fail-closed), capability/lease/replay + blind fill, `vault_fill` delegates to `fill_secret`, `vault_totp` RFC 6238 single-use, `SecretValue` zeroize and closed-field audit plugged into the live path, OpenBao-down → `VaultUnavailable` on fake; OTP IMAP/webhook crate-level (real mailbox = `handoff`; relay `resolve_before_flare` wiring not done); P5-08 `proxyRef` fail-closed parked; gate 1273/0/2 @ `071aa87`. Formal acceptance = operator; not declared closed. | [`VAULT-AUDIT.md`](VAULT-AUDIT.md); [`OTP.md`](OTP.md) |
| **6** | 2026-12-15 | Engine track opened by registered operator directive P6-03 (go to execute ≠ triggers satisfied). P6-01: 216 sessions, **40.1% blocked**, attribution to tells not proven; capacity bound by pid cgroup (wave 6 failed, safe ceiling 4, >100 not demonstrated); P6-02 prebuilt CEF pinned/measured, recommended not deprecated; P6-04 `engine/**` scaffold + `cxx` hello-world 5/5 standalone (not linked to workspace); P6-05 `trait Engine` + `CdpEngine` + fail-closed `ContentEngine` (26 tests), contract parity over a host process/in-memory double, rollback with tripwire+Chrome proven in scope; gate 1301/0/2 @ `11028a5`. **§12-6 NOT closed**, **no `//content`**, no production CEF engine. | [`research/P6-ENGINE.md`](research/P6-ENGINE.md); [`research/ENGINE-EVAL.md`](research/ENGINE-EVAL.md); [`research/P6-01-CORPUS.md`](research/P6-01-CORPUS.md) |
| **7** | 2026-12-15/16 | HumanControl / Flare Handoff product: `rowser-stream` merged (states/lease, `rstr1` single-use HMAC TTL tokens, WS v1 binary frames with latest-only hub and ack window 8, full input with p95 ≤250 ms asserted and 54–71 ms measured, `GatedTab` agent pause, crop, disconnect/reconnect, multi-operator, HMAC webhook/CLI), `human_control` in Rowser profile, no deploy. Phase 7 consolidation/stress/visual: 9 new stress tests, findings A1/A2/M1–M3/B1–B5 logged; V1 UI/UX spec + visual kit + swarm brand preference; UI not implemented in this phase; gate 1347/0/2 @ `7e2767c` (130 result lines; DOC 0 13 real warnings; counts 35/36 OFF + 46/47 ON; protocol v3). Pilot 0.0.1 ≠ GA; formal acceptance = operator; §12-6 open. | [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md); [`research/STREAM-RESEARCH.md`](research/STREAM-RESEARCH.md); [`V1-UI-UX.md`](V1-UI-UX.md) |
| **8** | 2026-12-16 | Continuation fixes/profile/doctor/docs canon/publish: A1 imprint plaintext cap fixed; B1 envelope metadata AEAD + snapshot cross-check; M1 host line cap (`MAX_FRAME_BYTES` 8 MiB) and fail-closed close/kill; M2 bounded channels (256) across the four non-CDP paths with drop counters; B2 `StreamServer::shutdown` tracks connections (`JoinSet`, close 1001, 2 s grace); B3 durable metadata-only replay opt-in via envs; B4 `#![deny(unsafe_code)]` in `rowser-stream`/`rowser-flare` + `// SAFETY:` marker; A2 workflows fixed in tree (`-p rowser`, `@ephemeral/rowser`, `release.yml` dispatch; **not published**); B5 per-target `binary-size.ts` baseline empty until CI seeds it; Rowser profile ON by default (**46/47**) and legacy `browse`/`ephemeral-browse` aliases OFF (**35/36**); read-only `rowser doctor [--json]` + `deploy/` artifacts; auth P1 real `FactorBackend` + `DriverEvidenceSource` + `human_control` `apply`; docs EN canon (55 md, 762 relative links 0 broken); repos published except workflows (`ephemeral-co/rowser` private, sanitized history; `ephemeral-co/rowser-mcp` public fork); gate 1413/0/2 @ `240fabf` (133 result lines; +66 vs 1347; DOC 0 14 real warnings). | [`ARCHITECTURE.md`](ARCHITECTURE.md); [`SECURITY.md`](SECURITY.md); [`V1-BACKLOG.md`](V1-BACKLOG.md); [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md) |
| **9** | 2026-12-16 | Continuation measured: CEF runtime spike real (prebuilt CEF `156.0.35+gee5e2fa`/Chromium `156.0.8078.149` headless without X11; minimal C++ host speaking HostOp JSONL v1 driven through `ContentEngine`/`HostBackend`: handshake 93 ms, navigate 43 ms, smoke 737 ms; open/read/fill/click/close real; `ax_snapshot` `Unsupported`; not a production engine; §12-6 open); capacity/admission bounded (`rowser-pack::admission` weighted gate + bounded queue + typed refusal; envs clamped 1–8; 4 concurrent Raptors safe; wave 6 partial 2/6 at `pids.current` 957/1000; >100/host not demonstrated); M3 debug @ `9f14af6`: p95 **741 / 674 / 868 ms** (p50 600/583/619), all pass debug budget <1000 ms, **none under the 500 ms O2 budget**; auth P1 automatic path e2e with Rowser profile ON (`factor_p1_e2e.rs`: real Chrome, loopback TLS synthetic TOTP fixture, `factor_accepted`/`advanced=true`, ≥2 closed boolean signals, replay rejected, no secret in output/audit/journal, no orphans; flag-OFF child remains `handoff`; browse-relay 361/0/1); OTP IMAP implicit TLS 993 offline (`TlsImapTransport`, verification always on, 7 loopback TLS tests; real mailbox = `handoff`; relay `resolve_before_flare` wiring still pending); P6-01 egress readiness harness + loopback fixture PASS (public controlled egress still operator gate); low-cost pluggable V1 research (P0 1 x86 host 4/8 ≤8/16, relay co-located, admission 4–8 + queue, BYO agent via MCP/CLI, backup €0–3.20 → **≈ €6–20/month excl. VAT, typical €8–15**; no purchase/provisioning/DNS/deploy; Railway kept for now); `/root` relieved 95% (271 MB free) → 55% (~2.1 GB free) via preserved moves (sha256 manifests + symlinks; nothing deleted); local hardening `69dcb84` (bounded CDP queue 256 + 32-session semaphore, panel lazy purge; not deployed); gate 1439/0/2 @ `9f14af6` (136 result lines incl. 15 doc-tests; +26 vs 1413/0/2; DOC 0 14 real warnings). | [`research/CEF-RUNTIME-SPIKE.md`](research/CEF-RUNTIME-SPIKE.md); [`research/CAPACITY-ADMISSION.md`](research/CAPACITY-ADMISSION.md); [`research/OTP-TLS.md`](research/OTP-TLS.md); [`research/P6-01-EGRESS.md`](research/P6-01-EGRESS.md); [`research/LOW-COST-V1.md`](research/LOW-COST-V1.md); [`research/RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md) |
| **10** | 2026-12-16 | Clean handoff / marco zero: integration `8999bc9` docs-only (code gate `9f14af6` unchanged); docs/assets `verify_docs` 0 (links, temporary-path refs, PII, assets). M3 release-profile re-measure: 3 attempts under shared loadavg 28–38 (`opt-level="z"` + hot deps opt-level 3, budget 500 ms): **FAIL 586.7 ms / FAIL 610.3 ms / PASS 491.0 ms** (p50 380/428/404) — 1/3 under budget, no repeatable pass claimed, **M3 open**; P6-01 egress loopback fixture PASS (1 test, 0.57 s; local recording proxy saw `p6-egress.invalid` and expected title; no clean public egress). OpenCode decoupling inventory [`research/OPENCODE-DECOUPLING.md`](research/OPENCODE-DECOUPLING.md) (459 lines): 436 files mention `opencode` (rust 108, cli/src 80, cli/test 56, src 21, docs 59, scripts/deploy/.github 17), 78 distinct `OPENCODE_BROWSER_*` env names, 4 OpenCode-Browser HTTP headers, pairing v3 (+v2 accepted), protocol 3/min 3, 3 `ROWSER_*` aliases, 4 CLI bin aliases, ~20 external agent adapters, no LLM SDK/embedded agent, no OpenCode runtime dependency; operator clarification: MCP remains the OpenCode browse fork, keep fork/protocol v3/env compatibility, decouple direct OpenCode product assumptions, agent-first MCP with optional future CLI seams; 11 open questions in §8. Railway read-only ledger: cost **$16.38 current / $40.43 estimated > hard 30** (soft 15 exceeded; memory 85% of spend), `opencode-data` volume API 4689.3/5000 MB = **93.8%** vs local `df /root` **56%** (~2.1G free; platform metric lagging/high-water), `opencode` 1 h memory max **8.00/8 GB**, OpenCode DB live 451,325,952 B (~165–167 MB recoverable by `VACUUM` in an operator window), receiver retention 2500 vs target 48; Railway kept for now by operator decision, no mutations; backups 40 tarballs (36 hourly + 4 predeploy) preserved; Gemini HQ swarm icon published; handoff clean awaiting operator directives. | [`LIMITATIONS.md`](LIMITATIONS.md); [`V1-BACKLOG.md`](V1-BACKLOG.md); [`research/OPENCODE-DECOUPLING.md`](research/OPENCODE-DECOUPLING.md); [`research/LOW-COST-V1.md`](research/LOW-COST-V1.md) |
| **11** | 2026-12-17 | F11 research swarm: 40 lanes (32 read-only research + 4 synthesis + 4 docs publication; 27 free-model lanes + 13 paid fallback `opencode-go/deepseek-v4.1-flash#max`). Delivered 4 dated research notes + index: [`FRONTEND-MINIMAL-TOUCH.md`](research/FRONTEND-MINIMAL-TOUCH.md) (402 lines), [`EXTENSION-HANDOFF-RESOURCES.md`](research/EXTENSION-HANDOFF-RESOURCES.md) (420), [`ENGINE-PERFORMANCE-PARALLELISM.md`](research/ENGINE-PERFORMANCE-PARALLELISM.md) (420), [`HARNESS-PLUG-AND-PLAY-FEFO.md`](research/HARNESS-PLUG-AND-PLAY-FEFO.md) (319); 5 docs-only commits, diff 8999bc9..9b14860 = 5 files +1565 lines, integration `9b14860`; 158 relative links checked 0 broken; no temporary or scratch paths in docs; no secret/PII; no code/test/config/protocol/canonical-doc changes; published fast-forward: `ephemeral-co/rowser` private main `0cfbf88`→`ad3cccd` (mirror synced), `ephemeral-co/rowser-mcp` public fork dev `ecfdcc7`→`5ff27c6` (workflows untouched); code gate `9f14af6` unchanged; counts 35/36 OFF + 46/47 ON; protocol v3. | [`VISION.md`](VISION.md); [`V1-UI-UX.md`](V1-UI-UX.md); research notes listed |
| **12** | 2026-12-17 | F12 frontend minimal-touch: **P0 static preview shell served by relay at `/ui/`** (tokenless GET/HEAD static branch; deterministic embed of `ui-dist` or committed `ui-fallback/index.html`; `/ui` 308; index `no-cache` + strong SHA-256 ETag; immutable hashed assets; misses existing JSON 404, no SPA fallback; non-GET/HEAD falls through to Bearer; CSP + nosniff + no-referrer; no `Set-Cookie`/`Content-Encoding`; 10 raw-TCP tests, fallback-only 10/10). Shell `ui/`: Handoff (default)/Hunts/Vault/Settings hash routes, calm `Nothing waiting for you.`, disabled `Example only — static, not live` previews with visible reasons, fictional `vault://browser/example/*` refs, `[hidden: N characters]`, B10 capture-veto wording, OTP parked, doctor/installer copy honest, no fake metrics, no storage/cookies/service worker/token/remote fonts, a11y landmarks/skip link/44 px/reduced motion/dark+light; official swarm icons as byte copies. Measured budget `ui-build.json`: total **18,400 B raw** (index 8,163 B ≤8 KiB with 29 B headroom; CSS 7,474; JS 473; icons 2,290; proposed ceiling ≤256 KiB unsigned OP-3); `release-check` asserts budget/version/no map/pairing/assets. Extension decoupling: `@opencode/ui` removed (8,717,743 B / 1,762 files before removal; lock −483 lines; 153 packages remain), Rowser-owned components/tokens, official swarm icons `16/32/192`, manifest key/name/permissions/version/content script/protocol untouched; `dist/` 536,248→**319,236 B** (−40.5%), release zip 157,349→**129,201 B** (−17.9%); `cli/src/fs-durability.ts` effect import removed for root-only typecheck; workflows `ci/release/perf` run `build:ui` in order in tree but remain unpublished. Rust frontend exploration (10 read-only lanes): keep static P0 embedded in relay + Solid extension pages; reject WASM/SSR runtime/native/new crates now; after gates open, in-process Rust read-model over existing `LeaseView` fields + visible-only ≥5 s polling `no-store` + short-lived read-only session, with trigger+bench+ADR for SSE/WS/SSR/WASM/native. **Data-bearing UI is NOT implemented** (Q2/OP-5, C13, UI/UX-03, OP-6 open). Gate @ `a0ed51e` **1449/0/2**, DOC 0, counts/protocol v3; docs consolidation + operator-prompts research added post-gate; operator-authorized deploy published fast-forward 2026-12-17 (workflows unpublished). | [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md); [`research/FRONTEND-MINIMAL-TOUCH.md`](research/FRONTEND-MINIMAL-TOUCH.md); [`V1-UI-UX.md`](V1-UI-UX.md); [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md) |

## 3. Human surface today (P0 static preview shell)

What **exists** at `/ui/` (served by the relay; detailed in
[`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md)):

- Static HTML/CSS/JS shell with four hash routes (`#handoff` default, `#hunts`, `#vault`,
  `#settings`; unknown routes fall back to Handoff).
- Calm empty state `Nothing waiting for you.`; every work view shows a clearly labeled
  `Example only — static, not live` preview with disabled controls and visible reasons.
- Secret-safe placeholders only: fictional `vault://browser/example/*` refs,
  `[hidden: N characters]` result placeholder, B10 capture-veto wording, OTP parked.
- No fake metrics/counts/timers, no `//content`, no GA claims; no inline script/style or
  event handlers, no forms/inputs/embeds, no `data:`/`javascript:` URLs, no remote URLs/fonts,
  no cookies/storage/service worker/IndexedDB, no bearer token in HTML/JS/URL/DOM.
- Accessible static baseline: landmarks, skip link, one `h1` per view, `aria-current`,
  `role=status aria-live=polite aria-atomic=true` region, 44 px targets, 3 px focus ring with
  2 px offset, reduced motion, dark/light tokens, no-JS readability fallback.
- Official swarm mark used as byte copies (`swarm-icon-16.png`, `swarm-icon-32.png` in `/ui/`;
  `16/32/192` in the extension), never redrawn/recolored.
- Relay contract: `/ui` 308 → `/ui/`; `/ui/` and `/ui/index.html` `no-cache` + strong ETag
  (quoted SHA-256 hex); `/ui/assets/*` immutable (`max-age=31536000`); `If-None-Match`
  weak/quote-aware/`*`/multiple → 304; HEAD same as GET; misses reuse the existing JSON 404;
  non-GET/HEAD falls through to the Bearer gate; every UI-branch response carries the exact
  CSP (`default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:;
  connect-src 'self' ws://127.0.0.1:*; font-src 'none'; object-src 'none'; base-uri 'none';
  form-action 'none'; frame-ancestors 'none'`) + `X-Content-Type-Options: nosniff` +
  `Referrer-Policy: no-referrer`; no `Set-Cookie`, no `Content-Encoding`, no `Vary`.
- Build/budget: `vite.ui.config.ts` (Vite 8, base `/ui/`, out dir
  `rust/crates/browse-relay/ui-dist`, no source maps, hashed assets, `ui-build.json` evidence
  not served); `scripts/ui-budget.ts` + `scripts/release-check.ts` assert version/budget/no
  map/pairing/assets/fallback placeholder; `ci.yml`/`release.yml`/`perf.yml` run `build:ui`
  in the required order in tree (not published); `.gitignore` ignores `ui-dist/`;
  `rust/script/release.sh` header + `RELEASING.md` note the order.

What does **not exist** (open/gated):

- **Data-bearing product UI**: no live Handoff queue/Flare viewer, no wired actions, no
  connected API calls or bearer/token in the page, no HITL flow UI, no screenshot/recording
  from the product. Blocked on Q2/OP-5 (data access without Bearer in page), C13
  (hostname/auth/tenancy; remote/mobile), UI/UX-03 (high-impact policy), OP-6 (out-of-band
  token delivery), OP-13 (protocol gaps) and the stack/budget sign-off OP-3.
- **Product/spec screens** from [`V1-UI-UX.md`](V1-UI-UX.md) remain specification:
  Hunt/Swarm/Packs/Flare takeover/challenge crop/TOTP approval/SecretValue confirmation,
  metrics aggregation, scheduler, onboarding flow, mobile/PWA.
- **Parked/not shipped:** OTP auto-fill (`resolve_before_flare` unwired; real mailbox =
  human `handoff`), profile copy (crate-only), capability enforcement default OFF, durable
  replay opt-in crate-only (relay factor replay in memory), remote/mobile/PWA, lightweight
  installer/managed runtime (Mode 1/2/Native Messaging are brainstorm ideas only), real
  screenshots.

## 4. Open operator gates and residuals (nothing self-approved)

- **UI/frontend:** UI/UX-03 (high-impact policy), C13 (hostname/auth/tenancy; loopback vs
  remote; Vault/Metrics on desktop v1), **OP-3** stack/budget sign-off (proposed ≤256 KiB
  raw: index ≤8 KiB, CSS ≤32, JS ≤200, icons ≤16; measured 18,400 B; index 29 B headroom),
  **OP-4** vector/high-resolution brand asset (only raster official derivatives used),
  **OP-10** copy/nav/i18n/anti-fatigue/screenshot policy + C11–C15, **Q2/OP-5** data access
  without Bearer in the page, **OP-6** out-of-band token delivery, **OP-13** protocol gaps
  P-1..P-13; UX-03/C13/OP-3/OP-4/OP-10/C3/C11–C15 remain operator decisions.
- **Other open gates:** formal acceptance of phases 0–12 and pilot/GA decision (acceptance =
  operator); **§12-6** (triggers 1/2/3 without complete evidence; CEF runtime spike executed
  but no production engine and AX unsupported; operator decision/amendment on “CEF evaluated
  and passed over” pending); **M3** (no repeatable <500 ms O2/release pass; needs idle-host
  measurement); GitHub `workflow` scope to publish `.github/workflows/{ci,release,perf}.yml`
  (fixed in tree, unpublished; no Actions run, binary-size baseline empty until real CI
  run); OP-7 OTP wiring (parked; real mailbox = `handoff`), OP-8 vault hygiene
  (`browser/github/totp_secret` recovery code consumed), OP-9 replay/registry defaults,
  OP-11 Railway cost/hard limit/mutations (Railway kept for now), OP-12 release
  gate/binary baseline; D2–D8 visibility/license/archive/destination/branches/default
  branch; low-cost V1 plan provider/purchase/DNS/deploy; Railway ledger items (cost
  $16.38 current / $40.43 estimated > hard 30, volume API 93.8% vs local 56%, `VACUUM`
  ~165–167 MB in an operator window, receiver retention 2500→48, inert automations/watchdog,
  OpenBao audit/HUP, healthchecks R5, deploy hardening `69dcb84`, backup/recovery);
  axe unavailable offline (manual static a11y smoke checklist passed; operator Chrome smoke
  optional); pre-existing TS failures untouched (7 `publish-cws` need missing `jq`; 1
  `file-size` ceiling test reflecting 10 existing Rust errors); `binary-size` baseline not
  seeded locally because `zig`/`cargo-zigbuild` are absent (CI seeds real `linux-x64`; no
  fake host baseline).
- **Invariants preserved:** no secret/PII in chat/prompt/log/report/commit/UI; no captcha
  bypass/solver; no new `unsafe` outside `rowser-ffi`; no new production
  `unwrap`/`expect`/`todo!`/`unimplemented!`/`#[allow]`; no new library without
  trigger/bench/ADR; no unbounded channels; no `//content`; no fake metrics; counts
  **35/36 OFF** and **46/47 ON**, protocol **v3**; live relay `:19988` pid 558 untouched;
  backups never deleted; no force-push.

## 5. Canonical links

- Status and indexes: [`README.md`](README.md) · [`LIMITATIONS.md`](LIMITATIONS.md) ·
  [`ROADMAP.md`](ROADMAP.md) · [`V1-BACKLOG.md`](V1-BACKLOG.md) ·
  [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md) · [`VISION.md`](VISION.md) ·
  [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md)
- Architecture, security and protocol: [`ARCHITECTURE.md`](ARCHITECTURE.md) ·
  [`SECURITY.md`](SECURITY.md) · [`TOOLS.md`](TOOLS.md) · [`MCP.md`](MCP.md) ·
  [`INTEGRATION.md`](INTEGRATION.md) · [`QUICKSTART.md`](QUICKSTART.md)
- Engine, perception, vault, HITL: [`PERCEPTION.md`](PERCEPTION.md) ·
  [`SOM.md`](SOM.md) · [`IMPRINT.md`](IMPRINT.md) · [`VAULT-AUDIT.md`](VAULT-AUDIT.md) ·
  [`OTP.md`](OTP.md) · [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) ·
  [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md)
- Human surface and brand: [`V1-UI-UX.md`](V1-UI-UX.md) ·
  [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) · [`BRAND.md`](BRAND.md) ·
  [`V1-LAUNCH-VISUAL.md`](V1-LAUNCH-VISUAL.md) ·
  [`V1-VISUAL-DISCOVERY.md`](V1-VISUAL-DISCOVERY.md)
- Research and evidence: [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md) ·
  [`research/FRONTEND-MINIMAL-TOUCH.md`](research/FRONTEND-MINIMAL-TOUCH.md) ·
  [`research/EXTENSION-HANDOFF-RESOURCES.md`](research/EXTENSION-HANDOFF-RESOURCES.md) ·
  [`research/ENGINE-PERFORMANCE-PARALLELISM.md`](research/ENGINE-PERFORMANCE-PARALLELISM.md) ·
  [`research/HARNESS-PLUG-AND-PLAY-FEFO.md`](research/HARNESS-PLUG-AND-PLAY-FEFO.md) ·
  [`research/OPENCODE-DECOUPLING.md`](research/OPENCODE-DECOUPLING.md) ·
  [`research/CAPACITY-ADMISSION.md`](research/CAPACITY-ADMISSION.md) ·
  [`research/CEF-RUNTIME-SPIKE.md`](research/CEF-RUNTIME-SPIKE.md) ·
  [`research/ENGINE-EVAL.md`](research/ENGINE-EVAL.md) ·
  [`research/P6-ENGINE.md`](research/P6-ENGINE.md) ·
  [`research/P6-01-CORPUS.md`](research/P6-01-CORPUS.md) ·
  [`research/P6-01-EGRESS.md`](research/P6-01-EGRESS.md) ·
  [`research/OTP-TLS.md`](research/OTP-TLS.md) ·
  [`research/LOW-COST-V1.md`](research/LOW-COST-V1.md) ·
  [`research/RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md)
- History: [`history/README.md`](history/README.md) · [`history/V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md) ·
  [`history/ROADMAP-LOG.md`](history/ROADMAP-LOG.md)
