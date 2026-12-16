# Rowser — Style/API guidelines, async streaming/backpressure, CPU-bound parallelism and memory/zero-copy

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> Consolidated note (lane `research-docs`, 2026-12-15), from
> `rust-style-streaming-research.md` (400 lines) + `rust-style-streaming-research-report.md`,
> cross-checked with `rust-research-report.md` and `stream-research.md`.
> Documentation only: no code compiled/measured in this lane.
> Sources accessed on **2026-12-15** (URLs in §8).
> Markers: **[E]** external evidence read at the source · **[C]** local code/doc read ·
> **[P]** proposal/estimate. Separating [E]/[C]/[P] is mandatory when applying: what is
> **[P]** only enters with attached measurement (criterion/soak). Code lines cited from the
> research are pre-P0-R4; after the global `cargo fmt`, re-locate by symbol (see §1.3).
> Real applied/pending state: see `RESEARCH-SYNTHESIS.md` §4 and `RESEARCH-ACTIONS.md`.

## 1. Executive summary and criteria

### 1.1 Conclusions

1. **Good style base where already applied**: edition 2024 + resolver 3, `panic = "abort"` in
   release, new `rowser-*` crates with `#![deny(unsafe_code)]`/`#![forbid(unsafe_code)]`,
   typed errors with `thiserror` and module docs explaining invariants **[C]**.
2. **What is missing is mechanical and cheap**: `rust-version`/MSRV, `rust-toolchain.toml` pinned
   against MSRV, complete workspace lints, `#[non_exhaustive]` on public error
   enums and `# Errors` sections (today **zero** in the `rowser-*` crates, despite 87 `#[must_use]`) **[C]**.
3. **`unwrap`/`expect` are not zero**: 6 in `browse-relay/src/rowse.rs`; 147 in
   `rowser-{pack,raptor,vault,flare}/src` (includes `#[cfg(test)]`; audit per crate) **[C]**.
   With `panic = "abort"` in release, a loose production `expect` **aborts the process**
   (it does not become a `JoinError`) **[C]**.
4. **Product streaming gets the essentials right**: `rowser-stream` — latest-only `watch` for
   frames, output bounded to 32 with `try_send`, ack 8, pointer pump with queue 8 + coalesced
   slot, session `Mutex` only in a synchronous section **[C]** (crate on a separate branch;
   see §3.2 and `RESEARCH-SYNTHESIS.md`).
5. **Remaining unbounded channels are on the CDP path**: WS writer (`browser.rs`), screencast
   frames (`screencast.rs`), `Network`/`Console` events, QuickJS host and relay
   link output **[C]**.
6. **The biggest memory risk is not the JPEG**: it is the `broadcast(8192)` of `CdpEvent { params:
   serde_json::Value }` per WS connection summed with `max_message_size(512 MiB)` — slow
   subscriber + large frames retain much more than the current frame **[C]**.
7. **`Arc<Vec<u8>>` for immutable JPEG is the right choice** and is already used (`ScreencastFrame`,
   `FrameData`, recording) **[C]**. `bytes` (`Bytes`/`BytesMut`) only pays off where there is
   slicing/partial views; `bytes 1.12.1` is already in the lockfile via `browse-relay` **[C]**.
8. **CPU-bound already has a boundary in part**: `spawn_blocking` in image (`raster.rs`) and in
   writing/ffmpeg (`browse-capture`) **[C]**. Missing: screencast decode and HITL
   base64 encodes **[C]**.
9. **Rayon is not a dependency yet** (nor `crossbeam`/`flume`) **[C]**. Recommendation:
   **do not add** before a benchmark with a gain; when it enters, dedicated pool +
   `spawn_blocking`, never `par_iter` directly on a Tokio worker **[P]**.
10. **Toolchain**: on 2026-12-15 stable is **1.100.1** (2026-11-27); 1.99.0/1.99.1 are from
    2026-10-01/15 **[E]**. Edition 2024 is current since 1.85 (2025-02-20) **[E]**:
    declare MSRV and test on it, without fixing "latest" as MSRV **[P]**.

### 1.2 Criteria: adopt now × later × avoid

| Band | Items |
|---|---|
| **Adopt now** | bounded channel at every browser event edge; `watch` for latest-only state; `mpsc` for commands; `spawn_blocking` for CPU/blocking > ~1 ms; `std::sync::Mutex` only in a short section without `.await`; typed error in lib, `anyhow` at the edge; `Arc<Vec<u8>>`/`Bytes` for immutable payload; `#[expect(..., reason)]` in new code; document capacity and drop policy next to each channel constant. |
| **Later (with measurement)** | `bytes` on the whole CDP/frame path; dedicated Rayon pool for image/AX/hash; end-to-end credit window in the ack; memory pool per Hunt/Raptor; reconnection with rotating ticket and per-lease metrics. |
| **Avoid** | `unbounded_channel` for browser events; `Arc<Mutex<State>>` across `.await`; cloning a large `serde_json::Value` for N subscribers; `rayon::par_iter` inside `async` without `spawn_blocking`; `block_in_place`; flow control by panic in release; a new channel crate (`flume`/`crossbeam`) without a concrete MPMC/blocking need. |

