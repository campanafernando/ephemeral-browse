# Rowser — consolidated measured state (phases 0–12, 2026-12-17; F13/F14 + F15 + F16 addenda)

> **Status:** pilot **0.0.1** (inherited internal numbering `0.4.0`), in evolution and to be
> tested; **pilot ≠ GA**. Formal acceptance is the **operator's** (never declared by an agent);
> **§12-6 remains open**; **M3 remains open**; **Railway is kept for now** as the
> development/operator environment; MCP counts are **35/36 OFF** and **46/47 ON**; protocol
> **v3**; **no `//content`**. This document is the dated consolidation of measured state
> across phases 0–12, plus the dated F13 prep / F14 dossier addendum (§2.1), the F15 local
> UI overhaul / verification addendum (§2.2; local only, not deployed), the F16 integrated
> state and full gate addendum (§2.3; latest full gate @ `dc84157`) and the
> operator-authorized Railway Mode B static web link (which still serves the previous
> 8,051 B shell). It cites the canonical docs and dated research notes for detail; it does
> not replace the per-topic docs and does not approve any operator gate.

## 1. Current gate and repository state (measured 2026-12-18; F13/F14/F15 rows historical)

| Item | Measured |
|---|---|
| **Latest full code gate (F16)** | **@ `dc84157`** (isolated): **F 0 / G1 0 / DOC 0 / G2 fallback 0 / `verify_docs` 0 / gscan 0**; G2 **1483 passed / 0 failed / 2 ignored** (139 `test result:` lines; ignored unchanged: `screencast::tests::measure_base64_decode`, `tests::memory_after_big_results`); fallback relay UI tests 13/13; debug build 0; isolated `check_adapters_local.py` 0; counts **35/36 OFF** and **46/47 ON** and protocol **v3** intact; `verify_docs` top_md 45 / all_md 86 (0 broken links/var_tmp/PII/bad assets); gscan 3262 added lines, 0 findings |
| **F16 TS checks** | typecheck/build/build:ui/release:check/release:prep/mobile-validate/folder-shape/node/bash-n/python-syntax/smoke self-test (35/35)/security-docs 0; manifest tests 13/13; full `bun test ./test` **262 pass / 8 fail** pre-existing (7 `publish-cws` need `jq`; 1 `file-size` ceiling test reflects 10 existing Rust errors); `file-size.sh` 10 pre-existing errors / 22 warnings; `bun install` not rerun (lock/deps unchanged) |
| F13 prep code gate (historical) | **@ `83fea04`** (isolated): **F 0 / G1 0 / DOC 0 / G2 fallback 0 / `verify_docs` 0 / gscan 0**; G2 clean rerun **1460 passed / 0 failed / 2 ignored** (138 `test result:` lines; the original run hit a `hunt_kill_supervisor` flake and the rerun was green; ignored unchanged); superseded as full gate by F16 @ `dc84157`, kept as history |
| **F16 integration tree** | local `rowser-integration` @ **`dc84157`**, clean; 5 local commits on top of `0ed147d`: `a22369e` Rust/harness, `bb95108` release manifest, `08f3813` Railway smoke, `002ed1a` UI QA, `dc84157` docs F15; no push/deploy; latest full gate @ `dc84157` |
| F15 local verification (historical, 2026-12-18) | local @ **`0ed147d`** (not a full isolated F/G1/DOC gate rerun; not operator acceptance): Rust **G2 full 1460 passed / 0 failed / 2 ignored** (138 result lines); TS `typecheck`/`build:ui`/`release:check`/`folder-shape` ok and UI tests **44/44** (453 expectations); local stress **PASS**; local E2E **24 PASS / 3 FAIL** with the 3 failures solely pre-existing external zombie assertions (functional Part 1 14/14 + Part 2 10/10 PASS; Chrome/relay/fixture/MCP cleanup ok) |
| F15 local TS checks (historical) | `bun run typecheck`/`build:ui`/`release:check`/`folder-shape` exit 0; UI tests **44 pass / 0 fail**; `release:check` `UI shell 23138 B (index 8126, css 12189, js 533, icons 2290; budget 262144)`; F13 gate baseline was `release:check` 0 with UI shell **18,348 B** raw / index **8,051 B** (historical) |
| Pre-existing TS failures (F13 baseline, still present at F16) | full `bun test ./test`: **262 pass / 8 fail** at F16 (was 241 pass / 8 fail at F13), all pre-existing: 7 `publish-cws` tests need `jq` (absent) and 1 `file-size` test reflects the repo ceiling with 10 existing Rust errors; F15 verification ran the focused UI tests, not the full suite |
| F13 UI artifact baseline (historical gate baseline) | fresh F13 `ui-dist`: total **18,348 B** (index **8,051 B**, 141 B headroom under 8 KiB; CSS 7,474; JS 533; icons 2,290); ui-index sha256 `d788bb987d8f2f4a225aa25a85c6b68719f16acfa2bd03fda5b18a17efb91047`; pinned binary 10,320,176 B sha256 `e5e88e24…e6ce64`; historical; this is the shell still served by Railway, not the current local F15 build |
| F13 integration tree (historical) | local `rowser-integration` @ `074edf0` clean at that point; F14 dossier commits `9ac0015`, `364a11f`, `9180cbf`, `074edf0`; F15 integration `0ed147d` (§2.2); current F16 integration `dc84157` (above) |
| **F15 local UI artifact (not deployed)** | fresh F15 `ui-dist` (`bun run build:ui`): total **23,138 B** raw; index **8,126 B** (66 B headroom under 8,192 B; sha256 `9e0edbe938e769bd91a5c351d2d9623a36a6ffee4afe29ea149eff42b7d3c412`); CSS 12,189; JS 533; icons 2,290; `ui-build.json` version 0.4.0 / totalBytes 23138; local release binary **10,324,272 B** sha256 `9bb92dc988d7bd370a3f8aae8a3ddc7fa9ed5af85a6ae4e1053bc3a37d893a8b`; see §2.2 and [`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md) |
| Railway Mode B (2026-12-17; still old shell) | operator-authorized **static P0 `/ui/` web link only**: existing service `opencode-thin-api`, deployment **`54bac4f9-e7b1-484d-9669-3636c76dd783` SUCCESS**, **0 new services/volumes**, original `ephemeral-opencode` repo untouched (temp-copy deploy); **still serves the previous P0 shell (index 8,051 B)** — the F15 local UI overhaul is not deployed and no new deploy/push occurred; edge needs `Cache-Control: no-transform` (Hikari gzip/weak ETag/Vary otherwise) — documented deviation from local exact `no-cache`/`immutable` strings; public stress ≤16 workers: **7,548 req, 0 errors**, RPS 142.8/467/652/625, p99 25.92/28.62/58.30/94.63 ms, CPU ≤0.006, mem ~0.065 GB, `/health` 200; PWA manifest/SW not enabled; APK deferred to isolated research; data-bearing UI not implemented |
| F15 local stress (2026-12-18) | **PASS** on local F15 binary + fresh `ui-dist` (pre-existing external zombie PID exempted in a temporary harness copy only; own/new zombies still fail-closed): smoke **344/344**; ramp 1/4/8/16 × 3 s **303,380 req, 0 errors/mismatches/timeouts** (RPS 14,987.4 / 26,603 / 30,252.1 / 29,296.7; p99 0.332 / 0.704 / 1.007 / 1.885 ms; RSS 9,416→11,380 kB; fds 10; threads 10; pids 1); ws-burst **100/100** ops, 0 errors (bytes 273,640; RSS +1,848 kB); soak 30 s @100 **3,000/3,000**, 0 errors, achieved RPS 100.03, p99 **2.044 ms**, RSS 13,228 kB slope 0, flatness true, SIGTERM exited true 201 ms, zombies_after 0; final checks pid 558 alive, Chrome 0, relay/port gone, expected files only, token mode 0600, unchanged config |
| Local real E2E (F13 prep, 2026-12-17, historical) | `v-e2e-real`: **PASS 27/27** (Part 1 UI 15 checks, Part 2 real automations 12; Chrome CfT headless local + extension + isolated relay + MCP OpenCode-like plain 45 / claude-code concurrent); local stress and universal harness PASS; remote browser via `tools.browse` loopback **BLOCKED** (cannot reach container 127.0.0.1; public Railway link loads) |
| F15 local E2E (2026-12-18) | headless Chrome 159 local E2E: **24 PASS / 3 FAIL**; 24 functional PASS (Part 1 14/14 + Part 2 10/10; all pins/bytes/headers/CSP/304/HEAD/308/404/405/network/storage/forms/views/skip-link/viewports/JS-off and MCP/extension/fixture checks PASS); the 3 FAIL are solely pre-existing external zombie assertions (`cleanup_hygiene` Part 1, `preconditions_pins_isolation` and `cleanup_hygiene` Part 2; external zombie processes were children of the live `railway mcp local` process, not lane-owned); Chrome/relay/fixture/MCP cleanup ok |
| F12 code gate (historical) | **@ `a0ed51e`** (superseded by F13 @ `83fea04`): F 0 / G1 0 / G2 0 / DOC 0; G2 **1449 passed / 0 failed / 2 ignored** (137 result lines; +10 vs 1439); fallback-only relay UI tests 10/10; TS UI+status tests 36 pass; `release:check` UI shell 18,400 B; `bun test ./test` 233 pass / 8 fail pre-existing |
| Docs / scans (F13 prep) | `verify_docs` 0 (bad links/temporary-path refs/PII/assets empty); gscan 0; no secret/PII, no new production `unsafe`/`unwrap`/`expect`/`todo!`/`unimplemented!`/`#[allow]`, no unbounded channel |
| Integration tree (F12) | F12 branch included the F12 code commits and post-gate docs commits (frontend implementation note, operator prompts 0–12, phases 0–12 consolidation); code gate **@ `a0ed51e`** (docs-only after gate) |
| Published remotes (F12, historical) | **operator-authorized F12 deploy (2026-12-17):** fast-forward published to `ephemeral-co/rowser` private `main` (mirror `personal/rowser`) and `ephemeral-co/rowser-mcp` public fork `dev`; backups + G-scan done; `.github/workflows/{ci,release,perf}.yml` fixed in tree but **not published** (operator `workflow` scope gate) |
| Hygiene | Chrome 0 before/after gate; live relay `:19988` pid 558 untouched; backups untouched; Railway web deploy = existing-service Mode B static P0 link only, no new services/volumes; workflows unpublished; F15 local verification kept pid 558 alive, Chrome 0, cleanup ok, no new deploy/push (2 pre-existing external zombies observed, not lane-owned) |

The F16 gate evidence is recorded in §2.3; F13/F14 in §2.1 and F15 local verification in
§2.2 (historical). The F12 evidence is summarized in
[`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md) §6 (historical
F12 numbers). Earlier gates: F12 @ `a0ed51e` (1449/0/2) and @ `9f14af6` (2026-12-16):
1439 passed / 0 failed / 2 ignored, DOC 0 (14 real warnings).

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
| **12** | 2026-12-17 | F12 frontend minimal-touch: **P0 static preview shell served by relay at `/ui/`** (tokenless GET/HEAD static branch; deterministic embed of `ui-dist` or committed `ui-fallback/index.html`; `/ui` 308; index `no-cache` + strong SHA-256 ETag; immutable hashed assets; misses existing JSON 404, no SPA fallback; non-GET/HEAD falls through to Bearer; CSP + nosniff + no-referrer; no `Set-Cookie`/`Content-Encoding`; 10 raw-TCP tests, fallback-only 10/10). Shell `ui/`: Handoff (default)/Hunts/Vault/Settings hash routes, calm `Nothing waiting for you.`, disabled `Example only — static, not live` previews with visible reasons, fictional `vault://browser/example/*` refs, `[hidden: N characters]`, B10 capture-veto wording, OTP parked, doctor/installer copy honest, no fake metrics, no storage/cookies/service worker/token/remote fonts, a11y landmarks/skip link/44 px/reduced motion/dark+light; official swarm icons as byte copies. Measured budget `ui-build.json`: total **18,400 B raw** (index 8,163 B ≤8 KiB with 29 B headroom; CSS 7,474; JS 473; icons 2,290; proposed ceiling ≤256 KiB unsigned OP-3); `release-check` asserts budget/version/no map/pairing/assets. Extension decoupling: `@opencode/ui` removed (8,717,743 B / 1,762 files before removal; lock −483 lines; 153 packages remain), Rowser-owned components/tokens, official swarm icons `16/32/192`, manifest key/name/permissions/version/content script/protocol untouched; `dist/` 536,248→**319,236 B** (−40.5%), release zip 157,349→**129,201 B** (−17.9%); `cli/src/fs-durability.ts` effect import removed for root-only typecheck; workflows `ci/release/perf` run `build:ui` in order in tree but remain unpublished. Rust frontend exploration (10 read-only lanes): keep static P0 embedded in relay + Solid extension pages; reject WASM/SSR runtime/native/new crates now; after gates open, in-process Rust read-model over existing `LeaseView` fields + visible-only ≥5 s polling `no-store` + short-lived read-only session, with trigger+bench+ADR for SSE/WS/SSR/WASM/native. **Data-bearing UI is NOT implemented** (Q2/OP-5, C13, UI/UX-03, OP-6 open). Gate @ `a0ed51e` **1449/0/2**, DOC 0, counts/protocol v3; docs consolidation + operator-prompts research added post-gate; operator-authorized deploy published fast-forward 2026-12-17 (workflows unpublished). *Historical F12 row; superseded by the F13 gate @ `83fea04` (1460/0/2; fresh UI 18,348 B / index 8,051 B) and the F13 Railway Mode B static web link — see §2.1.* | [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md); [`research/FRONTEND-MINIMAL-TOUCH.md`](research/FRONTEND-MINIMAL-TOUCH.md); [`V1-UI-UX.md`](V1-UI-UX.md); [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md) |

### 2.1 F13 prep + F14 dossier (2026-12-17; local, code gate `83fea04`; historical baseline)

- **Integration (at the F13/F14 point):** `rowser-integration` @ **`074edf0`**, clean; code
  gate **@ `83fea04`** (F13 prep commits) followed by F14 dossier/docs/test commits
  `9ac0015`, `364a11f`, `9180cbf`, `074edf0` (local only, no push). Current integration for
  F15 is `0ed147d` (§2.2).
- **Gate @ `83fea04`:** F 0 / G1 0 / DOC 0 / G2 fallback 0 / `verify_docs` 0 / gscan 0;
  G2 **1460 passed / 0 failed / 2 ignored** (138 result lines; original run flake
  `hunt_kill_supervisor`, rerun green; ignored unchanged). TS: typecheck/build/build:ui/
  UI tests **44 pass**/release:check/folder-shape 0; `bun test ./test` **241 pass / 8 fail**
  pre-existing (7 `publish-cws` need `jq`; 1 `file-size` ceiling for 10 existing Rust
  errors).
- **F13 fresh UI artifact (historical gate baseline; still the Railway-served shell):**
  `ui-dist` total **18,348 B** (index **8,051 B** with **141 B** headroom under 8 KiB; CSS
  7,474; JS 533; icons 2,290); ui-index sha256 `d788bb987d8f2f4a225aa25a85c6b68719f16acfa2bd03fda5b18a17efb91047`;
  pinned binary 10,320,176 B sha256 `e5e88e24…e6ce64`. F12 numbers (18,400 B / index
  8,163 B / 29 B headroom / gate @ `a0ed51e` 1449/0/2) in §1–§2 are historical. The F15
  local UI overhaul (§2.2) supersedes these numbers for local builds but is not deployed
  and does not erase this gate baseline.
- **Railway Mode B web deploy (operator-authorized, only `/ui/`):** existing service
  `opencode-thin-api` (`ephemeral`, production), deployment
  **`54bac4f9-e7b1-484d-9669-3636c76dd783` SUCCESS**; **0 new services/volumes**; link
  **https://opencode-thin-api-production.up.railway.app/ui/**; deployed from a temporary
  copy so the original `ephemeral-opencode` repo is untouched; edge requires
  `Cache-Control: no-transform` (Railway Hikari gzip/weak ETag/Vary otherwise) — documented
  deviation from the local exact `no-cache`/`immutable` strings; `smoke_ui.py --url` gives
  438/469 by that suffix plus the existing `/` panel route; PWA manifest/SW not enabled;
  APK deferred to an isolated research session.
- **Controlled public stress (cap ≤16 workers):** 7,548 requests, **0 errors**, RPS
  142.8/467/652/625, p99 25.92/28.62/58.30/94.63 ms, CPU ≤0.006, mem ~0.065 GB, `/health`
  200, service SUCCESS.
- **Real local E2E (`v-e2e-real`):** **PASS 27/27** (Part 1 UI 15, Part 2 real automations
  12; Chrome CfT headless local + extension + isolated relay + MCP OpenCode-like plain 45 /
  claude-code concurrent); local stress and universal harness PASS; remote browser loopback
  **BLOCKED** (cannot reach container `127.0.0.1`; public Railway link loads).
- **F13 prep / F14 dossier docs (existing, dated 2026-12-17):**
  [`RELEASE-PREP.md`](RELEASE-PREP.md) ([`RELEASING.md`](../../RELEASING.md) map),
  [`MOBILE-PREP.md`](MOBILE-PREP.md), [`RAILWAY-PREP.md`](RAILWAY-PREP.md),
  [`SECURITY-2FA-STEPUP.md`](SECURITY-2FA-STEPUP.md),
  [`RELEASE-SECURITY-STATUS.md`](RELEASE-SECURITY-STATUS.md),
  [`PERF-BLOAT-PLAN.md`](PERF-BLOAT-PLAN.md),
  [`PERF-STRESS-ENGINE-NEXT.md`](PERF-STRESS-ENGINE-NEXT.md),
  [`STRESS-PLAN.md`](STRESS-PLAN.md), [`UI-WEB-READINESS.md`](UI-WEB-READINESS.md),
  [`OPENCODE-HARNESS-PREP.md`](OPENCODE-HARNESS-PREP.md),
  [`HARNESS-FEFO-OPS-NEXT.md`](HARNESS-FEFO-OPS-NEXT.md),
  [`PUZZLE-HANDOFF-SPEC.md`](PUZZLE-HANDOFF-SPEC.md),
  [`UI-EXT-HANDOFF-NEXT.md`](UI-EXT-HANDOFF-NEXT.md), [`M3-BENCH.md`](M3-BENCH.md),
  [`RELAY-HARDENING.md`](RELAY-HARDENING.md).
- **Unchanged gates:** all operator gates remain open (see §4); data-bearing UI/PWA not
  implemented; UI consolidation after this point is local-only awaiting a separate
  operator-authorized deploy; no market/benchmark claims.

### 2.2 F15 local product UI overhaul + verification (2026-12-18; local only, not deployed)

- **Integration:** `rowser-integration` @ **`0ed147d`**, clean; F15 local commits `339a127`
  (UI overhaul) + `0ed147d` (docs) on top of `074edf0` (`339a127` UI + `0ed147d` docs; code
  gate remains `83fea04`). No commits beyond local, no push, no deploy.
- **Local UI overhaul (static P0 contract preserved):** product-style static shell —
  desktop browser-like tabs, mobile fixed bottom nav ≤720 px, static intent tile
  `What are we running after today?` + disabled `→ Hunt`, progressive `<details>/<summary>`
  cards, single English copy, light/dark tokens; routes
  `#handoff/#hunts/#vault/#settings` preserved; no forms/inputs/network/storage/token/data-
  bearing/PWA/deps (detail: [`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md)).
- **F15 local UI bytes (`bun run build:ui`):** index **8,126 B** sha256
  `9e0edbe938e769bd91a5c351d2d9623a36a6ffee4afe29ea149eff42b7d3c412` (budget 8,192 B → **66 B**
  headroom); CSS **12,189 B**; JS **533 B**; icons **2,290 B**; total **23,138 B** raw
  (budget 262,144 B; `ui-build.json` version 0.4.0 / totalBytes 23138).
- **F15 local release binary:** **10,324,272 B** sha256
  `9bb92dc988d7bd370a3f8aae8a3ddc7fa9ed5af85a6ae4e1053bc3a37d893a8b` (release build exit 0,
  local only). F13 baseline binary remains 10,320,176 B sha256 `e5e88e24…e6ce64`.
- **F15 checks:** Rust **G2 full 1460 passed / 0 failed / 2 ignored** (138 result lines;
  ignored unchanged: `screencast::tests::measure_base64_decode`,
  `tests::memory_after_big_results`); TS `typecheck`, `build:ui`, `release:check`
  (`UI shell 23138 B (index 8126, css 12189, js 533, icons 2290; budget 262144)`) and
  `folder-shape` exit 0; UI tests **44 pass / 0 fail** (453 expectations); tracked tree clean.
  **Not claimed:** full isolated F/G1/DOC/`verify_docs`/gscan gate rerun at `0ed147d`, new
  operator approval, or publish/signing.
- **Local stress PASS** (local F15 binary + fresh `ui-dist`; pre-existing external zombie PID
  exempted in a temporary harness copy only — own/new zombies still fail-closed): smoke
  **344/344**; ramp 1/4/8/16 × 3 s **303,380 requests**, 0 errors/mismatches/timeouts
  (RPS 14,987.4 / 26,603 / 30,252.1 / 29,296.7; p99 0.332 / 0.704 / 1.007 / 1.885 ms;
  RSS 9,416→11,380 kB; fds 10; threads 10; pids 1); ws-burst **100 @16**, 0
  errors/timeouts/unexpected, bytes 273,640 (extension 40×101, devtools 30×401, ui 30×200),
  RSS +1,848 kB; soak 30 s @100 issued/completed **3,000/3,000**, achieved RPS 100.03, 0
  errors, p50 0.584 / p95 1.156 / **p99 2.044** / max 4.42 ms, RSS 13,228 kB slope 0,
  flatness true, SIGTERM exited true 201 ms, forced_kill false, zombies_after 0; final
  checks pid 558 alive, own/global Chrome 0, zombies_new 0, relay/port gone, expected home
  files only, token mode 0600, unchanged config.
- **Local E2E (headless Chrome 159): 24 PASS / 3 FAIL** — 24 functional PASS (Part 1 14/14
  + Part 2 10/10; pins/served bytes/headers/CSP/304/HEAD/308/404/405/network/storage/forms/
  views/skip-link/viewports/JS-off and MCP/extension/fixture checks PASS); the 3 failures
  are solely pre-existing external zombie assertions (`cleanup_hygiene` Part 1,
  `preconditions_pins_isolation` and `cleanup_hygiene` Part 2) caused by external zombie
  processes that were children of the live `railway mcp local` process, not lane-owned;
  Chrome/relay/fixture/MCP cleanup ok. The historical 2026-12-17 `v-e2e-real` 27/27 PASS
  row remains historical.
- **Railway:** still serves the old P0 shell (**index 8,051 B**, deployment
  `54bac4f9-e7b1-484d-9669-3636c76dd783` SUCCESS); no new deploy/push. **Gates:** all
  operator gates remain open (§4); PWA/manifest/SW/data-bearing UI not implemented; APK
  deferred; no market/benchmark claims.
- **Active workstreams map:** [`ACTIVE-BACKLOG.md`](ACTIVE-BACKLOG.md).

### 2.3 F16 integrated state and full gate (2026-12-18; latest full gate @ `dc84157`)

- **Integration:** `rowser-integration` @ **`dc84157`**, clean; 5 local commits on top of
  `0ed147d`: `a22369e` (Rust/harness), `bb95108` (release manifest), `08f3813` (Railway
  smoke), `002ed1a` (UI QA), `dc84157` (docs F15 + ACTIVE-BACKLOG). Local only; no
  push/deploy/restart/publish/signing; author/committer unchanged.
- **Full isolated gate @ `dc84157`:** F 0 / G1 0 / G2 0 / DOC 0 / G2_fallback 0 /
  `verify_docs` 0 / gscan 0; debug build 0; isolated `check_adapters_local.py` 0.
  **G2 1483 passed / 0 failed / 2 ignored** (139 result lines; fallback relay UI tests
  13/13; the only 2 ignored remain `screencast::tests::measure_base64_decode` and
  `tests::memory_after_big_results`). `verify_docs` top_md 45 / all_md 86 with 0 broken
  links/var_tmp/PII/bad assets; gscan 3262 added lines, 0 findings (no secrets/PII, no new
  production unsafe/unwrap/expect/todo/allow, no unbounded channel, no `//content`).
- **F16 TS/checks:** `typecheck`, `build`, `build:ui`, `release:check`, `release:prep`
  (and node check), `mobile/validate.mjs`, `folder-shape.sh`, `bash -n`, Python syntax,
  `node --check`, `smoke_ui.py --self-test` (35/35), security-docs check all exit 0;
  manifest tests 13/13; full `bun test ./test` **262 pass / 8 fail** pre-existing (jq
  absent + file-size ceiling); `file-size.sh` 10 pre-existing errors / 22 warnings;
  `bun install` not rerun (lock/deps unchanged).
- **F16 delivered locally (no operator acceptance/GA/deploy):**
  - adapters: explicit `--tools plain` written for opencode/codex/claude/gemini, user
    `--tools` preserved without duplication, generic adapters unchanged, doctor additive
    `adapters` block + `adapter-surface` check, updated `check_adapters_local.py` and new
    `tests/adapters.rs`;
  - surfaces/session: exact client map (`opencode`, `opencode-desktop` → plain; unknown →
    execute) replaces the substring heuristic; generic `io.rowser/sessionID` accepted
    before legacy `ai.opencode/sessionID` (first valid wins; lease enforcement stays off);
  - small Rust hardening: R6-11 worker env upper clamp 32; R6-09 dead unbounded
    `Subscription::new` / variant removed with the test call migrated to bounded;
  - local headless visual QA: `scripts/ui-visual-qa.mjs` + [`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md)
    (PASS 0 failures, sampled contrast min 6.62 light / 6.64 dark, zero external network/
    storage/forms; axe absent, no WCAG claim);
  - release: combined local unsigned manifest `scripts/release/manifest.ts` + 13/13 tests +
    `RELEASING.md` + `package.json` script (local unsigned only; signing/publish gated);
  - Railway smoke contract: `scripts/deploy/smoke_ui.py` explicit `--edge-no-transform`,
    `--allow-panel-root-303`, `--self-test` (35/35) + dated `RAILWAY-PREP.md` addendum (no
    public run/claim; OP-11/C13 still open);
  - docs: canonical F15 alignment (`dc84157`) + [`ACTIVE-BACKLOG.md`](ACTIVE-BACKLOG.md).
- **Unchanged:** Railway still serves the previous F13 shell (index 8,051 B; deployment
  `54bac4f9-e7b1-484d-9669-3636c76dd783` SUCCESS); F15 local UI (23,138 B / index 8,126 B,
  66 B headroom) is not deployed; all operator gates remain open (§4); PWA/manifest/SW/
  data-bearing UI not implemented; APK deferred; no push/deploy/market/benchmark claim.

## 3. Human surface today (P0 static preview shell)

What **exists** at `/ui/` (served by the relay; detailed in
[`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md)):
in the **local F15 tree**, fresh-build baseline **23,138 B** raw, index **8,126 B** (66 B
headroom under 8,192 B) with the product-style static overhaul (§2.2,
[`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md)); **not deployed**. The
Railway Mode B static link (see §2.1 and [`RAILWAY-PREP.md`](RAILWAY-PREP.md)) still serves
the previous P0 shell (F13 baseline **18,348 B** raw, index **8,051 B**, 141 B headroom)
with the `Cache-Control: no-transform` edge deviation; PWA manifest/SW not enabled.

- Static HTML/CSS/JS shell with four hash routes (`#handoff` default, `#hunts`, `#vault`,
  `#settings`; unknown routes fall back to Handoff).
- F15 local visual/IA overhaul (static only, not deployed): desktop browser-like tab strip,
  mobile fixed four-column bottom nav ≤720 px, static intent tile
  `What are we running after today?` with disabled `→ Hunt`, progressive
  `<details>/<summary>` cards, single English copy, AA-safe accent tokens and light/dark
  surfaces; no fake tab controls, metrics or live state (detail:
  [`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md)).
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
  raw: index ≤8 KiB, CSS ≤32, JS ≤200, icons ≤16; F15 local build 23,138 B total / index
  8,126 B with **66 B** headroom, not deployed; F13 gate baseline 18,348 B / index 8,051 B
  / 141 B headroom is historical and still the Railway-served shell; F12 was 18,400 B /
  8,163 B / 29 B),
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
  axe/pa11y unavailable offline (no WCAG claim; manual static a11y checklist passed;
  F15 local headless E2E checked shell/product static assertions; F16 local headless visual
  QA evidence in [`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md) — PASS 0 failures, sampled
  contrast min 6.62 light / 6.64 dark, layout/focus/JS-off/console/network/storage/forms
  checks, with 320 px layout/full Tab walk/real-device safe-area/closed-details contrast
  still unproven; public staging smoke and operator Chrome smoke optional); pre-existing TS failures untouched (7
  `publish-cws` need missing `jq`; 1 `file-size` ceiling test reflecting 10 existing Rust
  errors); `binary-size` baseline not seeded locally because `zig`/`cargo-zigbuild` are
  absent (CI seeds real `linux-x64`; no fake host baseline). F15 UI remains local-only;
  redeploy is an operator decision (OP-11/directive) and the old 8,051 B shell stays live.
- **Invariants preserved:** no secret/PII in chat/prompt/log/report/commit/UI; no captcha
  bypass/solver; no new `unsafe` outside `rowser-ffi`; no new production
  `unwrap`/`expect`/`todo!`/`unimplemented!`/`#[allow]`; no new library without
  trigger/bench/ADR; no unbounded channels; no `//content`; no fake metrics; counts
  **35/36 OFF** and **46/47 ON**, protocol **v3**; live relay `:19988` pid 558 untouched;
  backups never deleted; no force-push.

## 5. Canonical links

- Status and indexes: [`README.md`](README.md) · [`ACTIVE-BACKLOG.md`](ACTIVE-BACKLOG.md) ·
  [`LIMITATIONS.md`](LIMITATIONS.md) ·
  [`ROADMAP.md`](ROADMAP.md) · [`V1-BACKLOG.md`](V1-BACKLOG.md) ·
  [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md) · [`VISION.md`](VISION.md) ·
  [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md) ·
  [`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md)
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
  [`V1-VISUAL-DISCOVERY.md`](V1-VISUAL-DISCOVERY.md) · [`UI-WEB-READINESS.md`](UI-WEB-READINESS.md) ·
  [`UI-EXT-HANDOFF-NEXT.md`](UI-EXT-HANDOFF-NEXT.md) · [`PUZZLE-HANDOFF-SPEC.md`](PUZZLE-HANDOFF-SPEC.md)
- Release, mobile, security and ops (F13/F14): [`RELEASE-PREP.md`](RELEASE-PREP.md) ·
  [`MOBILE-PREP.md`](MOBILE-PREP.md) · [`RAILWAY-PREP.md`](RAILWAY-PREP.md) ·
  [`SECURITY-2FA-STEPUP.md`](SECURITY-2FA-STEPUP.md) ·
  [`RELEASE-SECURITY-STATUS.md`](RELEASE-SECURITY-STATUS.md) ·
  [`OPENCODE-HARNESS-PREP.md`](OPENCODE-HARNESS-PREP.md) ·
  [`HARNESS-FEFO-OPS-NEXT.md`](HARNESS-FEFO-OPS-NEXT.md) ·
  [`PERF-BLOAT-PLAN.md`](PERF-BLOAT-PLAN.md) ·
  [`PERF-STRESS-ENGINE-NEXT.md`](PERF-STRESS-ENGINE-NEXT.md) · [`STRESS-PLAN.md`](STRESS-PLAN.md) ·
  [`M3-BENCH.md`](M3-BENCH.md) · [`RELAY-HARDENING.md`](RELAY-HARDENING.md) ·
  [`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md)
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
