# ENGINE-PERFORMANCE-PARALLELISM.md

> **Dated research note (2026-12-17)** · snapshot `8999bc9` · code gate `9f14af6` · pilot **0.0.1** · formal acceptance = **operator** · **no GA**.
> Front 3 synthesis (engine, performance, parallelism) consolidating ten F11 research lanes into one dossier. It records measurements, contracts and proposals; it does not claim pending features as done.
> Preserved state: **§12-6 open** · **M3 open** · **Railway kept for now** · Rowser **46/47** MCP tools ON (legacy alias `ephemeral-browse` 35/36 OFF) · extension protocol **v3** · **no `//content`**.
> Tags: **[E]** measured/verified in tree or docs · **[C]** code/test contract verified at `path:line` · **[P]** planning/arithmetic/estimate · **[H]** hypothesis/case reference. No metric was invented; every number is quoted from the source it cites.
> Canonical current documentation: [`../README.md`](../README.md). Sibling research notes are linked by file name. This note is a draft for the consolidation wave; the index of research notes is updated by the orchestrator after merge.

## 1. Status and invariants

| Invariant | Value | Evidence |
|---|---|---|
| Pilot / acceptance / GA | 0.0.1 · formal acceptance = operator · no GA | [E] [`../README.md`](../README.md) |
| Tool counts | Rowser 46 MCP tools (47 with Labs `pdf`); legacy alias 35 (36) | [E] [`../LIMITATIONS.md`](../LIMITATIONS.md); [C] `rust/crates/browse/tests/mcp_protocol.rs:1324-1388` |
| Extension protocol | v3 (`EXTENSION_PROTOCOL_VERSION=3`, `MIN=3`, pairing `opencode-browser-pairing-v3`) | [C] `rust/crates/browse-relay/src/protocol.rs:17-18,25` |
| Code gate `9f14af6` | F 0 / G1 0 / G2 0 / DOC 0; G2 **1439 passed / 0 failed / 2 ignored** | [E] final-gate logs (`EXITS`, `G2.log`) |
| Integration snapshot | `8999bc9`, clean | [E] marco-zero note of the F11 run |
| M3 | **OPEN** — no repeatable < 500 ms release/O2 result | [E] [`../LIMITATIONS.md`](../LIMITATIONS.md); [`../V1-BACKLOG.md`](../V1-BACKLOG.md) |
| §12-6 | **OPEN** — triggers not satisfied/signed; CEF evaluated and *recommended*, not "passed over" | [E] [`../ROADMAP.md`](../ROADMAP.md); `P6-ENGINE.md` |
| Railway | **Kept for now** as dev/operator environment; no new Rowser product workload | [E] `RESEARCH-INFRA-HOSTING.md` |
| Measured safe Raptors | **4** on the shared host; **>100/host never demonstrated** | [E] `CAPACITY-ADMISSION.md`; [`../ARCHITECTURE.md`](../ARCHITECTURE.md) |

## 2. Measured capacity model

### 2.1 Host capacity (live read-only sample, 2026-12-17)

| Signal | Value | Reading |
|---|---|---|
| `nproc` / `cpu.max` | 48 visible CPUs / `800000 100000` = **8 CPU quota** | The cgroup is the unit of truth, not host loadavg |
| `pids.max` / `pids.current` / `pids.peak` / `pids.events max` | **1000 / 155 / 1000 / 754** | Shared by all container processes; the cap was already hit 754 times historically |
| `memory.max` / `memory.current` | **8,000,000,000 B / 1,682,305,024 B** | ~8 GB limit, ~1.68 GB current including page cache |
| `memory.stat` | `anon` 605 MB, `file` 990 MB, `inactive_file` 895 MB | Working set ≈ current − inactive_file ≈ **0.75 GiB** |
| `memory.peak` / `memory.events` | ~8.00 GB / `max` 15723, `oom_kill` 0 | Reclaim absorbed the pressure so far; no OOM kill |
| `memory.pressure` / `cpu.pressure` | `some avg10=0.00` / `some avg10=0.63` | No memory stall; low CPU pressure at sample time |

[E] local `/sys/fs/cgroup/*` reads and `/proc/loadavg` 2026-12-17. cgroup v2 semantics: https://docs.kernel.org/admin-guide/cgroup-v2.html and PSI https://docs.kernel.org/accounting/psi.html (accessed 2026-12-17).

### 2.2 Per-Raptor cost and the pids bound

| Fact | Value | Evidence |
|---|---|---|
| Tasks per Raptor (threads + processes) | **~153** | [E] `P6-01-CORPUS.md` |
| PSS per Raptor | **p50 ~231–245 MB, p95 ~372–381 MB** | [E] `P6-01-CORPUS.md`; [`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) |
| Startup | p50 **158 ms** / p95 **181 ms** sequential; concurrent 4-wave p50 312 / p95 537 ms under loadavg ~30 | [E] `P6-ENGINE.md` |
| Planning constants | **400 MB/Raptor** + 2 GB reserve | [P] [`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md); `RESEARCH-INFRA-HOSTING.md` |

With baseline `B`, headroom `H`, per-Raptor tasks `T` and `pids.max`:

`raptors_by_pids = floor((pids.max - H - B) / T)` [P] arithmetic on [E] inputs.

| Scenario | B | H | T | Result |
|---|---:|---:|---:|---|
| Live sample 2026-12-17 | 155 | 100 | 160 | `(1000-100-155)/160 = 4.65` → **4** |
| Docs' "~6" | 150 | 0 | 153 | `1000/153 = 6.5`, ignores baseline: 6 Raptors ≈ 918+150 = 1068 > 1000 → **fails**, as wave 6 measured |
| Wave 6 measured | ~150 | 0 | ~134 observed delta | sampled `pids.current` 957/1000 → Chrome thread spawn failed |

Reading: **4 is the measured safe number and the arithmetic with a real headroom also gives 4**; a 5-Raptor wave was **never measured** and must not be presented as safe [P]/[H]. Memory on this host would admit **12+** (working set ≈ 0.75 GiB; 8 Raptors × 400 MB planning ≈ 3.2 GB, well under an 80% target of 6.4 GB) [P]; CPU at 0.3 vCPU/Raptor would admit ~21 but is only a soft brake because oversubscription degrades latency (M3 open) rather than killing processes [P]. On smaller or busier hosts memory binds first; on the Railway `opencode` container (~0.7 GB average headroom) memory binds at **1 Raptor** [P] (§11).

Failure mode when pids is exhausted: `Command::spawn` can return `EAGAIN`, mapped to `isolated_context_not_available`; `hunt_task_error` classifies it as a plain failed task, not `driver_lost`, so the supervisor does not retry it. The user sees a partial hunt with transient zombies, not a clean typed refusal [C] `rust/crates/browse-cdp/src/browser.rs:135,210-217`; `rust/crates/browse-relay/src/rowse.rs:3433-3451`; [E] `CAPACITY-ADMISSION.md`.

## 3. Parallelism control stack

Four layers plus the OS floor [P] (layers, not code):

```
L0 host/cgroup ........ pids 1000, 8 GB, 8 CPU  (OS enforces; other tenants share it)
L1 admission governor . relay-wide Raptor slots  (today: static semaphore, hunts only)
L2 hunt scheduler ..... per-hunt concurrency, queue, timeout, supervisor
L3 Raptor actor ....... bounded submit/control queue 8 + watch
L4 transports ......... CDP/BiDi/extension WS, broadcast rings, stream queue
```

- **L0** is measured (§2.1); it is shared, so capacity numbers are host-specific.
- **L1** exists as `rowser-pack::admission` but covers the `hunt` tool only; direct `spawn_raptor`/`imprint_clone` bypass it [C] `rowse.rs:554-584,658,2849`; `drivers.rs:25`.
- **L2–L4**: the hunt contract has policy gaps (§4.2) [C]; the Raptor actor has a bounded queue + watch channel [C] `rust/crates/rowser-raptor/src/actor.rs:9-38,203-232`; transports are bounded end to end (typed admission refusal, per-Raptor `QueueFull`, `JoinSet` fill bound, bounded WS writer, latest-only screencast), with outliers in §5.4 [C].