### 1.3 Baseline verified in the consolidation (worktree `research-docs` @ `0e3ce14`)

Direct verification of the code @ `0e3ce14` (post-P0-R4), so as not to confuse proposal with fact:

- **Applied (P0-R4)**: `rust/rust-toolchain.toml` pin `1.99.1` + components
  `rustfmt`/`clippy`; `rust/rustfmt.toml` (`edition=2024`, `max_width=160`,
  `use_small_heuristics="Max"`, chosen by measured churn); `[workspace.lints]` core
  (§2.3) in the 13 crates via `[lints] workspace = true`. Gates reported in lane P0-R4:
  `cargo fmt --all -- --check` exit 0; `cargo clippy --workspace --all-targets --locked
  -- -D warnings` exit 0; tests with 1 pre-existing failure proven on clean HEAD
  (`spawn_raptor` surface/`"act"`) + 1 environmental disk one — detail in
  `RESEARCH-SYNTHESIS.md` §4 **[C]**.
- **Still missing @ `0e3ce14`**: `rust-version`/MSRV (empty grep), `#[non_exhaustive]`
  (0), `# Errors` sections (0), `pedantic`/`missing_docs`/`unreachable_pub`/
  `allow_attributes` groups (measured and deferred in P0-R4: ~3,340 unique warnings in lib) **[C]**.
- **P0 hotspots still present @ `0e3ce14`** (current lines, post-fmt):
  `browse-cdp/src/browser.rs:345` `max_message_size(512 MiB)`,
  `:351` WS writer `mpsc::unbounded_channel`,
  `:352` `broadcast::channel(8192)`, `:737` second `broadcast(4096)`;
  `browse-cdp/src/lib.rs:665` `broadcast(2048)`;
  `browse-cdp/src/screencast.rs:23` frames `unbounded`, `:41` `tokio::spawn` per frame
  (ack), `:93` `base64::decode` inline;
  `browse-cdp/src/network.rs:462` and `console.rs:76` unbounded;
  `browse-relay/src/handshake.rs:340`, `link.rs:434` relay output unbounded;
  `browse-script/src/host.rs:115` engine→host unbounded;
  `browse-page/src/hitl.rs:363` `base64::encode` inline on the worker **[C]**.
- **Deps @ `0e3ce14`**: no `rayon`/`crossbeam`/`flume` (empty `Cargo.toml` grep);
  `bytes = "1"` only in `browse-relay/Cargo.toml:22` **[C]**. In the pre-P0-R4 research the
  lockfile had `tokio 1.54.1`, `tokio-tungstenite 0.27` (+0.24 dev), `base64 0.22`+`0.23`,
  `bytes 1.12.1`, `hyper 1.12`, `rquickjs 0.14` **[C]**.
- Ecosystem on 2026-12-15: `rayon 1.12.0`, `crossbeam 0.8.5`, `flume 0.12.0`,
  `bytes 1.12.2`, `tokio-tungstenite 0.30.0`, `hyper 1.13.1` **[E]** (docs.rs, §8).
  Individual MSRV was not verified **[P]**.

## 2. Style/API design

### 2.1 Rules applicable to Rowser

| Rule | Source | Application |
|---|---|---|
| 4 spaces, ≤100 columns (guide), block indent, trailing comma, no trailing whitespace | Rust Style Guide **[E]** | every crate; `rustfmt` — note: the workspace pinned `max_width=160` by churn measured in P0-R4 **[C]**, divergence recorded in `RESEARCH-ACTIONS.md` (RA-STYLE-*) |
| `///` for items, `//!` only module/crate, doc before attribute, a single `derive` | Rust Style Guide **[E]** | public APIs |
| RFC 430 naming; `as_`/`to_`/`into_`; getter without `get_` | API Guidelines C-CASE/C-CONV/C-GETTER **[E]** | Rowser types |
| Common traits, `Debug` on every public type, well-behaved error and documented `Result` | C-COMMON-TRAITS/C-DEBUG/C-GOOD-ERR/C-FAILURE **[E]** | errors, handles, snapshots |
| Validate arguments; private fields; `#[non_exhaustive]` on public enums | C-VALIDATE/C-STRUCT-PRIVATE + Google **[E]** | configs and errors |
| `&[T]`/`&str`, not `&Vec<T>`/`&String`; `enum` instead of `bool` | Google Rust Style Guide **[E]** | signatures |
| Avoid `Rc`/`Arc`; prefer borrow over deep clone | Google **[E]** | hot path |
| `expect` instead of `unwrap`; `# Safety` + `// SAFETY:` | Google **[E]** | init/test/FFI |
| No glob import; one module per `use` | Google **[E]** | all |

