# Rowser — M3 release-mode measurement harness and protocol (M3 OPEN)

> **Status:** **M3 remains OPEN and operator-gated.** This document and
> `scripts/m3-release-bench.sh` are preparation only: the harness was authored and tested in
> fail-closed `/ --preflight` / labeled diagnostic-stub mode on 2026-12-17; **no release build
> and no real M3 attempt was executed in this lane, no 500 ms pass is claimed, and M3 is not
> closed by anything here.** Formal acceptance of M3 is the operator's. Pilot **0.0.1**, MCP
> counts **35/36 OFF** / **46/47 ON**, protocol **v3**, no `//content`, no GA.
>
> Canonical context: [`LIMITATIONS.md`](LIMITATIONS.md) (`:53-60`, `:71`),
> [`V1-BACKLOG.md`](V1-BACKLOG.md) (`:62` M3 row),
> [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md) (`:50-54`),
> [`ROADMAP.md`](ROADMAP.md) (`:221` §12 Phase 3 criterion; `:123` P3-11), and
> [`PERCEPTION.md`](PERCEPTION.md). Harness: `scripts/m3-release-bench.sh`.

## 1. What the benchmark measures

- **Test:** `ax_bench_p95_five_thousand_nodes` in
  `rust/crates/browse-relay/tests/ax_e2e.rs:234-302`. One test process starts a temporary
  in-process relay (`port: Some(0)`, scratch dir under `std::env::temp_dir()`), spawns one
  Raptor (real headless Chrome) at loopback `http://127.0.0.1:<port>/5k`, then tears down
  (`ax_e2e.rs:154-186,296-300`).
- **Fixture:** synthetic static loopback page of 5,000 `<button aria-label="Button {i}">`
  elements served by a hand-written TCP listener (no external network)
  (`ax_e2e.rs:55-62,76-107`; raw AX nodes measured 5007 in `PERCEPTION.md`).
- **Workload:** default `ax_snapshot` args `{ "tab": tab }` (compact lines, maxItems 200,
  maxTokens 2000, bounds on). Output across historical runs: `nodes_shown=186 bytes=7959`
  (`ax_e2e.rs:249-250`).
- **Warmup:** 2 `ax_snapshot` calls in the same Chrome process, excluded from samples
  (`ax_e2e.rs:251-255`).
- **Samples / estimator:** `BENCH_SAMPLES = 30` timed calls; sorted; `p50`/`p95` by
  **nearest-rank** (`rank = ceil(len*percent/100)`, so p95 of 30 is the 29th value); `max`
  separately (`ax_e2e.rs:22-24,189-192,256-266`). No min, no p99, no CI, no raw sample list
  is emitted. PASS lines print integer-ms truncation (`as_millis()`), so the printed integer
  can hide sub-ms margin; panic output carries full precision
  (`ax_e2e.rs:282-291`).
- **Budget:** `P95_BUDGET = 1000 ms` in debug builds, **`500 ms`** when `debug_assertions` is
  off (`ax_e2e.rs:24-28`), with a strict `<` assertion (`ensure!(p95 < P95_BUDGET, ...)`).
- **Extra diagnostic (not budget-gated):** 30 further calls with `includeBounds: false`;
  prints `ax_bench_p95_no_bounds: n=30 p50=..ms p95=..ms` (`ax_e2e.rs:268-281`).
- **Release test command (arm R, shipped profile):**

  ```sh
  cd <worktree>/rust
  CARGO_TARGET_DIR=<workdir>/f13-m3-target \
  CARGO_BUILD_JOBS=2 \
  OPENCODE_BROWSER_CHROME=<chrome-for-testing>/chrome \
  BROWSE_TEST_CHROME=<chrome-for-testing>/chrome \
  cargo test -p browse-relay --test ax_e2e ax_bench_p95_five_thousand_nodes \
    --release --locked -- --test-threads=1 --nocapture
  ```