## 4. Admission and scheduling

### 4.1 Current contract [C]

Relay `hunt` tool (`rowse.rs:3310-3420,3836-3920`) → `PackScheduler` (`scheduler.rs:337-479`) → `Hunt` data (`hunt.rs:138-252`) → `PackLimiters` (`limits.rs:246-345`) → relay-wide `AdmissionController` (`admission.rs:160-293`) → Raptor actor (`actor.rs:9-22,435-470,678-720`).

`CollectAll`, `FailFast`, barrier, global timeout, drain, one `driver_lost` replacement, cross-Raptor concurrency and the `JoinSet` task queue are implemented and tested as documented. There is **no tab/context pool**: each task spawns a fresh isolated Raptor process/profile and destroys it; `max_contexts` is 1:1 with Raptors in the hunt path (`rowse.rs:3609-3652`; `hunt.rs:57-62`). The gaps are **policy edges**, not missing features.

Admission today is a weighted `tokio::Semaphore` with RAII permits, `AdmissionLimits { max_in_flight, max_waiters }`, typed errors (`Invalid`, `TooLarge`, `Busy`, `Cancelled`, `Closed`) and a serializable `AdmissionSnapshot` (`admission.rs:34-129,160-287`). Env clamps are panic-free via `hunt_env_usize` (`rowse.rs:3107-3109`) and admission env is read at tool-set construction, so a cap change needs a relay/service restart (`rowse.rs:3924-3934`).

### 4.2 Scheduler findings F1–F14

| ID | Finding (severity) | Core fact |
|---|---|---|
| F1 | Weighted admission head-of-line blocking (medium) | A hunt requests all `concurrency` slots in one `acquire_many`; FIFO semaphore lets a big request block a small one behind it even with free slots `[C]` `rowse.rs:3912`; `admission.rs:217-225` |
| F2 | Slots held for the whole call (medium) | Permit lives through drain and the post-drain supervisor, which runs replacements at `concurrency: 1` while holding 8 slots `[C]` `rowse.rs:3726-3742` |
| F3 | No priority classes, aging or per-caller fairness (medium) | FIFO only; a 3600 s hunt can delay interactive work; `SESSION` task-local exists, so per-session fairness needs no protocol change `[C]` `tools.rs:294-300` |
| F4 | Queue wait outside timeout and caller cancellation (medium) | Deadline starts after admission `[C]` `scheduler.rs:338`; the tool passes a fresh `CancellationToken` `[C]` `rowse.rs:3912` |
| F5 | Barrier hazards (medium, correctness) | CollectAll: one pre-barrier failure leaves other parties waiting until global timeout `[C]` `scheduler.rs:116-149`; pack wraps the barrier inside the CDP limiter while relay wraps it outside, so `max_cdp_inflight < parties` can deadlock `[C]` `scheduler.rs:192-207`; `rowse.rs:3638-3646` |
| F6 | Validation ordering (low-medium) | `concurrency` is validated against the global 8, but `Hunt::validate` rejects against the effective env cap **after** admission slots were taken `[C]` `rowse.rs:3114-3137,3912-3917` |
| F7 | Panic attribution best-effort (low) | `JoinSet` does not say which future panicked; first missing result is blamed `[C]` `scheduler.rs:648-656` |
| F8 | CDP limiter coarse / redundant in relay (low) | Holds one permit for a whole task; `min(8, raptors)` can never bind when tasks ≤ raptors `[C]` `scheduler.rs:97-114`; `rowse.rs:3123-3126` |
| F9 | Scheduler telemetry discarded (low-medium) | `let (telemetry, _sink) = Telemetry::in_memory();` — no metric reaches an operator `[C]` `rowse.rs:3697` |
| F10 | Supervisor after full drain, serial (medium) | Recovery waits for the slowest sibling and every earlier victim; inherits the reservation `[C]` `rowse.rs:3700-3744`; `scheduler.rs:430-437` |
| F11 | Retry classification/storm surface (medium) | Substring-based `driver_lost`; a 30 s load timeout can be retried as driver loss; no jitter; spawn failures under pressure are not retried; client retries unbounded `[C]` `rowse.rs:3422-3451,3714-3744`; `admission.rs:82-114` |
| F12 | Cleanup guard disarmed after destroy timeout (low, leak edge) | 15 s destroy timeout then `guard.armed = false` unconditionally `[C]` `rowse.rs:3584-3586`; all measured waves had 0 leftovers `[E]` |
| F13 | Small doc/impl mismatches (low) | `shutdown` doc vs impl; `INTEGRATION.md` barrier default true vs code false; `Hunt::new` defaults concurrency to `tasks.len()` while the relay tool defaults 1 `[C]` `scheduler.rs:314-320`; `hunt.rs:149-155`; `rowse.rs:3328-3330` |
| F14 | Admission default 8 exceeds measured safe 4 on this host (medium, host-specific) | Defaults 8/8/8 `[C]` `rowse.rs:3099-3103,3134-3137`; 4 safe measured `[E]` |

Failure-mode mapping from measured data [E]: wave 6 spawn failures under pid pressure have no circuit breaker today; zombies are invisible to the scheduler; cleanup works but the timeout edge leaks; a killed Chrome triggers exactly one replacement, after drain, holding the whole reservation.

Backpressure is correct at three levels [C]: typed admission refusal before spawn, bounded per-Raptor channels (`QueueFull`), and the `JoinSet` fill bound. No unbounded channel was found in the hunt path. What remains missing is queue policy (age/priority/deadline), server-side retry bounding and telemetry.

### 4.3 Adaptive admission governor (proposal, behind a flag)

Design goals: refuse **before** spawning when a hunt would push the host past a pids/memory margin; follow live pressure; never grow into a stall; keep the typed refusal and bounded queue; opt-in with unchanged default behavior [P]. Non-goals: preemption, OOM handling, per-task admission inside a running hunt, any claim above the measured 4.

Pressure inputs (all `Option`, unreadable ⇒ signal disabled, never panic): `pids.current/max/events`, `memory.current/max/high/stat/events`, `memory.pressure`, `cpu.pressure`/`cpu.stat`, `cpu.max`, plus the controller's own in-flight/waiters/peak [P].

Cost-model defaults [P]: `T=160` tasks/Raptor (153 measured + margin), `M=400 MB`, `raptor_cpu=0.3` (assumption, not measured), `pids_headroom=max(100, 10%)`, `mem_reserve=512 MB`, `mem_target=80%`, `pids_target=90%`.

Capacity: `raw = min(config_cap, by_pids, by_mem)`, `soft = min(raw, by_cpu)`. On the live host: `by_pids=4`, `by_mem=12`, `by_cpu=21`, config 8 → **effective 4** [P]. A hunt of `k` slots is admitted only if `in_flight + k <= capacity` (conservative reservation deliberately double-counts against `pids.current`).

State machine: `Normal`, `Constrained`, `Frozen`, `Cooldown`, `Degraded`. Fast multiplicative decrease (½) on a hard signal (`memory.events.max/oom_kill` delta, pids at target, `pids.events.max` delta, spawn failure, memory PSI full ≥ 10%); slow additive increase (+1 Raptor after 30 s of good samples); 120 s cooldown after a hard event; fail-closed (`cap = in_flight`) after ≥ 3 unreadable samples; 2 s sample period. Decreases never kill running hunts [P].

Refusal taxonomy keeps every existing message (tool prefix `hunt refused:` [C] `rowse.rs:3818`) and adds `pressure_pids`, `pressure_memory`, `pressure_frozen`, `degraded`; all numeric, no URL/page/secret [P].

### 4.4 Scheduler contract deltas S1–S13