### 2.2 Measured state (pre-P0-R4) × current state

| Rule | Pre-P0-R4 state [C] | State @ `0e3ce14` [C] |
|---|---|---|
| edition 2024 + resolver 3 | done | done (`rust/Cargo.toml`) |
| `panic = "abort"` release | done | done; per-package `opt-level=3` for hot deps (png, serde_json, base64, rquickjs-sys…) |
| `unsafe` policy | partial: `deny`/`forbid` only in the new `rowser-*`; legacy with libc `unsafe` | unchanged by P0-R4; no new `unsafe` in the lane |
| Typed errors | good in the new ones (`IsolatedContextUnavailable`, `OpenBaoError`, `LimitError`) | unchanged |
| `#[non_exhaustive]` on public enums | **absent** in the `rowser-*` | **absent** (grep 0) |
| `# Errors`/`# Panics`/`# Safety` | **zero** in the `rowser-*` | **zero** (grep 0) |
| `#[expect]` × `#[allow]` | 1 new use; 9+ legacy `#[allow]` | `allow`→`expect(reason)` conversions in 6 files (`too_many_arguments`/`dead_code` sites); 4 documented `#[allow]` remain (3× `secret.rs` from an active lane + 1× `unused_imports` where `expect` does not cross lib+test) **[C]** |
| `unwrap`/`expect` | 6 in `rowse.rs`; 147 in the `rowser-*` (includes tests) | not fully recounted; audit pending `[P]` |
| `#[must_use]` | good: 87 uses | — |
| MSRV/toolchain/rustfmt/lints | **absent** | toolchain+rustfmt+core lints **done** (P0-R4); MSRV absent; `pedantic`/`missing_docs`/`unreachable_pub`/`allow_attributes` deferred with measurement **[C]** |

### 2.3 Concrete improvements ([P] proposals, except where marked [C])

1. **Declared toolchain/MSRV**: `rust-version` in `[workspace.package]` measured as the
   lowest version the deploy accepts, not "latest"; 1.85 is the edition 2024 floor, but
   current dependencies demand more — measure with `cargo msrv`. Revisit the `1.99.1` pin
   against the MSRV decision (style research recommends declaring MSRV, not fixing 1.99).
2. **Remaining workspace lints** **[P]**: `pedantic` warn, `missing_docs` warn
   (start with `rowser-*`), `unreachable_pub` warn, `allow_attributes` deny (forces
   `#[expect(reason)]`) — enable per crate/wave, clearing per group; `restriction`
   not as a block. Already active: `correctness`/`suspicious` deny, `perf` warn,
   `await_holding_lock`/`await_holding_refcell_ref` deny, `dbg_macro`/`todo`/
   `unimplemented` deny, `unsafe_op_in_unsafe_fn` deny, `rust_2018_idioms` warn **[C]**.
3. **`#[non_exhaustive]`** on public error enums (`RaptorError`, `HuntError`,
   `LimitError`, `PackError`, `OpenBaoError`, `FlareError`, `FillError`) — they will grow.
4. **`# Errors`** on every public `fn` returning `Result`; **`# Panics`** where there is `expect`.
5. **IDs as newtypes** (`RaptorId`, `HuntId`, `TaskId`): today they are `String` in several
   places **[C]**; incremental migration at crate boundaries **[P]**.
6. **Explicit `expect` policy**: allowed in init/test with a message stating what broke,
   forbidden on the request path. With `panic = "abort"`, a loose `expect` aborts the process.
7. **`rustfmt`**: keep a single workspace config; the 100 (guide) × 160
   (measured pin) divergence is a recorded decision, not a silent failure — revisit only with new measurement.

### 2.4 Review checklist for Rowser PRs/lanes

- [ ] Is the new channel bounded, with justified capacity and drop policy + counter?
- [ ] Does a `Mutex`/`RefCell` guard never cross `.await` (clippy + review)?
- [ ] Is CPU > ~1 ms or blocking I/O in `spawn_blocking`/a dedicated thread?
- [ ] Public API: newtype where there is ambiguity, `&[T]`/`&str`, typed
      `#[non_exhaustive]` error, `# Errors`?