- **Profiles / arm ambiguity:** the shipped release profile is `opt-level = "z"`, LTO,
  codegen-units 1, strip, panic abort, with nine hot dependencies overridden to `opt-level = 3`
  (`rust/Cargo.toml:44-78`). The historical "375/462 ms O2" numbers were
  `CARGO_PROFILE_TEST_OPT_LEVEL=2` (test profile, debug assertions still on, 1000 ms assertion
  budget), **not** a `--release` build; the current tree has no explicit O2 release profile
  (historical report `f11-f3-m3-o2-bench/report.md`). Protocol therefore separates:
  - **Arm R (primary product acceptance):** shipped `--release` as-is (`z` + hot deps 3;
    budget 500 ms). This is what the harness runs by default.
  - **Arm O2 (historical comparison, manual/future):** `CARGO_PROFILE_RELEASE_OPT_LEVEL=2`
    with a separate fresh target dir, build and attempts interleaved with arm R; report both
    arms separately and never blend them. The harness does not run arm O2 automatically;
    exact override semantics should be confirmed with `cargo test --release --no-run -v` and
    recorded (no repo `Cargo.toml` edits).
  - **Historical echo (not acceptance):** `CARGO_PROFILE_TEST_OPT_LEVEL=2` test-profile runs
    (debug assertions on, 1000 ms assertion, compare reported p95 against 500 ms).
- **Scope:** this is a relay-side tool-call latency (relay→CDP→Chrome AX tree→prune→bounds→
  serialize→JSON text) over loopback. It excludes MCP transport, client parse and LLM
  tokenization; do not present it as end-to-end agent latency.

## 2. Idle-host gates and validity (fail-closed)

The protocol extends the f11 idle-host plan (`f11-f3-m3-o2-bench/report.md`) into an
enforceable script. All gate inputs are read from `/proc` and `/sys/fs/cgroup`; the script
**never contacts live relay `:19988`** — pid 558 is checked only via `/proc/558` — never reads
secrets, never edits source/tests, and never launches a browser itself (the test launches its
own isolated headless Chrome).

**Hard gates (never overridden; abort non-zero):**

- Worktree guard: script resolves repo root from its own path; expected files exist
  (`rust/Cargo.toml`, `rust/crates/browse-relay/tests/ax_e2e.rs`,
  `docs/rowser/CONSOLIDATION.md`), root is under `<workdir>/` or the workspace mirror
  `personal/rowser`, `git rev-parse --show-toplevel` equals that root, tracked
  tree is clean (untracked new files allowed and counted), optional `M3_EXPECT_HEAD` matches.
- `--out` absolute and character-safe; `CARGO_TARGET_DIR` absolute and outside the repo;
  `M3_HOME` absolute.
- Required tools present (`awk`, `grep`, `git`, `mkdir`, `rm`, `cat`, `date`, `bash`,
  `pgrep` or `ps`, plus `cargo` in cargo mode). Optional tools guarded individually.
- **Chrome/Chromium process count must be 0** before/after (via `pgrep -c -x chrome/chromium`,
  `ps` fallback); **live relay pid 558 must be present** (via `/proc/558` only); `--binary`
  path executable when used.

**Soft (idle) gates — default thresholds; failures abort non-zero unless
`--force-non-idle`:**

| Gate | Default | Source / rationale |
|---|---|---|
| Loadavg 1m and 5m | `<= 2.0` (`M3_LOADAVG_MAX`) | `/proc/loadavg`. Stricter explicit default than f11's provisional planning target `<= 8.0` (~0.17/CPU on 48 visible CPUs); historical M3 runs were 21–38 while the container has an **8-CPU cgroup quota** (`cpu.max = 800000 100000`). The threshold is recorded in artifacts and configurable for a documented quiet-window calibration. |
| CPU pressure | `cpu.pressure` `some avg10 < 1.0` (`M3_PRESSURE_SOME_MAX`) | f11 plan |
| Memory headroom | `memory.current <= 0.5 * memory.max` (`M3_MEMORY_FRAC_MAX`) | f11 plan; `memory.max` is 8 GB here. Note: the shared cgroup was at ~93% (7.45 GB / 8 GB) during this prep lane, so it fails this gate too. |
| PID headroom | `pids.current <= 0.5 * pids.max` (`M3_PIDS_FRAC_MAX`) | f11 plan; `pids.max` 1000 (wave-6 capacity failure was 957/1000) |
| `oom_kill` | cumulative value 0 (`memory.events`) and **delta 0 per attempt** | f11 plan; attempt delta is mandatory |
| Other build processes | `cargo` and `rustc` process count 0 | avoids contention from other lanes/compiles |
| Cgroup files readable | `cpu.max`, `cpu.stat`, `cpu.pressure`, `memory.current`, `memory.max`, `memory.events`, `pids.current`, `pids.max` | fail-closed if probing is incomplete |