| ID | Change | Contract impact |
|---|---|---|
| S1 | Per-task admission lease instead of one weighted permit per hunt | Ordering semantics change; schema unchanged |
| S2 | Fair queue: priority class + per-session virtual time + aging (uses `SESSION`) | Internal policy; no tool fields |
| S3 | Queue deadline + caller cancellation on the tool path | New typed refusal text |
| S4 | Failure-aware barrier latch; barrier outermost in both factories | Result semantics change in an edge case |
| S5 | Supervisor releases the initial lease, re-admits 1 slot per replacement | No schema change |
| S6 | Hunt-local + relay-wide pressure breaker with half-open probe | Task outcomes gain `not_run` + pressure error |
| S7 | Exact `driver_lost` classification + jitter + pressure check | Stricter behavior |
| S8 | Adaptive admission default from cgroup headroom (cross-lane with §4.3) | No schema change |
| S9 | Export metadata-only telemetry (queue wait, peak, timeouts, replacements, breaker trips) | No tool output change |
| S10 | Keep cleanup guard armed on destroy timeout; exact panic attribution; align shutdown doc | No schema change |
| S11 | Validate against effective `hunt_limits` before admission | No schema change |
| S12 | Docs: barrier default, admission hold/supervisor, state machine, measured 4 next to default 8 | Docs only |
| S13 | "Drain-running" FailFast variant | **Protocol change** — out of scope unless operator accepts |

Rollout [P]: S11+S12 → S6+S9 → S1+S5 → S4 → S2+S3+S8 after policy decisions → S7/S10.

## 5. Rust latency

### 5.1 Attribution first

Chrome/compositor dominates the measured E2E path: `captureScreenshot` p50 ~46 ms floor; CDP input round-trip p50 ~16.6 ms; HumanControl input→paint p95 54–71 ms. Rust-side ops are far smaller: `frame_encode` 100 KiB p50 2.00 µs / p999 188.8 µs, 1 MiB p50 21.41 µs / p999 961.8 µs; `base64_decode` 100 KiB p50 47.19 µs; `ax_prune` 5k p50 3.037 / p95 5.968 / p99 7.665 ms; `jpeg_crop_encode` 1280×720 p50 12.28 / p99 19.16 ms; `imprint_encrypt` 8 MiB p50 70.37 / p99 88.42 ms [E doc] `PF-P0-BASELINE.md`. The Rust plan therefore targets p99/allocation/CPU headroom, not the Chrome floor; do not promise E2E wins [P].

### 5.2 Copy chain (highest structural cost, all still present at `8999bc9`) [C]

1. `CdpEvent { params: Value }` is deep-cloned per broadcast receiver (`browse-cdp/src/wire.rs:26-32`; `browser.rs:481-495`) → `Arc<Value>` or split control/payload (RL-04).
2. CDP reader copies the whole WS text before parsing (`text.to_string()` then `from_str`) and `dispatch` clones `method`/`params`/`sessionId` out of the owned `Value` (`browser.rs:463-468,491-493`) → parse `&str`, then take/remove (RL-02/RL-03; BiDi already does `dispatch(text.as_str())` `transport.rs:165,254`).
3. Relay duplicates the pattern on the extension path (`observe.rs:21,124`; `tabs.rs:27,245`); BiDi clones `params` into its broadcast (`transport.rs:254-263`).
4. `encode_frame` copies the whole JPEG into a new `Vec` (`rowser-stream/src/protocol.rs:157-163`) → `BytesMut` reserved prefix + `freeze()` (RL-09).

### 5.3 CPU on workers and AX allocation passes [C]

HITL base64 encode inline (`browse-page/src/hitl.rs:373`), stream crop base64 decode inline (`rowser-stream/src/server.rs:317-318`), network body decode inline (`browse-cdp/src/network.rs:601`), imprint encryption inline (~70 ms p50 at the cap, `rowse.rs:2729`), and `jpeg-encoder` compiled at `opt-level="z"` although it is the most expensive measured op (12.28 ms p50) (`rust/Cargo.toml`). The screencast already thresholds decode at 128 KiB (`screencast.rs:37,41-65`); extend that pattern (RL-05/06/07).

`collect_ax` walks the node array several times; `ax_value_text_nodes` lowercases every role into a `Vec<String>`, `prune_ax_nodes` allocates role+name `String` per node, the kept loop clones them again, `ax_depths` builds another id map. ≥ ~15k short-lived allocations per 5k-node snapshot [P] on a measured 3.0 ms p50 / 7.7 ms p99 Rust cost [E]. A single borrowed pass (`&str`, `SmallVec<[&'static str;4]>`) is RL-08 with a ≥ 1.3× target on the existing bench (not a promise) [P].

### 5.4 Queues and locks [C]

Stream outbound queue is shared by frames and control text with no priority (`server.rs:70,1100-1125`); per-frame ack-window and metrics mutexes (`server.rs:564,607-613,1201`); relay `State` mutex taken several times per CDP command but never across `.await` (guard is `!Send`, `relay.rs:887-889,961,1101`); AX ref cache is a process-global `Mutex<HashMap>` (`rowse.rs:1283-1312`); BiDi inbound cap 1 GiB is the outlier vs CDP 128 MiB / relay 256 MiB (`browse-bidi/src/transport.rs:25`); `Subscription::new` still allows an unbounded receiver although no production caller uses it (`browse-core/src/driver.rs:713-733`).

### 5.5 Already good, do not re-propose [C]/[E]

Bounded WS writer with typed backpressure; latest-only screencast with ack task and no per-frame spawn; base64 thresholding; per-tab broadcast with lag counters; extension backpressure with drop counters; pointer coalescing; QuickJS on dedicated threads with CPU slice and heap cap; Raptor actor bounded queue; stream `try_send` counters; `Arc<Vec<u8>>` for immutable JPEG; bounded recording channel; content-host line cap.

### 5.6 Prioritized plan (merged, deduplicated)

| Pri | Item | Anchor |
|---|---|---|
| P0 | Re-run the PF baseline at `8999bc9` + add stage histograms; dhat/allocation profile (bench-only dep approval needed); runtime telemetry behind a feature (`tokio_unstable` + `tokio-metrics`/dial9) | RL-00/RL-01; RP-0; X2/X5/X6 |
| P1 | Cheap copy cuts: parse `&str`; take params; threshold base64 off workers; imprint encrypt `spawn_blocking`; `jpeg-encoder` at opt-level 3 | RL-02/03/05/06/07; RP-1 |
| P1 | `Arc<Value>` fan-out with slow-subscriber test | RL-04; RP-2; X9 |
| P1 | AX single borrowed pass | RL-08 |
| P2 | `BytesMut` frame encode; control-vs-frame queue; mutex→atomics only on profile; BiDi cap alignment; remove unbounded `Subscription` constructor | RL-09/10/11/13/15 |
| P2 | Micro-layout only after bench (`AxNode.bounds Option<Rect>`, `FrameHeader.kind` enum, `SmallVec`/FxHash) | RP-4; X7 |
| P3 | Relay state contention probe; blocking-pool wait histogram; typed command envelope; status re-serialize | RL-12/14/16/17 |
| No-go | Runtime swap, io_uring, shm, SIMD, WS crate swap, new channel crate, Rayon without ≥ 1.3× bench, allocator swap without bench | RP-5; X1/X10/X11 |

### 5.7 Measurement methodology

Every perf claim must carry: stage-level timings, idle-vs-load matrix, fair rebuilding (same SHA/profile/Chrome/fixture, ABBA, warmup, N ≥ 1000 events for p99 or report N as anecdote), allocation gate, and the existing acceptance rule (≥ 10% p99 with no p95 regression, or ≥ 1 copy/frame eliminated with allocation evidence, or RSS − 10% flat). `perf_event_open` is blocked in the container; use dhat/iai/histograms and never conclude "no profile" = "no cost" [P]/[E].

## 6. Perception and tokens

### 6.1 Measured facts [E]

- 12-page corpus median **92.30 %** token reduction (`o200k` provisional; p95 97.07; min 28.26; `chars4` 95.17; `cl100k` 92.25; `hf_gpt2` 94.71; 4/12 pages below 80%) `PERCEPTION-TOKENS.md`.
- `chars/4` vs a real tokenizer on AX: median absolute error **42.88 %**, systematic underestimate (~2.2 chars/token).
- 5k-node AX e2e p95: O2 baseline 375 ms; final gate O2 462 ms (p50 381, max 492); debug 613 ms; budget 500/1000 [C] `ax_e2e.rs:28`. M3 release re-measure 586.7/610.3/491.0 ms, 2 FAIL/1 PASS (M3 open); debug 741/674/868 ms.
- SoM: `screenshot{som:true}`, viewport PNG only, `MAX_NUMBERS=80`, name ≤ 80, never carries `value`, B10 first; **no latency p95 measured** [E] `SOM.md`.