- [ ] Secret never in `Debug`/`Display`/log/error; `zeroize` on drop?
- [ ] Does every task have an owner (`JoinSet`/`JoinHandle`/`AbortHandle`) and a cancellation token?
- [ ] `unwrap`/`expect` only in init/test with a reason; no `panic!` on user input?
- [ ] Does a new buffer have a cap (`MAX_*`) and a typed error path instead of OOM?
- [ ] `cargo fmt --check`, `clippy -D warnings`, tests with real Chrome (`--test-threads=1`)?
- [ ] Hot path changed? Attach measurement (criterion) before/after.

## 3. Async streaming and backpressure

### 3.1 Task model **[C]** (current symbols; pre-fmt lines in the research)

```text
CDP WS reader (WsConnection)
  └─ broadcast(8192) CdpEvent { method, params: Value, session_id }   browser.rs
       ├─ CdpTabDriver pump ──► broadcast(2048) PageEvent             lib.rs
       ├─ screencast subscriber ──► mpsc UNBOUNDED ScreencastFrame    screencast.rs
       │      └─ FrameHub watch<Option<Arc<FrameData>>> (latest-only) rowser-stream (separate branch)
       ├─ Network/Console collectors ──► mpsc UNBOUNDED               network.rs, console.rs
       └─ command replies ──► oneshot per id                          browser.rs
WS writer ◄── mpsc UNBOUNDED Message                                  browser.rs
rowser-stream: out mpsc(32) ──► WS writer; input WS ──► pointer mpsc(8) + MoveSlot watch ──► CDP
relay link: out mpsc UNBOUNDED Message                                handshake.rs, link.rs
QuickJS: engine ──► mpsc UNBOUNDED ToHost; host ──► std mpsc Settle   host.rs, engine.rs
```

### 3.2 What is already good (do not inflate)

- `rowser-raptor` (**merged**): bounded submit/control, snapshot/exit `watch`,
  `JoinSet`, cancellation tree, typed `QueueFull`. Verified @ `0e3ce14`:
  `rowser-raptor/src/actor.rs:204-209` `mpsc::channel(config.queue)` + `watch::channel` **[C]**.
- `rowser-pack` (**merged**): RAII semaphores 16/32/128 with fixed order, `JoinSet`+`Barrier`,
  `CollectAll`/`FailFast`, timeout and drain **[C]**.
- `rowser-stream` (**separate branch** `rowser-stream` @ `1abf27f` + evolution not
  merged into the integration): `FrameHub` latest-only `watch` (publishing never blocks;
  a slow consumer skips intermediates), output 32 with `try_send` (frames drop, control
  does not), ordered input 8 + coalesced slot, ack 8, session `Mutex` only in a
  synchronous section **[C]**. It is not part of the `research-docs` tree @ `0e3ce14` — relay/MCP
  merge/integration behind a flag is pending (see `RESEARCH-SYNTHESIS.md`).
- Recording `sync_channel(30)` + `try_send` + counters, writer on a thread; image in
  `spawn_blocking` (`raster.rs`) **[C]**.
- Correlation with `rust-research-report.md` §2.1–2.4 **[C]**: actor per Raptor owning the
  CDP session, Pack never waits on a page, semaphores separated per resource, Hunt =
  `JoinSet`+`Barrier`, cancellation in a tree Pack→Hunt→Raptor (in the current code the
  `rowser-raptor` cancel token is its own parent→child, without `tokio-util` — a conscious
  divergence recorded in the Phase 1 note).

### 3.3 Hotspots and findings (research severity [P]; presence @0e3ce14 verified [C])

| # | Current place @0e3ce14 | Finding | Sev |
|---|---|---|---|
| 1 | `browse-cdp/src/browser.rs:351` | WS writer queue **unbounded** | P0 |
| 2 | `browser.rs:352` (8192), `:737` (4096), `lib.rs:665` (2048) | `broadcast` of events with `params: Value` | P0 |
| 3 | `browser.rs:345` | `max_message_size(512 MiB)` (+ frame size) | P1 |
| 4 | `screencast.rs:23` | frames in **unbounded** `mpsc` | P0 |
| 5 | `screencast.rs:41` | `tokio::spawn` per frame only for the ack | P1 |
| 6 | `screencast.rs:93` | `base64::decode` inline on the worker | P0 |
| 7 | `network.rs:462`, `console.rs:76` | events in **unbounded** `mpsc` | P1 |
| 8 | `browse-script/src/host.rs:115` | engine→host **unbounded** (anti-deadlock defense of the JS thread; no cap) | P1 |
| 9 | `browse-relay/src/handshake.rs:340`, `link.rs:434` | relay WS output **unbounded** | P1 |
| 10 | `rowse-stream/protocol.rs` (separate branch) | `encode_frame` copies the whole JPEG into a new `Vec` | P1 |
| 11 | `rowse-stream/server.rs` (separate branch) | `try_send` drops a frame **without a counter** | P1 |
| 12 | `browse-page/src/hitl.rs:363` | frame `base64::encode` on the Tokio worker | P0 |
| 13 | `browse-relay/src/rowse.rs` global AX cache `Mutex` | short lock ok today; no per-tab cap | P2 |
| 14 | `browser.rs` `pending: Mutex<HashMap<i64, oneshot>>` | short lock ok; abandoned `send` is cleared by timeout | P2 |

