# Rowser backlog (findings + open decisions)

> Current as of 2026-12-18 (F16 integrated hardening + latest full gate @ `dc84157`,
> 1483/0/2; integration @ `dc84157` clean; F15 local UI/verification historical). Pilot
> 0.0.1; formal acceptance = operator; §12-6 not closed; M3 open; no GA; Railway kept for
> now; counts 35/36 OFF and 46/47 ON; protocol v3; no `//content`. Items delivered by the
> continuation/F12/F13/F14/F15/F16 lanes are marked **FIXED**/delivered with the measured
> evidence; everything unmarked is still a gate or an operator decision. Canonical index:
> [`README.md`](README.md); consolidated state: [`CONSOLIDATION.md`](CONSOLIDATION.md);
> active workstreams: [`ACTIVE-BACKLOG.md`](ACTIVE-BACKLOG.md); limits:
> [`LIMITATIONS.md`](LIMITATIONS.md); launch gates: [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md).

## F16 delivered (2026-12-18; integrated @ `dc84157`; local only, no deploy)

- **Integration:** `rowser-integration` @ **`dc84157`** clean; 5 local commits on top of
  `0ed147d`: `a22369e` Rust/harness, `bb95108` release manifest, `08f3813` Railway smoke,
  `002ed1a` UI QA, `dc84157` docs F15; all local only, no push/deploy.
- **Full isolated gate @ `dc84157`:** F 0 / G1 0 / G2 0 / DOC 0 / G2_fallback 0 /
  `verify_docs` 0 / gscan 0; G2 **1483 passed / 0 failed / 2 ignored** (139 result lines;
  fallback relay UI tests 13/13; ignored unchanged); debug build 0; isolated
  `check_adapters_local.py` 0; `verify_docs` top_md 45 / all_md 86 (0 broken links/var_tmp/
  PII/bad assets); gscan 3262 added lines, 0 findings.
- **TS/checks:** typecheck/build/build:ui/release:check/release:prep/mobile-validate/
  folder-shape/node/bash-n/python-syntax/smoke self-test (35/35)/security-docs 0; manifest
  tests 13/13; full `bun test ./test` **262 pass / 8 fail** pre-existing (jq absent +
  file-size ceiling); `file-size.sh` 10 pre-existing errors / 22 warnings; `bun install`
  not rerun (lock/deps unchanged).
- **Delivered locally:** explicit adapter `--tools plain` for opencode/codex/claude/gemini
  (user `--tools` preserved, generic adapters unchanged) + doctor additive `adapters` block
  and `adapter-surface` check + updated `check_adapters_local.py`/`tests/adapters.rs`;
  exact client-surface map (`opencode`/`opencode-desktop` → plain, unknown → execute) +
  generic `io.rowser/sessionID` accepted before legacy `ai.opencode/sessionID` (lease
  enforcement stays off); R6-09 dead unbounded `Subscription::new`/variant removed; R6-11
  worker env upper clamp 32; local headless visual QA `scripts/ui-visual-qa.mjs` +
  [`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md) (PASS 0 failures, sampled contrast min
  6.62 light / 6.64 dark, zero external network/storage/forms; axe absent/no WCAG claim);
  combined local unsigned release manifest `scripts/release/manifest.ts` + 13/13 tests +
  `RELEASING.md` + `package.json` script (signing/publish gated); Railway smoke explicit
  flags `--edge-no-transform`/`--allow-panel-root-303`/`--self-test` (35/35) +
  `RAILWAY-PREP.md` addendum; canonical F15 docs alignment + `ACTIVE-BACKLOG.md`.
- **Not deployed / unchanged:** Railway still serves the old F13 shell (index 8,051 B /
  total 18,348 B; deployment `54bac4f9` SUCCESS); F15 local UI (23,138 B / index 8,126 B,
  66 B headroom) not deployed; no push/deploy; all operator gates remain open; PWA
  manifest/SW and data-bearing UI not implemented; APK deferred; no GA/acceptance/benchmark
  claim.

## F15 local delivery (2026-12-18; historical local verification, not deployed/gated)

- **Integration:** `rowser-integration` @ **`0ed147d`** clean; F15 local commits `339a127`
  (UI overhaul) + `0ed147d` (docs) on `074edf0`; code gate remains `83fea04`; no push/deploy.
- **Local product-style static UI overhaul:** desktop browser-like tabs, mobile bottom nav,
  static intent tile `What are we running after today?` + disabled `→ Hunt`, progressive
  `<details>/<summary>` cards, single English copy, light/dark tokens; routes preserved; no
  forms/inputs/network/storage/token/data-bearing/PWA/deps; P0 relay contract kept. Detail:
  [`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md).