### 6.2 Five token-accounting problems [E doc + C code]

`maxTokens` is multiplied by 4 and compared with an estimate `ref+role+name+state+24` that excludes bounds and line syntax; ~8.2–8.7k chars are emitted at an 8,000-char nominal budget; real tokens are ~3.1–3.9k at the default, not 2,000; the 92.30 % number is partly the cap (default truncated output vs full HTML; no untruncated number published); the corpus assertion gates only the median, so a page can collapse to 28.26 % unnoticed.

### 6.3 Proposals

| Group | Headline items | Contract impact |
|---|---|---|
| Token budget (A1–A5) | Include bounds/line syntax in the estimate; expose actual chars + calibrated estimate; opt-in calibrated divisor; real tokenizer only in tests/client; add an untruncated measurement | Args same, more truncation possible ⇒ operator acceptance |
| Serialization (B1–B5) | Round/conditional bounds digits; `boundsFor` all/interactive/viewport; quote only when needed; columnar JSON; serialize `AxNode` directly | Additive except default text |
| Allocations (C1–C5) | One-pass prune (allocate only for kept), lowercase role once, typed AX path at CDP boundary, > 10k nodes to `spawn_blocking`, single-pass quad bounds | Internal |
| Bounds (D1–D3) | Cache "no box" per document, tune `AX_BOUNDS_CONCURRENCY` (16 today), lazy `ax_bounds` call | Additive for D3 |
| Diff/incremental (E1–E4) | Implement the already-promised `diff:true` with merged refs; `within` via `getPartialAXTree`; event mirror later; reuse bounds with SoM | Fulfils existing contract |
| SoM (F1–F5) | Windowed bounds (serial loop today), candidate cap, compact text map, reuse last AX bounds, measure p95 | Mostly internal |
| Caps/safety (G1–G5) | True byte-cap projection, pre-parse size guard, clear cache on tab destroy, document check for direct backend ids, navigation guard around snapshot | Additive note/error |
| Consolidation (H1–H3) | One shared AX projection module (three role lists/two projections today), document 80 vs 100 name cap, refresh stale doc anchors | Internal refactor + docs |
| Measurement (T1–T6) | Token corpus (default + untruncated, all four counters), M3 latency protocol, counting allocator per phase, SoM dense fixture, diff reconstruction test, safety proptests stay green | Test-only |

### 6.4 Bounds, safety and proposed defaults

Bounds are the largest controllable p95 share after Chrome's tree read and JSON parse: paired p95 deltas (bounds vs `includeBounds:false`) are +158/+146/+36 ms release and +20/+101/+278 ms debug; the pairs are separate p95s, so indicative only [E numbers, P subtraction]. Any default change (`includeBounds` is documented true) is a compatibility decision for the operator.

Safety is already strong [C]: `value` is never read by either projection and proptests assert stripping values does not change pruning; refs are re-checked against the last snapshot, the main document and `DOM.describeNode` before any input. Residual gaps: direct `backend_node_id` targets skip the document check; the document is optional; the AX cache is never cleared on tab destroy; `MAX_AX_NODES` does not bound peak memory (parse happened at the socket cap); the byte projection is approximate.

- Keep `maxTokens` default and `chars/4` until the tokenizer decision; make the estimate cover what is emitted (A1) and report actual chars + calibrated estimate (A2); never silently change the default (A3).
- Compression is never counted as a token budget: the 92.30% median always travels with its caveats (provisional `o200k`, truncated default, 12-page corpus, 4/12 below 80%).
- Bounds: add `boundsFor` (B2) and/or lazy `ax_bounds` (D3) only with measured p95 and token deltas; `includeBounds` default change is an operator/compat decision.
- Diff mode (E1) must merge unchanged refs so `act` keeps working, and a diff-reconstruction test must prove byte equality with the next full snapshot.
- One shared AX projection module (H1) in `browse-core`/`browse-ax` with a conformance suite; document the SoM 80 vs AX 100 name cap (H2).

## 7. M3 / O2 benchmark (M3 stays OPEN)

### 7.1 Status and the profile-validity problem [E]/[C]

M3 is **OPEN**. Release arm (`opt-level="z"` + hot deps 3): 586.7 / 610.3 / 491.0 ms, budget < 500 → **2 FAIL / 1 PASS**. Debug arm: 741 / 674 / 868 ms against the 1000 ms debug budget → 3/3 PASS, none < 500. Historical: 518.75 FAIL / 481 PASS release; 375 / 462 ms were **test-profile opt-level 2**, not `--release`. All runs had loadavg 21–38 on the shared 48-CPU host with an 8-CPU cgroup quota.

Two or three different profiles are conflated in the M3 narrative. The §12 budget (< 500 ms) is defined for an optimized build; the test only switches the budget on `debug_assertions` (1000 debug / 500 release); the shipped release is `opt-level="z"` + LTO + codegen-units 1, not O2; the historical "O2" values came from `CARGO_PROFILE_TEST_OPT_LEVEL=2`. No explicit O2 release profile exists in the tree. Never compare numbers across arms or hosts without naming both.

### 7.2 Idle-host measurement protocol (zero-code; full text in the lane)

- **Eligibility window** (10 min quiescent, sampled 1 Hz ≥ 60 s before and during): cgroup `cpu.stat` `nr_throttled`/`throttled_usec` delta **must be 0** per attempt; `cpu.pressure some avg10 < 1.0`; `memory.events oom_kill` delta 0 and `memory.current` < 50% of 8 GB; `pids.current ≤ 500/1000`; `pgrep -x chrome` = 0 before/after; no cargo/rustc/pytest/chrome/firefox from this deployment; HEAD = agreed snapshot, clean tree, `--locked`; pinned Chrome 159.0.8154.59; record `nproc`, `cpu.max`, `memory.max`, `pids.max`. If a gate is breached during an attempt, mark it **INVALID** with reason and rerun; never discard a failed assertion under valid conditions. If no valid window exists after ~60 min, report **NOT MEASURED (host not idle)**.
- **Arms**: **R** = shipped release (`cargo test --release`, 500 ms assertion); **O2** = `CARGO_PROFILE_RELEASE_OPT_LEVEL=2` with a separate target dir (hot deps stay at 3, verify with `--no-run -v`); optional historical echo `CARGO_PROFILE_TEST_OPT_LEVEL=2` clearly labelled as not acceptance.
- **Execution**: builds before the window; one discarded warm-up smoke per arm; pre-registered interleaved order (≥ 5 attempts per arm, `R,O2,R,O2,...`); fresh test process per attempt; 30–60 s cooldown + gate re-check between attempts; exact command recorded; ~25–30 s per attempt [P].
- **Metrics**: per attempt p50/p95/max (integers from the PASS line; full precision from panic), no-bounds p50/p95, `nodes_shown=186`, `bytes=7959`, PASS/FAIL, VALID/INVALID, loadavg/pressure/throttle deltas, chrome count, exit code. Across attempts: every attempt listed, valid count, pass count, min/median/max and range. p99 is **not available** from the current harness (n=30, nearest-rank p95 = 29th of 30); test-only instrumentation (raw samples, min/p99, N ≥ 100) is proposed but not applied [C].
- **Acceptance**: PASS on Arm R requires ≥ 5 valid pre-registered attempts, **every** attempt p95 < 500 ms (strict), expected nodes/bytes, valid gates and no code change vs the recorded SHA; if any attempt is 450–500 ms, label "pass at threshold, narrow margin" with no headroom claim. Arm O2 uses the same rule and is reported side by side; neither arm substitutes for the other. Any valid FAIL keeps M3 open. No valid window ⇒ INCONCLUSIVE, M3 open. Formal acceptance remains the operator's.
- **Artifacts** in a fresh timestamped directory outside the repo: protocol copy, env snapshot, preflight samples, build logs, every attempt log + env, warmup, `summary.json|md`, secret/PII scan. Never delete logs; fresh target dirs only.