### 3.4 Channel recommendation per edge **[P]**

| Edge | Today @0e3ce14 | Recommended | Policy |
|---|---|---|---|
| CDP control events | `broadcast(8192/4096/2048)` | `broadcast(1024)` or `mpsc` per consumer with a `Lagged` counter | state → `watch`; progress → drop-oldest with a metric |
| Screencast frames (human) | unbounded `mpsc` | latest-only `watch` (or `mpsc(2)` + drop) | never block the CDP reader |
| Screencast frames (recording) | `sync_channel(30)` | keep | `try_send` + counters (already exists) |
| CDP WS writer | unbounded `mpsc` | `mpsc(64)` | `send().await` for commands; `try_send` for ack/telemetry; timeout |
| Output to the client (human stream) | `mpsc(32)` (rowse-stream) | keep 32, separate control from frame | frame: `try_send`; control: reserve or its own queue |
| Pointer input | `mpsc(8)` + `MoveSlot` | keep | move coalesced; down/up ordered |
| Frame ack | advisory `AckWindow(8)` | keep, document: audit/latency, not credit | real credit only if the chaos test requires it |
| Engine→host (QuickJS) | unbounded | keep with a byte/log cap | unbounded is a deadlock defense; cap the content |
| Extension→relay per tab | `broadcast(256)` | keep | bound already justified in `tabs.rs` |

### 3.5 Recommended pipeline **[P]**

```text
CDP screencast ──► [decode base64 in spawn_blocking] ──► FrameHub watch (latest-only)
                                                        │
WS client ◄── writer (mpsc 32; frame try_send/drop, control reserve) ◄── forwarder (ack window)
   │ ack seq
   ▼
AckWindow (AtomicU64 instead of Mutex, if hot) ──► dropped/latency metrics

input WS ──► parser ──► pointer mpsc(8) ──► pump (MoveSlot latest) ──► CDP Input.dispatch*
                    └─► key/text/ime ordered ──────────────────────► CDP Input.dispatch*

Heavy CPU: spawn_blocking ──► (optional) dedicated Rayon pool
```

### 3.6 `spawn_blocking` boundaries

- **Already covered [C]**: image in `raster.rs`; file, ffmpeg, PDF and HAR in
  `browse-capture`; host lookup and HTTP resolver in `browse-relay`; QuickJS on dedicated
  threads with a CPU slice and interrupt.
- **Add [P]**: screencast and HITL base64 above ~64 KiB; imprint cipher/hash
  > 1 MiB; any `fsync`. **Never**: `block_in_place`, `rayon` directly on the
  worker or `std::fs` without `spawn_blocking`.
- The Tokio blocking pool has a high default (hundreds of threads) **[E]**; for
  sustained CPU-bound work, a dedicated Rayon pool avoids saturating it **[P]**.

### 3.7 `select!`, cancellation and timeouts **[E]**

Only cancel-safe branches in `select!`: `mpsc::recv`, `broadcast::recv`, `watch::changed`,
`JoinSet::join_next`, `StreamExt::next`, `AsyncReadExt::read`, `AsyncWriteExt::write`.
`read_exact`, `write_all`, `Mutex::lock`, `Semaphore::acquire` and `Notify::notified`
are **not** (tokio docs; cross-checked with `rust-research-report.md` §2.3).
`biased;` only with real priority (shutdown/cancel). Timeout via
`timeout_at(deadline, fut)`, never a `sleep` race + precondition. Every task has an owner
and is aborted on drop; `JoinSet` for groups; `AbortHandle` for forwarders. When
cancelling a page operation, `Page.stopLoading` + consistent state before releasing
the Raptor **[P]**.

### 3.8 Pitfalls to forbid in review

`Arc<Mutex<T>>` as a global registry; lock across await; `unbounded_channel` for browser events; `tokio::spawn` per frame; `select!` with a non-cancel-safe branch;
racy timeout with precondition; infinite retry on 407/429; `sleep` to coordinate
instead of `Notify`/`watch`/`Barrier`.

## 4. CPU-bound parallelism

