# Rowser — capacity bench and admission control (Phase 8, lane `f8-capacity-admission`)

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe
> states that have since changed. Canonical current documentation: [`../README.md`](../README.md).
>
> Scope: the `CAPACITY-AND-TRUST.md` §6 P0-2 item ("measure real capacity and admission").
> This note records the admission-control design/implementation and the reproducible
> capacity bench; it does **not** claim `>100 Raptors/host`, GA or formal acceptance.
> Markers: `[C]` local code/docs, `[M]` measured locally in this lane, `[P]` proposal or
> planning arithmetic.

## 1. State before this lane [C]

- Hunt capacity was bounded **per hunt call**: `rowse::hunt_limits()` gave every call its
  own `PackLimiters` (8 Raptors / 8 contexts / 8 CDP) in `HuntTool::call` and in
  `run_hunt_request_with_parent`. Two concurrent hunts therefore had two independent
  semaphores, and the tokio waiter queue was unbounded: nothing bounded Raptors
  **across** hunts, and overload queued forever instead of being answered.
- Measured context ([`P6-01-CORPUS.md`](P6-01-CORPUS.md) §5, [`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) §1):
  4 Raptors safely concurrent, ~6 by the shared pid cgroup (`pids.max=1000` ÷ ~153
  tasks/Raptor), 22 by memory under an 8 GB budget and 81 at 25% of available memory;
  8 burst the pid cgroup (`fork: Resource temporarily unavailable`). None of those is a
  product promise.

## 2. Admission control implemented [C]

`rowser-pack::admission` (new module) adds a weighted, bounded gate:

| Element | Behavior |
|---|---|
| `AdmissionLimits { max_in_flight, max_waiters }` | Slots in flight and queue length; `max_in_flight >= 1`, `max_waiters` may be 0 (fail fast). |
| `AdmissionController::admit(slots, cancel)` | Waits for `slots` weighted slots; joins the queue **only** if fewer than `max_waiters` are queued, else returns typed `Busy` immediately. Cancel-aware: a cancelled waiter leaves the queue. |
| `AdmissionController::try_admit(slots)` | Non-blocking form: slots or typed `Busy`. |
| `AdmissionPermit` | RAII; dropping it (success, error, cancellation, panic) releases its slots. |
| Typed errors | `Busy { max_in_flight, max_waiters }`, `TooLarge { requested, max_in_flight }`, `Cancelled`, `Closed`, `Invalid { field, value }`. |
| `AdmissionSnapshot` | `in_flight`, `waiters`, `peak`, limits (serializable for reports). |

Relay wiring (`browse-relay/src/rowse.rs`): the `hunt` tool holds **one relay-wide**
`AdmissionController`; a hunt admits `concurrency` slots (one per Raptor it can run at
once) and keeps them until the hunt ends. A hunt that cannot fit returns a tool error,
for example `hunt refused: admission busy: 2 slots in flight and 0 callers already
waiting`, **before any Raptor/Chrome process exists**. The sum over admitted hunts is
therefore bounded by `max_in_flight` concurrent Raptors, not by the number of callers.

Environment (read at tool-set construction; invalid/blank values fall back, out-of-range
values clamp, never a panic):

| Variable | Range | Default | Meaning |
|---|---|---|---|
| `OPENCODE_BROWSER_HUNT_MAX_RAPTORS` | 1..=8 | 8 | Per-hunt Raptor/context cap (`hunt_limits`); CDP in flight is `min(8, this)`. |
| `OPENCODE_BROWSER_HUNT_MAX_INFLIGHT` | 1..=8 | = Raptor cap | Raptor slots shared by all hunts. |
| `OPENCODE_BROWSER_HUNT_MAX_QUEUE` | 0..=8 | 8 | Hunts allowed to wait; 0 refuses instead of queueing. |

What admission does **not** do [P]: it is not a memory-aware scheduler (the operator sets
the numbers), it does not preempt a running hunt, and it does not promise more Raptors than
the host can hold. The planning formula stays
`slots = min(configured cap, memory budget / per-Raptor p95, pid budget / tasks per Raptor)`;
on this container that is ~6 by pids, which is why the bench never runs an 8 burst.

## 3. Tests (fake, no Chrome) [M]

All run without starting Chrome:

- `rowser-pack` unit tests (`cargo test -p rowser-pack --lib`): 6 admission tests covering
  weighted slots, RAII release, exact queue bound with typed `Busy`, cancel-aware waits,
  already-cancelled tokens, zero-waiter refusal and `strict()`.
- `browse-relay/tests/hunt_admission.rs` (6 tests): through the real
  `run_hunt_request_admitted` runner with a fake gated Raptor factory:
  concurrent hunts bounded (peak 2 = budget), overload refused typed with **zero factory
  calls**, one hunt queued then admitted after release, a third refused while the queue is
  full, a request larger than capacity refused as `TooLarge`, and a queued hunt cancelled by
  its parent token (never spawns). A child-process probe checks the env clamps/defaults.
- `browse-relay/tests/capacity_bench.rs` (4 tests): wave-list parsing/clamping (an `8` is
  dropped), `/proc` PSS/RSS/tasks/fds/zombie readers against the test process, the real
  wave test skipping without `BROWSE_CAPACITY_BENCH=1`, and one measured admission record:

  ```json
  {"chrome":false,"kind":"admission","max_in_flight":1,"max_waiters":1,"peak_slots":1,"queued_wait_ms":0,"refused":"admission busy: 1 slots in flight and 1 callers already waiting","refused_after_us":19}
  ```

  These are fake-gate timings (the refusal is immediate by design), not browser capacity.

## 4. Capacity bench harness [C]

`rust/crates/browse-relay/tests/capacity_bench.rs` measures **real Raptors in waves**
(default `1,4,6`; `BROWSE_TEST_CAPACITY_LEVELS`), through the real `hunt` tool on a
loopback fixture, and records one JSONL line per wave (`BROWSE_TEST_CAPACITY_JSONL`, else
stderr):

| Field group | Recorded |
|---|---|
| Wave/admission | `wave`, `status`, `refusal`, `tasks_ok`, `admission.{max_in_flight,max_waiters,hunt_max_raptors}` |
| Memory | `pss_peak_kb`, `rss_peak_kb`, `raptor_pss_p50_kb`, `raptor_pss_p95_kb` (PSS summed over each Raptor process tree via `smaps_rollup`) |
| Startup/ramp | `ramp_to_peak_ms` (first 50 ms sample with every wave Raptor alive), `task_duration_p50_ms/p95_ms`, `hunt_duration_ms` |
| Load | `tasks_peak` (threads), `fds_peak`, `zombies_max`, `pids_peak` (shared cgroup), `peak_raptors`, `samples` |
| Cleanup | `leftover_processes`, `leftover_profiles`, `zombies_after`, `cleanup_ms` (asserted: no orphan) |
| Host | `cpus`, `mem_available_kb`, `pids_max`, `pids_current` |

Reproduce (isolated window, no other Chrome lane; the shared cgroup allows ~6):

```bash
cd rust
export PATH=/root/.cargo/bin:$PATH CARGO_HOME=/root/.cargo RUSTUP_HOME=/root/.rustup \
       CARGO_TARGET_DIR=/tmp/opencode/target-f8-capacity CARGO_BUILD_JOBS=2 \
       HOME=/tmp/opencode/home-f8-capacity TMPDIR=/tmp/opencode \
       OPENCODE_BROWSER_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome
export BROWSE_CAPACITY_BENCH=1 BROWSE_TEST_CAPACITY_LEVELS=1,4,6 \
       BROWSE_TEST_CAPACITY_JSONL=/tmp/opencode/f8-capacity-admission-logs/capacity.jsonl
cargo test -p browse-relay --test capacity_bench --locked -- --test-threads=1 --nocapture
```

### 4.1 Measured on this host [M]

Run 2026-12-16 19:56 UTC, isolated Chrome window (no other Chrome lane; `pgrep -x chrome` = 0
before and after), Chrome for Testing **159.0.8154.59**, cgroup `cpu.max` 8 CPUs,
`memory.max` 8 GB, `pids.max` 1000 with a baseline `pids.current` ~148–153, host
`MemAvailable` ~124 GB, loadavg ~24–27 from other (non-Chrome) sessions, overlay 1.4 TB free.
Waves run in one relay, `1,4,6`, concurrency = wave:

| Wave | Status | Raptor roots peak | PSS peak, whole wave | PSS/Raptor p50 | p95 | Tasks peak | FDs peak | `pids.current` peak | Zombies during burst | Cleanup |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | completed 1/1 | 1 | 351,662 KB (~343 MB) | 221,578 KB (~216 MB) | 351,662 KB (~343 MB) | 123 | 443 | 294 | 0 | 3 ms |
| 4 | completed 4/4 | 4 | 975,937 KB (~953 MB) | 134,914 KB (~132 MB) | 282,523 KB (~276 MB) | 614 | 1,934 | 680 | 0 | 4 ms |
| 6 | **partial_failure 2/6** | 6 | 888,308 KB (~867 MB) | 132,749 KB (~130 MB) | 227,884 KB (~223 MB) | 635 | 1,810 | **957** | 3 | 2 ms |

Per-task duration (spawn + load + destroy) and ramp: wave 1 `341 ms`, ramp 63 ms; wave 4
p50 `696` / p95 `728 ms`, ramp 69 ms; wave 6 p50 `880` / p95 `1028 ms`, ramp 186 ms. Hunt
duration 346 / 732 / 1034 ms.

Reading:

- **Wave 1 and wave 4 completed cleanly**: 4 concurrent Raptors remain the measured safe
  ceiling; no leftover process, profile or zombie after either wave.
- **Wave 6 is not a capacity measurement**: it reproduces the shared pid-cgroup ceiling
  (`pids.current` sampled at 957 of 1000, Chrome `failed to spawn thread: ... Resource
  temporarily unavailable`), only 2 of 6 tasks succeeded and 3 transient zombies appeared
  during the burst. Cleanup was still complete (2 ms, 0 leftover processes/profiles, 0
  zombie children after). A first run reproduced the same failure (1/6 ok, 7 transient
  zombies), so it is not a fluke of one run.
- Therefore on this host the honest numbers are: **4 Raptors measured safe; ~6 is only
  arithmetic from an idle baseline and actually fails at a ~150 baseline**; the 8 GB
  memory guard would allow more (~21 by p95) but the pid cgroup binds first. No
  `>100 Raptors` claim.

Evidence: `/tmp/opencode/f8-capacity-admission-logs/capacity.jsonl` (wave + admission
records), `capacity-bench.log`, first run in `capacity-attempt1.{jsonl,log}`.

## 5. Limits of these numbers [P]

- One host, one Chrome build, `--no-sandbox --disable-gpu`, shared cgroup; results do not
  transfer to another host, architecture or Chrome version without re-measurement.
- The sampler reads `/proc` every 50 ms: it can miss a short peak, and PSS apportions
  shared pages (it under-counts actual demand less than RSS double counts it). Per-Raptor
  p50 is biased low because samples catch trees while they are still starting (wave 4
  p50 ~132 MB vs `P6-01-CORPUS.md` ~231–245 MB); the p95 (~276–343 MB) is the number to
  compare with the earlier ~372–381 MB p95.
- `ramp_to_peak_ms` is process-observation latency, not the in-process launch time measured
  in `P6-01-CORPUS.md` (158/181 ms p50/p95); `task_duration_*` covers spawn + load +
  destroy.
- Waves are per hunt: the pid cgroup is shared with every other process of the host, so a
  wave can fail for reasons outside Rowser. Failures are recorded, not retried into a
  prettier number.

## 6. Links

- Capacity/trust context: [`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) ·
  [`P6-01-CORPUS.md`](P6-01-CORPUS.md) · [`RESEARCH-INFRA-HOSTING.md`](RESEARCH-INFRA-HOSTING.md)
- Code: `rust/crates/rowser-pack/src/admission.rs` ·
  `rust/crates/browse-relay/src/rowse.rs` (hunt limits + admission) ·
  `rust/crates/browse-relay/tests/{hunt_admission,capacity_bench}.rs`