**Threats to validity** [H]/[P]: neighbors can start mid-attempt (mitigate with before/after counters); a shared host may never satisfy the gate (fallback: operator-approved dedicated host or NOT MEASURED); the test binary is a proxy for the shipped binary (record its hash); integer-ms truncation hides sub-ms margins; n=30 gives no real p99; profile ambiguity is an acceptance question for the operator.

## 8. Case catalogs (external evidence; [H] for Rowser)

### 8.1 Rust browser-integration projects (sources accessed 2026-12-17 unless noted)

| Project | What it is | Lesson for Rowser [P] |
|---|---|---|
| chromiumoxide / rust-headless-chrome / rustenium / thirtyfour | CDP and BiDi/WebDriver clients | Rowser's own `browse-cdp` already covers the CDP surface; the BiDi ecosystem is thin (matches the beta Firefox posture); references and conformance use, not swaps |
| rustwright (Skyvern) | In-process Rust CDP + PyO3/napi bindings, Playwright-compatible; vendor claim "70% less memory, 2.55× faster boot" vs Playwright's Node driver (2026-07-15, not reproduced) | Reinforces removing a driver subprocess — Rowser already has no Node driver; claim does not transfer |
| browserx (AGPL-3.0) | Worker with bounded FIFO admission, leases with TTL + fencing generation, persistence modes, outcome enums, audit | Closest control-plane peer; borrow design ideas only, never AGPL code |
| browserserve | Capacity from memory + **PID/thread budget** + CPU; CDP **over pipes**; refusal reasons incl. `threads`; vendor ~140 MB/session | Directly confirms pids-bound admission, pipes option, honest tiers |
| fluxwright | Context-per-job on reused Chrome, priority queue, PSS memory ceiling, recycle policy, AIMD scaling | Admission under memory pressure + recycle policy reference |
| cdp-mux | CDP multiplexer: id remap, per-client session ownership, disconnect cleanup, Origin rejection, bearer token, metadata-only audit | Security/ownership checklist for multi-client relays |
| eiger (AGPL-3.0) | Lifecycle/limits/health around Chromium | `/health` vs `/ready` split |
| Native-messaging hosts (tabctl, IberAI/Swiip, firefox-agent-bridge, ...) | Stdio length-prefixed JSON, per-OS manifests, `allowed_origins` | Alternative transport only if a trigger appears; protocol v3 WS stays |
| cef-rs / re_cef | Rust CEF bindings: OSR into wgpu, sandbox feature; runtime linking/build-without-CEF in the fork | Credible CEF stack if Phase 6 is ever revisited; does not close §12-6 |

Cross-cutting: Rowser's extension-v3 WS relay is unusual in the Rust landscape (peers mostly launch Chromium and speak direct CDP, or use BiDi); peers converge on the same primitives Rowser already has (bounded admission, leases, process isolation, explicit refusal reasons, bounded channels, metadata audit); capacity is PID/thread-bound in the peers too; vendor benchmarks are unverified.

### 8.2 Rust performance cases X1–X12 (sources accessed 2026-12-17)

| ID | Source | Published claim (as stated) | Rowser mapping |
|---|---|---|---|
| X1 | Tokio blog 2019-10-13, https://tokio.rs/blog/2019-10-scheduler | Work-stealing rewrite: `chained_spawn` 2,019,796→168,854 ns, `ping_pong` 1,279,948→562,659 ns; Hyper hello-world 113,923→152,259 req/s | Keep multi-thread Tokio; scheduler changes need measurement |
| X2 | https://github.com/tokio-rs/tokio/issues/8065 (2026-04-18), PR #8100 (2026-05-04) | LIFO steal regression: +8.5% CPU 1.50→1.52.1, park count 2.6×, steal 18×; DataDog saluki ~30% throughput drop; reverted in 1.52.2 | Pin and vet Tokio upgrades with runtime metrics; Rowser is on 1.54.1 |
| X3 | https://tokio.rs/blog/2020-04-preemption; https://ryhl.io/blog/async-what-is-blocking/ | Cooperative budget 128 ops/tick; tail latency reduced "by almost 3x"; no blocking > 10–100 µs between awaits | Keep CPU > ~1 ms off workers; HITL encode candidate |
| X4 | https://blog.cloudflare.com/how-we-built-pingora-the-proxy-that-connects-cloudflare-to-the-internet | Rust proxy > 1 T req/day; TTFB p95 −80 ms; ~70% less CPU, ~67% less memory vs old stack | Architecture (connection reuse, shared pool) beats micro-ops; Rowser already uses persistent WS + shared state |
| X5 | https://tokio.rs/blog/2026-03-18-dial9 | Flight recorder found 10 ms+ kernel delays, fd-table lock 100 ms+, task hopping across 5 workers in 2 ms; backtrace overhead 5%→50%, normal < 5% | Rowser has zero runtime telemetry; add opt-in diagnostics |
| X6 | https://tokio.rs/blog/2022-02-announcing-tokio-metrics; https://tokio.rs/blog/2021-12-announcing-tokio-console | Metrics/console for park/steal/busy and long tasks | Feature-gated measurement lane |
| X7 | https://nnethercote.github.io/perf-book/ (heap allocations, hashing, type sizes) | DHAT finds hot allocation sites; SmallVec trade-off; default SipHash slow on short keys; shrink hot types | Keep existing "no micro-item without bench" rule |
| X8 | https://docs.rs/bytes/latest/bytes/ | `Bytes`/`BytesMut` zero-copy views and split/freeze | `encode_frame` via BytesMut; keep `Arc<Vec<u8>>` elsewhere |
| X9 | https://docs.rs/tokio/latest/tokio/sync/broadcast/index.html | Broadcast stores once and **clones on demand per receiver**; `Lagged` on slow receivers | Confirms `Arc<Value>` fan-out fix |
| X10 | https://github.com/snapview/tungstenite-rs/issues/352; tokio-tungstenite README; lib.rs yawc | WS library benchmarks conflict and are buffer-size dependent; README acknowledged a historical ~30% gap to fastwebsockets, parity claimed > 0.26.2 | Do not swap WS library without a CDP-like loopback spike ≥ 1.3× |
| X11 | Tokio release notes / docs.rs | 1.51 LIFO steal introduced, 1.52.2 reverted; 1.52.3 `try_recv`; 1.53 broadcast-lag docs | Track the pin; verify before scheduler-sensitive changes |
| X12 | https://rs4ts.dev/15-serialization/08-performance; https://leapcell.io/blog/achieving-zero-copy-data-parsing-in-rust-web-services-for-enhanced-performance | Borrowed deserialization avoids String allocs; `Value` builds an owned tree; `from_slice(&Bytes)` borrows | Parse `&text`; typed envelope/`RawValue` later only after profiling |

Excluded as unreliable: several search-result posts with unverifiable claims (e.g. "Tokio 1.40 scheduler rewrite", "73% malloc" style); none was used for a decision.

## 9. Engine decision memo: CdpEngine vs ContentEngine/CEF (no §12-6 assumption)

**Recommendation** [P] on [E]/[C]: **pilot 0.0.1 stays on the CDP path** (headless Chromium per Raptor + extension protocol v3 + Firefox/Zen BiDi). Do not ship CEF in the pilot, do not rewire relay/MCP to `trait Engine`, do not touch counts or protocol. Keep `ContentEngine`/`HostBackend` as the fail-closed second-backend seam and `engine/cef-host` as research/spike evidence only.