### 4.1 Where it helps × where not **[P]**

| Candidate | Load | Does order matter? | Verdict |
|---|---|---|---|
| JPEG crop/encode, PNG decode/stitch, image diff | medium/high per frame | per frame, not between frames | **yes**: `par_chunks` of scanlines/tiles inside the existing `spawn_blocking` |
| Hash/sha256, imprint ChaCha20 | high on MBs | no | **yes** if > 1 MiB; today it fits in `spawn_blocking` |
| AX pruning/serialization, token estimate, corpus | medium | preserve tree order | **maybe**: measure 5k nodes first |
| Tokenizer/benchmark corpus | high in batch | no | **yes** in test tooling |
| Clone soak / batch crypto in tests | high | no | **yes** in heavy tests |
| CDP dispatch, input, frame send/ack | low per item, I/O | **yes** | **no**: order and latency rule |
| QuickJS | stateful CPU | yes | **no**: it already has its own thread + interrupt per slice |

### 4.2 Granularity **[E/P]**

A job too small is dominated by overhead: group with `par_chunks`/`par_chunks_mut` instead of
`par_iter` per element **[E]** (Dantalion). Chunk aligned to L1/L2 and contiguous access:
for image `[u8]`, chunks per row of tiles; for `[u64]`, ~L2/
`size_of::<u64>()` **[E]**. Practical threshold: only parallelize when the sequential
function exceeds ~100 µs–1 ms per item and there are ≥ 4 items **[P]** (estimate to be
measured). Imbalance: sort by weight before `par_iter` or use recursive `join` **[E]**.

### 4.3 Rayon × `spawn_blocking` **[P]**

From `async`: `tokio::task::spawn_blocking(move || pool.install(|| par_work())).await`;
never `par_iter` directly on the worker. Dedicated `ThreadPoolBuilder` pool (do not compete
with Tokio I/O nor with the blocking pool); size = physical cores for image/hash.
A CPU-job `Semaphore` limits queue and memory; the current `PackLimits` limits
Raptor/context/CDP, **not** CPU — add `max_cpu_jobs` if Rayon enters.
Integration: the perception executor receives an `Arc<CpuPool>` and a `MemoryReservation`;
the Raptor actor does not wait for CPU without timeout/cancellation.

### 4.4 `crossbeam`/`flume` when they are worth it **[P]**

- `crossbeam-channel`: blocking writer thread (MJPEG recording) that needs MPMC
  or synchronous `select!`; today `std::sync::mpsc::sync_channel(30)` suffices **[C]**.
- `flume`: async+sync bridge on the same channel; only when that mixture appears.
- `crossbeam::queue::ArrayQueue`: fixed MPMC buffer without async; buffer reuse, not
  browser events.

### 4.5 Suggested measurement (criterion, `benches/`) — gate to adopt **[P]**

| Bench | Input | Metric | Criterion to adopt Rayon |
|---|---|---|---|
| `base64_decode` | 15 KB and 100 KB | ns/op, alloc | gain > 1.3× median, without worse p95 |
| `jpeg_crop_encode` | 320×120 and 1280×720 | ms/op | > 1.3× |
| `ax_prune` | 5k nodes | ms/op | > 1.3× |
| `imprint_encrypt` | 1 MB and 8 MB | ms/op | > 1.3× |
| `frame_encode` | 100 KB × 1000 | alloc/bytes | at least 1 copy less |

## 5. Memory and zero-copy

### 5.1 State **[C]**

| Data | Representation | Comment |
|---|---|---|
| Screencast frame | `Arc<Vec<u8>>` | O(1) clone, immutable: good |
| Recording frames | `Arc<Vec<u8>>` + `sync_channel(30)` | bounded + counters: good |
| CDP event | `serde_json::Value` cloned per broadcast | multiplies memory per subscriber |
| Frame to the client | new `Vec<u8>` (header+jpeg copied) in `rowse-stream` | 1 copy per frame |
| AX | `String`/`Value` per node, per-tab cache | no `MAX_AX_BYTES` per tab |
| Imprint | variable base64 envelope | 8 MiB/10k entry caps exist |
| QuickJS | own heap, 64 MiB limit, 1 MiB stack | good |
| Relay HTTP body | `bytes::Bytes` | `bytes` is already a relay dep |

### 5.2 Low risk (P0/P1) **[P]**

1. Keep `Arc<Vec<u8>>` for immutable JPEG; `Bytes` only where there is slicing without a copy.
2. Cap the `broadcast` and count `Lagged`; **drop counter** in the stream `try_send`.
3. Avoid the intermediate `Vec`: `base64::encode_slice`/`decode_slice` into a
   pre-allocated buffer; `serde_json::to_vec` directly into the final buffer.