**Per-attempt validity:**

1. **Before the window:** initial preflight; abort non-zero if hard/soft gates fail (unless
   forced). In cargo mode build the test binary first with
   `cargo test -p browse-relay --test ax_e2e ax_bench_p95_five_thousand_nodes --release
   --locked --no-run` (`CARGO_BUILD_JOBS=2` default, isolated target dir) and run the preflight
   again so no compiler activity overlaps the measurement window. Fixed env for builds/tests
   is explicit via `env -i`: `PATH`, isolated `HOME`, `CARGO_HOME=$HOME/.cargo`,
   `RUSTUP_HOME=$HOME/.rustup`, `TMPDIR=<workdir>`, `LC_ALL=C`, `LANG=C`,
   `CARGO_BUILD_JOBS`, `CARGO_TARGET_DIR`, `OPENCODE_BROWSER_CHROME` and
   `BROWSE_TEST_CHROME` pinned to `<chrome-for-testing>/chrome` (override via
   `M3_CHROME`). No repo writes; `--locked`; env var names only are reported, never values.
2. **Each attempt, fresh process, sequential, `--test-threads=1`:** snapshot pre-state; if soft
   gates fail and not forced, **do not run** the attempt (record skipped/INVALID, stop
   fail-closed); run command with per-attempt timeout `M3_ATTEMPT_TIMEOUT` (default 600 s) when
   `timeout` is available; write raw log; snapshot post-state. Default cooldown 30 s between
   cargo attempts (0 in diagnostic modes).
3. **Attempt is `VALID` only if:** pre soft gates pass, post checks pass (throttle
   `nr_throttled` delta 0 **and** `throttled_usec` delta 0, `oom_kill` delta 0, Chrome count
   after 0, pid 558 alive after, post loadavg 1m/5m `<=` threshold, post `cpu.pressure`
   `some avg10 <` threshold), and initial preflight was clean. Any failure marks the attempt
   `INVALID` with reason codes; failed assertions under valid conditions are never relabeled
   or discarded.
4. **No CPU pinning** on this shared 48-CPU / 8-CPU-quota host (f11 recommendation): pinning
   would add self-contention or collide with other tenants; record `nproc`/cgroup instead.

**`--force-non-idle`** is an explicit diagnostic override for soft gates only: it prints a
warning, proceeds without aborting on soft failures, labels attempts/summary
`INVALID/NON-IDLE` (with `forced_non_idle: true`), **never** yields PASS, and **still exits
non-zero (3)**. Hard gates are never bypassed. It exists to test the harness/parse path on a
busy host, not to produce evidence.

## 3. Harness usage and output schema

`scripts/m3-release-bench.sh` (bash, no new dependencies; `bash -n` clean):

```sh
# fail-closed preflight only (exit 0 READY, 3 INVALID/NON-IDLE)
scripts/m3-release-bench.sh --preflight --out <workdir>/f13-m3-results

# full measurement in an operator-approved idle window (default mode/run; exit 0 only on PASS)
scripts/m3-release-bench.sh --attempts 3 --budget-ms 500 --out <workdir>/f13-m3-results

# diagnostic/stub parse test only (NOT M3 evidence; labeled DIAGNOSTIC/INVALID/NON-IDLE)
scripts/m3-release-bench.sh --force-non-idle \
  --test-cmd 'printf "ax_bench_p95: n=30 p50=100ms p95=200ms max=250ms nodes_shown=186 bytes=7959\n"' \
  --attempts 1 --out <workdir>/f13-e9-results/stub-pass
```