| Axis | CDP current path | ContentEngine + CEF spike | Verdict |
|---|---|---|---|
| Latency | Raptor startup 158/181 ms; AX p95 375 ms O2 / 613 debug; M3 open; input→paint p95 66.9 ms; stream 59.9 fps full / 9.3 fps crop | Handshake 93 ms, navigate 43 ms, smoke 737 ms, launch 98.9 ms, open_tab 112.6 ms, run 545.8 ms — one warm loopback fixture, no baseline contrast | CDP; CEF numbers are not comparative |
| Memory/process | PSS p50 ~231–245 MB, p95 ~372–381 MB; 12 pids/Raptor; pids binds (safe 4) | 8 processes, summed RSS 740,416 kB at one page (double-counts shared); ~1.6 GB runtime artifact, `libcef.so` 1.48 GB unstripped | CDP; no proven CEF win |
| AX completeness | `Accessibility.getFullAXTree` working, integrated, caps, no value | `ax_snapshot` **Unsupported** (no `CefAccessibilityHandler`); conformance fails at AX (`conformance.rs:102-116`) | CDP decisively |
| Stability/soak | 1 h soak flat, waves clean, 0 leftovers | Several smokes, no multi-tab/context/soak/bench/security review | CDP |
| Feature parity | Capture console/network/screencast, stream, input injection, B10 | `capture()=None`; no capture/stream/input ops in host protocol v1; OnPaint ignores pixels | CDP; CEF parity is protocol+host work |
| Security/supply chain | Pinned Chrome, loopback CDP, vault/B10 independent | Prebuilt CEF SHA1 matches index but **no verified signature**; runs `--no-sandbox`; no review | CDP; CEF gates open |
| §12-6 | Current default; nothing in production | Spike only; CEF recommended, not "passed over"; parity over double; rollback over double/tripwire | Keep boundary; operator decision |

**§12-6 stays open** [E]: trigger 1 (impossible via CDP) not proven; trigger 2 (40.1% blocked over 216 sessions without tell attribution; >100 Raptors/host not demonstrated); trigger 3 (senior C++/Chromium staffing ≥ 2 quarters) without evidence. The "CEF evaluated and passed over with numbers" item is not met by the letter (CEF was measured and recommended). The minimal `cxx` bridge is a standalone 5/5 hello-world, not a real host. `ContentEngine` parity is a contract over an in-memory double, not browser parity. `engine/core/BUILD.gn:3` explicitly has **no `//content` dependency**; `rust/Cargo.lock` has **no `cxx`** [C].

**What would justify opening §12-6** (all required, operator-signed): a concrete production requirement proven impossible via CDP after ≥ 1 cycle; > 30% sessions blocked **by tells** with controlled-egress attribution **or** > 100 Raptors/host demonstrated on a host without the shared pid-cap artifact; senior C++/Chromium staffing + build/QA for ≥ 2 quarters; plus real-host parity/rollback, verified CEF signature, license audit, sandbox-enabled runtime, and a packaging decision [P].

## 10. Residual register

| ID | Residual | Owner (gate) | Risk if left | Next evidence |
|---|---|---|---|---|
| R-01 | C11 Flare counter absent — no product endpoint; `0 Flares` is illustrative | operator + relay/UI | Copy read as a real metric | Omit the number, or an opt-in metadata-only counter |
| R-02 | C12 no idle-slots endpoint; `64` is illustrative; `AdmissionSnapshot` is in-crate only | relay/platform + operator | Capacity overclaim | Expose only the real snapshot, labelled as configured hunt limits |
| R-03 | C15 no aggregated progress/elapsed/steps | UI/telemetry + operator | Fake progress claims | Closed aggregate from Telemetry spans, only with a known denominator |
| R-04 | Relay telemetry sink discarded (`_sink`) | relay | Observability blindness; C11–C15 cannot become real | Bounded sink behind a default-off contract |
| R-05 | Durable replay env flags not wired to the relay: relay `FactorReplay` uses in-memory `rowse_stream::auth::ReplayCache` (`MAX_ENTRIES=1024`, `MAX_STEPS_PER_KEY=4`); `rowser-vault` durable `ReplayStore` is only constructed inside `rowser-vault`; `rowse-stream` has no `rowser-vault` dependency | relay/auth | Single-use TOTP/recovery lost on restart even when env is set; docs overclaim | Wire opt-in, fail-closed, with restart/tamper/permission tests; then update docs |
| R-06 | Replay store limits: in-memory default, FIFO eviction can re-admit old codes, single-process, not authentication | auth + docs | Over-promised single-use | Keep limits documented; operator if a stronger guarantee is needed |
| R-07 | `execute` is a qualified guard, not an OS sandbox (QuickJS + P0-R3 secret-registry refusal); wording says "sandboxed JavaScript engine" | script/security + docs | Security overclaim | Copy audit; OS isolation only as a separate operator lane |
| R-08 | Chromium launches `--no-sandbox` when `euid == 0` or `OPENCODE_BROWSER_CHROME_NO_SANDBOX` is set | engine/ops + operator | Weaker containment on root deployment | Document; optional doctor warning |
| R-09 | Prebuilt CEF without verified signature (only index SHA1 match); DCHECK ABI trap | supply-chain + operator | Tampered artifact/CVE exposure if adopted | Pin exact tuple + SHA-256 manifest; explicit unsigned-risk acceptance or avoid |
| R-10 | CEF spike limits: AX Unsupported, no capture, one fixture, no soak/bench/security/license audit | engine/operator | Spike mistaken for production | Keep isolated; real-host parity before any adoption; no `//content` |
| R-11 | §12-6 open: triggers 1/2/3 incomplete; "passed over" letter unmet; parity/rollback only over double/tripwire | operator + engine/perf | False closure/GA claim | Operator decisions: CEF interpretation, controlled egress, host without pid cap, staffing |
| R-12 | M3 open (adjacent) | perf/final gate | Incorrect 500 ms O2 claim | Idle-host O2/release measurement (§7) |
| R-13 | OTP real mailbox = handoff; `resolve_before_flare` wiring absent; webhook lacks provider signature | operator + auth/OTP | OTP automation overclaimed | Keep handoff framing; wire only under contract + tests |
| R-14 | CI workflows not published (token lacks `workflow` scope); binary-size baseline empty | operator GitHub gate | Release pipeline unproven | Operator grants scope; a real CI run seeds the baseline |
| R-15 | Docs/backlog wording vs code on replay envs | docs + relay | False "wired" belief | Explicitly say "crate-side only" until R-05 lands |

B10 remains strong [C]/[E]: revealed-password refusal is the first call in snapshot/screenshot/recording/pdf/HAR/eval/SoM/stream; `FrameGate` exists; TOTP sets a ≤ 30 s sensitive window; pixels are not redacted.

## 11. Railway phase-1

### 11.1 Cost ledger and headroom [E]/[P]

Current bill **USD 16.38** against soft 15 / hard 30; **estimated period USD 40.43 > hard 30**. Breakdown: memory **13.93 (85.0%)**, CPU 1.39, egress 0.56, volume 0.50. 10/10 services SUCCESS, 9 always-on, only `opencode-backup` sleeping, 3/10 platform healthchecks. 1 h memory: `opencode` **7493.7 MB (75.9%; max 8.00 GB = limit, avg 7.50)**, `browser` 1579.6 (16.0%), `opencode-backup` 387.9, `backup-drive` 96.5, `opencode-thin-api` 89.1, Postgres 76.0, `openbao` 61.8, `bot-gateway` 56.7, `openbao-adapter` 22.4, `browser-stream` 8.0; sum 9871.7 MB, and `opencode` + `browser` = 91.9% [P arithmetic]. CPU is not the driver. `opencode-data` volume: API 4689.3 MB (93.8%) vs local `df` 56% with 2.1 G free — **local df is the truth**; `backup-drive-volume` 83.2 MB stable.

Inside the `opencode` container, 7493.7 of 8192 MB average leaves ~698 MB (and ~192 MB at the observed 8.00 GB max). One Raptor p95 (372–381 MB) fits the average but not the pinned ceiling; two exceed the average headroom. Therefore cap the live relay at **1 concurrent Raptor** (`MAX_RAPTORS=1`, `MAX_INFLIGHT=1`, `MAX_QUEUE=0/1`, hunt `concurrency=1`) until ≥ 1.2–1.5 GB headroom is measured. A dedicated 8 GB engine host with the 2 GB reserve can use the measured-safe **4/4/4**.

### 11.2 Containment profile (proposal, not applied; every Railway change is an operator gate)