- **Measured local UI (`bun run build:ui`):** index **8,126 B** sha256
  `9e0edbe938e769bd91a5c351d2d9623a36a6ffee4afe29ea149eff42b7d3c412` (budget 8,192 B → **66 B**
  headroom); CSS **12,189 B**; JS **533 B**; icons **2,290 B**; total **23,138 B** raw
  (budget 262,144 B; `ui-build.json` 0.4.0 / totalBytes 23138). Local release binary
  **10,324,272 B** sha256
  `9bb92dc988d7bd370a3f8aae8a3ddc7fa9ed5af85a6ae4e1053bc3a37d893a8b`.
- **F15 checks (local):** Rust G2 full **1460 passed / 0 failed / 2 ignored** (138 result
  lines); TS `typecheck`/`build:ui`/`release:check`/`folder-shape` exit 0 and UI tests
  **44/44** (453 expectations); local stress **PASS** (smoke 344/344; ramp 303,380 req 0
  errors; ws-burst 100/100; soak 3,000/3,000, 0 errors, p99 2.044 ms, RSS flat,
  zombies_after 0; pre-existing external zombie PID exempted only); local E2E **24 PASS / 3
  FAIL** with the 3 failures solely pre-existing external zombie assertions (functional
  Part 1 14/14 + Part 2 10/10 PASS; Chrome/relay/fixture/MCP cleanup ok). Not a full
  isolated F/G1/DOC gate rerun; all operator gates remain open.
- **Not deployed:** Railway still serves the old P0 shell (F13 baseline index 8,051 B /
  total 18,348 B; deployment `54bac4f9` SUCCESS); no new deploy/push; PWA manifest/SW and
  data-bearing UI not implemented; APK deferred. Non-claims: no GA/acceptance/benchmark.

## F13 prep + F14 dossier delivered (2026-12-17; historical gate baseline)

- **Last full code gate @ `83fea04`:** F 0 / G1 0 / DOC 0 / G2 fallback 0 / `verify_docs` 0 /
  gscan 0; G2 clean rerun **1460 passed / 0 failed / 2 ignored** (138 result lines; original
  run hit a `hunt_kill_supervisor` flake, rerun green; ignored unchanged); counts 35/36 OFF +
  46/47 ON; protocol v3. Integration tree at the F13/F14 point `rowser-integration` @
  **`074edf0`** clean; F14 dossier commits `9ac0015`, `364a11f`, `9180cbf`, `074edf0` local
  only. Current F15 integration is `0ed147d` (section above).
- **F13 TS/UI baseline (historical; still the Railway-served shell):**
  typecheck/build/build:ui/UI tests **44 pass**/release:check/folder-shape 0; full
  `bun test ./test` **241 pass / 8 fail** pre-existing (7 `publish-cws` need `jq`; 1
  `file-size` ceiling for 10 existing Rust errors). Fresh F13 `ui-dist`: **18,348 B** total
  (index **8,051 B**, 141 B headroom under 8 KiB; CSS 7,474; JS 533; icons 2,290); ui-index
  sha256 `d788bb98…fb91047`; pinned binary 10,320,176 B sha256 `e5e88e24…e6ce64`. F15 local
  build above supersedes these numbers for local builds without erasing this gate baseline.
- **Railway Mode B static web link (operator-authorized, only `/ui/`):** existing service
  `opencode-thin-api`, deployment **`54bac4f9-e7b1-484d-9669-3636c76dd783` SUCCESS**, **0 new
  services/volumes**, link https://opencode-thin-api-production.up.railway.app/ui/ (temp-copy
  deploy; original `ephemeral-opencode` repo untouched). Edge requires `Cache-Control:
  no-transform` (Hikari gzip/weak ETag/Vary otherwise) — documented deviation from local
  exact `no-cache`/`immutable`; public `smoke_ui.py --url` 438/469; public stress ≤16 workers:
  **7,548 req, 0 errors**, RPS 142.8/467/652/625, p99 25.92/28.62/58.30/94.63 ms, CPU ≤0.006,
  mem ~0.065 GB, `/health` 200, service SUCCESS. PWA manifest/SW not enabled; APK deferred to
  isolated research session.
- **Local real E2E (`v-e2e-real`):** **PASS 27/27** (Part 1 UI 15, Part 2 real automations
  12; Chrome CfT headless local + extension + isolated relay + MCP OpenCode-like plain 45 /
  claude-code concurrent; local stress and universal harness PASS; remote browser loopback
  **BLOCKED**). No market/benchmark claims.