4. **`BytesMut` with a reserved prefix**: decode the JPEG after `4 + header_len`,
   fill the header in place and freeze to `Bytes` (eliminates the `encode_frame` copy).
   `Cow<'a, T>` only in parsers/config, not on the frame path.

### 5.3 Medium term **[P]**

- `CdpEvent.params` as `Bytes` (raw JSON) or separate small events (control)
  from large ones (frame/network body); `Bytes` makes payload fan-out O(1).
- Reusable buffer pool (`Vec<u8>`/`BytesMut`) per session with a cap and return on drop.
- `MemoryPool` with RAII reserve per Hunt/Raptor (DataFusion model, `rust-research-report.md`
  §2.5), integrated into `PackLimits`.
- `MAX_AX_BYTES`/`MAX_AX_NODES` per snapshot and per tab.

### 5.4 Caps and quotas (review) **[C/P]**

| Cap | Value today | Assessment |
|---|---|---|
| CDP / driver `broadcast` | 8192, 4096 / 2048 | **too high** if it carries a frame; reduce or separate by type |
| Stream output / `ACK_WINDOW` / recording | 32 / 8 / 30 | ok (ack is advisory) |
| `MAX_IMPRINT_BYTES`/entries | 8 MiB / 10k | ok; validate with a real corpus |
| AX `max_tokens` | 20k (arg) | missing an independent byte cap |
| QuickJS / HTTP body / `EVENT_BUFFER` | 64 MiB / 16 MiB / 256 | ok |
| CDP WS message | 512 MiB | **reduce** to what is needed (real maximum screenshot) |

### 5.5 Soak and profiling **[P]**

RSS baseline per Raptor with N=1,8,32 contexts; slope in a 1 h soak, fds
(`/proc/self/fd`), tasks (empty `JoinSet`), zombies and `Target.getTargets` at baseline.
`dhat`/`heaptrack` in a feature test, allocator stats in production, byte counters
per channel. Proposed acceptance: RSS flat ±5% in the soak, zero unbounded growing,
`dropped` observable.

### 5.6 WASM/JS/QuickJS **[C/P]**

QuickJS already has a heap/stack limit and interrupt per slice **[C]**: image buffers
do not enter the JS heap (they would double memory and break the limit). WASM does not exist today; if it
enters, linear memory with an explicit cap and a separate budget **[P]**.

## 6. Audit/application checklist (P0/P1/P2) **[P]**

| ID | Item | Evidence | Acceptance |
|---|---|---|---|
| P0-1 | Bounded WS writer in CDP | `browser.rs` writer | slow-writer test: RSS flat, command with timeout |
| P0-2 | Screencast bounded/latest-only + ack without spawn per frame | `screencast.rs` | 2 min of animation without a consumer: RSS flat, `dropped>0` |
| P0-3 | Screencast and HITL base64/JPEG in `spawn_blocking` | `screencast.rs`, `hitl.rs` | CDP command p95 latency without regression |
| P0-4 | Reduce `broadcast`/`max_message_size` and count `Lagged` | `browser.rs`, `lib.rs` | worst case per event type documented |
| P0-5 | Drop counters in the stream + documented ack | `rowse-stream` (separate branch) | `dropped/coalesced` in the status event |
| P0-6 | Audit remaining unbounded channels (`network`, `console`, `script host`, `link`) | §3.3 #7–9 | each channel: bound + policy or documented reason |
| P1-1 | `bytes::Bytes`/`BytesMut` on the frame path | `rowse-stream/protocol.rs` | `frame_encode` bench: 1 copy less |
| P1-2 | Remaining lints + MSRV (+ revisited toolchain) | §2.3 | `cargo fmt --check`, `clippy -D warnings` green per wave |
| P1-3 | `#[non_exhaustive]` + `# Errors` + `expect` policy | §2.3 | `cargo doc` without warning; production `unwrap` grep drops |
| P1-4 | Dedicated Rayon pool for image (if the bench approves) | §4.5 | ≥1.3× median, without worse p95 |
| P1-5 | AX caps per tab/snapshot (`MAX_AX_BYTES`) | `rowse.rs` AX | typed error on overflow |
| P1-6 | RAII memory pool per Hunt/Raptor | §5.3 | reserve released on drop; overflow test |
| P2-1 | `crossbeam`/`flume` only with an MPMC/bridge need | §4.4 | ADR with a concrete case |
| P2-2 | Reconnection with rotating ticket + per-lease metrics | stream ADR-3 | chaos test: no duplicated frame |
| P2-3 | `loom`/`proptest` of the stream state machine | `rowse-stream/src/state.rs` | model without deadlock |
| P2-4 | Criterion baselines in CI | §4.5 | per-PR trend |