| Knob | `opencode` container | Dedicated engine host | Why |
|---|---|---|---|
| `OPENCODE_BROWSER_HUNT_MAX_RAPTORS` | 1 | 4 | Measured-safe 4; current headroom fits 1 |
| `OPENCODE_BROWSER_HUNT_MAX_INFLIGHT` | 1 | 4 | Shared across hunts |
| `OPENCODE_BROWSER_HUNT_MAX_QUEUE` | 0 (or 1) | 4 | Fail-fast when headroom is small |
| `hunt.concurrency` | 1 | ≤ 4 | Must be ≤ shared in-flight |
| `OPENCODE_BROWSER_WORKER_THREADS` | 2 or 4 | 4 | Default is `available_parallelism().clamp(4,8)`; the env value itself has **no upper clamp** |
| `OPENCODE_BROWSER_IDLE_TAB_TTL_MS` | 300000–600000 | 300000–600000 | Never `0` (0 = never reap) |
| Auto-update / debug / imprint key | off / unset / unset | off / unset / unset | No hourly install, no unbounded stderr; imprint key on = up to ~2.73 GiB store ceiling |

Also: `KEEPALIVE_MS=0` disables pings, `WATCHDOG_MS=0` disables the watchdog, `IDLE_TAB_TTL_MS=0` disables cleanup — never use zero as "faster cleanup" [C].

### 11.3 Lifecycle containment [C]/[E]

`hunt` destroys each Raptor after its task and holds admission for the whole call; direct `spawn_raptor` leaves the Raptor process alive until `destroy_raptor`, relay shutdown or driver disconnect, and the idle sweep closes only tabs, not zero-tab Raptor processes; there is no startup GC for stale Raptor profiles (38 stale profiles, 339 MB locally). Rule [P]: prefer `hunt`; always pair `spawn_raptor` with `destroy_raptor`; keep `TMPDIR` on the overlay, not the 5 GB volume.

### 11.4 Safe prep vs operator gates

Safe (read-only) prep S1–S6: S1 reconcile volume API vs `df`; S2 pre-compute admission/headroom; S3 verify the Drive archive read-only (blocked: `rclone` absent here); S4 prepare the R5 healthcheck matrix; S5 fresh backup + restore round before VACUUM; S6 snapshot env **names** for rollback. Operator gates O1–O12: O1 cost/hard-limit decision; O2 deploy hardening `69dcb84` (bounds browser-stream queue 256, 32 sessions, 500 ms critical timeout; not deployed); O3 apply any relay env change + restart; O4 VACUUM (~165–167 MB recoverable, 36.5% free pages); O5 volume alert/prune; O6 receiver retention 2500→48 after Drive verify; O7 healthchecks; O8 OpenBao audit rotation + HUP; O9 inert automations; O10 consumed TOTP recovery code; O11 publish workflows (`workflow` token scope); O12 any migration/purchase/§12-6/GA decision.

## 12. Invariants and anti-claims

### 12.1 Must stay green

46/47 and 35/36 tool counts (`mcp_protocol.rs:1324-1388`), protocol v3 handshake tests, gate baseline 1439/0/2 without reducing tests or adding ignores, `#![deny(unsafe_code)]` in the six rowser crates + `#![forbid(unsafe_code)]` in `rowser-vault`, no new `unwrap`/`expect`/`todo!`/`#[allow]` in production, B10/anti-egress tests, bounded channels, metadata-only telemetry/replay/audit, and no `//content`/`cxx`.

### 12.2 Anti-claims

- 5 Raptors were never measured; **>100 Raptors/host is not demonstrated**; 4 is the measured safe number on this shared host, not a product promise.
- **M3 is open**; no repeatable < 500 ms release/O2 result exists. **§12-6 is open**; CEF was recommended, not "passed over", its `ax_snapshot` is **Unsupported** and the spike is not production parity. Railway is **kept for now**.
- The UI client is **spec only**; profile copy is **not wired**; `resolve_before_flare` wiring is **absent**; the OTP real mailbox is an **operator handoff**; workflow publishing is blocked by the missing `workflow` token scope.
- Pilot **0.0.1**, formal acceptance is the operator's, **no GA**.

### 12.3 Open questions carried forward