- **F13/F14 docs:** [`RELEASE-PREP.md`](RELEASE-PREP.md), [`MOBILE-PREP.md`](MOBILE-PREP.md),
  [`RAILWAY-PREP.md`](RAILWAY-PREP.md), [`SECURITY-2FA-STEPUP.md`](SECURITY-2FA-STEPUP.md),
  [`RELEASE-SECURITY-STATUS.md`](RELEASE-SECURITY-STATUS.md),
  [`PERF-BLOAT-PLAN.md`](PERF-BLOAT-PLAN.md),
  [`PERF-STRESS-ENGINE-NEXT.md`](PERF-STRESS-ENGINE-NEXT.md), [`STRESS-PLAN.md`](STRESS-PLAN.md),
  [`UI-WEB-READINESS.md`](UI-WEB-READINESS.md),
  [`OPENCODE-HARNESS-PREP.md`](OPENCODE-HARNESS-PREP.md),
  [`HARNESS-FEFO-OPS-NEXT.md`](HARNESS-FEFO-OPS-NEXT.md),
  [`PUZZLE-HANDOFF-SPEC.md`](PUZZLE-HANDOFF-SPEC.md),
  [`UI-EXT-HANDOFF-NEXT.md`](UI-EXT-HANDOFF-NEXT.md), [`M3-BENCH.md`](M3-BENCH.md),
  [`RELAY-HARDENING.md`](RELAY-HARDENING.md). All open gates unchanged.

## F12 delivered (2026-12-17, historical; superseded by F13 gate @ `83fea04` and F15 local UI, not deployed)

- **P0 static preview shell at `/ui/`** served by the relay: deterministic embed
  (`rust/crates/browse-relay/build.rs`; `ui-dist` or committed `ui-fallback/index.html`),
  tokenless GET/HEAD branch in `src/ui.rs` after Fetch-Site and before Bearer; `/ui` 308;
  `/ui/` + `/ui/index.html` `no-cache` + strong SHA-256 ETag; `/ui/assets/*` immutable;
  misses reuse existing JSON 404 (no SPA fallback); POST/non-GET/HEAD falls through to
  Bearer; exact CSP + nosniff + no-referrer; no `Set-Cookie`/`Content-Encoding`; 10 raw-TCP
  tests, fallback-only 10/10.
- **Shell source** `ui/` + `vite.ui.config.ts` + `bun run build:ui` + `scripts/ui-budget.ts`
  + `scripts/release-check.ts` asserts: Handoff (default)/Hunts/Vault/Settings hash routes;
  calm `Nothing waiting for you.`; disabled `Example only — static, not live` previews with
  visible reasons; fictional `vault://browser/example/*` refs; `[hidden: N characters]`;
  B10 capture-veto wording; OTP parked; doctor/installer copy honest; no fake metrics; no
  inline script/style/forms/inputs/embeds; no storage/cookies/service worker/token/remote
  URLs/fonts; a11y landmarks/skip link/44 px/reduced motion/dark+light; official swarm icons
  byte copies. Measured budget `ui-build.json`: **18,400 B raw** (index 8,163 B ≤8 KiB with
  29 B headroom; CSS 7,474; JS 473; icons 2,290) vs proposed ≤256 KiB ceiling (**OP-3
  unsigned**).
- **Extension decoupling:** `@opencode/ui` removed (8,717,743 B / 1,762 files before removal;
  `bun.lock` −483 lines; 153 packages remain); Rowser-owned `src/status/components/` +
  tokens; official `swarm-{16,32,192}.png` byte copies; manifest key/name/permissions/
  version/content script/protocol untouched; `dist/` 536,248→**319,236 B** (−40.5%), release
  zip 157,349→**129,201 B** (−17.9%); `cli/src/fs-durability.ts` effect import removed for
  root-only typecheck. `ci.yml`/`release.yml`/`perf.yml` run `build:ui` in order in tree but
  remain unpublished.
- **Gate @ `a0ed51e`:** F 0 / G1 0 / G2 0 / DOC 0; **1449 passed / 0 failed / 2 ignored**
  (137 result lines; +10 vs 1439); DOC 14 pre-existing real warnings, 0 new; fallback-only
  10/10; TS install/typecheck/build/build:ui/UI+status tests (36 pass)/release:check/
  folder-shape PASS; `bun test ./test` 233 pass / 8 fail pre-existing (7 `publish-cws` need
  missing `jq`; 1 `file-size` ceiling test for 10 existing Rust errors); `verify_docs` 0;
  counts 35/36 OFF + 46/47 ON; protocol v3; Chrome 0 before/after; operator-authorized repo publish fast-forward 2026-12-17 (workflows unpublished; no live deploy).
- **Rust frontend exploration (10 read-only lanes):** keep static P0 embedded in relay +
  Solid extension pages; reject WASM/SSR runtime/native/new crates now; conditional
  in-process read-model after gates open with trigger + bench + ADR.
- **Not delivered (open gates):** data-bearing UI (Q2/OP-5, C13, UI/UX-03, OP-6), OTP
  auto-fill (parked), profile copy (crate-only), capability enforcement (default OFF),
  durable replay (opt-in crate-only), remote/mobile/PWA (PWA manifest/SW not enabled; APK
  deferred to isolated research), installer Mode 1/2 (brainstorm only), real screenshots,
  published workflows (token lacks `workflow` scope), automated axe run offline (manual
  static a11y checklist passed; operator Chrome smoke optional).

## 1. Stress findings (A1/A2/M1–M3/B1–B5) and capacity

