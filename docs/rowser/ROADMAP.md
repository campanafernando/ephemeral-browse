# Rowser — Executable roadmap (phases 0–7 and the 2026-12-16 continuation)

> Derived from the canonical docs: [`ARCHITECTURE.md`](ARCHITECTURE.md), [`MCP.md`](MCP.md),
> [`SECURITY.md`](SECURITY.md), [`TOOLS.md`](TOOLS.md), [`LIMITATIONS.md`](LIMITATIONS.md) and the
> research indexed in [`research/README.md`](research/README.md) (Rust/engines, stream, perception,
> egress, capacity). Per-phase reuse addendum: [`research/RESEARCH-REUSE.md`](research/RESEARCH-REUSE.md).
> Nothing here was invented: every task originates in a doc or measured evidence.
> English; identifiers, paths and code in English. No secret/PII.
>
> **Consolidated measured state (phases 0–12, 2026-12-17):** [`CONSOLIDATION.md`](CONSOLIDATION.md).

## Status per phase

| Phase | Delivery | Real status | Evidence |
|---|---|---|---|
| 0 | `rowser` CLI/package, alias, brand/docs, isolated updater, contract of the 9 tools | **Done in local branch; not declared closed** (P0-R1/R2 operator gates parked) | Legacy surface intact: 35 MCP tools with Labs off / 36 registered; P0-R3/P0-R4 core done; P0-R1 local PR ready/parked (fmt FAIL 4713 hunks); P0-R2 org parked (note `phase0-pr.md` in the EPHEMERAL vault; `P0-R1-PR.md`/`P0-R2-GATE.md` in the handoff) |
| 1 | Isolated Raptor + Flank | **Done; §12 criteria measured and met technically @ `9bef366`, with reservations/formal operator acceptance pending (see §12)** | **Chromium process per Raptor** (`launch_raptor` typed `isolated_context_not_available`; pool `createBrowserContext` refused by the extension — P1-11; 100 browser-contexts browser-level inside the Raptor process measured, `ace2d10`). Crates `rowser-raptor`/`rowser-pack` + `hunt` tool P1-09 (`26b1b09`; `supervise` + real kill in a single test, `dd41727`) in the Rowser profile. Flank hardening (5 tests) + geo per Raptor + egress/bypass/WebRTC **via tool** in real Chrome ([`EGRESS-MEASUREMENTS.md`](research/EGRESS-MEASUREMENTS.md), `4287ddc`); **1 h soak measured** (requested=3600s elapsed=3600.16957s hunts=485524 tasks=3884192 factory_calls_delta=3884192 RSS 5500→5108 kB delta -392 slope -0.1 kB/s allowed +8192 fds 10→10 threads 6→6 zombie_children 0→0; 7 passed/0 failed finished 3601.68s EXIT:0, `p1-soak-ext-3600s.log`); **407 authenticated via CLOSED tool** HTTP+CONNECT (`flank.proxyRef`+`Fetch`, `a373bc7`; limits TLS cert/capability-mint/SOCKS); public egress/public STUN/formal DNS leak **not measured** (local evidence via tool) |
| 2 | Encrypted imprint + clone | **§12-2 criteria measured and met technically @ `3e09994`; formal acceptance = operator (reservations in §12)** | crate `rowser-imprint` (45 tests) + relay wired: CHIPS/expiry loopback, isolated-world storage, scope/caps `MAX_IMPRINT_BYTES`/`ResourceExhausted`, clone ≥2 isolated Raptors/immutable source, soak 100 clones RSS 29976→30320 kB (+1.1%) fds 15→15, final gate **1171/0/2** (`b5fc519`/`f0508b3`/`ad8a562`); IDB closed by the explicit **`PartialCapture`** clause (real IDB not captured); profile-copy P2-10 crate-only not wired; new `expect` in `audit.rs:177` (fixed in Phase 4 p4-relay `8304a9c`). Detail [`IMPRINT.md`](IMPRINT.md) §6–§7 |
| 3 | AX perception | **§12-3 criteria measured and met technically (2026-12-15); formal acceptance = operator; see §12** | `ax_snapshot` `compact`/`aria`/`ax` without emitting `value` (nor textual value descendants) and `act` by `ref`/`backendNodeId` with anti-TOCTOU recheck; corpus 12 real pages median **92.30%** o200k (`2a20502`); round-trip **58/58=100%** (`67d0eb5`); p95 5k **375 ms O2 / 613 ms debug** (`a269f65`); caps `MAX_AX_NODES/BYTES` + `ResourceExhausted`; `mode:"aria"` byte-identical; OOPIF measured limitation; SoM on demand with B10 (`30a189a`). Details in [`PERCEPTION.md`](PERCEPTION.md) |
| 4 | Flare HITL per Raptor | **§12-4 criteria measured technically with reservations (p4-core/p4-acceptance lanes); formal acceptance = operator; not declared closed** | `rowser-flare` (tunnel, audit, concurrency/virtual TTL) + relay: B10 in the stream, unified `FlareActor`, dispatch gate, durable reaper (p4-relay `8304a9c`); **p4-core `00ddb3e`:** pause closed in `GuardedTabDriver::protocol_send`/`check_paused` and in `RelayBrowser::check_lease` of nested `execute`, single-use token renewal on expired `Paused`, track reconciliation; **p4-acceptance `b19010c`:** 4 §12-4 tests green (3-Raptor Hunt real Chrome, token replay/expired/origin, tunnel, audit). **Remaining:** real `execute` not linked in tests, `foreground`/`bringToFront`, key/replay in memory, single-host journal, WebRTC/QUIC (ADR-2 only) |
| 5 | Vault + TOTP | **Partial; §12-5 measured technically with reservations (formal acceptance = operator); OTP crate-level with mailbox parked; not declared closed** | `rowser-vault`: OpenBao KV2 + capability/lease/replay + blind fill (`2b6cc8f`) and RFC 6238 vectors. Integrated: `vault_fill` delegates to `fill_secret`; `vault_totp` fills TOTP code (6/30/SHA-1, `27b14f6`) in the Rowser profile; `flank.proxyRef` delivered for proxy (`a373bc7`); `ScopedSecretRegistry` zeroize + closed-field `VaultAuditRecord` (`2f05c8d`/`11ab03b`) **plugged into the live path** (`0c1df3b`) and residuals **G1-a/b/c + G2-a/b/c closed with limits** (`eb72999`/`f800243`: real Raptor/clear paths, `jti_hash`, Swarm provenance, internal `execute` audit, structural `reason`) in [`VAULT-AUDIT.md`](VAULT-AUDIT.md); OTP IMAP/webhook delivered crate-level (`4bccc44`; real mailbox = `handoff` parked); OpenBao down→`VaultUnavailable` end-to-end on fake (`1330317`/`8100619`, resolver opt-in); P5-08 fail-closed parked. Final gate @ `071aa87` (isolated target): F 0; G1 workspace 0; G2 workspace `--test-threads=1` pinned Chrome **1273 passed / 0 failed / 2 ignored** (97 binaries + 14 doc-tests; +45 vs Phase 4); `cargo doc` 0 (13 warnings: 11 pre-existing + 2 new private links in `browse-core`); secret/PII scan 0 real hits (§12) |
| 6 | Engine `//content` | **Active by registered operator directive (P6-03, 2026-12-15 ~21:25 UTC); Wave 1 @ `b6398f3` + `p6-05b` integrated @ `2716885`; §12-6 NOT closed; formal acceptance = operator** | Directive registered in `PHASE-6-HANDOFF.md` (go to execute the phase ≠ triggers satisfied): **P6-01 measured** — 216 sessions, 40.1% blocked, but attribution to tells **not proven**; capacity limited by the pid cgroup (wave 6 failed; safe ceiling 4; by memory 22–81) ([`P6-01-CORPUS.md`](research/P6-01-CORPUS.md), `229ff04`); **P6-02** — CEF prebuilt pinned `156.0.35+…8078.149` downloaded/SHA1-checked/measured (wrapper 179/179 in 19.0 s), **recommended, not deprecated/eliminated**; CEF runtime spike executed 2026-12-16 (`f8-cef-host`, [`CEF-RUNTIME-SPIKE.md`](research/CEF-RUNTIME-SPIKE.md); AX unsupported, no production engine, §12-6 still open) ([`ENGINE-EVAL.md`](research/ENGINE-EVAL.md), `fa6a375`); **P6-04** — `engine/**` scaffold + `cxx` hello-world bridge **5/5** standalone (re-measured 5/5 by `p6-05b`, **not** linked to the workspace), **without** Chromium checkout/build (infeasible on the host: no depot_tools/gn/clang, load 25–31); Path B CEF recommended (`f0bcc4a`); **P6-05** — `trait Engine` + `CdpEngine` + fail-closed `ContentEngine` seam, **17 tests** (`e3f16ad`); **`p6-05b`** — `ContentEngine` over a **host process** (closed JSONL protocol v1, `HostBackend`), **26 tests** in the crate (`content_host` 9), **contract parity with `CdpEngine` and rollback with tripwire+Chrome proven — over an in-memory host double, without a real CEF/Chromium host** (`46f4406`). Consolidation and honest §12-6 in [`P6-ENGINE.md`](research/P6-ENGINE.md) |
| 7 | HumanControl / Flare Handoff (product) | **Merged @ `3cc43c1` (Rowser profile; product layer pending)** | Crate `rowser-stream` merged (`659309c`): states/token/WS/input/`GatedTab`/crop/webhook, E2E with real Raptors, clippy 0; p95 asserted ≤250 ms (measured 54–71 ms); disconnect→`human_disconnected`/resume; `human_control` in `browse-relay/src/human_control.rs` in the Rowser profile; no deploy, 35 default tools intact; limitations in §14.1 |
| 7-consolidation | Final V1 consolidation + stress + UI/visual (directive 2026-12-16) | **Wave 1 integrated @ `468f0a0`; docs consolidated; Phase 7 final gate was @ `7e2767c` (1347/0/2; superseded by the Phase 8/9 gate); pilot 0.0.1 ≠ GA; §12-6 NOT closed** | Reconciliation with the §14 line above in a dated note in §14 and in [`history/V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md) §2. Wave 1/consolidation deliveries: stress (findings A1/A2/M1–M3/B1–B5), auth/captcha P0 (rollback OFF 35/36), final GitHub (D2–D8 assumptions), visual D-VD2-s swarm + UI spec **not implemented**; backlog in [`V1-BACKLOG.md`](V1-BACKLOG.md) |
| 8/9 | Continuation: fixes, profile, doctor, positioning, docs canon (2026-12-16) | **Integrated; final gate @ `9f14af6` measured — F/G1/G2/DOC 0, 1439/0/2** | A1/B1 imprint caps+metadata AEAD; M1 host cap/fail-closed; M2 bounded channels; B2 stream shutdown; B3 durable metadata-only replay (opt-in envs); B4 deny unsafe; A2 CI/release (`-p rowser`, `release.yml` dispatch, `@ephemeral/rowser`, per-target binary-size); B5 baseline per target. `rowser` profile ON by default (46/47) and legacy OFF (35/36); `rowser doctor [--json]` read-only + `deploy/` artifacts; auth P1 real `FactorBackend` + `human_control` `apply`. Final gate @ `9f14af6`: 1439 passed / 0 failed / 2 ignored (136 result lines incl. 15 doc-tests; +26 passed/+3 lines vs `240fabf`), DOC 0 (14 real warnings, 0 fatal), MCP counts 35/36 OFF and 46/47 ON, protocol v3. Phase 8 continuation: M3 dedicated debug p95 741/674/868 ms (none under the 500 ms O2 budget; still open), real-Chrome capacity bench 4 safe / wave 6 not a number, CEF runtime spike executed (§12-6 still open), OTP TLS 993 + auth P1 e2e ON, hunt admission control, low-cost pluggable V1 infra research; see [`LIMITATIONS.md`](LIMITATIONS.md) and [`V1-BACKLOG.md`](V1-BACKLOG.md) |
| 10 | Clean handoff / marco zero (2026-12-16) | **Integrated; docs-only @ `8999bc9`, code gate @ `9f14af6` unchanged; awaiting operator directives** | M3 release-profile re-measure: 3 attempts under shared loadavg 28–38 (`opt-level="z"` + hot deps opt-level 3, budget 500 ms): **FAIL 586.7 ms / FAIL 610.3 ms / PASS 491.0 ms** (p50 380/428/404; 1/3 under budget; **M3 open**). P6-01 egress loopback fixture PASS (1 test, 0.57 s; local proxy saw `p6-egress.invalid`; no clean public egress). OpenCode decoupling inventory [`research/OPENCODE-DECOUPLING.md`](research/OPENCODE-DECOUPLING.md) (459 lines): 436 files mention `opencode` (rust 108, cli/src 80, cli/test 56, src 21, docs 59, scripts/deploy/.github 17), 78 distinct `OPENCODE_BROWSER_*` env names, 4 HTTP headers, pairing v3, protocol v3; MCP remains the OpenCode browse fork, decouple direct OpenCode product assumptions, keep fork/protocol v3/env compatibility, agent-first MCP with optional future CLI. Railway read-only ledger: **$16.38 current / $40.43 estimated > hard 30**, `opencode-data` volume API 4689.3/5000 MB = 93.8% vs local `df /root` 56% (~2.1G free), `opencode` 1 h memory max 8.00/8 GB, OpenCode DB ~165–167 MB recoverable by `VACUUM`; Railway kept for now, no mutations; backups 40 tarballs preserved; Gemini HQ swarm icon published; docs/assets `verify_docs` 0. Evidence: [`LIMITATIONS.md`](LIMITATIONS.md), [`V1-BACKLOG.md`](V1-BACKLOG.md) |
| 11 | F11 research swarm — Rowser consolidation + OpenCode decoupling (2026-12-17) | **Research delivered (40 lanes); docs-only integration @ `9b14860`; published fast-forward remotes @ `ad3cccd` (`rowser`) / `5ff27c6` (`rowser-mcp`); code gate @ `9f14af6` unchanged** | 40 lanes (32 read-only research + 4 synthesis + 4 docs publication; 27 free-model lanes + 13 paid fallback `opencode-go/deepseek-v4.1-flash#max`). Delivered 4 dated research notes + index: [`FRONTEND-MINIMAL-TOUCH.md`](research/FRONTEND-MINIMAL-TOUCH.md) (402 lines), [`EXTENSION-HANDOFF-RESOURCES.md`](research/EXTENSION-HANDOFF-RESOURCES.md) (420), [`ENGINE-PERFORMANCE-PARALLELISM.md`](research/ENGINE-PERFORMANCE-PARALLELISM.md) (420), [`HARNESS-PLUG-AND-PLAY-FEFO.md`](research/HARNESS-PLUG-AND-PLAY-FEFO.md) (319); 5 docs-only commits, 8999bc9..9b14860 = 5 files +1565 lines; 158 relative links checked 0 broken; no temporary or scratch paths in docs; no secret/PII; no code/test/config/protocol/canonical-doc changes; counts 35/36 OFF + 46/47 ON; protocol v3; `ephemeral-co/rowser` main `0cfbf88`→`ad3cccd`, `rowser-mcp` dev `ecfdcc7`→`5ff27c6` (workflows untouched) |
| 13 | F13 prep + F14 dossier + Railway Mode B static web link (2026-12-17; historical F13 gate baseline) | **F13 baseline, historical:** local integration @ `074edf0` clean; code gate @ `83fea04` GREEN: F/G1/DOC/G2_fallback/verify_docs/gscan 0, G2 clean rerun 1460/0/2 (138 result lines; original run `hunt_kill_supervisor` flake, rerun green); F13 UI 18,348 B / index 8,051 B (141 B headroom); static P0 `/ui/` temporarily public via existing `opencode-thin-api` (deployment `54bac4f9` SUCCESS, 0 new services/volumes, `no-transform` edge deviation); data-bearing UI/PWA NOT implemented; APK deferred; all gates open; no push/deploy beyond the authorized static web link | Gate @ `83fea04`: TS typecheck/build/build:ui/UI tests 44/release:check/folder-shape 0; `bun test ./test` 241 pass / 8 pre-existing fails; file-size 10 pre-existing errors. Fresh F13 `ui-dist`: index 8,051 B, total 18,348 B (CSS 7,474; JS 533; icons 2,290; 141 B headroom); ui-index sha256 `d788bb98…fb91047`; pinned binary 10,320,176 B sha256 `e5e88e24…e6ce64`. Railway Mode B link https://opencode-thin-api-production.up.railway.app/ui/ (existing service, production; temp-copy deploy, original `ephemeral-opencode` repo untouched; edge needs `Cache-Control: no-transform` because Hikari otherwise gzips/weakens ETag/adds Vary — documented deviation; public `smoke_ui.py --url` 438/469); controlled public stress ≤16 workers: 7,548 req, 0 errors, RPS 142.8/467/652/625, p99 25.92/28.62/58.30/94.63 ms, CPU ≤0.006, mem ~0.065 GB, `/health` 200, service SUCCESS; local real E2E `v-e2e-real` PASS 27/27 (UI 15 + real automations 12; remote browser loopback BLOCKED); PWA manifest/SW not enabled; APK deferred to isolated research. F13/F14 notes: [`RELEASE-PREP.md`](RELEASE-PREP.md), [`MOBILE-PREP.md`](MOBILE-PREP.md), [`RAILWAY-PREP.md`](RAILWAY-PREP.md), [`SECURITY-2FA-STEPUP.md`](SECURITY-2FA-STEPUP.md), [`RELEASE-SECURITY-STATUS.md`](RELEASE-SECURITY-STATUS.md), [`PERF-BLOAT-PLAN.md`](PERF-BLOAT-PLAN.md), [`PERF-STRESS-ENGINE-NEXT.md`](PERF-STRESS-ENGINE-NEXT.md), [`STRESS-PLAN.md`](STRESS-PLAN.md), [`UI-WEB-READINESS.md`](UI-WEB-READINESS.md), [`OPENCODE-HARNESS-PREP.md`](OPENCODE-HARNESS-PREP.md), [`HARNESS-FEFO-OPS-NEXT.md`](HARNESS-FEFO-OPS-NEXT.md), [`PUZZLE-HANDOFF-SPEC.md`](PUZZLE-HANDOFF-SPEC.md), [`UI-EXT-HANDOFF-NEXT.md`](UI-EXT-HANDOFF-NEXT.md), [`M3-BENCH.md`](M3-BENCH.md), [`RELAY-HARDENING.md`](RELAY-HARDENING.md). Evidence: [`CONSOLIDATION.md`](CONSOLIDATION.md) §2.1, [`RELEASE-SECURITY-STATUS.md`](RELEASE-SECURITY-STATUS.md) |
| 14 | F15 local product UI overhaul + verification (2026-12-18; historical local verification) | **Local integration @ `0ed147d` clean; local UI 23,138 B / index 8,126 B (66 B headroom), not deployed; F15 local verification: G2 full 1460/0/2, TS checks + UI tests 44/44, local stress PASS, local E2E 24 PASS / 3 FAIL (only pre-existing external zombie asserts); local release binary 10,324,272 B; Railway still serves old 8,051 B shell (deployment `54bac4f9`); all gates open; no deploy/push; APK deferred** | Commits `339a127` (UI overhaul) + `0ed147d` (docs) local only, no push/deploy. Local UI (`bun run build:ui`): index 8,126 B sha256 `9e0edbe938e769bd91a5c351d2d9623a36a6ffee4afe29ea149eff42b7d3c412` (budget 8,192 B → 66 B headroom); CSS 12,189; JS 533; icons 2,290; total 23,138 B (budget 262,144). Product-style static shell: desktop tabs, mobile bottom nav, static intent tile `What are we running after today?` + disabled `→ Hunt`, progressive `<details>` cards, routes preserved, zero forms/inputs/network/storage/token/data-bearing/PWA/deps ([`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md)). F15 checks: Rust G2 full **1460 passed / 0 failed / 2 ignored** (138 result lines); TS `typecheck`/`build:ui`/`release:check`/`folder-shape` ok, UI tests **44/44** (453 expectations); local stress PASS (smoke 344/344; ramp 303,380 req 0 errors; ws-burst 100/100; soak 3,000/3,000 0 errors p99 2.044 ms RSS flat zombies_after 0; pre-existing external zombie PID exempted only); local E2E 24 PASS / 3 FAIL where 3 failures are solely pre-existing external zombie assertions (functional Part 1 14/14 + Part 2 10/10 PASS; cleanup ok; headless Chrome 159); local release binary 10,324,272 B sha256 `9bb92dc988d7bd370a3f8aae8a3ddc7fa9ed5af85a6ae4e1053bc3a37d893a8b`. Not a full isolated F/G1/DOC gate rerun; all operator gates open. Evidence: [`CONSOLIDATION.md`](CONSOLIDATION.md) §2.2, [`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md), [`ACTIVE-BACKLOG.md`](ACTIVE-BACKLOG.md) |
| 15 | F16 integrated hardening + docs/gate status (2026-12-18; latest full gate) | **Latest full gate @ `dc84157`: F/G1/G2/DOC/G2_fallback/verify_docs/gscan 0; G2 1483/0/2 (139 result lines); integration @ `dc84157` clean (5 local commits `a22369e`, `bb95108`, `08f3813`, `002ed1a`, `dc84157`); all gates open; Railway old F13 shell (8,051 B, deployment `54bac4f9`); no push/deploy; APK deferred** | F16 isolated gate: debug build 0; `check_adapters_local.py` 0; fallback relay UI tests 13/13; `verify_docs` top_md 45 / all_md 86 (0 broken links/var_tmp/PII/bad assets); gscan 3262 added lines / 0 findings; TS typecheck/build/build:ui/release:check/release:prep/mobile-validate/folder-shape/node/bash-n/python-syntax/smoke self-test (35/35)/security-docs 0; manifest tests 13/13; full `bun test ./test` **262 pass / 8 fail** pre-existing (jq absent + file-size ceiling); `file-size.sh` 10 pre-existing errors / 22 warnings; `bun install` not rerun. Delivered locally: explicit adapter `--tools plain` for opencode/codex/claude/gemini (user `--tools` preserved; doctor additive `adapters`/`adapter-surface` check; updated `check_adapters_local.py`/`tests/adapters.rs`); exact client-surface map + generic `io.rowser/sessionID`; R6-09 dead unbounded `Subscription::new` removed; R6-11 worker env clamp 32; local headless visual QA (`scripts/ui-visual-qa.mjs`, [`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md), PASS 0 failures, sampled contrast min 6.62/6.64, zero external network/storage/forms, axe absent/no WCAG claim); combined local unsigned manifest (`scripts/release/manifest.ts`, 13/13 tests, `RELEASING.md`); explicit Railway smoke flags `--edge-no-transform`/`--allow-panel-root-303`/`--self-test` (35/35) + `RAILWAY-PREP.md` addendum; canonical F15 docs alignment + [`ACTIVE-BACKLOG.md`](ACTIVE-BACKLOG.md). Counts 35/36 OFF + 46/47 ON + protocol v3 unchanged; public acceptance/OP-11/C13/signing/publish still open; F15 UI 23,138 B / index 8,126 B local only (66 B headroom), not deployed; APK deferred. Evidence: [`CONSOLIDATION.md`](CONSOLIDATION.md) §2.3, [`ACTIVE-BACKLOG.md`](ACTIVE-BACKLOG.md) |

> **Current state (2026-12-18):** pilot 0.0.1, not GA; formal acceptance = operator;
> **§12-6 remains open**; **M3 remains open**; Railway kept for now; no `//content`.
> MCP counts **35/36 OFF** and **46/47 ON**; protocol **v3**. The last measured full gate is
> **F16 @ `dc84157` (2026-12-18)**: F 0 / G1 0 / DOC 0 / G2 fallback 0 / `verify_docs` 0 /
> gscan 0; G2 **1483 passed / 0 failed / 2 ignored** (139 result lines); fallback relay UI
> tests 13/13; debug build 0; isolated `check_adapters_local.py` 0; counts 35/36 OFF and
> 46/47 ON / protocol v3. F16 TS: typecheck/build/build:ui/release:check/release:prep/
> mobile-validate/folder-shape/node/bash-n/python-syntax/smoke self-test (35/35)/
> security-docs 0; manifest tests 13/13; full `bun test ./test` **262 pass / 8 fail**
> pre-existing (jq absent + file-size ceiling); `file-size.sh` 10 pre-existing errors / 22
> warnings; `bun install` not rerun. Integration tree `rowser-integration` @ `dc84157`
> clean (5 local commits `a22369e` Rust/harness, `bb95108` release manifest, `08f3813`
> Railway smoke, `002ed1a` UI QA, `dc84157` docs F15); no push/deploy. **Historical
> local verification F15 @ `0ed147d` (2026-12-18; not a full isolated F/G1/DOC gate and not
> operator acceptance):** Rust G2 full **1460 passed / 0 failed / 2 ignored** (138 result
> lines); TS `typecheck`/`build:ui`/`release:check`/`folder-shape` ok, UI tests **44/44**;
> local stress PASS (smoke 344/344; ramp 303,380 req 0 errors; ws-burst 100/100; soak
> 3,000/3,000, 0 errors, p99 2.044 ms, RSS flat); local E2E 24 PASS / 3 FAIL with only
> pre-existing external zombie assertions failing (functional Part 1 14/14 + Part 2 10/10
> PASS); F15 commits `339a127` UI + `0ed147d` docs local only; F15 local release binary
> 10,324,272 B sha256 `9bb92dc9…893a8b`. F13 @ `83fea04` (1460/0/2) remains the historical
> gate baseline. Workflows remain fixed in tree but unpublished (`workflow` scope gate).
> **Human surface:** a **P0 static preview shell** exists at `/ui/` (static-only: no live
> data, no wired actions, no bearer/token; F15 local build **23,138 B**, index **8,126 B**
> with 66 B headroom, product-style static overhaul; **not deployed**; F13 baseline
> **18,348 B** / index **8,051 B** / 141 B headroom historical) and the temporary
> operator-authorized **Railway Mode B** web link still serves the old P0 shell on the
> existing `opencode-thin-api` service (deployment `54bac4f9-e7b1-484d-9669-3636c76dd783`
> SUCCESS, 0 new services/volumes; edge requires `Cache-Control: no-transform`, documented
> deviation; public stress 7,548 req / 0 errors; PWA manifest/SW not enabled; APK deferred);
> **product/data UI is not implemented** (Q2/OP-5, C13, UI/UX-03, OP-6 open). F16 local
> headless visual QA evidence: [`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md) (PASS 0
> failures; axe absent/no WCAG claim). Consolidated phase 0–12 state plus F13/F14, F15 and
> F16 addenda: [`CONSOLIDATION.md`](CONSOLIDATION.md); active workstreams:
> [`ACTIVE-BACKLOG.md`](ACTIVE-BACKLOG.md).
> **Historical measured state:** F12 @ `a0ed51e` (2026-12-17): 1449 passed / 0 failed /
> 2 ignored; previous @ `9f14af6` (2026-12-16): 1439 passed / 0 failed / 2 ignored;
> M3 dedicated debug p95 741/674/868 ms (none under the 500 ms O2 budget) and release
> 586.7/610.3/491.0 ms (1/3 under). Dated update log moved to
> [`history/ROADMAP-LOG.md`](history/ROADMAP-LOG.md).

## 1. State

The current phase state is the table at the top of this document and the per-phase
sections below. The 2026-12-15 snapshot was moved to
[`history/ROADMAP-LOG.md`](history/ROADMAP-LOG.md) so this file keeps one truth.

## 2. Backlog conventions

- **E (effort):** `S` ≤ ½ subagent session · `M` = 1 session · `L` = 2–3 sessions or requires a spike.
- **Deps:** IDs that must be merged before starting.
- **Test (shortcuts):**
  - `F` = `cargo fmt --all -- --check`
  - `G1` = `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `G2` = `BROWSE_TEST_CHROME=<chrome> CARGO_TARGET_DIR=<target> cargo test --workspace --locked -- --test-threads=1`
  - `T1 <crate> <test>` = `cargo test -p <crate> --test <test> -- --test-threads=1` with the two envs above
- **Isolation rule:** all work runs in a worktree outside the repo (`rowser-*`) with its own
  `CARGO_TARGET_DIR`. Nothing touches relay `:19988`, `/root/.local/bin/*`, `opencode.json`,
  OpenBao, panel or the operator's Chrome.

## 3. Phase 0 — residues (close before promoting to phase 1)

| ID | Task | Scope | Deps | Verifiable acceptance | Test | E | Risk/trigger |
|---|---|---|---|---|---|---|---|
| P0-R1 | PR/merge of phase 0 | branch `rowser-phase0` → PR in repo `rowser` | — | diff reviewed, 2 commits, `G1`+`G2` green, no push without authorization | `G1`,`G2` | S | conflict with upstream `browse-*`; resolve only with upstream v0.4.0 merge |
| P0-R2 | G0 org/repo gate | `README.md`, `docs/rowser/*`; confirm `ephemeral.co` handle/visibility | — | decision recorded in the handoff (public/private, Apache-2.0/MIT license) | doc review | S | requires operator decision |
| P0-R3 | Close P0 gap `execute`/`page.evaluate` vs secret registry | `browse-script/src/*`, `browse-relay/src/tools.rs` | — | `execute` refuses evaluate when the tab registry is not empty; dedicated test | `T1 browse-script execute_secret_guard` | M | pierces the `eval` refusal; **blocks** tool aliases (P1-08/P1-09) |
| P0-R4 | Edition 2024 + workspace lints | `rust/Cargo.toml`, `rust-toolchain.toml`, `rustfmt.toml` | — | `cargo fix --edition` applied, `G1`+`G2` green, research §1.7 lints | `F`,`G1`,`G2` | M | big diff; own branch, before P1-06 |

## 4. Phase 1 — Raptor + Flank

| ID | Task | Scope (likely files) | Deps | Verifiable acceptance | Test | E | Risk/trigger |
|---|---|---|---|---|---|---|---|
| P1-01 | Browser-level CDP driver | `browse-cdp/src/browser.rs` (new), `wire.rs`, `lib.rs`, `tests/browser_driver.rs` | — | connects browser-level WS, creates 2 targets, events routed by `sessionId`, typed errors (`CdpError`) | `T1 browse-cdp browser_driver` | L | unstable CDP → pin `browser_protocol.json` and Chrome 159 |
| P1-02 | Context lifecycle/dispose | `browse-cdp/src/browser_context.rs` (new) | P1-01 | `create/dispose` ×100; `Target.getTargets` back to baseline; `DropGuard` closes context and target | `T1 browse-cdp context_lifecycle` | M | orphan context on crash → reaper + failpoint |
| P1-03 | Proxy + auth per context | `browse-cdp/src/proxy_auth.rs` (new), `tests/proxy_auth.rs` | P1-01 | `Fetch` armed **before** navigate; HTTPS `CONNECT` 407→200 against local TLS fixture; `proxyBypassList` honored; credential only via resolver | `T1 browse-cdp proxy_auth` | L | Chrome ignores `proxyServer` in some builds → P1-05 fallback |
| P1-04 | Egress and leak proof | `tests/egress.rs` + echo server fixture | P1-03 | 2 contexts → distinct egress IPs (measured JSON); WebRTC flags documented; DNS/preconnect observed | `T1 browse-cdp egress` | M | proxy does not cover WebRTC/DNS → track 1a trigger |
| P1-05 | Launch + process-per-identity pool | `browse-cdp/src/launch.rs`, `browse-relay/src/pool.rs` | — | pinned headless with `--user-data-dir`/`--proxy-server`; reads `DevToolsActivePort`; CDP only loopback/UDS + local auth; `kill`+`wait` without zombie | `T1 browse-relay pool` | M | exposed port = security failure; mandatory gate |
| P1-06 | Raptor actor (commands + cancellation) | crate `rowser-raptor`: `src/actor.rs`, `command.rs`, `state.rs` | P1-02,P1-03 | `mpsc`+`oneshot` per Raptor; `CancellationToken` child of the Hunt; state `Ready/Busy/PausedForHuman/Failed/Closed`; no `Arc<Mutex>` across `.await` | `T1 rowser-raptor actor` | L | deadlock/backpressure → bounded channels |
| P1-07 | Pack scheduler + Hunt | crate `rowser-pack`: `scheduler.rs`, `hunt.rs`, `limits.rs` | P1-06 | separate semaphores (processes/contexts/CDP in flight); `JoinSet`+`Barrier`; `FailFast`/`CollectAll`; shutdown drains | `T1 rowser-pack hunt` | L | p95 overhead > 50 ms → measure before product |
| P1-08 | `spawn_raptor` tool | `browse-relay/src/tools.rs`, `browse-page/src/schemas.rs`, `surface.rs` | P1-06,P0-R3 | returns `raptor_id`+`tab`; real isolation; without isolation → `isolated_context_not_available` error (never a tab in the user profile) | `T1 browse-relay spawn_raptor` | M | breaks prompts if it replaces `tabs new`; keep dual-name |
| P1-09 | `hunt` tool | `browse-relay/src/tools.rs`, `browse-pack` | P1-07,P1-08 | validates `tasks`/`concurrency` **before** firing; partial results with `ok:false`; cooperative cancellation | `T1 browse-relay hunt` | M | global timeout without killing Raptors → use `CancellationToken` |
| P1-10 | Emulation Flank per Raptor | `browse-page/src/emulate.rs`, `browse-cdp/src/browser_context.rs` | P1-01 | TZ/locale/UA/viewport/geo applied per session; extension stops refusing TZ/locale on the new path | `T1 browse-page emulate_raptor` | M | inconsistent fingerprint → test combinations |
| P1-11 | Spike: relay `chrome.debugger` limit | doc `docs/rowser/CDP-LIMITS.md`; test relay on its own port/state | — | measured answer: `createBrowserContext`/`proxyServer` exposed or not; decision recorded | documented manual run | S | **do not** touch `:19988`; if required, abort and report |
| P1-12 | Soak + failpoints | `tests/soak.rs`, feature `fail` | P1-05,P1-07 | 1 h: RSS slope ≈0, fds/tasks flat, 0 zombies; browser kill mid-Hunt → Raptors `Failed`, supervisor refills | `cargo test -p browse-pack --test soak --features fail -- --test-threads=1` | M | 8 GB cgroup → ≤4 heavy lanes |
| P1-13 | Minimal observability | `browse-pack/src/telemetry.rs`, `tracing` spans | P1-06 | span per Raptor/Hunt with `raptor_id`,`browser_context_id`,`target_id`; queue/context metrics; no secret | `T1 browse-pack telemetry` | S | log with page value → mandatory scrub |

## 5. Phase 2 — Imprint

| ID | Task | Scope | Deps | Verifiable acceptance | Test | E | Risk/trigger |
|---|---|---|---|---|---|---|---|
| P2-01 | Versioned envelope + schema | crate `rowser-imprint`: `src/envelope.rs` | P1-06 | `ImprintEnvelope{version,id,created_at,origins,entries,bytes,cipher,sha256,aad}`; parser proptest | `T1 rowser-imprint envelope` | M | immutable schema after shipped → version it |
| P2-02 | Cookies (includes CHIPS) | `src/cookies.rs` | P2-01 | `Storage.getCookies/setCookies` with `partitionKey`,`sourceScheme`,`expiry`; expired cookie discarded; golden jar | `T1 rowser-imprint cookies` | M | partitioned cookie loss → dedicated fixture |
| P2-03 | localStorage/sessionStorage | `src/web_storage.rs` | P2-01 | dump/restore per origin in isolated world; byte cap; origin out of scope refused | `T1 rowser-imprint web_storage` | M | script in the main world = egress; never |
| P2-04 | IndexedDB: spike and honest limit | `src/idb.rs`, doc `IMPRINT.md` | P2-01 | measures what CDP covers; decides custom dump per object store **or** explicit `PartialCapture`; never a silently partial copy | `T1 rowser-imprint idb` | L | incomplete CDP → track 1a (P2-10) |
| P2-05 | Encryption with AAD | `src/crypto.rs` | P2-01 | XChaCha20-Poly1305 (or `age` at rest); AAD = `id/origin/version`; wrong key fails; tampered AAD fails; `zeroize` on drop | `T1 rowser-imprint crypto` | M | key on disk → gate failure |
| P2-06 | Atomic persistence | `src/store.rs` | P2-05 | `temp`+`rename`, mode 0600, only ciphertext+sha256+metadata; scan for known strings = 0 | `T1 rowser-imprint store` | S | temporary plaintext → write encrypted directly |
| P2-07 | Clone between Raptors | `src/clone.rs` | P1-06,P2-02,P2-03,P2-05 | cookies before navigation, storage after origin; ≥2 logged-in isolated Raptors; unchanged source | `T1 rowser-imprint clone` | L | clone inherits another task's session → only by explicit `imprint_id` |
| P2-08 | `imprint_save`/`imprint_clone` tools | `browse-relay/src/tools.rs`, `surface.rs` | P2-07 | return with `sha256`/`entries`/`bytes`; `MAX_IMPRINT_BYTES` → `ResourceExhausted`; error never dumps state | `T1 browse-relay imprint_tools` | M | MCP surface changes → dual-name and doc |
| P2-09 | Clone soak | `tests/clone_soak.rs` | P2-08 | 100 clones: RSS flat ±5%, no fd leak, contexts back to baseline | `T1 rowser-imprint clone_soak` | M | Chromium memory outside the pool → measure RSS |
| P2-10 | Profile copy fallback (track 1a) | `src/profile_copy.rs`, doc | P1-05,P2-04 | copies `user-data-dir` with browser stopped; restores in a new process; usage decision recorded | `T1 rowser-imprint profile_copy` | M | profile corruption → copy with lock and verify |

## 6. Phase 3 — Perception (AXTree/SoM)

| ID | Task | Scope | Deps | Verifiable acceptance | Test | E | Risk/trigger |
|---|---|---|---|---|---|---|---|
| P3-01 | AXTree fetch | `browse-cdp/src/ax.rs` (new) | — | `Accessibility.enable` + `getFullAXTree`; frames/OOPIF covered or documented limitation; raw typed nodes | `T1 browse-cdp ax_tree` | M | OOPIF without AX → per-frame session |
| P3-02 | Normalization and pruning | `browse-page/src/ax/prune.rs` | P3-01 | discards `ignored`/zero area; collapses generic single-child container; keeps focus/role/name; truncates name; proptest does not remove actionable node | `T1 browse-page ax_prune` | M | aggressive pruning loses target → property test |
| P3-03 | Bounds | `browse-page/src/ax/bounds.rs` | P3-01 | `DOM.getBoxModel`/`getContentQuads` per `backendNodeId`, cache + limited concurrency, viewport intersection | `T1 browse-page ax_bounds` | M | cost per node → bulk via `DOMSnapshot` if p95 blows |
| P3-04 | Compact serializer + `eN` refs | `browse-page/src/ax/serialize.rs` | P3-02 | `eN`↔`backendNodeId` stable while the node exists; `diff` mode; one line per node | `T1 browse-page ax_serialize` | M | unstable ref breaks prompts → reuse test |
| P3-05 | `ax_snapshot` tool | `browse-page/src/tools.rs`, `schemas.rs` | P3-04 | `mode: compact/aria/ax`; `maxItems` truncates with `truncated:true`; `mode:aria` byte-identical to the current `snapshot` | `T1 browse-page ax_snapshot` | M | regression of current snapshot → byte-by-byte golden |
| P3-06 | Sensitive value redaction | `browse-page/src/ax/redact.rs` | P3-05 | `password`/secret field never in plaintext; tab registry scrubbed; fixture test | `T1 browse-page ax_redact` | S | AX exposes `value` → redact by role and registry |
| P3-07 | `act` tool by `backendNodeId` | `browse-page/src/tools.rs`, `actions.rs` | P3-04 | resolves node and dispatches input; never CSS derived from page name/id; preserves granular tool errors | `T1 browse-page act` | L | detached node between snapshot and action → recheck |
| P3-08 | SoM on demand | `browse-capture/src/som.rs` | P3-03 | numbered overlay + `number→backendNodeId` map; only when requested; never primary perception | `T1 browse-capture som` | M | screenshot with revealed password → B10 first |
| P3-09 | Token measurement | `tests/token_budget.rs` + corpus ≥10 pages | P3-05 | median ≥80% fewer tokens than raw HTML; numbers recorded per page | `T1 browse-page token_budget` | M | target model tokenizer uncertain → record method |
| P3-10 | Action round-trip | `tests/ax_roundtrip.rs` | P3-07 | ≥95% of actionable nodes act on the correct element | `T1 browse-page ax_roundtrip` | M | unstable fixture → serve local pages |
| P3-11 | Perf + limits | `benches/ax.rs`, `MAX_AX_NODES/BYTES` | P3-05 | p95 <500 ms for 5k nodes on loopback; overflow → `ResourceExhausted` | `cargo bench -p browse-page ax` | S | OOM on a big page → cap before serializing |

## 7. Phase 4 — Flare (HITL)

| ID | Task | Scope | Deps | Verifiable acceptance | Test | E | Risk/trigger |
|---|---|---|---|---|---|---|---|
| P4-01 | `PausedForHuman` state per Raptor | `rowser-raptor/src/state.rs`, `actor.rs` | P1-06,P1-07 | only the Raptor pauses; Hunt siblings continue; resumes by `oneshot`; no global lock during pause | `T1 rowser-raptor paused` | M | accidental global pause → 3-Raptor test |
| P4-02 | Single-use TTL token | `rowser-flare/src/token.rs` | P1-06 | HMAC bind `raptor_id/tab/origin/exp`; replay 403; expired closes; same pattern as capability v1 | `T1 rowser-flare token` | M | replay after restart → persisted cache or short TTL |
| P4-03 | Tunnel lifecycle | `rowser-flare/src/tunnel.rs` | P4-02 | `DropGuard` destroys on resolve/timeout/drop; no orphan stream | `T1 rowser-flare tunnel` | M | tunnel survives crash → TTL reaper |
| P4-04 | Current transport + B10 guard | `browse-relay/src/handoff.rs`, `browse-capture` stream | P4-03 | reuses existing stream; refuses capture with revealed password; no code/captcha in text | `T1 browse-relay flare_stream` | M | WebRTC later; do not block the phase |
| P4-05 | `request_flare` tool | `browse-relay/src/tools.rs`, `surface.rs` | P4-01,P4-04 | returns `{outcome: resumed/timeout/cancelled}`; nonexistent tab/duplicated HITL → error; siblings intact | `T1 browse-relay request_flare` | M | replacing `handoff` breaks automation → dual-name |
| P4-06 | Audit | `rowser-flare/src/audit.rs` | P4-05 | line per open/resolve/expire with `raptor_id`,`hunt_id`,`origin`,`ttl`,`outcome`; no secret/code | `T1 rowser-flare audit` | S | PII in log → closed fields |
| P4-07 | Concurrency and TTL tests | `tests/flare_concurrency.rs` | P4-05 | `tokio::time::pause` covers TTL; 3 Raptors: A in Flare, B/C complete; tunnel-drop failpoint | `T1 rowser-flare flare_concurrency` | M | time flakiness → virtual time |
| P4-08 | WebRTC/QUIC (deferred) | `rowser-flare/src/transport/` behind trait | P4-07 | only with trigger: current stream latency/quality fails with measurement | — | L | do not start without measurement; keep the trait |


## 8. Phase 5 — Vault

| ID | Task | Scope | Deps | Verifiable acceptance | Test | E | Risk/trigger |
|---|---|---|---|---|---|---|---|
| P5-01 | Crate + `vault://` parser | crate `rowser-vault`: `src/ref.rs`, `resolver.rs` | — | typed `SecretRef`; `browser/*`,`pii/*` paths preserved; parser proptest/fuzz | `T1 rowser-vault secret_ref` | M | new path breaks panel → keep canonical format |
| P5-02 | OpenBao KV v2 client | `src/openbao.rs` | P5-01 | reuses current adapter; origin outside ref → 403; timeout/backoff; `VaultUnavailable` without leaking connection | `T1 rowser-vault openbao` | M | vault down → typed error, **never** env/plaintext fallback |
| P5-03 | `SecretValue` with zeroize | `src/secret.rs` | P5-01 | `secrecy`+`zeroize`; no implicit `Debug`/`Display`/`Clone`; `tracing` redaction test | `T1 rowser-vault secret` | S | value in panic/Debug → type does not implement |
| P5-04 | Capability + lease + replay in the crate | `src/capability.rs`, `lease.rs` | P5-01 | mint 200 / no capability 403 / replay 403 / wrong origin 403; lease `write/all`; dual-path with current relay | `T1 rowser-vault capability` | L | break live fill → feature flag and 1:1 parity |
| P5-05 | Blind fill inside the Raptor | `rowser-vault/src/fill.rs`, `browse-page/src/secret.rs` | P1-06,P5-03,P5-04 | `Runtime.callFunctionOn`/`Input.insertText`; return only `[hidden: N]`; TOCTOU recheck frame/generation; resolve 1× | `T1 rowser-vault blind_fill` | M | value in main world → isolated world + registry |
| P5-06 | TOTP RFC 6238 | `src/totp.rs` | P5-01 | RFC vectors pass; skew accepted; single-use code; monotonic clock | `T1 rowser-vault totp` | M | MSRV of the `totp-rs` crate → validate first |
| P5-07 | OTP IMAP/webhook | `src/otp/imap.rs`, `webhook.rs` | P5-06 | resolves OTP **before** opening Flare; timeout/typed error; mailbox credential via `vault://` | `T1 rowser-vault otp` | L | human credential → `handoff` gate, never chat |
| P5-08 | `vault_fill` tool (dual-name) + `proxyRef` | `browse-relay/src/tools.rs`, `schemas.rs` | P5-05 | alias of `fill_secret`; `proxyRef` resolves proxy credential (never in URL/log) | `T1 browse-relay vault_fill` | M | MCP surface → doc + dual-name |
| P5-09 | Registry per Raptor + restart | `browse-core/src/registry.rs` | P5-03 | registry per tab/Raptor zeroized on drop; durability decision recorded (loss on restart = accepted risk) | `T1 browse-core registry_zeroize` | M | restart loses registry → document window |
| P5-10 | Audit with Swarm ids | `browse-relay/src/log.rs`, `rowser-vault/src/audit.rs` | P5-04 | `raptor_id/session_id/hunt_id/imprint_id` in every line; `jti_hash` at mint; no value | `T1 browse-relay audit_ids` | S | fill log with ref → hash only |


## 9. Phase 6 — Engine (only with trigger)

| ID | Task | Scope | Deps | Verifiable acceptance | Test | E | Risk/trigger |
|---|---|---|---|---|---|---|---|
| P6-01 | Measure CDP/headless tells | `tests/detection_matrix.rs`, doc | phases 1–5 in production | % of sessions blocked by CDP/headless tell; Raptors/host reachable within budget | measured run + report | M | number without corpus → sample ≥200 sessions |
| P6-02 | Spike CEF vs `//content` | doc `docs/rowser/ENGINE-EVAL.md` | P6-01 | cost (build, CI, FTE, binary, license) of both paths | doc review | M | CEF solves 80% → do not build Chromium |
| P6-03 | Operator go/no-go | doc + handoff | P6-02 | 3 triggers of `ARCHITECTURE.md` §4 all satisfied and signed | recorded decision | S | **without a decision, phase 6 does not start** |
| P6-04 | `//rowser` scaffold + minimal `cxx::bridge` | `BUILD.gn`, `core/`, `rust/rowser-ffi` | P6-03 | bidirectional hello-world compiles; `unsafe` only in `rowser-ffi` with safety comment | GN build + gtest | L | checkout ≥100 GB, build 45–120 min |
| P6-05 | `ContentEngine` behind `trait Engine` | `browser/`, `core/`, `rowser-pack` | P6-04 | behavior parity with `CdpEngine` in conformance tests | conformance suite | L | coupling phases 1–5 to cxx → forbidden |


## 10. Execution order / waves

Macro dependency: `P0-R3/R4` → `P1-01` → `P1-02/P1-03/P1-10` → `P1-05/P1-06` → `P1-07` →
`P1-08/P1-09` → `P1-12/P1-13`. Phase 2 after `P1-06`. Phase 3 independent (only `P3-01`).
Phase 4 after `P1-07`. Phase 5 can start in parallel from `P5-01`. Phase 6 only post-gate.

| Wave | Parallel lanes | Prerequisite | Note |
|---|---|---|---|
| W0 | P0-R1, P0-R3, P0-R4, P1-11 | — | P1-11 is a read-only spike; P0-R4 on its own branch |
| W1 | P1-01, P3-01, P5-01, P2-01 | W0 | P3/P5 do not depend on the browser-level driver |
| W2 | P1-02, P1-03, P3-02, P5-02/P5-03, P2-02 | W1 | max. 4 heavy lanes (real Chrome counts as heavy) |
| W3 | P1-05, P1-06, P1-10, P3-03/P3-04, P2-05 | W2 | P1-06 is the product bottleneck |
| W4 | P1-07, P1-12, P3-05/P3-06, P2-03/P2-06 | W3 | — |
| W5 | P1-08, P1-09, P1-13, P3-07/P3-08, P2-07 | W4 | P1-09 and P2-07 require a stable Raptor actor |
| W6 | P1-12 (final soak), P3-09/P3-10, P2-08/P2-09, P4-01/P4-02 | W5 | — |
| W7 | P4-03..P4-07, P5-04/P5-05, P2-10 | W6 | P5-04 is the biggest regression risk |
| W8 | P5-06..P5-10, P4-08 (only with trigger) | W7 | — |

Wave rules:
- **Real Chrome mandatory:** P1-01..P1-12, P2-02..P2-10, P3-01..P3-11, P4-04..P4-07, P5-05/P5-08.
  Only unit/proptest can run without Chrome; skipping Chrome does not count as a phase gate.
- **Human handoff:** P4-04/P4-05 (real captcha/2FA), P5-07 (mailbox credential), P6-03
  (decision), P0-R2 (org). Never ask for a value in chat; use `handoff`/panel.
- **Isolation:** each lane in its own worktree outside the repo (`rowser-<lane>`) + own `CARGO_TARGET_DIR`;
  watchdog `parallel-work-watchdog-1m` is the default protection (≤4 heavy, 8 GB cgroup).
- **No commit/push/merge** by a subagent, unless the lane owns that step and has explicit authorization.

## 11. Gates per PR/branch

Minimum checklist (all boxes before asking for review):

- [ ] `F` without diff.
- [ ] `G1` = 0 warnings in the touched scope (whole workspace before merging into `main`).
- [ ] `G2` green with pinned real Chrome; `--test-threads=1`; no new `no Chromium found`/skip.
- [ ] `cargo doc --workspace --no-deps` without warnings (new public crates).
- [ ] New test covers the task acceptance (test name cited in the PR).
- [ ] `git diff` without secret/PII: no value, cookie, `Authorization` header, TOTP code, URL with
  credential; `vault://` only as ref.
- [ ] Nothing touched in: `/root/.local/bin/{ephemeral-browse,rowser}`, `opencode.json` (global/project),
  relay `:19988`, OpenBao (`browser/*`,`pii/*`), panel, operator's Chrome/profile.
- [ ] No `--no-sandbox` outside a test harness; CDP only loopback/UDS + local auth.
- [ ] No new `unsafe` outside `rowser-ffi` (phase 6); `#![deny(unsafe_code)]` preserved.
- [ ] No `unwrap`/`expect`/`todo!`/`unimplemented!` in a production path; `#[expect(..., reason)]`
  instead of `#[allow]`.
- [ ] Bounded channels; no `unbounded_channel` for browser events.
- [ ] Docs updated when the surface changes: `ARCHITECTURE.md`, `TOOLS.md`, `MCP.md`, `SECURITY.md`.
- [ ] Branch/worktree outside the repo, base SHA recorded in the handoff; PR describes rollback.

## 12. Ready per phase (measurable)

| Phase | Ready when (all) |
|---|---|
| **0** | PR merged; `G1`+`G2` green; `rowser --version` = `0.4.0`; `ephemeral-browse` alias works; 35 MCP tools unchanged; `rowser update` without `OPENCODE_BROWSER_RELEASE_SERVICE` does no network; live relay same pid/port/config; P0-R3 closed |
| **1** | 2 Raptors without shared cookie/localStorage/sessionStorage/IndexedDB; distinct egress IP measured + 407 authenticated (HTTP and HTTPS `CONNECT`); bypass honored; 100 create/dispose without growing `Target.getTargets`; browser crash → Raptors `Failed` and refill; Hunt of 8 synchronizes at the barrier (p95 scheduling <50 ms); `spawn_raptor`/`hunt` registered; zero secret in log |
| **2** | `imprint_save` writes only ciphertext+sha256 (scan = 0 plaintext); wrong key/AAD fail; CHIPS cookie preserved and expired discarded; IndexedDB complete or explicit `PartialCapture`; `imprint_clone` produces ≥2 logged-in isolated Raptors, immutable source; `MAX_IMPRINT_BYTES` enforced; 100 clones with RSS flat ±5% and no fd leak |
| **3** | median ≥80% fewer tokens than HTML in corpus ≥10 pages; round-trip ≥95% of actionable nodes; pruning never removes focus/role/name (proptest); p95 <500 ms for 5k nodes; password/secret never in plaintext; current `snapshot` byte-identical in `mode:"aria"`; OOPIF covered or documented limitation |
| **4** | Hunt of 3: A in Flare, B/C complete, A resumes and completes; token replay/expired/swapped-origin = 403/closes; tunnel destroyed on resolve/timeout/drop; `clippy await_holding_lock` clean; complete audit without secret/code |
| **5** | `vault_fill` blind continues (capability/replay/lease proven); TOTP passes RFC 6238 vectors and does not reuse a code; OTP resolves before Flare; `SecretValue` zeroizes on drop; zero secret in log/panic/`Debug`/MCP response; OpenBao down → `VaultUnavailable` with backoff |
| **6** | 3 triggers of `ARCHITECTURE.md` §4 satisfied and signed; CEF evaluated and deprecated with numbers; minimal bridge compiles; `ContentEngine` with conformance parity; rollback to `CdpEngine` proven |

### Honest evaluation (Phase 1 @ `9bef366`, Phase 2 @ `3e09994`; Phases 0/3–6 in the state below)

No phase 0–6 is declared closed without all items measured. History @ `eee9661` is kept in
[`history/ROADMAP-LOG.md`](history/ROADMAP-LOG.md); this evaluation is the §12 assessment:

| Phase | Honest evaluation |
|---|---|
| **0** | **Not declared closed:** P0-R3 closed and surface intact measured, but the criterion requires a merged PR (P0-R1) and org gate (P0-R2) — both **operator gates, pending**. State 2026-12-15: local PR ready and **parked** (`P0-R1-PR.md` in the session handoff); on this branch `cargo fmt --check` **FAIL** (4713 hunks/161 files — the P0-R4 config/reformat only exists in the integration), G1 cache and G2 829/0/1; measured target: future `main` repo `rowser` (clean by construction) vs `dev` (2 conflicts) vs `ephemeral-v1` (clean local merge; remote `168539e` ahead → fetch before). P0-R2 (org/visibility/license) recorded **parked** (`P0-R2-GATE.md`). |
| **1** | **§12 criteria measured and met technically @ `9bef366`** (formal acceptance of the reservations = operator, below): 2 Raptors without shared cookie/localStorage/sessionStorage/IndexedDB (process-per-Raptor; IDB via `PartialCapture` is Phase 2); distinct egress IP measured + bypass honored + WebRTC via tool ([`EGRESS-MEASUREMENTS.md`](research/EGRESS-MEASUREMENTS.md)); **407 authenticated via CLOSED tool** HTTP+CONNECT (`a373bc7`: HTTP `proxied-ok`, CONNECT tunnel bytes>0); 100 create/dispose without growing `Target.getTargets` (old 100 targets valid + 100 browser-contexts `browser_context_lifecycle` 512 ms baselines flat, 2 contexts isolate cookies/storage); crash → `Failed` + refill (`hunt_kill_supervisor` single test, ≤1× `CollectAll`, cleanup 0); Hunt8 synchronizes at the barrier p95 ~0.9–1.2 ms fake (<50 ms); `spawn_raptor`/`hunt` registered; **1 h soak measured** (requested=3600s elapsed=3600.16957s hunts=485524 tasks=3884192 factory_calls_delta=3884192 RSS 5500→5108 kB delta -392 slope -0.1 kB/s allowed +8192 fds 10→10 threads 6→6 zombie_children 0→0; 7 passed finished 3601.68s EXIT:0, `p1-soak-ext-3600s.log`; previous 300 s slope 0.63 kB/s); zero secret in log (metadata-only telemetry/P0-R3/LA-P0); final workspace gate EXIT 0 **1094 passed/0 failed/2 ignored** (`int-workspace-test8.log`); fmt/clippy 0; LA-P0 applied (`c00ac0f`). **Honest reservations for formal operator acceptance:** (i) public egress/public STUN/formal DNS leak **not measured** — evidence is local via tool (127.0.0.1/127.0.0.2, local STUN); (ii) authenticated HTTPS CONNECT has a proven tunnel but the TLS page does not load without an insecure flag (stub self-signed cert); (iii) capability-mint fails closed on the `proxyRef` path (binding `https://proxy.invalid`); (iv) SOCKS5/Digest/NTLM auth not measured; child session best-effort; (v) 100 browser-contexts is browser-level inside the Raptor process ≠ process-per-Raptor — relay/extension still without `createBrowserContext` ([`CDP-LIMITS.md`](research/CDP-LIMITS.md)). Operator gates parked: P0-R1/P0-R2/P6-03 (do not start Phase 6). Phase 2 is next (`PHASE-2-HANDOFF.md`; backlog §5/§10). |
| **2** | **§12 criteria measured and met technically @ `3e09994`** (formal acceptance of the reservations = operator): final gate **F 0, G1 0, G2 1171 passed/0 failed/2 ignored** (89 blocks, EXIT 0; delta +77 passed/+16 blocks vs Phase 1, ignored equal), doc EXIT 0 (11 pre-existing warnings outside the new crates), secret/PII scan of the diff = 0 real hits; live relay pid 558 intact. Per criterion: (1) only ciphertext+sha256/0 plaintext (`crypto.rs:41`, `store.rs:66`, canary in the soak); (2) wrong key/AAD fail (`crypto.rs:55,62`, `store.rs:95`); (3) CHIPS preserved and expired discarded (`cookies.rs:17,44`, `imprint_clone_hardening.rs:206,259`, real Chrome `imprint_capture_e2e.rs:103`); (4) IDB by the **alternative clause** explicit `PartialCapture` (`idb.rs:7`; real IDB not captured by design); (5) clone ≥2 logged-in/isolated Raptors/immutable source (real `rowse_e2e` + `imprint_clone_hardening.rs`); (6) `MAX_IMPRINT_BYTES`/`MAX_IMPRINT_ENTRIES`/`MAX_STORAGE_BYTES`→`ResourceExhausted` (`envelope.rs:83`, `store.rs:131`, `web_storage.rs:35`); (7) soak 100 clones RSS 29976→30320 kB (+344, +1.1%, ±5% band), fds 15→15, 100 clones verified (`imprint_clone_soak.rs:436`). Crate `rowser-imprint` extracted (`ad8a562`, 45 tests with profile-copy), relay wired (`f0508b3`), P2-10 profile-copy crate (`8092ccb`, 9 tests with real Chrome; **relay does not consume it**). **Reservations for acceptance/stress/product:** IDB only partially declared; CHIPS proven on loopback http (HTTPS production not measured); soak depends on glibc tunables and measures the relay, not Chrome; profile-copy not wired; key only via env (no KMS/rotation); new `expect` in `rowser-flare/src/audit.rs:177`. Full gaps in [`IMPRINT.md`](IMPRINT.md) §7 and [`IMPRINT-PROFILE-COPY.md`](research/IMPRINT-PROFILE-COPY.md). |
| **3** | **§12-3 criteria measured and met technically @ `803902f` (2026-12-15); formal acceptance = operator.** Per criterion [E]: (1) median **92.30%** ≥80% in a corpus of **12** real pages (`o200k_base`, provisional target; `token_budget` revalidated post-merge; 4/12 individual pages <80% and corpus bias documented); (2) round-trip **58/58 = 100%** ≥95% of actionable nodes (16 roles, counted denominator, loopback fixture); (3) pruning never removes focus/role/name — deterministic proptest 300 trees (`ax_props` 2 tests); (4) p95 **375 ms** <500 ms for 5k nodes in O2 build (final gate re-run `803902f`: **462 ms**, p50 381/max 492, n=30; `613 ms` in debug, Chrome/parse CDP floor); (5) password/secret never in plaintext (`value` not even collected; value descendants pruned; canaries); (6) current `snapshot` **byte-identical** in `mode:"aria"`; (7) OOPIF **measured and documented limitation** (same-origin iframe outside the main AX; snapshot/aria reach it). SoM P3-08: 6 `som` tests (5 in Chrome) + 72 lib with B10 before capture. **Final gate @ `803902f`:** F 0; G1 workspace `-D warnings` 0; G2 workspace **1218 passed / 0 failed / 2 ignored** (88 binaries + 14 doc-tests; EXIT 0, pinned Chrome, `--test-threads=1`; +47 vs Phase 2); `cargo doc --workspace --no-deps --locked` 0 (11 pre-existing warnings); `cargo bench --bench ax` p95 8.01 ms; secret/PII scan of the diff 0 real hits; gate logs preserved outside the repo. **Honest reservations:** 1-day/static-HTML corpus, provisional target tokenizer (`chars/4` errs 42.88% on AX → LA-P1-03 triggered), round-trip on a benign fixture without re-render, debug p95 >500, SoM without latency p95, OOPIF not covered. Full detail in [`PERCEPTION.md`](PERCEPTION.md). |
| **4** | **§12-4 criteria measured technically with reservations (2026-12-15); formal acceptance = operator; NOT declared closed.** The 4 formal `p4-acceptance` tests (`b19010c`, `flare_acceptance.rs`, **4 passed/0 failed**, 6 green runs in the final version) cover: (1) **Hunt of 3** `hunt_of_three_a_flare_b_c_complete_a_resumes` — A on `paused`/`agent_paused` lease, `eval` in A refused `paused_for_human` without reaching Chrome (null canary), B/C complete, real release → `resumed` and A completes, audit `opened/paused/resumed` without capability, cleanup 0 Chrome; **real Chrome** (3 Raptors of the same relay); (2) **token replay/expired/swapped-origin** `token_replay_expired_wrong_origin_rejected` — crate + real WS loopback, connection closed, wrong scope does not spend `jti`, typed code reaches the injector and not the audit; (3) **tunnel** `tunnel_destroyed_on_resolve_timeout_drop` — resolve/timeout/drops/`reap_expired` close and the registry zeroes, journal clean, audit `resumed/timed_out/closed` without token; (4) **audit** `audit_complete_without_secret_or_code` — 7 closed fields in both tracks, complete events, tokens/`jti` absent; (5) **`clippy await_holding_lock`** clean (G1 0). **Final gate @ `bfc1628`:** F 0; G1 workspace clippy `-D warnings` 0; G2 workspace `--test-threads=1` pinned Chrome **1228 passed / 0 failed / 2 ignored** (91 binaries + 14 doc-tests; EXIT 0; +10 vs Phase 3 `1218`); `cargo doc --workspace --no-deps --locked` 0 (11 pre-existing warnings); secret/PII scan of the diff 0 real hits; gate logs preserved outside the repo; relay pid 558 intact. **Pause gate:** closed at dispatch (`8304a9c`), in `GuardedTabDriver::protocol_send`/`check_paused` and in `RelayBrowser::check_lease` of nested `execute` (`00ddb3e`; `nested_execute_gate`/`protocol_send_gate` real Chrome). **TTL token×pause:** mitigated by single-use renewal on `take_over` in expired `Paused` (`view:"renewed"`/`token_renewed`, supersede, OOB; pause deadline untouched). **Reconcile:** true terminal once in both tracks. **Reservations:** `request_flare` in-tab card not exercised in headless; Hunt of 3 = 3 Raptors of the same relay (the `hunt` scheduler creates its own); real `execute` not linked in relay tests (seam proven); acceptance tunnel uses a real 50 ms deadline; `foreground`/`bringToFront` outside `check_lease`; key/replay in memory, local single-host journal, no external audit sink; WebRTC/QUIC **not started** (ADR-2 only); final workspace G2 in the orchestrator. Detail in [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8/§8.8. |
| **5** | **§12-5 measured technically with reservations (2026-12-15); formal acceptance = operator; NOT declared closed.** Lane evidence (report totals, each in its own target): `p5-residual` `eb72999` — `rowser-vault` 63/0; relay vault/audit/rowse_tools/vault_residual 33/0; `rowse_e2e` 1/0 Chrome; `browse-page --lib` 116/0; `browse-core` 20/0; `browse-script` 19/0; `browse-relay --lib` 220/1 ignored; F/G1 0. `p5-otp` `4bccc44` — `rowser-vault` 89/0 (+28 OTP); F/G1 0. `p5-openbao` `1330317` (merge `8100619`) — `vault_unavailable` 5/0; `audit_ids` 4/0; `vault_wiring` 2/0; F/G1 0. `p5-wiring` `0c1df3b` — `vault_wiring` 2, `audit_ids` 4, `rowse_tools` 22, `rowse_e2e` 1, `browse-page --lib` 114. `p5-vault` `2f05c8d` — `rowser-vault` 61, `audit_ids` 4. Per criterion: (1) blind fill/capability/replay/lease still proven (suites above; nothing removed); (2) TOTP RFC 6238 and single-use/replay proven in the crate (6 `rfc6238`, P5-06); (3) OTP resolves before Flare via `resolve_before_flare` proven in fake/mock (`otp_resolve` 5) — **wiring in `request_flare` not done** (API/doc; real mailbox = `handoff` parked); (4) `SecretValue` zeroizes on drop and the live registry is zeroizing with clear paths; (5) zero secret in log/panic/`Debug`/MCP response — canary absent in the `vault_audit` lines, in the resolver/OTP and in the fill (limits: `values()` plaintext copy, transient `read_kv_text` copy); (6) OpenBao down → `VaultUnavailable` with backoff end-to-end **on fake loopback** (`vault_unavailable` 5/0), without real OpenBao. **Final gate @ `071aa87`** (new isolated target; gate logs preserved outside the repo; attempt 1 preserved in `logs-attempt1/` with a timing flake in `browse-capture` `live_capture_tools` under loadavg ~34, isolated retry 1/0 and complete attempt 2 EXIT 0): **F 0; G1 workspace clippy `-D warnings` 0; G2 workspace `--test-threads=1` pinned Chrome EXIT 0, 1273 passed / 0 failed / 2 ignored** (97 binaries + 14 doc-tests; 111 blocks; +45 passed/+6 binaries vs Phase 4 `1228`; zero `FAILED/panicked/no Chromium found/skipping`; `mcp_tools_list_counts_are_measured_per_surface_and_labs` ok = 35/36 OFF and 46/47 ON intact; `vault_unavailable` 5/0, `vault_wiring` 3/0, `vault_residual` 3/0, `audit_ids` 5/0, `otp_*` 17/0, `rowse_e2e` 1/0 Chrome); `cargo doc --workspace --no-deps --locked` 0 with **13 warnings** (11 pre-existing + 2 new private links `REGISTRY_RAPTOR_SCOPE` in `browse-core` doc; non-fatal); secret/PII scan of diff `6956257..071aa87` 0 real hits; live relay pid 558 intact. **Reservations:** P5-07 real mailbox/`handoff` (IMAP TLS 993 transport delivered 2026-12-16); P5-08 `proxyRef` fail-closed parked; OpenBao resolver not installed by default/no real TLS; `jti_hash` only with readable payload; hunt provenance without a named test outside Chrome; fill chain proven in parts (no fill Chrome e2e via http fixture); memory durability; 16-hex hash = correlation, not authentication. Detail in [`VAULT-AUDIT.md`](VAULT-AUDIT.md) and [`OTP.md`](OTP.md). |
| **6** | **§12-6 NOT closed (2026-12-15, Wave 1 @ `b6398f3` + `p6-05b` @ `2716885`); formal acceptance = operator; Phase 6 not declared closed.** P6-03 **registered** (operator directive ~21:25 UTC to execute the phase) ≠ 3 triggers satisfied/signed: (1) impossible requirement via CDP **not proven**; (2) **40.1% blocked** measured over 216 sessions ([`P6-01-CORPUS.md`](research/P6-01-CORPUS.md)), but attribution to tells **not proven** (single egress, same tells in ok×blocked) and **>100 Raptors/host not demonstrated** (wave 6 failed at the shared pid cap; safe ceiling 4; by memory 22–81) ⇒ trigger undefined, not satisfied; (3) senior staffing+build/QA ≥2 quarters **without evidence** in the lanes. **CEF evaluated with numbers and recommended, not deprecated** — by the letter of the criterion the item is not met (operator interpretation or criterion amendment missing); CEF prebuilt measured (`156.0.35+…8078.149`, wrapper 179/179 in 19.0 s) and **the runtime spike has now been executed** (2026-12-16, `f8-cef-host` `655dff6`: prebuilt CEF `156.0.35+gee5e2fa`/Chromium `156.0.8078.149` headless without X11, a minimal C++ host speaking HostOp JSONL v1 driven through the Rust `ContentEngine`/`HostBackend`, AX honestly `Unsupported`; [`CEF-RUNTIME-SPIKE.md`](research/CEF-RUNTIME-SPIKE.md)) — still **not** a production engine, no `//content` runtime, no browser parity, and the operator decision/amendment on "CEF evaluated and passed over" is pending ([`ENGINE-EVAL.md`](research/ENGINE-EVAL.md)). **Minimal bridge:** only `cxx` hello-world standalone 5/5 (`engine/rust/rowser-ffi`, P6-04; re-measured 5/5 by `p6-05b`, **not linked** to the workspace — no `cxx` in `Cargo.lock`) — **without** Chromium checkout/`gn gen`/build nor a real CEF host (infeasible on the host; no C++ host built). **`ContentEngine` with parity: contract partial, not browser** — `p6-05b` (`46f4406`, @ `2716885`): host process via JSONL v1 (`HostBackend`), same suite vs `CdpEngine` with identical checks and rollback with tripwire+Chrome proven (crate **26 tests**: lib 6, `conformance_cdp` 4, `conformance_memory` 2, `content_host` 9, `selection` 5) — but the host is an **in-memory double** (`capture()` absent; AX/act/navigation of the double), **without** a measured real CEF/Chromium backend (no rendering/JS/RSS/tells). **Rollback:** proven in the measured scope (default `Cdp`; `rollback()` zeroes `content_host`; tripwire does not run post-rollback); with a real host, together with parity. Full table in [`P6-ENGINE.md`](research/P6-ENGINE.md) §7. Outcome = `PHASE-6-CONTINUE.md` (orchestrator); Phase 7 does not start without a decision. |

## 13. Cross-cutting risks and stop triggers

| Risk | Signal | Action |
|---|---|---|
| CDP unstable between versions | conformance test fails after bump | pin Chrome + `browser_protocol.json`; do not update mid-phase |
| `proxyServer` ignored / leaks WebRTC-DNS | same egress IP between contexts, or real IP in leak test | enable track 1a (P1-05/P2-10); record in doc |
| Extension 0.3.1 does not run in off-the-record context | Raptor without the extension cover | decide: own headless pool (current route) or context with extension |
| Incomplete IndexedDB | restore loses session | explicit `PartialCapture` + P2-10 |
| Context/process leak | `Target.getTargets` grows, fds rise | failpoint + reaper; block merge |
| Security regression in fill | value in log/snapshot/response | redaction gate; revert PR |
| Hosting cost | >budget per Raptor | measure real RSS in phase 1 before sizing host |
| Phase 6 by enthusiasm | C++/`//content` PR without §12-6 evidence | block: P6-03 is registered as a directive to execute the phase, but `//content`/CEF only with measured evidence (C9) — see [`P6-ENGINE.md`](research/P6-ENGINE.md) §7 |

## 14. Phase 7 — HumanControl / Flare Handoff (product)

> Product layer over phase 4, derived from the operator decision of 2026-12-15
> (`ADDENDUM-browser-x-brand.md` §7.2): human control is a **native actor of the engine**, not an
> external transmission. Product/UX contract: [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md); research,
> measurements and ADRs: [`STREAM-RESEARCH.md`](research/STREAM-RESEARCH.md). This phase does **not** renumber
> phase 6 and can run in parallel with phases 1–5.

### 14.1 Real state (2026-12-15)

| Piece | Status | Evidence |
|---|---|---|
| Crate `rowser-stream` (P0 + P1) | **Merged @ `3cc43c1`** | merge `659309c` (P1 `86833c0` on top of P0 `1abf27f`, base `c523906`); ~5.1k lines src+tests; no deploy |
| Native states/lease | Done | `HumanControl`/`SessionLease`; one lease per `(raptor,tab,origin)`; siblings continue; real expiration timer |
| Token/capability | Done | `rstr1` HMAC single-use, TTL 1–300 s, bind raptor/tab/origin/challenge, replay, revoke, rate-limit |
| WS v1 + frames/ack | Done | binary `[len][header][JPEG]`, `seq`, ack window 8, latest-only hub, drop-not-block; `contract_json` |
| Full input + pump | Done | pointer/interpolated drag, wheel, keyboard/text, IME, touch/pinch, focus; coalesced pump with p95 ≤250 ms asserted (54–71 ms measured) |
| `GatedTab` (agent pause) | Done | semantic writes refused; reads free; `protocol_send` checks the lease and dispatch refuses page tools during the pause (p4-relay `8304a9c`); `GuardedTabDriver`/`check_lease` close raw CDP and nested `execute` (p4-core `00ddb3e`; real `execute` not linked in tests) |
| Disconnect/reconnect | Done in the crate | 5 s grace + rotating resume; no resume → `failed/human_disconnected` + revocation + notifier |
| Multi-operator | Done in the crate | 2nd `auth` → `busy` without spending the token; `resume` replaces the controller; the old one receives `substituted` |
| Server-side pixel-crop | Done in the crate (poll) | `register_tab_cropped` + `captureScreenshot{clip}`; floor ~46 ms, not video; real crop E2E |
| Webhook/CLI | Done in the crate | `WebhookNotifier` (HMAC, metadata only); CLI `rowse-stream` `protocol`/`states` |
| SDK/UI/mobile/a11y | Not started | P1 below |
| Relay/MCP/integration | **Done in the Rowser profile** | `human_control` tool in `browse-relay/src/human_control.rs` (separate module); the legacy profile preserves 35 tools/protocol v3; no deploy |

### 14.2 P1 backlog

Test/effort conventions: the same as §2. `H7-*` depends on `P4-04` (current transport) and on
the engine integration; no item touches the live relay without the flag and the gate.


| ID | Task | Scope (likely files) | Deps | Verifiable acceptance | Test | E | Risk/trigger |
|---|---|---|---|---|---|---|---|
| H7-01 | Close input p95 | `rowser-stream/src/server.rs`, `coords.rs` | — | input→paint p95 ≤250 ms local with coarse client (target ≤150–250); coalesce queued moves, dispatch without `await` per point or adaptive cadence; typical ≤66 ms maintained | `T1 rowser-stream e2e_slider` + real measurement | M | reordering/dropping a move changes slider trajectory → minimal-path test |
| H7-02 | Pixel-crop + regional zoom | `rowser-stream/src/server.rs`, `coords.rs`, `browse-cdp` capture | H7-01 | `view=crop` default with server-side clip; explicit `view=full`; zoom/fullscreen normalized to crop; measure pipelining of the ~46 ms floor | meter + `T1 rowser-stream crop` | L | compositor floor limits to ~15–20 fps → do not promise smoothness without measurement |
| H7-03 | Explicit disconnect/reconnection | `state.rs`, `server.rs` | H7-01 | human drops → `verifying`/`expired` with `reason:"disconnected"` (no orphan lease); resume with rotating ticket resumes `seq`/credit; 1 reconnection per ticket | network chaos + `T1 rowser-stream reconnect` | M | double reconnection steals lease → single-use ticket + test |
| H7-04 | Multi-operator / 2nd connection | `state.rs`, `server.rs` | H7-03 | 2nd connection does not drive without arbitration; explicit substitution (`4410`) or refusal; audit of who/when | `T1 rowser-stream multi_operator` | M | legitimate operator blocked → explicit policy + release |
| H7-05 | SDK/CLI/events/webhook | crate/SDK, `cli/`, relay | H7-03 | `browser.handoff.request/takeOver/release/on("handoff.state")`; CLI `rowser handoff …`; HMAC webhook `handoff.requested/resolved` metadata only | unit + HTTP fixture | L | contract becomes debt → version `contract:1` and optional fields |
| H7-06 | Real mobile/touch/pinch + a11y | UI/console, `rowser-stream` touch | H7-02 | tap/pinch on a real device; return button always reachable; focus/contrast/aria-live/keyboard/reduced-motion | mobile E2E + a11y checklist | M | pixel canvas without parallel DOM → status/controls layer |
| H7-07 | Opt-in recording/replay | `browse-capture`, `rowser-stream` sink | H7-02 | off by default; opt-in reuses MJPEG→MKV/webm; declared retention; revealed field never recorded | `T1 browse-capture recording` | M | recording a frame with revealed password → B10 before start |
| H7-08 | WebRTC only with trigger | `trait Transport`, new crate | H7-01,H7-02 | only if real p95 >250 ms with WS, mobile bandwidth > budget with real corpus or continuous-video requirement; ICE/TURN/SDP tested | network/NAT harness | L | complexity without measured gain → ADR-2 blocks |
| H7-09 | Relay/MCP integration in the Rowser profile | `browse-relay/src/rowse.rs`, `tools.rs` | H7-03,H7-05 | `human_control {request|take_over|release|status}` in the Rowser profile; `request_flare` compatible; `GatedTab` on the agent path; 35 default tools intact | `T1 browse-relay human_control` | L | surface regression → byte-by-byte parity without flag |
| H7-10 | Arkose/FunCaptcha detector | `browse-page/src/challenge.rs` | — | vendor/kind recognized; unknown → `generic`; no false positive on the corpus | fixture + `T1 browse-page challenge_arkose` | M | widget variation → explicit `interactive`/`block` kind |
| H7-11 | OOPIF/cross-origin captcha | `browse-page`, `rowser-stream` input | H7-02 | captcha in child iframe receives correct input/crop; limitation documented if not covered | iframe E2E | M | synthetic frame outside AX/screenshot → per-frame session |
| H7-12 | B10 in stream/recording | `rowser-stream/server.rs`, relay gate | H7-07 | revealed password refuses frame/recording (same relay B10); `type=password` field masked by default; no pixel "redacted" on purpose | `T1 rowser-stream b10` | S | integrate without piercing the current gate → reuse the relay check |
| H7-13 | Durable token/lease/audit | `token.rs`, `state.rs`, OpenBao | H7-03 | key via OpenBao/rotation; restart does not re-enable a spent token; orphan leases expire; replay cache purge | `T1 rowser-stream durability` | M | replay after restart → persisted cache or short TTL + fail-closed |
| H7-14 | Unify `rowser-flare` + `HumanControl` | `rowser-flare/src/pause.rs`, `state.rs` | H7-04 | states `PausedForHuman` ↔ lease (`paused/human_active`) without two actors; single token with challenge bind | `T1 rowser-flare human_control_bridge` | M | two sources of truth → one state owner per Raptor |
| H7-15 | E2E with real captcha (gated) | operator via `handoff` | H7-09 | hCaptcha/reCAPTCHA/Turnstile/Arkose solved by a real human; drag/keyboard/2FA; outcome + audit without content | gated session | S | third-party captcha/ToS → operator account only, no retry loop |

### 14.3 Phase 7 ready

1. Input p95 ≤250 ms on a local network with a coarse client (target ≤150–250 ms) and without regression of the
   agent path.
2. Pixel-crop/zoom measured (not promised) and `view=crop` as the privacy default.
3. Disconnect/reconnection and multi-operator with explicit state, without orphan lease.
4. SDK/CLI/webhook/notification and UI/mobile/a11y delivered with `contract:1` contract.
5. Relay/MCP integration in the Rowser profile, 35 tools/protocol v3 intact without the flag, `request_flare`
   compatible.
6. Zero token/text/cookie/frame in log/audit/event; B10 respected in stream/recording.
7. Real E2E with operator (captcha/2FA) and metadata-only audit.

## 15. Product — visual concept and product intent (2026-12-15)

> **UX north, not a new phase nor gate.** Contract: [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md);
> wireframes: [`assets/product-visual-wireframe.svg`](assets/product-visual-wireframe.svg) (mobile) and
> [`assets/product-visual-desktop-wireframe.svg`](assets/product-visual-desktop-wireframe.svg) (desktop/web, §8).

Visual concept provided by the operator (3 mobile screens, 2026-12-15) adopted for Rowser's human
surface:

1. **Intent Launch** — the person declares the outcome in natural language (`→ Hunt`), with suggestions
   (chips) and recent Hunts; top `● Pack ready · N slots`. Intent: minimal time-to-intent; no
   browser/tab/CDP/JS on the human surface.
2. **Parallel Swarm** — `HUNT #… · ACTIVE`, N Raptors, goal + progress, cards per Raptor
   with role/step, status/phase, `Flank: <region>` and logical ref `vault://…`; footer
   "N instances running in parallel". Intent: swarm transparency; Flare handoff on the Raptor card
   (pauses only that one, siblings continue); B10 on any frame/thumbnail.
3. **Automated Packs** — *Automations* with search, `All/Scheduled/Completed` filters, Pack cards
   (cadence/trigger, # Raptors, `vault://ref`, On/Off toggle, `Run`/`View`) and a `+` FAB. Intent:
   operational reuse (what worked becomes a scheduled/triggered Pack); cost/limits surface.

Fixed bottom navigation: **Hunt · Packs · Vault · Metrics**. Official palette in [`BRAND.md`](BRAND.md)
(`#0F172A`, `#D9531E`, `#475569`, `#94A3B8`) over light canvas `#F5F6F8`/white cards; flat,
no gradients/extra mascots; lowercase `rowser` wordmark + `ephemeral.co`.

**Desktop/web ([`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) §8, 2026-12-15, `ef6f160`):** concept
browser shell with 3 tabs **Hunt (New Command)** / **Swarm Execution (`#HUNT-741`)** /
**Automated Packs (Workflows)** — the mobile×desktop relation is Intent Launch→Parallel Swarm→
Automated Packs; the mobile bottom nav (Hunt/Packs/Vault/Metrics) becomes tabs, and **Vault/Metrics
absent on desktop are a gap/decision**. Honest corrections C9–C15 recorded in §8.4/§8.5:
`//content` is false today (Phases 0–5 are headless Chromium CDP process-per-Raptor; `//content`
only Phase 6 — P6-03 registered on 2026-12-15 as a directive to execute the phase, but
`//content` **not built** and §12-6 not closed, see [`P6-ENGINE.md`](research/P6-ENGINE.md));
`PACK #HUNT-741` mixes taxonomy (read `HUNT #741`); `0 Flares` and
`65%`/`0m42s` have no metric/aggregation today; `64 idle slots` is illustrative (no slot
telemetry); `my.ephemeral.co` is concept (domain/auth/tenancy = operator decision); Flank IDs are
region+slot label and `vault://` is only a ref (B10 never on screen). Desktop wireframe:
[`assets/product-visual-desktop-wireframe.svg`](assets/product-visual-desktop-wireframe.svg).

**Honest state:** the mobile/web/console UI **does not exist** yet; the concept maps to real
existing/partial primitives (Hunt/Pack/Raptor/Flank/AX perception/Imprint/Vault/Flare/metadata-only
audit — table in `PRODUCT-VISUAL.md` §4) and to explicit gaps (intent→Hunt planner, progress
aggregation, scheduled/triggered Packs, Vault/Metrics UI, auth/tenancy in
`cloud.ephemeral.co`). Future construction must respect: intent never becomes arbitrary JS/CSS;
secret only as `vault://` (never on screen); B10; Flare token out-of-band; metadata-only audit/Metrics;
a11y; 35 default tools/flag OFF intact (P6-03 registered, §12-6 not closed — see
[`P6-ENGINE.md`](research/P6-ENGINE.md)). Platform/auth/i18n/plan decisions remain
with the operator.

> **Dated note (2026-12-17; updated 2026-12-18):** a **P0 static preview shell** exists at
> `/ui/` (Handoff/Hunts/Vault/Settings; static-only: no live data, wired actions or token).
> F15 local build **23,138 B** / index **8,126 B** (66 B headroom) has a product-style
> static overhaul (desktop tabs, mobile bottom nav, static intent tile, `<details>`
> disclosures) and is **not deployed**; F16 integrated it at `dc84157` with full gate
> 1483/0/2 and local headless visual QA evidence in [`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md)
> (PASS 0 failures; axe absent/no WCAG claim); the temporary operator-authorized Railway **Mode B**
> static web link still serves the old P0 shell (F13 baseline 18,348 B / index 8,051 B;
> `opencode-thin-api`, deployment `54bac4f9-e7b1-484d-9669-3636c76dd783` SUCCESS, 0 new
> services/volumes, `Cache-Control: no-transform` edge deviation; PWA manifest/SW not
> enabled). The product/data UI described above remains unimplemented and gated (Q2/OP-5,
> C13, UI/UX-03, OP-6). See [`CONSOLIDATION.md`](CONSOLIDATION.md) §2.2,
> [`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md),
> [`RAILWAY-PREP.md`](RAILWAY-PREP.md) and
> [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md).