1. **Host-specific capacity**: 4 safe is measured on this shared pid cgroup; a dedicated host may allow more. Any adaptive default must be re-measured, never inferred.
2. **PSS range discrepancy** (both [E], unreconciled): `231–245 / 372–381 MB` vs `130–216 / 223–343 MB` from the same doc set. Re-read `CAPACITY-ADMISSION.md` §4.1 and [`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) §1.1 and record which wave/method each belongs to. The 400 MB planning constant is used regardless.
3. **Capacity arithmetic is a guess at the edges** [H]/[P]: `T=160` may be too low for heavy pages; `pids.max` may be `max` on another host; `pids.current` can jump between sample and spawn, so the 100-task headroom needs a busy-host bench, and hysteresis thresholds are unmeasured (too-aggressive growth oscillates, too-slow wastes capacity).
4. **Admission covers hunts only**: `spawn_raptor`/`imprint_clone` can still reach `MAX_DRIVERS = 8` (8 × 153 = 1,224 tasks > 1,000) [C]. Extend the gate or state that the budget is hunt-only.
5. **Weighted-FIFO head-of-line blocking** remains until S1/S2, and long hunts hold slots up to 3600 s with no preemption [H]/[P].
6. **No snapshot exposure**: operators cannot see in-flight/waiters/peak; `rowser doctor` does not report admission [C].
7. **Defaults 8/8/8 remain unsafe on this host** until adaptive is enabled or env is lowered; 5 Raptors were never measured and >100 Raptors/host is not demonstrated, so adaptive does not raise the demonstrated ceiling [E]/[P].
8. **No builds/tests were run for this synthesis**: every latency/token gain is [P] until a bench decides it.
9. **Docs are stale relative to `8999bc9`** (AX anchors, barrier default, replay env wording, HITL line moves). Re-locate by symbol, not old line numbers.
10. **Broadcast clone semantics** are a Tokio contract, not measured here; confirm with dhat before/after `Arc<Value>` [C]. `CdpEvent` is used by relay, page, capture, stream and BiDi, so the Arc migration must be one mechanical commit with the full workspace gate.
11. **M3 profile ambiguity is an acceptance question**: shipped release `z`, true O2 release, or historical test-profile O2? Operator decides which closes M3 if they differ. Do not change the production profile just to win the bench (that is an ADR/PF-P1-05 decision with its own criteria).
12. **M3 p99/CI unavailable** with n=30 nearest-rank; closing on repeated-attempt p95 leaves tail risk documented [C]. A valid idle window may not exist on this shared host [H]; fallback is a dedicated host or NOT MEASURED.
13. **CEF §12-6 letter**: "evaluated and passed over" was not met (CEF was recommended); needs an operator interpretation/amendment, never a self-declaration. CEF supply chain is open too (unsigned prebuilt, debug-info `.so`, no license audit, `--no-sandbox`) [E].
14. **ContentEngine host boundary** is a trusted local executable, not a sandbox/auth; availability is last-known state [E].
15. **Replay envs are not wired to the relay** despite docs wording [C]; fix code or docs.
16. **Railway hard limit** is a financial operator decision (estimate $40.43 > hard 30) [E]; agents must not mutate Railway. Direct Raptor leaks/stale profiles have no startup GC [C]/[E], and `browser-stream` hardening `69dcb84` is not deployed [E].
17. **Volume API metric lag** (93.8% vs 56% local `df`): never prune on the API value [E].

## 13. Evidence index

### 13.1 Input lane reports

Ten F3 lanes of the F11 research swarm (2026-12-17, each with its own contract): `f11-f3-admission-adaptive` · `f11-f3-hunt-scheduler` · `f11-f3-rust-latency` · `f11-f3-ax-snapshot-tokens` · `f11-f3-m3-o2-bench` · `f11-f3-cases-rust-browsers` · `f11-f3-cases-rust-perf` · `f11-f3-cdp-vs-cef` · `f11-f3-residuals-boundary` · `f11-f3-railway-engine`. Reports are archived with the run, not shipped in this repository.

### 13.2 Repo code anchors (snapshot `8999bc9`)

- Admission/scheduler: `rust/crates/rowser-pack/src/admission.rs:34-129,160-287`; `scheduler.rs:5-18,116-149,192-207,314-380,405-463,503-631,648-656`; `hunt.rs:138-252`; `limits.rs:82-96,129-138,213-240,246-345`; `telemetry.rs:1-55,267-271`; `failpoints.rs:133-190`.
- Relay hunt path: `rust/crates/browse-relay/src/rowse.rs:554-584,658,683-760,767-830,851-1136,1140-1255,1275-1313,1455-1519,2729,2849,3043-3151,3310-3420,3422-3451,3457-3587,3591-3653,3685-3801,3804-3920,3924-3934`; `drivers.rs:25,145-146,591-608,671-681`; `relay.rs:319,887-889,957,961,1017-1048,1101,1274-1325`; `serve.rs:1240-1338`; `tabs.rs:25-27,245,658-697`; `tools.rs:294-300,403-445`; `protocol.rs:17-18,25`; `log.rs:1-49`; `link.rs:39-62,110-135,240-266`; `handshake.rs:39,364-373`; `human_control.rs:46-47,84-89,277,969-980,1030-1044`.
- CDP/BiDi/stream/script/engine: `browse-cdp/src/browser.rs:30-55,135,172-226,321-360,394-500,520-574,715-749`; `browse-cdp/src/wire.rs:26-32,43-89`; `browse-cdp/src/screencast.rs:27-65,71-153`; `browse-cdp/src/lib.rs:28-29,671,694,735-744`; `browse-bidi/src/transport.rs:23-28,140-180,238-282,297-304`; `browse-core/src/driver.rs:713-761`; `rowser-stream/src/server.rs:65-85,143-175,478-560,607-656,1100-1125,1201`; `rowser-stream/src/protocol.rs:157-163`; `browse-script/src/host.rs:20-29,343-349,375-386,431-437`; `browse-page/src/hitl.rs:373`; `browse-page/src/secret.rs:598-604,649-655`; `rowser-engine/src/content_host.rs:36-172,276-341,481-520`; `rowser-engine/src/engine.rs:17-236,280-314`; `rowser-engine/src/ax.rs:17-23,117-193`; `rowser-engine/src/conformance.rs:102-116`; `rowser-raptor/src/actor.rs:9-38,203-232,409,678-720`.
- AX: `browse-relay/src/rowse.rs:767-799,802-830,919-976,997-1013,1017-1098,1100-1186,1283-1312`; `browse-capture/src/som.rs:17-39,74-173`; `browse-relay/benches/ax.rs:14-62`; `browse-relay/tests/ax_e2e.rs:22-28,234-302`; `tests/token_budget.rs:221-278,387`; `tests/ax_props.rs:99-134`.
- Build/runtime/deploy: `rust/Cargo.toml:44-78`; `rust/crates/browse/src/serve.rs:40-59`; `rust/Cargo.lock` (tokio 1.54.1, tokio-tungstenite 0.27, bytes 1.12.1; no `cxx`); `deploy/systemd/rowser.service:1-37`; `deploy/rowser.env.example:1-29`; `deploy/docker/compose.yaml:1-22`; `deploy/README.md`.
- Engine/CEF: `engine/core/BUILD.gn:3`; `engine/cef-host/main.cc:693-699,902`; `engine/cef-host/Makefile:1-38`; `engine/rust/rowser-ffi/Cargo.toml:8-20`.

### 13.3 Canonical docs and sibling research in this repository

Canonical docs: [`../README.md`](../README.md) · [`../ARCHITECTURE.md`](../ARCHITECTURE.md) · [`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) · [`../LIMITATIONS.md`](../LIMITATIONS.md) · [`../ROADMAP.md`](../ROADMAP.md) · [`../V1-BACKLOG.md`](../V1-BACKLOG.md) · [`../SECURITY.md`](../SECURITY.md) · [`../PERCEPTION.md`](../PERCEPTION.md) · [`../SOM.md`](../SOM.md) · [`../TOOLS.md`](../TOOLS.md) · [`../INTEGRATION.md`](../INTEGRATION.md) · [`../PRODUCT-VISUAL.md`](../PRODUCT-VISUAL.md). Sibling research: `CAPACITY-ADMISSION.md` · `P6-01-CORPUS.md` · `P6-ENGINE.md` · `ENGINE-EVAL.md` · `CEF-RUNTIME-SPIKE.md` · `CDP-LIMITS.md` · `PERCEPTION-TOKENS.md` · `PF-P0-BASELINE.md` · `RUST-PERF-LOWLEVEL.md` · `RUST-STYLE-STREAMING.md` · `STREAM-RESEARCH.md` · `RESEARCH-INFRA-HOSTING.md` · `LOW-COST-V1.md` · `RESEARCH-ACTIONS.md` · `EGRESS-MEASUREMENTS.md` · `P6-01-EGRESS.md` · `P6-01-HEADLESS-TELLS.md` · `OTP-TLS.md` · `IMPRINT-PROFILE-COPY.md`.

Run-directory evidence (marco-zero, phase handoffs, capacity/M3/Railway/CEF reports, gate logs) is archived outside the repository and is referenced by name only in this note.

### 13.4 External sources (accessed 2026-12-17 unless the source date is stated)

- Tokio: https://tokio.rs/blog/2019-10-scheduler · https://tokio.rs/blog/2020-04-preemption · https://tokio.rs/blog/2022-02-announcing-tokio-metrics · https://tokio.rs/blog/2021-12-announcing-tokio-console · https://tokio.rs/blog/2026-03-18-dial9 · https://github.com/tokio-rs/tokio/issues/8065 · https://github.com/tokio-rs/tokio/pull/8100 · https://docs.rs/tokio/latest/tokio/sync/broadcast/index.html
- Async/blocking: https://ryhl.io/blog/async-what-is-blocking/
- Cloudflare Pingora: https://blog.cloudflare.com/how-we-built-pingora-the-proxy-that-connects-cloudflare-to-the-internet
- Rust Performance Book: https://nnethercote.github.io/perf-book/heap-allocations.html · https://nnethercote.github.io/perf-book/hashing.html · https://nnethercote.github.io/perf-book/type-sizes.html
- bytes: https://docs.rs/bytes/latest/bytes/
- WebSocket benchmarks: https://github.com/snapview/tungstenite-rs/issues/352 · https://docs.rs/crate/tokio-tungstenite/0.29.0 · https://lib.rs/crates/yawc
- serde zero-copy (secondary): https://rs4ts.dev/15-serialization/08-performance · https://leapcell.io/blog/achieving-zero-copy-data-parsing-in-rust-web-services-for-enhanced-performance
- Kernel cgroup v2 / PSI: https://docs.kernel.org/admin-guide/cgroup-v2.html · https://docs.kernel.org/accounting/psi.html
- Rust browser/CEF projects: https://github.com/mattsse/chromiumoxide · https://github.com/rust-headless-chrome/rust-headless-chrome · https://github.com/Skyvern-AI/rustwright (+ vendor blog 2026-07-15) · https://github.com/noxred-research/browserx · https://github.com/browser-gateway/browserserve · https://github.com/harshit-d3v/fluxwright · https://github.com/travisjeffery/cdp-mux · https://github.com/dzole0311/eiger · https://github.com/ekroon/tabctl · https://github.com/tauri-apps/cef-rs · https://github.com/rerun-io/re_cef
- CEF docs (inherited from `ENGINE-EVAL.md`, source date 2026-12-15, not re-fetched): https://cef-builds.spotifycdn.com/index.html · https://github.com/chromiumembedded/cef · https://chromiumembedded.github.io/cef/branches_and_building · https://chromiumembedded.github.io/cef/general_usage

**Live host reads (2026-12-17):** `/sys/fs/cgroup/{pids.max,pids.current,pids.peak,pids.events,memory.max,memory.current,memory.stat,memory.events,memory.peak,memory.pressure,cpu.pressure,cpu.max,cpu.stat}` · `/proc/loadavg` · `nproc` · local `df -h`, database sizes, Raptor profile leftovers. No relay contact, no Railway call, no browser use, no repository mutation.