| ID | Sev. | Finding | Suggested owner | Plan |
|---|---|---|---|---|
| CAP | Medium | Hunt capacity/admission: no relay-wide admission with a bounded queue before spawning, and no real-Chrome capacity table on the merged tree; wave 6 failed at the shared pid cgroup (2/6, `pids.current` 957/1000) while 4 concurrent Raptors stayed clean. | `browse-relay` / `rowser-pack` / docs | **FIXED with limits (2026-12-16, `f8-capacity-admission`):** weighted bounded admission gate in `rowser-pack::admission` + relay-wide hunt admission (`OPENCODE_BROWSER_HUNT_MAX_RAPTORS`/`_MAX_INFLIGHT`/`_MAX_QUEUE`, clamp/fallback never panic; overload → typed refusal before any spawn; default hunt contract/schema unchanged); real-Chrome waves measured (4 safe; wave 6 is not a capacity number). Dedicated-host waves without the shared pid cap remain open ([`CAPACITY-ADMISSION.md`](research/CAPACITY-ADMISSION.md)). |
| A1 | **High** | Inconsistent imprint cap at the boundary: plaintext up to `MAX_IMPRINT_BYTES` encrypts, but ciphertext (+16 B tag) is rejected by `validate` — unusable envelope in `(MAX-16, MAX]`. Evidence: new test `p7_imprint_stress.rs`. | `rowser-imprint` | **FIXED (2026-12-16, `p8-imprint-fixes`):** `MAX_IMPRINT_PLAINTEXT_BYTES = MAX_IMPRINT_BYTES - IMPRINT_AEAD_TAG_BYTES`; encrypt refuses above it and re-checks the ciphertext cap; boundary test `MAX-16` ok / above fail-closed. |
| A2 | **High** (CI/release) | Stale workflows after rename: `ci.yml`/`perf.yml` use `-p browse` (real package is `rowser`); scripts point to nonexistent `release.yml` and npm `@opencode/browse` vs `@ephemeral/rowser`. Pilot 0.0.1 with no functional pipeline in this tree. | CI/GitHub/installer | **FIXED (2026-12-16, `p8-ci-release`):** workflows use `-p rowser`/`rowser`; `release.yml` exists as a `workflow_dispatch` dry run; npm identity `@ephemeral/rowser(-<target>)`; per-target `scripts/binary-size.ts`. Locally validated (YAML parse, typecheck, `bun run release:check`, package dry run); **no GitHub Actions run executed** yet. The workflows are fixed in the integration tree but **not published to GitHub** because the current `gh` token lacks the `workflow` scope (`gist, read:org, repo`) — operator gate. |
| M1 | Medium | Host content does not close on malformed frame/wrong id (`content_host.rs` reads line without cap; wrong parse/id does not call `close_with`). Host is trusted local (not a sandbox): impact = robustness/DoS by a broken host. | `rowser-engine` | **FIXED (2026-12-16, `p8-engine-host`):** capped line reader (`MAX_FRAME_BYTES` 8 MiB) and fail-closed `close_with`/`start_kill` on over-cap, unparseable JSON, wrong id and wrong shape; 4 breach tests. |
| M2 | Medium | Unbounded channels outside the CDP path: `browse-script` host, WS handshake writer, `browse-bidi` capture/transport (RA-STREAM-05 residual). The CDP path is already bounded. | owning crates | **FIXED (2026-12-16, `p8-bounds-channels`):** `channel(256)` for the four paths with backpressure or typed drop counters (`dropped_outbound`, capture drops); no new unbounded channel; CDP path untouched. |
| M3 | Medium | AX e2e p95 (5k, Chrome) at the edge of the 500 ms budget under shared host: attempt 1 FAIL (518.75 ms, loadavg ~30), attempt 2 PASS (481 ms). Parser/prune with no regression (p95 CPU 5.20 ms). | perf/final gate | **OPEN (dedicated isolated run done 2026-12-16, `f8-m3-perf`, merged tree `9f14af6`):** isolated Chrome window (`chrome=0` before/after; shared host loadavg 21–32, cgroup 8 CPU/8 GB), 3 sequential runs of `ax_bench_p95_five_thousand_nodes`: **p95 741 / 674 / 868 ms** (p50 600 / 583 / 619; max 811 / 677 / 868; `no_bounds` p95 721 / 573 / 590; nodes_shown=186 bytes=7959). All three passed the **debug** budget (<1000 ms, `ax_e2e.rs:28`); **none is below the 500 ms §12 budget**, which is defined for an optimized build — **no 500 ms pass is claimed**. Historical release attempts kept: 518.75 ms FAIL / 481 ms PASS (O2 baseline 375 ms, debug 613 ms). **Release-profile re-measure 2026-12-16 (`f10-m3-release-egress`)**: 3 attempts under shared loadavg 28–38 (`--release`, `opt-level="z"` + hot deps 3; budget 500 ms): **FAIL 586.7 ms / FAIL 610.3 ms / PASS 491.0 ms** (p50 380/428/404; `no_bounds` p95 429/464/455) — only 1/3 under 500 ms; **no repeatable pass claimed**. 2026-12-17 prep: [`M3-BENCH.md`](M3-BENCH.md) + `scripts/m3-release-bench.sh` fail-closed harness tested in preflight/diagnostic-stub mode only; no real M3 attempt, **M3 remains OPEN**. Next: clean idle-host O2/release measurement; if it fails idle, profile relay/Chrome serialization and review budget/ADR. |
| B1 | Low | Imprint envelope metadata (`origins`/`entries`/`name`/`created_at`) outside the AEAD; `decrypt_snapshot` only compares `capture`. | `rowser-imprint` | **FIXED (2026-12-16, `p8-imprint-fixes`):** optional `metadata_sha256` folded into the effective AAD plus snapshot cross-check of origins/entries/capture; tamper and legacy-envelope tests. |
| B2 | Low | `StreamServer::shutdown` aborts accept/hubs, but accepted connections (`tokio::spawn` detached) are not tracked — an open WS can survive shutdown. | `rowser-stream` | **FIXED (2026-12-16, `p8-stream-shutdown`):** `JoinSet` tracks connections; shutdown closes them with 1001, drains under a 2 s grace and aborts the rest; shutdown test with an open pre-auth and an authed connection. |
| B3 | Low | In-memory FIFO single-use TOTP/OTP replay (lost on restart; evicted code accepted again — confirmed in test); `find_step` returns early (timing leaks the step position). | `rowser-vault` | **FIXED with limits (2026-12-16, `p8-auth-p1`):** durable metadata-only `ReplayStore` in `rowser-vault`, opt-in via `OPENCODE_BROWSER_TOTP_REPLAY_PATH` / `OPENCODE_BROWSER_OTP_REPLAY_PATH` (no env = memory, rollback); `find_step` scans the whole skew window. The relay providers still use the in-memory cache unless the envs are configured. |
| B4 | Low | `deny(unsafe_code)` missing in `rowser-stream`/`rowser-flare`; pre-existing `unsafe` outside `rowser-ffi` (mostly with `// SAFETY:`, at least one without an explicit marker). 0 new `unsafe` in Phase 7. | rowser crates | **FIXED (2026-12-16):** `#![deny(unsafe_code)]` in `rowser-stream` and `rowser-flare` (`p8-stream-shutdown`) and the missing `// SAFETY:` marker in `browse-relay/src/host.rs` (`p8-bounds-channels`); no new `unsafe`. |
| B5 | Low | Measured host release binary 10,120,656 B (default target) vs historical 9.15 MB glibc/zigbuild — different targets, **not** proof of regression. | release (after A2) | **FIXED as tooling (2026-12-16, `p8-ci-release`):** `scripts/binary-size.ts` compares only the same target (`--strict`, `--update`, `--summary`); CI measures `linux-x64`; the baseline file starts empty and is seeded from a real CI run (blocked by the same GitHub `workflow`-scope gate). No like-for-like size claim yet. |

