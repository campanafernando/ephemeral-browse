# Rowser — Performance & Stress Engine Next (Topics 2 + 3)

> **Status (2026-12-17, F14 Lane B):** consolidation and light executable prep only, against the
> integration tree at **`83fea04`** (Wave V isolated code gate **GREEN: 1460 passed / 0 failed /
> 2 ignored**; F/G1/DOC/fallback/docs/gscan 0). This lane delivered a standalone local timeout/stall
> drill [`stress/local/timeouts.mjs`](../../stress/local/timeouts.mjs) and this plan; no Rust, TS,
> manifest, UI, workflow, canonical-doc or existing-harness changes. **M3 remains OPEN** and
> operator-gated; headed stress remains **BLOCKED** (no `wssh`/Xvfb); Railway/cost, release signing/
> workflow scope and **§12-6** remain operator gates. Benchmarks (simulated and proven) are a later
> activity; no market, benchmark, GA or acceptance claim is made here.
>
> **F16 status (2026-12-18):** current integration is `rowser-integration` @ **`dc84157`**
> clean; latest full gate **F16 @ `dc84157`** (F/G1/G2/DOC/G2_fallback/`verify_docs`/gscan 0;
> G2 **1483 passed / 0 failed / 2 ignored**, 139 result lines; debug build 0; isolated
> `check_adapters_local.py` 0). Delivered locally at F16 (`a22369e`): R6-09 dead unbounded
> `Subscription::new` / `Unbounded` variant removed (test call migrated to bounded); R6-11
> `OPENCODE_BROWSER_WORKER_THREADS` upper clamp 32 with 4 tests. **Still open:** S4 real
> CDP/BiDi driver Rust timeout tests (F14 `timeouts.mjs` remains fake-helper-only; the
> STRESS-PLAN S4 row now notes this), BiDi/cap alignment ADR, M3 (OPEN), headed (BLOCKED),
> §12-6 (OPEN). No deploy/push.