Options: `--help`/`-h`; `--preflight`; `--run` (default); `--attempts N` validated **1..5**
(default 3); `--budget-ms N` positive int (default 500); `--out DIR` absolute (default
`<workdir>/f13-m3-results`); `--test-cmd CMD` / `--binary PATH` mutually exclusive
diagnostic-only overrides (the latter runs a prebuilt ax_e2e test binary with
`ax_bench_p95_five_thousand_nodes --exact --test-threads=1 --nocapture`); `--force-non-idle`.
Environment overrides are listed in `--help` (`CARGO_TARGET_DIR` default
`<workdir>/f13-m3-target`, `CARGO_BUILD_JOBS` default 2, `M3_LOADAVG_MAX`,
`M3_PRESSURE_SOME_MAX`, `M3_MEMORY_FRAC_MAX`, `M3_PIDS_FRAC_MAX`, `M3_EXPECT_HEAD`,
`M3_ATTEMPT_TIMEOUT`, `M3_CHROME`, `M3_OUT`, `M3_COOLDOWN_SECS`, `M3_HOME`).

**Artifacts under `--out`:**

- `preflight.json` / `preflight.txt` — timestamp UTC, mode/diagnostic/forced flags, verdict,
  worktree root/HEAD/branch/tracked-clean/untracked count/known-prefix/Cargo.toml sha256,
  host snapshot (`nproc`, loadavg 1m/5m/15m, cgroup dir and `cpu.max`, `nr_throttled`,
  `throttled_usec`, `cpu.pressure` some/full avg10, `io.pressure` some avg10,
  `memory.current`/`memory.max`/`oom_kill`, `pids.current`/`pids.max`, Chrome count, pid 558
  alive/comm, other cargo/rustc counts, rustc/cargo/Chrome versions and Chrome path),
  thresholds, per-gate `{name, ok, soft, detail}`, `soft_fail`/`hard_fail` code lists,
  `m3_status`, non-claim.
- `build.log` (cargo mode) — `--no-run` command, env context, full output, exit.
- `attempt-<n>.log` — raw combined stdout/stderr of the test command.
- `attempt-<n>.cmd.txt` — mode/command/cwd (diagnostic warning for stub/binary).
- `attempt-<n>.json` and `attempts.jsonl` — one object per attempt:
  `attempt`, `started_utc`, `finished_utc`, `duration_ms`, `command_mode`, `diagnostic`,
  `exit_code`, `parse_ok`, `parse_reason`, `skip_detected`, `test_result`,
  `p50_ms`/`p95_ms`/`max_ms` (printed integer ms), `p95_exact_ms`/`p50_exact_ms`/`max_exact_ms`
  (from the assertion panic line when present), `no_bounds_n`/`no_bounds_p50_ms`/
  `no_bounds_p95_ms`, `nodes_shown`, `bytes`, `budget_ms`, `under_budget`, `validity`,
  `invalid_reasons`, `throttle_delta`, `throttled_usec_delta`, `oom_kill_delta`,
  `chrome_after`, `pre` and `post` snapshots (loadavg, throttle counters, pressure, memory,
  oom_kill, pids, Chrome count, pid 558 alive/comm, other cargo/rustc).
- `summary.json` — verdict, exit code, reason, requested/run/valid/under-budget/failed/invalid
  counts, diagnostic/forced flags, worktree, thresholds, non-claim, full `attempts` array.
- Known parse outcomes: PASS/FAIL lines are parsed from `ax_bench_p95: n=.. p50=..ms p95=..ms
  max=..ms nodes_shown=.. bytes=..`, panic line full precision from
  `p95 <exact>ms must stay under <budget>ms (p50 <exact>, max <exact>)`, and `no_bounds`;
  `skipping: no Chromium/Chrome found` is `NO_CHROME_SKIP` (never a pass); missing metric is
  `NO_METRIC_LINE` (never a pass). `under_budget` is strictly `< budget_ms` (and exact panic
  precision when present).