## 2. P1/P2 residuals — auth/captcha (from `p7-auth-captcha-handoff`)

| Priority | Item | Plan/verification |
|---|---|---|
| P1 | Real execution of `FactorBackend` in the automatic flow (call `vault_totp`/`fill_secret`/OTP via `ToolContext` + real page evidence) | **FIXED with limits (2026-12-16, `p8-auth-p1` + `f8-auth-e2e` `bd10287`):** `RelayToolInvoker` runs the real tool through `delegate_tool` with all guards, `DriverEvidenceSource` reads closed boolean evidence from the real driver, and `human_control` action `apply` advances the flow. The automatic P1 path is now **exercised end-to-end with the Rowser profile ON** (`factor_p1_e2e.rs`: real Chrome, loopback TLS synthetic TOTP fixture, real registry, `factor_accepted`/`advanced=true`, ≥2 closed boolean signals, replay rejected, no ref/seed/code in output/audit/journal, no orphans; flag-OFF child remains `handoff`; browse-relay 361 passed / 0 failed / 1 ignored; counts 35/36 OFF & 46/47 ON preserved). A real production bug was fixed: `FactorBrowser`/`FactorTabPolicy` lifts **only** `check_paused` for the factor tool call on the lease tab (agent-initiated calls on a paused tab still refused). Residues: real mailbox, OTP relay wiring, durable replay not wired by default, quota pre-check is "registry reachable", capability pre-check is "resolver present", client UI spec. |
| P1 | Durable replay across restarts (TOTP/recovery/OTP) | **PARTIAL (2026-12-16, `p8-auth-p1`):** durable metadata-only store exists in `rowser-vault` and is opt-in by env (`OPENCODE_BROWSER_TOTP_REPLAY_PATH` / `OPENCODE_BROWSER_OTP_REPLAY_PATH`); the relay providers still use the in-memory cache unless configured. FIFO eviction can re-allow an old code; no cross-process lock. |
| P1 | Real `OtpResolverProvider` (IMAP TLS 993 / signed webhook) | **TLS 993 DELIVERED with limits (2026-12-16, `f8-otp-tls` `0bac305`):** `TlsImapTransport` (rustls over tokio, verification always on, platform roots, SNI, no insecure flag, no plaintext fallback; `ImapClient::connect_tls`), 7 offline loopback TLS tests with a synthetic test PKI, `rowser-vault` 116 passed/0 failed; Cargo.lock only +2 edges to already-locked crates. Limits: real mailbox = `handoff` (P5-07 parked), no STARTTLS, platform roots not exercised against a public server, webhook without provider signature, relay `resolve_before_flare` wiring still not done ([`OTP.md`](OTP.md)). |
| P1 | Client UI: `getCoalescedEvents()`, rendered optimistic cursor, per-Raptor/panel OOB queue | Wire accepts `coalesced`; `OptimisticCursor` is visual-only with no dispatch. P0 static preview shell exists at `/ui/` (static-only; no live data/actions/token); the product/data UI remains spec ([`V1-UI-UX.md`](V1-UI-UX.md)) and gated ([`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md)). |
| P1 | Journal v2→v1 downgrade with active flow discards entry metadata in the old binary | No secret loss (metadata only); documented. |
| P2 | WebP/PNG/WebRTC/rayon/new codec | Only with bench/ADR (WebRTC only ADR-2 trigger). |

## 3. Installer/packaging (plan only — [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md))

| Priority | Item | Owner/gate |
|---|---|---|
| P0 | Read-only `rowser doctor` (version/paths/relay probe/extension/`--json`, zero writes, no browser launch) | **FIXED (2026-12-16, `p9-daemon-doctor`):** implemented in `browse/src/doctor.rs` with deterministic JSON, exit codes, warns/gates and no writes; deploy artifacts in `deploy/` and a second-instance smoke (`scripts/rowse-doctor-smoke.sh`). Live relay switch remains an operator gate. |
| P0 | Runtime spec/order under `paths.data` + per-target size baseline **in CI** | **PARTIAL (2026-12-16):** `scripts/binary-size.ts` + CI measurement exist (A2 fixed); the baseline file is empty until a real CI run seeds it with `--update`. |
| P0 | Close/document BiDi unbounded residual | = M2, **FIXED** (bounded capture/transport). |
| P1 | Pinned CfT runtime on demand (SHA-256 verified at implementation); manifest/artifact signing decision; own release channel or upstream confirmation | Installer plan gates Q3/Q4/Q5. |
| P2 | CEF runtime spike; Native Messaging if the gate triggers; rewire `trait Engine` to the relay with conformance | **CEF runtime spike DELIVERED with limits (2026-12-16, `f8-cef-host` `655dff6`, [`research/CEF-RUNTIME-SPIKE.md`](research/CEF-RUNTIME-SPIKE.md)):** prebuilt CEF `156.0.35+gee5e2fa`/Chromium `156.0.8078.149` executed headless (no X11) via a minimal C++ host speaking HostOp JSONL v1, driven through the Rust `ContentEngine`/`HostBackend` harness (handshake 93 ms, navigate 43 ms, full smoke 737 ms; open/read/fill/click/close real; `ax_snapshot` honest `Unsupported`; 8 processes/740,416 kB summed RSS; one fixture page, no soak/bench/security review, prebuilt CEF without verified signature). **§12-6 remains OPEN** (operator decision/amendment pending); Native Messaging / relay rewire still gates. |

## 4. Operation (Railway/OpenCode — monitor 2026-12-16)

| Sev. | Item | Plan (safe order) |
|---|---|---|
| Critical-op | `opencode-data` volume Railway API **4689.3/5000 MB = 93.8%** (22:03 UTC) vs container `df /root` **56% / 2.1G free** after relief (platform metric lagging/high-water; local df is current truth); Railway is **kept for now** as dev/operator environment (operator 2026-12-16), not V1 product cost | Alert ≥85% on volume; prune only via the infra guarded script (dry-run + snapshot, outside the burst); check move loop. Operator gate. |
| High-op | `opencode` memory: 1 h max **8.00/8 GB** (avg 7.50, last 7.79 at 2026-12-16 22:02 UTC; no OOM proven in log) | Correlate drops with restart events in an operator window; investigate subprocesses per session. |
| High-op | Cost: **current $16.38, estimated $40.43 > hard 30** (soft 15 exceeded; Railway kept for now as dev/operator env) | Operator financial decision: raise limit, sleep serverless bridges or reduce allocated memory. |
| Medium-op | OpenCode DB: live **451,325,952 B**; latest hourly backup `opencode-2026-12-16T18-00-25-434Z.tar.gz` (98 MB) restore-tested in `/tmp` (integrity ok, 286 sessions, compact DB 264,081,408 B) → **~167 MB recoverable** by `VACUUM` | No-lane window with a fresh backup + restore round first; never at peak. |
| Medium-op | Deployed receiver retention 2500 vs target 48 | Verify intact file on Drive (read-only) → dry-run → reduce; never copy a value between services (opposite semantics). |
| Medium-op | Operational blindness: post-boot stdout missing (opencode/browser/thin-api); Railway healthcheck missing in 6/10 | Robust endpoint + alarm before enabling healthcheck (R5), one service at a time. Read-only R5 plan in the `f8-hardening-ops` report: first safe candidate `browser-stream /healthz`, `/readyz` only with alarm; never a platform healthcheck on opencode/browser/openbao. |
| Medium-op | `mirror-forwarder`: spawn per connection + unbounded CDP channel | **FIXED locally (2026-12-16, `f8-hardening-ops` `69dcb84`, branch `f8-hardening-ops` of `ephemeral-opencode`):** bounded CDP queue 256 + 32-session semaphore (503 at saturation; dropped acks counted; critical send 500 ms timeout); Rust 34/0, pytest bridge 346/0 (1 skip), clippy clean. **Not deployed**; deploy is an operator window. |
| Low-op | Panel: `LoginLimiter`/`SessionRevocationStore` caches without proactive purge | **FIXED locally (same `69dcb84`):** lazy purge of inert limiter entries + opportunistic sweep, and `retain` of expired revocations on insert; `pytest` bridge 346/0 (1 skip). Not deployed. |
| Low-op | Inert automations (4 paused/done) + noisy 1m watchdog (1717 runs) | Removal/evaluation via official UI by the operator (no official API in this version); note recreation before removing. `openbao-volume` 108 MB: read-only `ls` + rotation+HUP in a window, no redeploy without planned unseal. |

## 5. Operator / open decisions (not presumed)

| Item | State | Decision needed |
|---|---|---|
| D2 visibility | Applied assumption: `rowser` private (history sanitized 2026-12-16: single root commit, no PII), `rowser-mcp` public; brand repo `ephemeral` not created | Open `ephemeral-co/rowser`? Create brand repo? |
| D3 license | Assumption: existing MIT kept; **Apache-2.0 not invented** | Open-core (Apache-2.0 engine/protocols) vs full MIT. |
| D5 archive | Assumption: private README tombstone, `archived=false` | Archive `ephemeral-opencode`/`EPHEMERAL` after the structure ends? |
| D6 private destination | Assumption: kept at `campanafernando/` | Transfer to `ephemeral-co` or keep personal? |
| D7 branches | Selective push; other local heads bundle-only | Formal human review of G-scan fixtures; push more heads? |
| D8 default branch | `rowser-mcp`=`dev`, `rowser`=`main` | Change `rowser-mcp` default? |
| GitHub `totp_secret` in the vault | Contains an already-consumed recovery code (no value in this doc) | Replace with the real base32 setup key or clear; passkey on remote Chromium = partial support → record as `HumanRelay`. |
| UX-03 (high impact) | Policy is an operator decision | Closed enum per Hunt/Pack vs origin+action allowlist. |
| P0-R1 / P0-R2 | Parked (PR/merge; org/visibility/license) | Operator gates pre-GA. |
| P5-08 `proxyRef` | Fail-closed kept | Proxy capability mint implementation decision. |
| Telemetry C11/C12/C15 | No endpoint today (0 Flares / 64 slots / 65% / 0m42s are illustrative) | Become real metadata-only telemetry or leave the copy. |
| C3 redirect | "redirect all tabs" banner with no decision | Exists in V1 or retired? |
| Hostname/auth/tenancy (C13) | `my.ephemeral.co` is a concept; UI/auth/tenancy nonexistent | Final hostname, auth/tenancy model, Vault/Metrics in desktop v1? |
| LA-P1-03 | Real tokenizer of the target model pending (`o200k` provisional; `chars/4` errs 42.88% on AX) | Measure with the target tokenizer when available. |
| PF-P0-02 | `dhat` blocked (outside the offline cache) | dhat as dev-dep when the owning lane allows + network. |
| §12-6 (gaps) | Triggers 1/2/3 without complete evidence; CEF runtime spike executed (2026-12-16) but no production engine and AX unsupported; operator decision/amendment on "CEF evaluated and passed over" pending; >100/host not demonstrated | Controlled egress to attribute 40.1%; host with no pid cap; operator amendment decision on CEF; staffing evidence ≥2 quarters. |
| Infra low-cost V1 | Recommendation `[P]` in [`research/RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md) §14 + [`research/LOW-COST-V1.md`](research/LOW-COST-V1.md): one scoped x86 host 4/8 GB (≤8/16) with the relay co-located, admission 4–8 + bounded queue, BYO external agent via MCP/CLI, encrypted backup €0–3.20 → **≈ €6–20/month excl. VAT** (typical €8–15) vs the old CPX42+CAX11 €65.98–76.48 baseline; **no purchase/provisioning/DNS/provider account/deploy was done** | Operator approves the plan, provider/plan and monthly ceiling; purchase/provisioning/DNS/relay switch = operator gate. |
| OpenCode decoupling | Inventory read-only at `78754c5` (`research/OPENCODE-DECOUPLING.md`): MCP **remains the OpenCode browse fork** (`browse-*`, protocol v3, extension, `browser-mcp`); decoupling targets are direct OpenCode product assumptions (`opencode.json`, OpenCode client/session surface, npm/update/install/extension naming, dev-env paths); agent-first MCP with optional future CLI. F11 research adds adapter/session-seam design (`research/HARNESS-PLUG-AND-PLAY-FEFO.md`); F12 removed `@opencode/ui` from extension status pages; no breaking rename/protocol change done | Operator answers to the open questions in the note §8 + HARNESS operator decisions (A1–A10, B11–B18, C19–C25, D26–D32); protocol v3/extension compatibility to keep per clarification |
| Swarm symbol vector | Only JPEG presentation raster (crop+scale derivatives; official byte copies used in `/ui/` and extension) | Brand owner to provide vector/high-resolution standalone for print/large (OP-4). |
| Installer Q1–Q8 | Version/channel/pinned runtime/signing/`doctor`/Native Messaging/Raptor browsers | Approve minimum P0 scope (Q1/Q2/Q6) before P1. |
| UI v1 stack/budget/brand/copy (OP-3/OP-4/OP-10) | F15 local P0 static shell: 23,138 B raw / index 8,126 B with 66 B headroom (product-style static overhaul, **not deployed**); F16 integrated @ `dc84157` with local headless visual QA evidence ([`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md), PASS 0 failures, sampled contrast min 6.62 light / 6.64 dark, axe absent/no WCAG claim); F13 gate baseline 18,348 B / index 8,051 B / 141 B headroom historical; Railway still serves the old 8,051 B shell (existing `opencode-thin-api`, deployment `54bac4f9` SUCCESS, 0 new services/volumes, `no-transform` edge deviation; no new deploy/push); PWA manifest/SW not enabled; product/data UI not implemented | Sign off OP-3 stack/budget (proposed ≤256 KiB raw), OP-4 vector brand asset, OP-10 copy/nav/i18n/anti-fatigue/screenshot policy + C11–C15; classify border contrast; decide the `no-transform` contract deviation and whether/when to authorize a redeploy of the F15 local UI. |
| UI data access/token/protocol (Q2/OP-5, OP-6, OP-13) | P0 shell (F15 local static overhaul included) has no live data, wired actions or bearer/token; data-bearing UI blocked; APK deferred to isolated research session | Decide data access without Bearer in page, out-of-band token delivery, protocol gaps P-1..P-13; mobile/TWA release signing. |
| Release/CI (A2/B5/OP-12) | Workflows fixed in tree (incl. F12 `build:ui` order) but unpublished; GitHub `workflow` scope missing; binary-size baseline empty until real CI run; **latest full gate F16 @ `dc84157` (1483/0/2)**; combined local unsigned release manifest delivered (`scripts/release/manifest.ts`, 13/13 tests, `RELEASING.md`); F15 local verification historical @ `0ed147d` (G2 1460/0/2, TS 44/44, local stress PASS, local E2E 24 PASS / 3 FAIL external-zombie asserts only; local release binary 10,324,272 B sha256 `9bb92dc9…893a8b`) | Refresh token scope, publish workflows, seed real `linux-x64` baseline; decide release gate; decide signing/publish. |
| Frontend residual checks | Automated axe/pa11y unavailable offline (manual static a11y checklist passed; no WCAG claim); F16 local headless visual QA PASS 0 failures (sampled contrast min 6.62 light / 6.64 dark, layout/focus/reduced-motion/JS-off/console/network/storage/forms; 320 px layout, full Tab walk, real-device safe-area, closed-details contrast, zoom/forced-colors, non-Chrome engines unproven); TS pre-existing 8 failures (`jq` missing; `file-size` Rust ceilings; full suite 262 pass/8 fail at F16) untouched; local binary-size baseline empty (`zig`/`cargo-zigbuild` absent); public `smoke_ui.py --url` 438/469 was measured on the old Railway shell (no-transform suffix + existing `/` panel route); F16 added explicit smoke flags `--edge-no-transform`/`--allow-panel-root-303`/`--self-test` (35/35) but no public run was made | Optional offline axe/operator Chrome smoke; decide whether to fix pre-existing TS/tooling thresholds and the public smoke expectation; CI seeds real `linux-x64`; operator decides whether the F15 UI is deployed. |

Links: [`V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md) · [`LIMITATIONS.md`](LIMITATIONS.md) ·
[`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md) · [`ROADMAP.md`](ROADMAP.md) ·
[`P6-ENGINE.md`](research/P6-ENGINE.md) · [`SECURITY.md`](SECURITY.md)