**Already good (do not inflate)**: actor per Raptor with a bounded queue and `watch`; Pack
RAII semaphores; bounded recording with counters; image `spawn_blocking`;
`Arc<Vec<u8>>` for JPEG; imprint and QuickJS caps; `panic = "abort"` +
per-package `opt-level` for hot deps; absence of `unsafe` in the new crates.

## 7. Consolidation with the other research

The original research proposal was a single Rust architecture note; this consolidation
realizes it in four files without editing the existing ones:

```text
docs/rowser/RUST-ENGINES.md ........... engines/FFI/headless (sibling note)
docs/rowser/RUST-STYLE-STREAMING.md ... this file: style, channels, CPU, memory
docs/rowser/RESEARCH-SYNTHESIS.md ..... cross of the 4 research notes + ADRs + real status
docs/rowser/RESEARCH-ACTIONS.md ....... actionable backlog (RA-* IDs)
```

Short ADRs proposed in the style/streaming research (status `proposed` until the
operator/orchestrator accepts them; see `RESEARCH-SYNTHESIS.md` for the state):

- **ADR-7 — Channel policy**: bounded browser-event edge; `watch` state,
  `broadcast` only for small fan-out, `mpsc` commands; drop policy + counter mandatory.
- **ADR-8 — Payload representation**: `Arc<Vec<u8>>` for immutable frames; `Bytes`
  where there is slicing; `Value` only for small events.
- **ADR-9 — CPU boundary**: `spawn_blocking` always; Rayon only with bench ≥1.3× and a dedicated pool.
- **ADR-10 — Toolchain and lints**: declared MSRV, single rustfmt, workspace lints per wave.
- **ADR-11 — Memory as a resource**: RAII reserves per Hunt/Raptor + per-structure caps.
- **ADR-12 — Stream ack/backpressure**: ack is audit/latency; real credit only
  if the chaos test requires it.

Cross-reference: `rust-research-report.md` provides toolchain/lints, actors/cancellation and
memory pool; `rust-engines-research.md` decides engine and FFI; `stream-research.md`
fixes transport and HumanControl states. This note adds the mechanical layer
(channels, CPU, buffers).

## 8. Sources

All accessed on **2026-12-15**. [E] external · [C] local code.

| Source | URL / path | Use |
|---|---|---|
| Rust Style Guide | https://doc.rust-lang.org/style-guide/ | formatting/doc [E] |
| Rust API Guidelines + checklist | https://rust-lang.github.io/api-guidelines/ · /checklist.html | C-* [E] |
| Google Rust Style Guide | https://google.github.io/styleguide/rustguide.html | naming/borrow/expect [E] |
| Tokio Streams | https://tokio.rs/tokio/tutorial/streams | Stream/adapters/pin [E] |
| OneUptime Tokio runtime | https://oneuptime.com/blog/post/2026-02-01-rust-tokio-async-runtime/view | practical article, not official [E] |
| Biriukov Tokio I/O | https://biriukov.dev/docs/async-rust-tokio-io/1-async-rust-with-tokio-io-streams-backpressure-concurrency-and-ergonomics/ | backpressure/cancellation [E] |
| Rayon / crossbeam / flume / bytes | https://docs.rs/rayon/ · https://docs.rs/crossbeam/ · https://docs.rs/flume/ · https://docs.rs/bytes/ | versions/MSRV to check [E] |
| Dantalion concurrency | https://dantalion.nl/2026/10/08/rust-concurrency-and-parallelism.html | chunking/cache [E] |
| tokio-tungstenite / hyper | https://docs.rs/tokio-tungstenite/ · https://docs.rs/hyper/ | cancel safety [E] |
| Rust Blog releases | https://blog.rust-lang.org/ | 1.100.1 (2026-11-27), 1.99.x [E] |
| Rust 1.85/2024 | https://blog.rust-lang.org/2025/02/20/Rust-1.85.0/ | edition 2024 since 1.85 [E] |
| Rowser code | `rust/crates/*` @ `0e3ce14` (current lines in §1.3/§3.3) | [C] |
| Rowser docs | `docs/rowser/{ARCHITECTURE,SECURITY,INTEGRATION,ROADMAP,RUST-ENGINES}.md` | local contract [C] |
| Sibling notes | `rust-research-report.md`, `rust-engines-research.md`, `stream-research.md` | cross-check [C] |

Limitations: no `rustc`/`cargo` in this consolidation lane, nothing was compiled,
measured or benchmarked; capacities and gains are **[P]** to validate with criterion and
soak. MSRV of the ecosystem crates was not checked individually; the `unwrap` count includes tests.