**Final verdict and exit-code semantics:**

- `PASS` only if preflight was valid and **all N requested attempts are `VALID`, exit 0, and
  every valid attempt's p95 is strictly `< budget`** (all valid attempts under budget);
  otherwise `FAIL/OPEN` if a valid attempt is at/above budget or a valid-condition command/
  parse error occurred; `INVALID/NON-IDLE` if preflight/attempt environment gates failed,
  `--force-non-idle` was used, or measurement stopped early on a pre-gate failure.
- `DIAGNOSTIC` (stub/binary mode) never says PASS; it is clearly labeled not evidence.
- Always prints the methodology line and **"M3 remains OPEN/operator-gated"**; a PASS is
  technical evidence only, never closure.
- Exit codes: **0** PASS/READY (diagnostic: DIAGNOSTIC only); **1** FAIL/OPEN (at/above
  budget, command error, parse failure, incomplete valid measurement after valid preflight);
  **2** usage/config error; **3** INVALID/NON-IDLE (hard/soft gate fail, forced run, or
  attempt invalidated; fail-closed, never a pass).

## 4. Current measured history (summary, all citations)

| When / lane | Build / profile | Attempts (n=30 each) | p50 / p95 / max (ms) | `no_bounds` p50/p95 | Host loadavg | Verdict |
|---|---|---|---|---|---|---|
| 2026-12-15 Phase 3 (`p3-core`) | debug, before/after bounds fix | 1 (n=20 before) | before 899/**1302**/1302; after 555/**613**/618 | — | not recorded | debug budget 1000 PASS; >500 §12 not met (`PERCEPTION.md:205-215`; `p3-core-report.md:47`) |
| 2026-12-15 Phase 3 (`p3-core`) | **test profile opt-level 2** (`CARGO_PROFILE_TEST_OPT_LEVEL=2`) | 1 | 317/**375**/387 | 297/348 | not recorded | <500 ms for that build only; **not** `--release` (`PERCEPTION.md:209`; `p3-core-report.md:47`) |
| 2026-12-15 Phase 3 final gate | test profile opt-level 2 | 1 | 381/**462**/492 | 355/420 | not recorded | <500 ms for that build (`PHASE-4-HANDOFF.md:38-40`; `PERCEPTION.md`) |
| Phase 7 (`p7-engine-stress`) | release (`--release`, historical O2) | 2 | 432/**518.75 FAIL**; 408/**481 PASS** | 530 | ~30, 8-CPU cgroup | 1 FAIL / 1 PASS; M3 opened (`p7-engine-stress-report.md:71,77,159,250-252`) |
| 2026-12-16 `f8-m3-perf` | **debug** @ `9f14af6` | 3 sequential | p50 600/583/619; p95 **741/674/868**; max 811/677/868 | 721/573/590 | 21–32 | 3/3 debug (<1000) PASS; **none <500**; M3 open |
| 2026-12-16 `f10-m3-release-egress` | **release** `--release`, `opt-level="z"` + hot deps 3 | 3 sequential | p50 380/428/404; p95 **586.7 FAIL / 610.3 FAIL / 491.0 PASS**; max 608/627/546 | 429/464/455 | 28–38 | **2 FAIL / 1 PASS**; only 1/3 under budget; M3 open |

Canonical citations: [`LIMITATIONS.md`](LIMITATIONS.md) (`:53-60` debug/release narrative and
`:71` release re-measure), [`V1-BACKLOG.md`](V1-BACKLOG.md) (`:62` M3 row with full history
and next step), [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md) (`:50-54` open M3 item),
[`ROADMAP.md`](ROADMAP.md) (`:221` criterion `p95 <500 ms for 5k nodes`;
`:26` release re-measure), `PERCEPTION.md:197-216` (setup/decomposition/budget semantics),
`research/RUST-PERF-LOWLEVEL.md:106-114,171,269,309-315` (measurement rules, throttling,
profile-change criteria). Lane reports: `f8-m3-perf-report.md`,
`f10-m3-release-egress-report.md`, `p7-engine-stress-report.md`,
`f11-f3-m3-o2-bench/report.md`, `f10-m3-release-egress-logs/attempt-{1,2,3}.log` (raw PASS/FAIL
lines; panic exacts `586.729203 ms` and `610.321439 ms`; logs retained as
F10 M3 evidence). **Certifying status: M3 OPEN** — no repeated
`<500 ms` result exists for any single build arm; the single release PASS (491.0 ms) is 1/3
and only ~1.8% under budget; historical O2 values are test-profile opt-level 2, not shipped
release.

## 5. Prepared-lane checks (2026-12-17, base `e14f51b7`, no build / no real attempt)

Worktree `<workdir>/f13-e9-m3-bench` (branch `f13-e9-m3-bench`, base `e14f51b`), owned
new files only (`scripts/m3-release-bench.sh` executable `755`, `docs/rowser/M3-BENCH.md`).
Checks run, artifacts under `<workdir>/f13-e9-results/` (stub only; **not M3 evidence**):

- `bash -n scripts/m3-release-bench.sh` → exit 0.
- `scripts/m3-release-bench.sh --help` → exit 0, prints modes/options/gates/exit codes.
- `scripts/m3-release-bench.sh --preflight --out <workdir>/f13-e9-results/preflight` →
  **exit 3, `verdict=INVALID/NON-IDLE`**, `soft_fail=loadavg_1m,loadavg_5m,
  memory_current_under_limit` (later probes also hit `cpu_pressure_some_avg10` and
  `other_build_processes_zero` while sibling lanes compiled), `hard_fail=none`; measured
  snapshot at first run: UTC `2026-12-17T18:22:20Z`, nproc 48, loadavg `29.38/31.22/32.01`,
  cgroup `cpu.max=800000 100000`, `nr_throttled=8050`, `throttled_usec=3747207589`,
  `memory.current=7,457,067,008 / 8,000,000,000`, `oom_kill=0`, `pids.current=130/1000`,
  Chrome count 0, pid 558 alive (`ephemeral-brow`), `chrome_processes=0`,
  `tracked_dirty=0 untracked=1`, HEAD `e14f51b70c8a2c343bd7ba9ea8b7d07af62c85c7`; the
  shared host is not idle and memory headroom is tight (~93%).
- Fail-closed no-force stub: `--test-cmd 'touch <marker>; printf ax_bench_p95...'` →
  **exit 3**, marker **not created** (command never invoked), `attempts_run=0`, no
  `build.log`, summary `INVALID/NON-IDLE` with `preflight_soft_fail=...`.
- Labeled diagnostic stubs with `--force-non-idle` (all **exit 3**, `verdict=INVALID/NON-IDLE`,
  `diagnostic=true`, attempts `INVALID` with `forced_non_idle`/pre/post gate reasons; no PASS):
  pass stub (`p50=100 p95=200 max=250`, `no_bounds p95=20`, `nodes_shown=186 bytes=7959`,
  2 attempts) parsed correctly with `under_budget=true`; fail stub (`p50=428 p95=610 max=627`)
  parsed with `under_budget=false`; panic stub (bench line + full-precision
  `p95 586.729203ms must stay under 500ms (p50 380.832817ms, max 608.945836ms)`, exit 101)
  captured `p95_exact_ms=586.729203` and `under_budget=false`; Chrome-skip stub →
  `parse_ok=false`, `parse_reason=NO_CHROME_SKIP`; `--binary /bin/true` → mode `binary`,
  `parse_ok=false`, `parse_reason=NO_METRIC_LINE`, exit 3.
- Usage validation: `--attempts 6`, `--attempts 0`, `--budget-ms 0`, relative `--out`,
  unknown option → **exit 2** with clear message.
- A non-forced relaxed-threshold diagnostic probe was **blocked** by the
  `other_build_processes_zero` soft gate (sibling lanes' `cargo`/`rustc` active) — further
  evidence the fail-closed gates hold.
- No release build, no cargo test, no Chrome launch, no live relay contact (`:19988`/pid 558
  only checked via `/proc/558`), no network mutation, no secrets read/printed.

## 6. Interpretation rules for a future operator-approved run

1. Run only in an operator-approved idle window; build both arms (if O2 comparison approved)
   **before** the window; no other builds/tests/Chrome/browsers from this deployment during
   attempts; one Chrome lane max.
2. Pre-register attempts (default 3; 1–5; f11 recommends 5 for tighter range) and publish
   **every** attempt including failures/invalids; never select only PASS runs, never average
   away a failing attempt.
3. **PASS (arm R, technical only):** all requested attempts `VALID`, each `p95 < 500 ms`
   strict, `nodes_shown=186 bytes=7959`, all gates valid, no code/config change vs recorded
   HEAD/Cargo.toml sha256. If any attempt is in 450–500 ms, label "pass at threshold, narrow
   margin" and claim no headroom. Formal acceptance remains the operator's.
4. **FAIL/OPEN:** any valid attempt at/above budget or command/parse failure; profile
   relay/Chrome serialization, use `no_bounds` split, review budget/ADR with the operator.
5. **INVALID/NON-IDLE (or NOT MEASURED):** preflight/attempt gates failed, forced run, or
   fewer valid attempts than pre-registered. Do not publish a pass/fail claim; M3 stays OPEN;
   rerun only in a clean idle window (or recommend an operator-approved dedicated host if no
   valid window is obtainable).
6. Do **not** count debug-budget (<1000 ms) passes toward M3; do **not** compare z-release,
   test-opt2, debug or different hosts as equivalent; do **not** claim p99/CI from n=30;
   never present the result as end-to-end MCP/LLM latency.

## 7. Limitations, threats to validity, and gates

- **Shared host is not idle:** host loadavg has been 21–38 (and 23–31 during this prep lane)
  on 48 visible CPUs with an 8-CPU cgroup quota; other lanes/tenants are outside our control.
  The explicit default loadavg threshold is 2.0 (1m/5m), memory headroom gate is 50% (cgroup
  observed ~93% used during prep), and per-attempt throttle/idle deltas are mandatory; a
  valid window may be impossible on this shared host without an operator-approved dedicated
  host/quiet window.
- **Profile ambiguity:** shipped release is `opt-level = "z"` + hot deps 3, not historical
  O2; the §12 budget wording says "optimized (O2) build". Arm R is primary for product
  acceptance; Arm O2 is a separate historical comparison. Do not edit `Cargo.toml` just to
  win the bench (binary-size / ADR implications).
- **Estimator limits:** n=30 per attempt, nearest-rank p95 = 29th value, no raw samples, no
  p99, no CI, no min; one f8 attempt had `p95 == max`; PASS lines truncate to integer ms;
  full precision only appears in failure panic lines. A test-only instrumentation candidate
  (emit raw full-precision samples + min/p99/mean, raise n to ≥100/200, keep default
  assertion/test count unchanged, requires normal gate) remains future work and is **not**
  applied here.
- **Proxy/test harness:** `cargo test --release` builds a test harness (unwind panic profiles
  differ from shipped `panic = "abort"`, includes test-only code); it is a proxy for the
  shipped `rowser` binary. No pinning on the shared host; cgroup scheduling and Chrome
  variance remain threats. The synthetic 5k-button loopback fixture and default compact
  snapshot are narrow representations; OOPIF/iframes are outside AX.
- **Execution gates:** M3 measurement requires an operator-approved idle window; no browser
  launch, live relay `:19988` pid 558 contact, secrets, service/browser-profile mutation, or
  Railway mutation in this prep lane. Wave E/V integration gates, code gate ≥1449 passed /
  0 failed / 2 ignored if code changes, counts **35/36 OFF** and **46/47 ON**, protocol **v3**,
  no `//content`, no fake metrics remain in force.
- **Non-claims:** this harness does not close M3, does not claim any 500 ms pass or p99, does
  not make a diagnostic/stub run evidence, does not modify source/tests, and does not assert
  §12-6/GA/acceptance. M3 remains **OPEN/operator-gated** until an operator-approved valid
  run meets the rules above and the operator accepts it.