Related docs: [`STRESS-PLAN.md`](STRESS-PLAN.md), [`PERF-BLOAT-PLAN.md`](PERF-BLOAT-PLAN.md),
[`RELAY-HARDENING.md`](RELAY-HARDENING.md), [`M3-BENCH.md`](M3-BENCH.md),
[`LIMITATIONS.md`](LIMITATIONS.md), [`V1-BACKLOG.md`](V1-BACKLOG.md),
[`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md), [`ROADMAP.md`](ROADMAP.md),
[`research/ENGINE-PERFORMANCE-PARALLELISM.md`](research/ENGINE-PERFORMANCE-PARALLELISM.md),
[`stress/local/README.md`](../../stress/local/README.md).

## 1. Scope and reconciliation with the dossier

The operator dossier (`Tópicos 2` stress/anti-bloat/limits + `Tópicos 3` parallelism/Rust engine,
2026-12-16, read-only research with no code access) is treated as **stale guidance**. Reconciled
with current code and Wave E/V deliveries:

- **Already delivered — do not redo:** `e4` manifest/lock trim + [`PERF-BLOAT-PLAN.md`](PERF-BLOAT-PLAN.md);
  `e6` local stress harness [`stress/local/`](../../stress/local/) (smoke/ramp/ws-burst/soak/run-all);
  `e7` relay/stream/CDP hardening [`RELAY-HARDENING.md`](RELAY-HARDENING.md) and full gate green;
  `e9` fail-closed M3 harness `scripts/m3-release-bench.sh` + [`M3-BENCH.md`](M3-BENCH.md);
  `v-e2e-stress` local isolated stress PASS and universal harness check PASS; Wave V code gate GREEN.
- **Already answered/enumerated:** `r6-perf-concurrency` candidates R6-01..R6-11, `r7-stress-plan`
  S0–S8 plan and isolation contract, `r8-infra-health` host/cgroup facts, `r2` bloat audit.
- **Residual closed in this lane (light):** S4 stalled-timeout execution that does not require a
  browser (`stress/local/timeouts.mjs`, documented in [`stress/local/README.md`](../../stress/local/README.md));
  this consolidated next-step plan with verified `path:line` anchors at `83fea04`.
- **Not closed here:** real browser/driver timeout invocation, M3 measurement, any Rust hot-path
  optimization, soak extension, Railway validation or operator gates. `STRESS-PLAN.md` still
  listed S4 as "Planned, not implemented" because existing docs were not owned by this lane;
  the F16 docs update points its S4 row at `stress/local/timeouts.mjs` (F14, fake-helper-only;
  real Rust driver timeout tests remain open).

## 2. Product goal and measurement rules

- **Product goal (operator):** the most lightweight and snappiest agentic-platform automation on the
  market (browser-for-agents), running multiple simultaneous automations with low resource use.
  Universal multi-harness/multi-connection logic and low-resource guarantees must be preserved; the
  multi-connection/API-key/MCP path is not limited to one harness.
- **Benchmarks are later activity:** simulated and proven benchmarks come after install/test prep and
  gates. No market, "snappiest", capacity or M3 claim may be made before the measured activity exists;
  never invent metrics or reuse illustrative UI counters (C11/C12/C15 have no telemetry).
- **Fidelity:** separate measured facts (with host/env/SHA/fixture), arithmetic/estimates and
  hypotheses. Every Rust perf change follows the methodology in
  [`research/ENGINE-PERFORMANCE-PARALLELISM.md`](research/ENGINE-PERFORMANCE-PARALLELISM.md)
  §5.7/§7.2 (same SHA/profile/fixture, warmup, repeated arms, p99 sample count or labeled anecdote,
  allocation evidence, ≥10% p99 improvement or no p95 regression / one copy-per-frame elimination /
  RSS ≥10% drop); no new library without trigger + bench + ADR; no fake metrics.

## 3. Measured baseline facts (from reports; no measurement invented here)

| Area | Measured fact | Evidence |
|---|---|---|
| Code gate / invariants | `83fea04`: clean full gate rerun exit 0, 138 result lines, **1460 passed / 0 failed / 2 ignored**; F/G1/DOC/G2_fallback/verify_docs/gscan 0; 35/36 OFF, 46/47 ON, protocol v3, no `//content` | Wave V `v-final-gate-rerun3` / Wave V report; `FINAL-REPORT.md` (handoff dir) |
| Binary/lock bloat (`e4`) | Host-x64-local fallback release build 10,299,600 → 10,293,008 B (**−6,592 B, −0.064%**); text −2,616 B; lock packages 253 → 252; unique crates 182 → 181; full workspace tests 1449/0/2 at e4 | [`PERF-BLOAT-PLAN.md`](PERF-BLOAT-PLAN.md) §2; `e4-bloat-perf/report.md` |
| Pinned Wave V build | 10,320,176 B, SHA-256 `e5e88e243635a8389531a7baa7fcb11064c7ebe1d477b070d699cba970e6ce64`; fresh `ui-dist` index 8,051 B, total 18,348 B; version 0.4.0, rust runtime | `v-e2e-stress/report.md`; Wave V handoff pin |
| Local isolated static stress (Wave V Phase B) | Ramp `1,4,8,16` × 3 s: **252,287 requests**, 0 errors/mismatches/timeouts; c1→c16 p99 0.422→2.130 ms; RSS 9,480→11,256 KB, PSS 7,655→9,430 KB, fds 10, threads 10, PIDs 1, zombies 0. WS burst 100 ops 0 err (101×40, 401×30, 200×30). Soak 60 s @100 rps: 6,000/6,000, 0 err, p50 0.662 / p95 1.492 / p99 2.738 ms, RSS slope −1,490 KB, fds/threads/PIDs/state flat, 0.85 CPU-s, clean SIGTERM 201 ms | [`STRESS-PLAN.md`](STRESS-PLAN.md) first drill; `v-e2e-stress/report.md` Phase B |
| Local isolated static stress (`e6` first drill) | 255,264 req ramp 0 err; 100 ws ops; 30 s soak 3,000/3,000 0 err; pb 7.718 ms; clean stop 201 ms; host loadavg ~33–35; cgroup throttle delta 0 | `e6-stress-tools/report.md`; [`STRESS-PLAN.md`](STRESS-PLAN.md) |
| S4 timeout/stall drill (this lane) | Isolated pinned binary, ephemeral loopback port, default 800 ms bound, 16 stalled HTTP sockets (8 header + 8 body) all bounded client timeouts at 800.5–801.2 ms, 0 bytes received; relay `/version` pid match + `/ui/` 200 after; fds 10→10, threads 10→10, PIDs 1→1, RSS 9,060→9,380 kB, PSS 7,314→7,634 kB, zombies own/global 0, cgroup `nr_throttled` delta 0; fake raw TCP/WS endpoints: silent accept / partial upgrade / partial frame timed out at ~800–806 ms, abrupt RST and closed-port refusal at 0.14–1.23 ms; cleanup SIGTERM 352 ms, port closed, expected temp files only, token mode 600, no leftovers; host loadavg ~21.6 | `lane-b-perf-stress-engine/report.md`; `<workdir>/results/timeouts.json`; [`stress/local/README.md`](../../stress/local/README.md) |
| Host/cgroup baseline | cgroup **8 CPU / 8 GB**, `pids.max=1000`; measured safe concurrent Raptors **4**; wave 6 failed 2/6 at sampled `pids.current` 957/1000; PSS/Raptor p50 ~231–245 MB, p95 ~372–381 MB; >100 Raptors/host not demonstrated; 8 GB planning constants not a measurement | [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md); [`LIMITATIONS.md`](LIMITATIONS.md) §1; [`research/ENGINE-PERFORMANCE-PARALLELISM.md`](research/ENGINE-PERFORMANCE-PARALLELISM.md) §2 |
| M3 open state | Historical release attempts (**`opt-level="z"` + hot deps 3**, budget 500 ms, shared loadavg 28–38): FAIL 586.7 / FAIL 610.3 / PASS 491.0 ms (p50 380/428/404), n=30 nearest-rank, no p99/raw; debug runs 741/674/868 ms; O2 baseline 375 ms; release profile differs from historical O2. `e9` preflight on shared host: **INVALID/NON-IDLE** (loadavg 29.38/31.22/32.01; memory ~7.46 GB / 8 GB = 93%; `nr_throttled` cumulative; `oom_kill 0`; Chrome 0; pid 558 alive) | [`M3-BENCH.md`](M3-BENCH.md); [`LIMITATIONS.md`](LIMITATIONS.md) §2; `e9-m3-bench/report.md` |
| Hot-path audit baseline (`r6`) | No allocation/RSS profile at `e14f51b`; lock contention (R6-05) and teardown worker-park (R6-02) unmeasured; caps: stream WS now 1 MiB, CDP 128 MiB, extension 256 MiB, BiDi 1 GiB, HTTP body 16 MiB; `ax_prune` 5k p50 3.037 / p95 5.968 / p99 7.665 ms and `jpeg_crop_encode` 1280×720 p50 12.28 / p99 19.16 ms are prior doc measurements, not re-run in this lane | [`RELAY-HARDENING.md`](RELAY-HARDENING.md); `r6-perf-concurrency/report.md`; [`PERF-BLOAT-PLAN.md`](PERF-BLOAT-PLAN.md) |
| Universal harness / E2E | Harness check PASS: all 46 tools, OpenCode plain 45, claude-code plain 45, execute 6, 24 concurrent API requests / 2 identities 0 failures, 2 concurrent MCP stdio sessions 45 each; real OpenCode provider-key E2E remains operator gate. Browser E2E Phase A **BLOCKED** (remote Chromium host cannot reach container loopback; isolated relay `ERR_CONNECTION_REFUSED`); own tab closed, 7 existing tabs untouched | `v-e2e-stress/report.md`; `e8-opencode-harness/report.md` |

## 4. Done vs open gaps (Topics 2 + 3)

### 4.1 Done (verified in code or local isolated runs)

| Item | Status at `83fea04` | Anchor |
|---|---|---|
| Stream WS inbound cap (R6-03) | Explicit `MAX_CLIENT_MESSAGE_BYTES = 1 MiB` message/frame via `accept_async_with_config`; oversize pre-auth → `auth_failed`, post-auth → `bad_request`; auth timeout unchanged (5 s) | `rust/crates/rowser-stream/src/server.rs:65-75,1097-1106,1148,1299-1303` |
| AX ref cache leak (R6-04 part) | `remove_tab` clears tab's process-global AX refs after releasing state lock | `rust/crates/browse-relay/src/tabs.rs:345`; `rust/crates/browse-relay/src/rowse.rs:1289-1313` |
| Imprint memory cap + audit eviction (R6-08) | In-memory `IMPRINTS` enforces `MAX_STORED_IMPRINTS = 256` with typed `ResourceExhausted` (no eviction; replace allowed; early + atomic check); `HumanControl` audit is `VecDeque` (`pop_front`/`push_back`) | `rust/crates/browse-relay/src/rowse.rs:2491-2507,2718-2721,2771-2774`; `rust/crates/rowser-imprint/src/envelope.rs:32`; `rust/crates/rowser-stream/src/state.rs:950-962` |
| CDP reader/dispatch copies (R6-01 items 1–2) | Reader parses text via `Utf8Bytes::as_str()` and binary slice without lossy String; `dispatch` consumes owned `Value` with `Value::take` for result/params/method/sessionId | `rust/crates/browse-cdp/src/browser.rs:462-468,485-509` |
| Local stress harness + proc sampler | `proc.mjs` (RSS/PSS/HWM/CPU/fds/threads/PIDs/zombies/loadavg/cgroup), `smoke_ui.py`, `ramp.mjs`, `ws-burst.mjs`, `soak.mjs`, `run-all.sh`, isolation contract; first drill PASS | [`stress/local/README.md`](../../stress/local/README.md); [`STRESS-PLAN.md`](STRESS-PLAN.md) |
| S4 no-browser timeout drill | New `stress/local/timeouts.mjs`: self-spawned isolated relay, stalled HTTP header/body waves, fake raw TCP/WS-like endpoints + bounded raw client helpers, leak/hygiene/clean-stop checks; tested locally PASS (~9.6 s) | [`stress/local/timeouts.mjs`](../../stress/local/timeouts.mjs); [`stress/local/README.md`](../../stress/local/README.md) |
| M3 fail-closed harness + doc | `scripts/m3-release-bench.sh` preflight/attempts/parse/verdict with hard + soft idle gates; `--preflight` correctly INVALID/NON-IDLE; stub parsing verified; **M3 OPEN** | [`M3-BENCH.md`](M3-BENCH.md); `e9-m3-bench/report.md` |
| Dependency/manifest trim (e4) | Removed unused `anyhow` (stream), tightened `chacha20poly1305` features, aligned base64 0.23; lock 253→252; host build −6,592 B | [`PERF-BLOAT-PLAN.md`](PERF-BLOAT-PLAN.md) §1–2 |
| Existing sound bounds preserved | latest-only structs/coalescing/queues, CDP writer 64, screencast base64 threshold 128 KiB, bounded capture/recording, QuickJS dedicated threads, persist/pdf/HAR `spawn_blocking`, admission semaphore/bounded waiters, `mallopt` allocator settings | [`RELAY-HARDENING.md`](RELAY-HARDENING.md) "Remaining"; `r6-perf-concurrency/report.md` "What NOT to change" |
| R6-09 dead unbounded constructor removal (F16 local) | Removed `Subscription::new` and the `Unbounded` receiver variant; the capture test call site migrated to bounded `Subscription::bounded` | `rust/crates/browse-core/src/driver.rs`; `rust/crates/browse-capture/src/network/mod.rs`; commit `a22369e` |
| R6-11 worker env clamp (F16 local) | `OPENCODE_BROWSER_WORKER_THREADS` positive value clamped to `MAX_WORKER_THREADS = 32`; invalid/overflow falls back to default `cores` clamped 4..=8; 4 tests | `rust/crates/browse/src/serve.rs:43-56`; commit `a22369e` |

### 4.2 Real open gaps

| # | Gap | Why still open / what is missing | Anchor at `83fea04` |
|---|---|---|---|
| G1 | **M3 OPEN** | Shared host not idle; no valid idle window; release `z` vs historical O2 ambiguity; n=30 nearest-rank only, no p99/raw/CI; no valid release/O2 comparison | [`M3-BENCH.md`](M3-BENCH.md); `rust/crates/browse-relay/tests/ax_e2e.rs:24-28,234-302`; `rust/Cargo.toml:44-49,53-78` |
| G2 | **Real browser/headed/E2E stress missing** | Headless local E2E stack exists (`stress/perf/stack.ts`) but no dedicated browser lane result; Phase A browser E2E blocked (remote browser cannot reach loopback); headed box needs `wssh`, Xvfb/xvfb-run absent; `/ui/` static shell has no live WS/data; E2E Chrome RSS/CPU/latency not measured | [`STRESS-PLAN.md`](STRESS-PLAN.md) S6/S8; `stress/README.md`; `v-e2e-stress/report.md` |
| G3 | **R6-02 sync blocking work on Tokio workers** | Raptor teardown `remove_dir_all` + `thread::sleep(25ms)` retry loop inline; imprint serialize/encrypt/`store.save`/load/decrypt inline (up to 8 MiB; ~70/88 ms prior doc measurement); crop/network/HITL base64 inline without 128 KiB threshold; no worker-park measurements | `rust/crates/browse-cdp/src/browser.rs:743-763`; `rust/crates/browse-relay/src/rowse.rs:2722-2774,2849`; `rust/crates/rowser-stream/src/server.rs:327-329`; `rust/crates/browse-cdp/src/network.rs:590-606`; `rust/crates/browse-page/src/hitl.rs:373`; existing threshold pattern `rust/crates/browse-cdp/src/screencast.rs:33-44` |
| G4 | **R6-01 item 3 Arc fan-out** | `CdpEvent` still `Clone` with owned `params: Value`; broadcast deep-clones per subscriber (screencast frames ~100 KiB base64); no allocation profile; public type change needs ADR | `rust/crates/browse-cdp/src/wire.rs:26-32`; `rust/crates/browse-cdp/src/browser.rs:505-509` |
| G5 | **R6-04 rest AX CPU/allocations** | `ax_depths` builds `HashMap` + per-node `Vec`; `ax_value_text_nodes` allocates lowercase role `Vec<String>` per node; `prune_ax_nodes` clones role/name `String` per node; `bounds_from_quad` allocates two `Vec<f64>` per node; `collect_ax` lowercases again for `find`; all inline on async worker; no 5k allocation count | `rust/crates/browse-relay/src/rowse.rs:881-942,961-994,1017-1097`; `rust/crates/browse-relay/benches/ax.rs:1-6,35-56`; `rust/crates/browse-relay/tests/ax_e2e.rs:234-302` |
| G6 | **R6-05 state lock overhead unmeasured** | `st()` locks state, locks holder, mutates thread-local HELD; drop locks holder again + scans; global relay state mutex serializes commands; no lock-wait/lock-hold histogram under concurrent CDP; watchdog-holder semantics need ADR if changed | `rust/crates/browse-relay/src/relay.rs:887-917,1097-1113` |
| G7 | **R6-06 admission/capacity policy gaps** | Direct Raptors (`spawn_raptor`, `imprint_clone`, hunt task spawn) bypass admission; only `hunt` is admitted; hunt permit held for whole `run_hunt_with_factory` including supervisor replacement; supervisor replacement uses `concurrency(1)` while holding original permit; defaults 8 vs measured safe 4; queue wait deadline/cancel policy gaps; needs ADR/operator | `rust/crates/browse-relay/src/rowse.rs:554-584,658,2874,3572,3850-3859,3937-3942,3736-3755,3126-3128,3160-3161`; `rust/crates/browse-relay/src/drivers.rs:25,145,848` |
| G8 | **R6-07 stream frame/control queue** | `encode_frame` allocates header `Vec` + exact-size frame and copies JPEG header+payload into contiguous wire buffer (protocol layout requires contiguous); one bounded `OutMsg` queue (32) carries both control/text and binary frames, so on a slow socket `pong`/status/error text can be dropped by full queue; no slow-client saturation test; backpressure change needs ADR | `rust/crates/rowser-stream/src/protocol.rs:157-164`; `rust/crates/rowser-stream/src/server.rs:80,638-648,1111,1120-1125,1155-1167,1274,1302` |
| G9 | **R6-09 cap outliers + dead unbounded constructor** | BiDi 1 GiB vs CDP 128 MiB vs extension 256 MiB vs HTTP 16 MiB; no measured max legitimate payload per transport; lower caps need ADR + fixture tests. **F16:** dead unbounded `Subscription::new` / variant already removed (`a22369e`); cap alignment/ADR still open | `rust/crates/browse-bidi/src/transport.rs:24-25,140`; `rust/crates/browse-cdp/src/browser.rs:35-39`; `rust/crates/browse-relay/src/serve.rs:186-187,793`; `rust/crates/browse-core/src/driver.rs` |
| G10 | **R6-10 telemetry sink discarded** | `let (telemetry, _sink) = Telemetry::in_memory();` discards every hunt's events; `InMemorySink` stores unbounded `Vec` for hunt lifetime; no queue-wait/peak/timeouts/replacements/breaker or lock-wait visibility; bounded opt-in metadata-only sink/doctor field needs contract/ADR | `rust/crates/browse-relay/src/rowse.rs:3722`; `rust/crates/rowser-pack/src/telemetry.rs:150-192` |
| G11 | **R6-11 config/profile/sync log** | Relay log does sync file open/rotate/append on caller async task; `jpeg-encoder` has no `opt-level = 3` override in release profile; allocator `mallopt`/arena tuning unmeasured (keep allocator; no swap). **F16:** `OPENCODE_BROWSER_WORKER_THREADS` upper clamp 32 delivered (`a22369e`); log/jpeg/allocator remain open | `rust/crates/browse-relay/src/log.rs:18-50`; `rust/crates/browse/src/serve.rs:43-56`; `rust/Cargo.toml:44-78`; `rust/crates/browse-cdp/src/raster.rs:60-69`; `rust/crates/browse-relay/src/host.rs:75-88` |
| G12 | **S4 real driver timeouts not exercised** | `timeouts.mjs` fake raw TCP/WS endpoints test only its own raw client helpers; no Rust CDP/BiDi driver invocation, so no typed `DriverError::Timeout` claim; relay has no configured hyper HTTP/1 header-read timeout (`http1::Builder::new()` default), only `DRAIN_TIMEOUT` 5 s for draining a turned-away request body; client-enforced 800 ms bound only. **F16:** real-driver Rust timeout tests still open (no lane owned `browse-cdp`/`browse-bidi`); no change | `rust/crates/browse-cdp/src/browser.rs:30-34,55,417,544,554`; `rust/crates/browse-bidi/src/transport.rs:22-28,120,128,141,205`; `rust/crates/browse-relay/src/serve.rs:186-189,397,462-475` |
| G13 | **Long soak / E2E soak / Rust soak** | `stress/local` supports 600/3600 s but only 30 s (e6) and 60 s (Wave V) were run; E2E headless soak (workers 2→4, local-safe chaos subset) not run; Rust `rowse-pack/tests/soak.rs` is feature-gated (`fail`) and ran 0 tests in the gate; `/ui/` live WS deferred by data-bearing UI gate | [`STRESS-PLAN.md`](STRESS-PLAN.md) S5–S6; `r7-stress-plan/report.md`; `rust/crates/rowser-pack/tests/soak.rs` |
| G14 | **Bloat/tooling residuals** | `cargo-bloat`/`cargo-deny`/`cargo-auditable` absent (no installs); `linux-x64` binary baseline unseeded until real CI; dev-only `tokio-tungstenite` 0.24→0.27 dedupe pending (zero release effect); dual TLS stores/ICU4X/miniz duplicates need ADR/leave; per-package opt-level re-bench needs M3/idle protocol | [`PERF-BLOAT-PLAN.md`](PERF-BLOAT-PLAN.md) §3; `r2-rust-bloat/report.md` |
| G15 | **Headed / Xvfb / Railway / §12-6 gates** | Headed box blocked (`wssh` absent; Xvfb/xvfb-run absent, no installs); Railway kept for now, OP-11 cost/mutation gate, volume 93.8%; §12-6 remains open operator decision/amendment; no production CEF/`//content`; data-bearing UI not implemented | [`LIMITATIONS.md`](LIMITATIONS.md) §1, §4; [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md); [`V1-UI-UX.md`](V1-UI-UX.md) |

## 5. Ranked next actions (trigger → bench → ADR/gate)

No action below was implemented in this lane. Ranking favors unblocked measurement/light safety
over speculative optimization; any Rust change stays inside the §5.7 methodology.

| Pri | Action | Anchor(s) at `83fea04` | Trigger | Bench / evidence | ADR / gate |
|---|---|---|---|---|---|
| **P0** | **M3 idle-window measurement (OPEN)** | `rust/crates/browse-relay/tests/ax_e2e.rs:24-28,234-302`; `rust/Cargo.toml:44-49,53-78`; [`M3-BENCH.md`](M3-BENCH.md) | Operator-approved idle window: `scripts/m3-release-bench.sh --preflight` reports READY (loadavg ≤2, pressure, memory ≤50%, pids ≤50%, oom 0, Chrome 0, pid 558 alive, no sibling builds) | 3–5 sequential valid release attempts (`ax_bench_p95_five_thousand_nodes`, 5k fixture, n=30 nearest-rank); per-attempt p50/p95/max + no_bounds; optional documented Arm O2 comparison; require throttle delta 0, oom_kill 0, Chrome 0 after | **M3 remains OPEN/operator-gated.** Test-only p99/raw instrumentation is a separate gated test change (no default assertion change) |
| **P1** | **S4 real driver timeout follow-up** | `rust/crates/browse-cdp/src/browser.rs:30-34,55,417,544,554`; `rust/crates/browse-bidi/src/transport.rs:22-28,120,128,141,205`; `rust/crates/browse-relay/src/serve.rs:186-189,397,462-475` | Current `timeouts.mjs` is fake-helper-only; need typed driver timeout proof without mixing scopes | Stub loopback TLS/TCP CDP/BiDi servers in a Rust integration test (or later dedicated browser/driver lane) asserting bounded typed errors (CDP connect 10 s, send 30 s, enqueue 5 s; BiDi connect/session 10 s), relay alive, fds/pid/zombies clean; keep script's fake-only label. Decide separately whether relay wants a server-side header-read timeout (policy), since current hyper builder configures none | No new library; ADR only if adding a server-side header-timeout policy or changing wire limits. No Chrome for stub Rust test; real E2E requires later browser lane |
| **P1** | **R6-02 `spawn_blocking` offloads** | `rust/crates/browse-cdp/src/browser.rs:743-763`; `rust/crates/browse-relay/src/rowse.rs:2722-2774,2849`; `rust/crates/rowser-stream/src/server.rs:327-329`; `rust/crates/browse-cdp/src/network.rs:590-606`; `rust/crates/browse-page/src/hitl.rs:373`; `rust/crates/browse-cdp/src/screencast.rs:33-44` | Worker-stall/teardown measurements: Raptor teardown p95 under 4 concurrent hunts; imprint 8 MiB p50/p99; crop stream fps/worker stall; base64 large payloads | Teardown p95/worker-park/wall (4 concurrent hunts × 20 cycles), imprint 8 MiB p50/p99 (prior doc ~70/88 ms), crop stream fps; no mid-size `spawn_blocking` round-trips (reuse 128 KiB threshold); keep zeroization order and no sync sleep on Tokio workers; bound blocking pool/queue if shared | No new dependency; ADR if adding a shared helper API or blocking-pool queue policy; M3 stays OPEN; secret-free metadata errors |
| **P1** | **R6-04 borrowed AX pass (+ optional thresholded offload)** | `rust/crates/browse-relay/src/rowse.rs:881-942,961-994,1017-1097`; `rust/crates/browse-relay/benches/ax.rs:1-6,35-56` | Allocation count/bytes on existing 5k fixture; current per-node lowercase/Vec/HashMap/clone work; decide `spawn_blocking` only if bench shows ≥2k-node worker stall | `cargo bench -p browse-relay --bench ax --locked` + `ax_e2e` 5k p50/p95/p99 + allocation count; target ≥10% p99 improvement or no p95 regression; preserve B10 invariants (never read node values) | ADR if moving prune/filter/bounds to shared blocking queue or changing thresholds; M3 idle protocol for e2e; no new dependency |
| **P1** | **R6-10 bounded opt-in metadata telemetry** | `rust/crates/browse-relay/src/rowse.rs:3722`; `rust/crates/rowser-pack/src/telemetry.rs:150-192` | Need visibility into queue wait/peak/timeouts/replacements/breaker and lock waits to validate R6-04/05/06; current sink discarded and unbounded Vec | Bounded ring (counts only, no payload/secret/PII), default off, read-only doctor/diagnostic field or existing contract surface; fake event burst shows bounded memory and no leak; use it as evidence for other candidates | New contract/feature surface → ADR; no fake/illustrative counters (C11/C12 stay absent); no new library without trigger+bench+ADR |
| **P2** | **R6-01 item 3 `Arc` fan-out** | `rust/crates/browse-cdp/src/wire.rs:26-32`; `rust/crates/browse-cdp/src/browser.rs:505-509` | Allocation profile proving broadcast deep-clone cost on screencast/large payloads × subscribers; slow-subscriber test | Allocation count/bytes per 1000 events and 1000 screencast frames; p99 before/after per §5.7; bounded rings/lag test retained | ADR required because `CdpEvent`/`Arc<Value>` changes a cross-crate public type; mechanical workspace consumers update; no protocol change |
| **P2** | **R6-06 admission policy gaps** | `rust/crates/browse-relay/src/rowse.rs:554-584,658,2874,3572,3850-3859,3937-3942,3736-3755,3126-3128,3160-3161`; `rust/crates/browse-relay/src/drivers.rs:25,145,848` | Repeat wave/admission stress (4 safe; 5 unmeasured); direct `spawn_raptor`/`imprint_clone` bypassing gate; permit held through supervisor; operator wants explicit refusal/queue semantics | Admission stress (4 safe vs 5), concurrent queued/failed hunts, cancel/timeout during queue wait; pids/memory/refusal latency; preserve typed refusal/bounded waiters | ADR + operator decision for direct-Raptor admission, permit release/re-admit per supervisor replacement, defaults vs measured safe 4, queue deadline/cancel; no protocol schema change for env policy; medium-high risk |
| **P2** | **R6-05 state lock instrumentation first** | `rust/crates/browse-relay/src/relay.rs:887-917,1097-1113` | Concurrent 2–8 tab CDP commands: measure lock wait/hold histogram before touching `st()`; only optimize if contention is proven | Lock-wait histogram/stage timings; p95 under concurrent CDP; if changed, re-run stress/soak; keep `StateGuard` `!Send` and `await_holding_lock = deny` | ADR if changing watchdog holder semantics/removing holder bookkeeping; no blind mutex→atomic churn |
| **P2** | **R6-07 stream frame/control queue** | `rust/crates/rowser-stream/src/protocol.rs:157-164`; `rust/crates/rowser-stream/src/server.rs:80,638-648,1111,1120-1125,1155-1167,1274,1302` | `encode_frame` bench + allocation count; slow-client saturation shows text/control loss on full bounded queue | Frame encode 100 KiB/1 MiB p50/p99/allocs; slow-client WS test saturating `OUT_QUEUE` (32) proves whether pong/status/error drops; keep bounded/drop-counted frames; do not change wire format | ADR if changing backpressure policy/adding reserved control slots; no new dependency; low risk for header allocation alone |
| **P2** | **R6-09 cap alignment + unbounded constructor** | `rust/crates/browse-bidi/src/transport.rs:24-25,140`; `rust/crates/browse-cdp/src/browser.rs:35-39`; `rust/crates/browse-relay/src/serve.rs:186-187,793`; `rust/crates/browse-core/src/driver.rs:710-735` | Measure max legitimate payload per transport (full-page screenshot/AX/HAR); `Subscription::new` has no production callers left | Fixture max-size captures + inbound oversize tests; constructor removal/mark test-only with test update; keep 128 MiB CDP unless measured payload exceeds it; do not lower BiDi blindly | ADR for any cap lowering (BiDi 1 GiB currently); low risk for constructor removal; no protocol v3 change |
| **P2** | **R6-11 small config/profile items** | `rust/crates/browse/src/serve.rs:40-46`; `rust/Cargo.toml:44-78`; `rust/crates/browse-cdp/src/raster.rs:60-69`; `rust/crates/browse-relay/src/log.rs:18-50`; `rust/crates/browse-relay/src/host.rs:75-88` | Env `OPENCODE_BROWSER_WORKER_THREADS` oversubscription; `jpeg_crop_encode` 12.28/19.16 ms prior measurement; sync log only if profile shows stall; allocator contention only if profiled | Worker env clamp: simple config test (1..=clamp) no bench. `jpeg-encoder` opt-level 3: crop/JPEG bench before/after + binary-size delta ≤10% + update release-size baseline. Log: extension log burst bench if triggered. Allocator: `mallinfo`/RSS/CPU under concurrent CDP before any tuning; no allocator swap | Worker clamp: low-risk config/tests. `jpeg-encoder`: profile change + bench + M3/idle release comparison. Log offload: medium compliance/ordering risk, only with profile trigger. No allocator swap |
| **P2** | **Stress depth + browser E2E lane** | [`STRESS-PLAN.md`](STRESS-PLAN.md) S4–S8; [`stress/local/timeouts.mjs`](../../stress/local/timeouts.mjs); `stress/perf/stack.ts` | Static harness default tested 30/60 s; E2E Phase A blocked; headed missing `wssh`/Xvfb; operator wants install/test prep first | Dedicated window: `run-all.sh` 600 s (optional 3600 s) soak; Rust `rowse-pack --features fail` soak explicitly if cheap; later dedicated headless CfT E2E lane (own Chrome/tab/profile, isolated relay, local-safe chaos subset, no iptables/systemctl/xdotool) with explicit unavailable-chaos reporting | Headed Xvfb/box **operator gate** (no installs by swarm; private display/profile/port ≠19988/9222, no VNC/external, never operator profile/live relay); browser lane owns its tab via `tools.browse.*` and closes it; data-bearing UI gates stay closed |
| **P3** | **Bloat/tooling follow-up** | [`PERF-BLOAT-PLAN.md`](PERF-BLOAT-PLAN.md) §3; `rust/crates/browse-page/Cargo.toml:24`; `rust/crates/browse-script/Cargo.toml:22` | Dev-only `tokio-tungstenite` 0.24→0.27 dedupe (zero release effect) separate lane/PR; tooling absent (`cargo-bloat`/`cargo-deny`/`cargo-auditable`) | Lock duplicate count + full tests; zero-install fallback temp unstripped build + `nm`/`readelf` only if operator allows; `linux-x64` baseline seeded only by real CI workflow (workflows unpublished, workflow scope operator gate) | Operator approval for tool install/workflow publish; no new library without trigger+bench+ADR; no baseline mixing host-x64-local vs linux-x64 |
| **P3** | **Railway validation / §12-6 engine** | [`LIMITATIONS.md`](LIMITATIONS.md) §1, §4; [`RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md) | Railway cost/volume/hard-limit gate OP-11; public staging smoke/soak only after operator decision; §12-6 decision | Read-only staging smoke (`/ui/` + relay headers/empty state) per [`RAILWAY-PREP.md`](RAILWAY-PREP.md) and deploy smoke script; no load/mutation without authorization; CEF/ContentEngine remains spike/contract-only as documented | Railway OP-11/cost mutation gate; §12-6 stays operator-gated; no `//content` production engine; no capacity/bench claims from Railway dev box |

## 6. Gate matrix (unchanged, operator-owned)

| Gate | State | Consequence for Topics 2/3 |
|---|---|---|
| **M3** (`ax_snapshot` 5k p95 < 500 ms, idle-host release) | **OPEN** | No pass claim; requires dedicated idle window + clean `scripts/m3-release-bench.sh` preflight and valid attempts; profile arm R vs O2 documented separately; operator decides acceptance |
| Headed box / Xvfb / visual geometry | **BLOCKED** | `wssh` absent; Xvfb/xvfb-run absent; no installs by swarm. Headless local battery is the executable path; headed S8 stays manual/staging until operator authorizes Xvfb/box |
| Railway cost / OP-11 / deploy / public ingress | **Operator gate** | No Railway mutation, no public load/soak, no live service/relay `:19988` or profile/token access; volume 93.8%, estimated cost above hard cap per docs |
| **§12-6** engine decision | **OPEN** | CEF evaluated with numbers/spike, not deprecated/eliminated; no production CEF/`//content`; do not reopen engine decision through perf work |
| Release signing / workflow scope / GA / acceptance / token rotation / backups | **Operator gates** | No workflow publish, signing, GA or acceptance claim; secrets never printed/logged; backups untouched |
| Data-bearing UI / live UI WS | **Not implemented by gate** | P0 `/ui/` stays static/tokenless; UI/frontend gates UX-03/C13/OP-3/4/5/6/10/13/Q2 remain open; no live UI/WS soak until approved |

## 7. Update instructions and docs convention

- **Ownership:** this lane owns only `stress/local/timeouts.mjs`, a small documentation note in
  `stress/local/README.md` and this new doc. Existing canonical docs, `run-all.sh` behavior,
  Rust/TS/manifests/tests, `stress/perf/**`, `stress/*.ts` and `scripts/m3-release-bench.sh` were not
  edited. Orchestrator integrates and commits; lanes do not commit/push/merge/deploy.
- **Follow-up canonical updates (after integration, by orchestrator):**
  1. Update [`STRESS-PLAN.md`](STRESS-PLAN.md) S4 row, script inventory and checks section to point at
     `stress/local/timeouts.mjs`; record its local run evidence and keep the fake-endpoint-only scope
     explicit. Optionally reference it from the "Later E2E lane criteria" section; do not wire it into
     `run-all.sh` defaults (standalone owns its own relay).
  2. Update [`M3-BENCH.md`](M3-BENCH.md)/[`V1-BACKLOG.md`](V1-BACKLOG.md)/[`LIMITATIONS.md`](LIMITATIONS.md)/
     [`ROADMAP.md`](ROADMAP.md)/[`CONSOLIDATION.md`](CONSOLIDATION.md)/[`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md)
     only when a real measurement changes the fact (e.g. valid M3 window, gated headed/Xvfb decision,
     Railway gate, §12-6 decision); until then keep **M3 OPEN**, **headed BLOCKED**, **§12-6 OPEN**.
  3. When a code candidate lands, update [`PERF-BLOAT-PLAN.md`](PERF-BLOAT-PLAN.md) and
     [`RELAY-HARDENING.md`](RELAY-HARDENING.md) (or a successor doc) with the before/after measurement,
     host/SHA/profile/fixture/n, and mark the candidate delivered; remove it from §5 here only via
     that record.
- **Docs hygiene:**
  - Keep relative Markdown links; no temporary absolute filesystem paths in `docs/` — use
    placeholders such as `<worktree>`, `<workdir>`, `<browser-binary>`, `<chrome-for-testing>` and
    lane report names. Never include secret/token values or PII; describe counts/paths only.
  - Re-verify every `path:line` anchor against the target SHA before editing (anchors in this doc
    were verified at `83fea04`; lines shift with refactors).
  - Run link checks (`verify_docs`/relative-link check), temp-path/PII/secret scan, and markdown
    checks for new/changed docs; do not edit generated vault files by hand.
- **Code hygiene for future candidates:** no new `unsafe` outside `rowser-ffi`; no new production
  `unwrap`/`expect`/`todo!`/`unimplemented!`/`#[allow]`; no new library without trigger + bench +
  ADR; no unbounded channels; preserve 35/36 OFF, 46/47 ON, protocol v3, no `//content`, no fake
  metrics; single changed behavior per bench record with reproducible commands.
- **Local checks for the new script:** `node --check stress/local/timeouts.mjs`; run standalone with
  a fresh workdir and `<rowser>` binary (`node stress/local/timeouts.mjs --binary <rowser> --workdir <new-dir-under-tmp-opencode>`;
  the script itself refuses port 19988/pid 558 and uses only its own relay, no browser); keep
  `bash -n stress/local/run-all.sh` green and `stress/local/run-all.sh` behavior untouched. See
  [`stress/local/README.md`](../../stress/local/README.md) for options and outputs.

## 8. Explicit non-claims

- No M3 pass, no acceptance/GA claim, no market/benchmark claim; M3 is **OPEN** and operator-gated.
- No browser/Chrome launch or real CDP/BiDi driver invocation in this lane; `timeouts.mjs` fake
  endpoints prove only local raw client helper bounds, and stalled HTTP probes only show relay
  survival/cleanup under isolated loopback stalls.
- No Rust/TS/manifest/UI/workflow changes, no new dependency, no heavy build, no commit/push/merge/
  deploy, no Railway mutation, no live relay `:19988`/pid 558 contact, no operator profile/token/
  secret read or print, no backup deletion.
- No headed/Xvfb/box stress run; headed remains **BLOCKED**; no data-bearing UI; no live UI WS test.
- Shared-host loadavg/cgroup context is recorded, not controlled; local isolated drill numbers are
  not release-latency acceptance. No capacity claims beyond the cited measured 4-Raptor safe ceiling
  and documented arithmetic limitations.
