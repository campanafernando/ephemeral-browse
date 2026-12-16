# Rowser — extreme performance, memory layout and low level in Rust

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> **`research2-docs` consolidation (2026-12-15).** Full copy/adaptation of the note from research lane `rust-perf-lowlevel-research` (`rust-perf-lowlevel-research.md`, 343 useful lines + sibling report), preserving sources/URLs/dates, tables, `[E]/[C]/[P]` markers, code findings @ `6610597`, PF-P0/P1/P2 recommendations, do-not and risks/limitations. Executable backlog: [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) §6 (`PF-*` IDs); synthesis: [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md) §1A. No new bench was run in this consolidation; no PF-* item is applied.

> Research lane `rust-perf-lowlevel-research`, 2026-12-15. Research/documentation only:
> no repo, vault, code, live browser, relay, OpenBao or panel was touched; no browser MCP
> was used. Code read: worktree `/tmp/opencode/rowser-integration` @ `6610597` (lines may
> diverge from docs written at earlier SHAs). Docs read: `PHASE-HANDOFF.md`,
> `ADDENDUM-browser-x-brand.md` §7/7.1/7.2, `stream-research.md`, `rust-research-report.md`,
> `rust-style-streaming-research.md`, `rust-engines-research.md` and
> `docs/rowser/{ARCHITECTURE,RUST-STYLE-STREAMING,RUST-ENGINES,RESEARCH-SYNTHESIS,RESEARCH-ACTIONS,INTEGRATION,HUMAN-CONTROL}.md`.
> Public sources accessed on **2026-12-15** (table in §9). Markers: **[E]** evidence/measurement
> from an external source read · **[C]** local Rowser code/doc read · **[P]** proposal/estimate
> of this note (not a fact nor a measurement). No new benchmark was run in this lane.

## 1. Executive summary and criteria

1. **The measured bottleneck is not Rust: it is Chrome and the compositor.** Capture via `captureScreenshot`
   has a floor of ~46 ms (p50 46.35 ms; p95 52.97 ms for 320×120) and a
   `Input.dispatchMouseEvent` round trip of p50 16.64 ms/p95 18.48 ms on loopback **[E: stream-research §1.2]**.
   HumanControl E2E measured input→paint p95 of 54–71 ms against a 250 ms gate **[C:
   HUMAN-CONTROL.md §12]**. Nanosecond JSON optimization does not move that p99; queue,
   coalescing, allocator and capture do.
2. **The release build is already on the "fast" side of the perf book**: `lto = true` (fat),
   `codegen-units = 1`, `panic = "abort"`, `strip = true` (`rust/Cargo.toml:44-49`) **[C]**, which are
   exactly the recommended speed levers **[E: perf-book/build-configuration]**.
   But workspace crates compile with `opt-level = "z"`, and only hot deps have `3`
   (`Cargo.toml:50-78`) **[C]**; the perf book itself says `"z"` "may also reduce runtime speed"
   **[E]**. That is a cheap experiment, not a certainty.
3. **The frame path has a known and measurable copy chain** [C]:
   `Message::Text → text.to_string()` (`browse-cdp/src/browser.rs:425-432`) →
   `serde_json::Value` (allocates the base64 string) → `params.cloned()` (`browser.rs:452-457`) →
   base64 decode → `encode_frame` copying the whole JPEG (`rowser-stream/src/protocol.rs:108-115`).
   Two to four payload copies per frame are removable without `unsafe`.
4. **`broadcast` of `CdpEvent { params: Value }` clones the payload per subscriber** **[C:
   browser.rs:444-463 + tokio broadcast semantics]**; with screencast, network, console and the tab
   pump, a large frame is copied several times before any decode. `Arc<Value>`/`Bytes` is the
   O(1) fan-out cut.
5. **`Arc<Vec<u8>>` for immutable JPEG is the right choice and is already used** (`ScreencastFrame.jpeg`,
   `rowse_stream::FrameData`, recording) **[C: driver.rs:872-873, server.rs:49-58]**; `bytes` only
   exists in the relay for HTTP bodies (`serve.rs:14`) **[C]**. Do not swap by inertia: `Bytes` wins
   where there is slicing.
6. **`std::simd` is still nightly in 2026**: std 1.100.1 (2026-11-25) still marks
   `portable_simd` as experimental (issue #86656) **[E]**; on the repo pin 1.99.1 **[C]** it is also
   not stable. Stable SIMD = `std::arch` with unsafe or existing crates.
7. **`base64`, `png` and `sha2` already do SIMD when available**: base64 has `Simd` engines
   (AVX2/NEON with runtime detection; docs.rs documents 0.23.1, the workspace uses 0.22.1) **[E:
   docs.rs/base64][C: Cargo.lock:66-74]**, the profile already gives `opt-level = 3` to
   `png/fdeflate/simd-adler32/crc32fast/base64/serde_json` **[C]**, and `sha2` uses SHA-NI/aarch64-sha2
   **[E: docs.rs/sha2]**. Custom SIMD at those points is waste until a profile proves otherwise.
8. **io_uring is not the path now**: the `io_uring_*` syscalls are blocked by the default seccomp
   of Docker and containerd/Kubernetes' `RuntimeDefault` **[E: docs.docker.com/engine/security/seccomp]**,
   and `tokio-uring` (0.5.0, 2024-05), `monoio` (0.2.4, 2024-08) and `glommio` (0.9.0, 2024-03) have been
   stalled for ~2–3 years **[E: crates.io]**. The relay is dominated by WS/CDP/PTY, not by disk IOPS.
9. **The biggest memory consumer is Chrome, not Rust**: each Raptor is its own Chromium
   process **[C: ARCHITECTURE.md §1]**. The relay global allocator changes the latency/tail of the Rust
   process, not the Raptor RSS; measure both separately.
10. **Front rule: measure before swapping.** No allocator, `unsafe`, SIMD, arena,
    shm or io_uring change enters without a before/after bench and numeric acceptance (panel in §7). What does not pass
    closes as "do not do" with the table attached.

### 1.1 Decision criteria

| Criterion | What it requires | Weight |
|---|---|---|
| p99/tail latency | p99 improvement on the target (frame/input/CDP/AX) **without** worsening p95; histogram with N and CI, not mean | gate |
| Real zero-copy | copy(ies) eliminated proven by byte/allocation counts (dhat), not by aesthetics | gate |
| Footprint | RSS and fds flat in the soak (±5% proposed); no unbounded; caps justified by worst case | gate |
| Security/unsafe | new `unsafe` only with `# Safety`/`// SAFETY:`, Miri/fuzz where pure, and an exhausted reason (no safe alternative) | gate |
| Portability | compiles on x86_64 and aarch64 Linux; runtime detection; scalar fallback | gate |
| Maintenance/supply | active crate, compatible license (MIT/Apache/BSD), 1 maintainer ok if auditable; no new dep out of enthusiasm | tie-break |
| Effort | S/M/L; S only enters now if the gain is measured or trivially removable | tie-break |

## 2. Profiling and benchmarking methodology

### 2.1 What to measure, per surface

| Surface | Primary metric | Instrumentation | Care |
|---|---|---|---|
| Screencast frame | sojourn per stage: Chrome→broadcast→slot→forwarder→WS queue→write→client ack | monotonic `Instant` per stage + histogram; `StreamStats` already counts produced/delivered/coalesced/dropped **[C]** | measure from event arrival (t0), not from processing start (coordinated omission) **[E: Gil Tene, "How NOT to Measure Latency"]** |
| HumanControl input | WS text→map→pump→`Input.dispatch*`→CDP reply→(paint) | timestamps per step; N≥1000 moves for p99 | E2E p95 is already 54–71 ms **[C]**; p99 needs a larger sample |
| CDP command | `send()`→`oneshot` reply per method | wrapper in `Cdp::send` with a histogram per method | include `captureScreenshot` separately: the compositor floor dominates **[E]** |
| AX snapshot | start→end; raw/retained nodes; bytes; estimated tokens | current `ax_snapshot` stats **[C: rowse.rs:681-730]** | compare the same page/fixture; Chrome AXTree is dynamic |
| Memory | RSS (`/proc/self/status` VmRSS, `smaps_rollup`), peak, fds (`/proc/self/fd`), threads (`/proc/self/task`) | 100 ms polling in the soak; per Chrome process via cgroup `memory.current` | Rust vs Chrome separately |
| CPU throttling | cgroup v2 `cpu.stat`: `nr_throttled`, `throttled_usec` **[E: docs.kernel.org/admin-guide/cgroup-v2.html]** | read before/after each run | an 8 CPU container with a 100 ms quota can create a p99 of tens of ms |

### 2.2 Tools (2026 state)

- **criterion 0.8.2** (2026-02-04) **[E: crates.io]**: good for micro comparison with regression;
  it measures **batches** and reports mean/median/stddev/MAD with bootstrap CI, **not p99** **[E: criterion
  book, Analysis Process]**. Use for `encode_frame`, base64 decode, `ax_prune`, sha256.
- **divan 0.1.21** (2025-04-10) and **iai-callgrind 0.16.2** (2026-12-04) **[E: crates.io]**: iai
  measures instructions/cycles via Valgrind, low variance, ideal for CI and noisy machines.
- **hdrhistogram 7.6.0** (2026-07-18) **[E: crates.io]**: high-range histogram for p99/p999;
  a no-dep alternative is an own logarithmic histogram with fixed buckets.
- **dhat-rs 0.3.3**: in-process allocation profiling (bytes and blocks per site) **[E:
  perf-book/heap-allocations recommends DHAT]**. `heaptrack`/Valgrind require LD_PRELOAD/external execution.
- **perf**: `perf_event_open` is blocked by Docker's default seccomp **[E: Docker seccomp docs]**;
  run it on the host or with a profile that allows `perf_event_open`/`CAP_PERFMON`, never depend on it
  inside the container.
- **pprof 0.15.0 / flamegraph 0.6.15** **[E: crates.io]** for sampling in Rust; alternative
  `tracing` spans + tokio-console for async.

### 2.3 Measurement rules (anti "benchmark theater")

1. **Release always** (`--release`); debug only for logic. Perf book: 10–100× speedups are common between dev and release **[E]**.
2. **Same machine, same binary, same fixture**; never compare a number from another lane or host.
3. **Pin CPU** (`taskset -c` or cgroup cpuset) and run with the container quiet; record `cpu.stat`.
4. **Warmup** before measuring (criterion already does **[E]**); warm code and allocator caches.
5. **Distribution, not mean**: report p50/p95/p99/p999, N, min, max and outliers; mean alone is forbidden for a decision.
6. **Enough N**: p99 needs ≥100 samples in the bucket and ideally ≥1,000 events; <100 is an anecdote.
7. **Avoid the 1-frame benchmark**: micro is ok for a pure function; for the pipeline, run ≥30 s/≥1,000 frames.
8. **Distinct real synthetic frames**: an animated fixture is the worst case for bandwidth; a text page is the best; report both **[E: stream-research §1.2]**.
9. **Measure allocation alongside**: time without allocation hides the malloc cost in p99.
10. **Do not optimize a path <5% of the total**: attach the profile showing the fraction before any swap.

## 3. Allocation and layout

### 3.1 Global allocator in the multi-process/multi-thread context

- Today: the system allocator (glibc malloc on Linux) via std, without `#[global_allocator]` in the workspace **[C: empty grep in `rust/crates`]**.
- Candidates **[E: crates.io, 2026-12-15]**: `mimalloc 0.1.52` (MIT, 2026-05-22), `tikv-jemallocator 0.8.0` (MIT/Apache-2.0, 2026-12-06), `jemallocator 0.5.4` (2023-07-27, stalled). The perf book documents the first two **[E]**.
- **What the global allocator does NOT solve**: each Raptor is a separate Chromium process with Chrome's own allocator **[C: ARCHITECTURE.md §1]**. Swapping the relay allocator does not reduce Chrome RSS; it only affects the Rust process (relay, stream, vault, pack) and the QuickJS threads.
- **Where it may help**: the relay allocates a lot per CDP event (`serde_json::Value` tree + `String` per field) and has multiple tasks on 8 CPUs; allocators with per-thread tcache/free-list reduce arena contention and p99 jitter. jemalloc also has configurable purge/THP, which may **increase** RSS if misconfigured **[E: perf-book/build-configuration]**.
- **Acceptance [P]**: input/frame p99 −10% or RSS −10% with equal throughput; otherwise keep glibc. Test mimalloc first (MIT, drop-in, cross-platform) and only then jemalloc (more knobs, bigger binary).
- **Care**: `panic = "abort"` (`Cargo.toml:49`) **[C]**: an allocation failure/abort does not become a `JoinError`; memory caps remain the defense.

### 3.2 Arenas (bumpalo)

`bumpalo 3.20.4` (MIT/Apache-2.0) is bump allocation for phase-scoped allocation, without individual `Drop`; the `Allocator` API in std is nightly, but there is `allocator-api2` for compatible collections on stable **[E: docs.rs/bumpalo]**.

- **Real fit in Rowser**: parsing an AX snapshot produces a transient `Value` tree + role/name/state Strings. An arena per snapshot would cut thousands of frees, but `serde_json` does not accept a custom allocator on stable **[E: bumpalo docs + allocator_api nightly]**, and `AxNode`s must survive the parse (per-tab cache) **[C: rowse.rs:883-912]**. That is: the arena is a bad fit for the AX cache; it would only make sense if the parse were fully transient (e.g. token estimate, `find` filter).
- **Where it fits without forcing**: per-frame/parse buffers with short-lived ownership (e.g. building the point list of a drag, `ax_depths` adjacency), or test tooling. Measure first.
- **Cost/portability**: bumpalo is `!Sync` (needs one Bump per thread/`bumpalo-herd`) **[E: docs.rs/bumpalo]**; it adds a dep and a new lifetime model. P2, only with a bench.

### 3.3 SmallVec/ArrayVec/CompactString

`smallvec 1.16.6` stable (2.0.0-rc.2), `arrayvec 0.7.9`, `compact_str 0.10.0` **[E: crates.io]**. The Rowser lockfile already brings `smallvec 1.16.5` transitively **[C: rust/Cargo.lock:1767-1768]**, so adopting it may not add a new crate. The perf book warns: `SmallVec` reduces allocations but is slightly slower on normal operations (checks heap vs inline) and may grow the type; bench mandatory **[E]**.

Candidate hotspots **[C]**:

| Place | Today | Proposal | Hypothetical gain |
|---|---|---|---|
| `rowse.rs:549-565` `ax_state` | `Vec<String>` with `name.to_string()` of static flags | `SmallVec<[&'static str; 4]>` (the flags are `&'static str`) | zero alloc per stateful node |
| `rowse.rs:545-547` `ax_text` | `String` per field | `&str` borrowed from the `Value` + truncate only on output | fewer copies in the parse |
| `coords.rs:81-96` `interpolate_points` | `Vec<(f64,f64)>` per flush | `SmallVec<[(f64,f64); 16]>` or a reused buffer | 1 alloc per drag flush |
| `rowser-stream/server.rs:824-832` `points` | `Vec<TouchPoint>` | `SmallVec<[TouchPoint; 2]>` | 1 alloc per touch event |
| `browse-cdp/lib.rs:232` `tree_ids` | `HashSet<String>` | `HashSet<u64>`/FxHash if ids are numeric | cheaper hash |

### 3.4 SoA/AoS, cache lines, MaybeUninit

- **SoA vs AoS** **[P]**: AX arrives as an AoS of `Value` and is walked 3× (`ax_depths`, `ax_value_text_nodes`, filter). A SoA stage (index arrays, role `&str`, name range, flags) in a single `Vec` would improve locality and avoid a `Vec` per node in `children()` (`rowse.rs:585-591`). The size is modest (5k nodes); measure `ax_prune` first.
- **Cache lines/false sharing** **[E: Nomicon/other-reprs `repr(align)`]**: `StreamStats` has 21 `AtomicU64` (~168 B, 3 lines) updated by different tasks; `#[repr(align(64))]`/padding per producer is possible, but each update is ~ns against 16–46 ms of CDP/capture **[E/C]**. **Not justified today**; measure only with `perf c2c` (on the host).
- **MaybeUninit** **[E: Nomicon/uninitialized]**: useful to reuse capacity without zeroing (e.g. read into `spare_capacity_mut`). The current frame path uses `Vec::with_capacity` + `extend_from_slice` **[C: protocol.rs:110-114]**, which already writes without zeroing. Do not introduce `unsafe`/MaybeUninit without a bench showing zeroing as a cost.
- **Large types**: `AxNode` carries `bounds: Option<Value>` (heap map) **[C: rowse.rs:527-535]**; a 32 B `Rect { x, y, w, h }` would avoid one map per node and is serializable at the end. `FrameHeader.kind: String = "frame"` allocates per frame **[C: protocol.rs:91-106]**; a unit `FrameKind` enum solves it without heap.

### 3.5 Hashers and serde_json

- `FxHash` (`rustc-hash 2.1.4`) is great for short/integer keys; `AHash` (`ahash 0.8.17`) uses AES when available **[E: perf-book/hashing]**. Rule: FxHash only for trusted internal keys (numeric ids, indexes); keep a quality hasher in maps indexed by page content (HashDoS).
- Hot maps today are small and control-only: `Pending` by i64 id (`browser.rs:353`), AX node index (`rowse.rs:578,617`), AX ref caches (`rowse.rs:883-895`) **[C]**. Swapping to FxHash is P3 until the profile shows hash at the top.
- `serde_json 1.0.157` **[E]** already has `opt-level = 3` in the profile **[C]**. For control events (`Value`) it is acceptable; for a large frame payload, the cost is parsing/copying the base64 string (§4).

### 3.6 LTO/codegen-units and `opt-level`

Workspace `[profile.release]`: `opt-level="z"`, `lto=true`, `codegen-units=1`, `strip=true`, `panic="abort"`; `png/fdeflate/miniz_oxide/flate2/simd-adler32/crc32fast/serde_json/base64/rquickjs-sys` at `opt-level=3` **[C: Cargo.toml:44-78]**.

- LTO fat + codegen-units 1 maximize speed **[E: perf-book]**; already done.
- `"z"` optimizes size and may cost speed; `"s"` allows more inlining and vectorization **[E: perf-book]**.
- **P1 experiment**: `opt-level = 3` (or `"s"`) per package for `browse-cdp`, `rowser-stream`, `browse-core`, `browse-relay`; measure criterion + binary size. Acceptance: ≥1.1× median on the named benches, no worse p95, binary ≤+10%.

## 4. Real zero-copy, FFI and IPC

### 4.1 Frame copy chain (measured by reading, not by a profiler)

| # | Stage | Code | What happens | Removable? |
|---|---|---|---|---|
| 1 | WS read → text | `browser.rs:425-427` | `Message::Text(Utf8Bytes) → text.to_string()`: copy of the whole base64 payload | **yes**, parse `&text` (Utf8Bytes deref `str`) |
| 2 | JSON parse | `browser.rs:431` | `serde_json::from_str::<Value>` allocates map + base64 `String` | partial: typed envelope/`RawValue` avoids the map, not the string |
| 3 | fan-out | `browser.rs:452-461` | `params: value.get("params").cloned()` and then a clone per `broadcast` subscriber | **yes**: `value` is owned (`remove`/`take`) and `params: Arc<Value>` makes fan-out O(1) |
| 4 | base64 decode | `screencast.rs:41-65` | decode allocates the JPEG `Vec` | inherent to CDP (text); `decode_slice` into a pre-allocated buffer avoids reallocation |
| 5 | header+JPEG | `rowse-stream/protocol.rs:108-115` | `Vec::with_capacity(4+h+j)` + 3 `extend_from_slice` = full copy of the JPEG | **yes**: `BytesMut` with a reserved prefix, decode the JPEG after the header, fill the header in place, `freeze` |
| 6 | WS queue → socket | `server.rs:543` `Message::Binary(bytes.into())` | `Vec<u8> → bytes::Bytes` is O(1) **[E: docs.rs/bytes]**, write copies to the kernel | inherent |

Conclusion **[P]**: removing #1 and #3 is cheap and safe; #5 is a second removable copy with `BytesMut`. #4 is inherent to the CDP protocol (textual base64) while Chrome is the producer.

### 4.2 bytes/BytesMut/Bytes

- `Bytes` = cheap, sliceable clone of the same memory; `BytesMut` = single mutable buffer **[E: docs.rs/bytes 1.12.2]**.
- In Rowser, `bytes` is a dependency **of the relay only**, for HTTP bodies (`serve.rs:14,353-354,535`) **[C]**; the frame path uses `Arc<Vec<u8>>` **[C: server.rs:49-58]**.
- Rule: `Arc<Vec<u8>>` for immutable JPEG without slicing; `Bytes` when there is a slice/view (crop, header prefix, HAR/body) or broadcast fan-out. Do not convert everything.
- `bytes 1.12.2` in the ecosystem (2026-11-17); the workspace uses 1.12.1 in the lockfile **[C: rust-style-streaming §1.3]**.

### 4.3 zerocopy/rkyv/memmap2

- `zerocopy 0.8.66` (BSD-2/Apache/MIT): `FromBytes/IntoBytes/TryFromBytes` conversions, endianness and alignment checked at compile time; maintained by Google, tested with Miri/Kani **[E: docs.rs/zerocopy]**.
  - **Plausible use [P]**: fixed binary frame header (magic/flags/seq/ts/crop/viewport) instead of the JSON `FrameHeader`; read/write protocol big-endian integers; parsing fixed MKV/HAR structures.
  - **Not worth it now**: the JSON header is ~200 B against a ~100 KB JPEG (0.2%); the gain only appears if the profile shows header serialization/deserialization.
- `rkyv 0.8.18` (MIT) = zero-copy deserialization of archived data **[E: rkyv.org]**.
  - **Plausible use [P]**: large immutable indices/artifacts on disk (recording index, HAR, golden AX fixtures) with `memmap2 0.9.12` (MIT/Apache) **[E: docs.rs/memmap2]**.
  - **Not worth it on the frame path**: imprint is encrypted (zero-copy does not cross decryption), MJPEG recording is sequential, and rkyv adds format/validation/unsafe to the pipeline. P2 with a concrete case.
- `memmap2` on a file that can be truncated is potential UB (SIGBUS on an unmapped page); only for immutable artifacts and with an error fallback **[P]**.

### 4.4 base64/JPEG pipeline

- Chrome's base64 is mandatory (CDP text) **[C]**; `base64` has `Simd` AVX2/NEON engines (0.23.1 documented; the workspace pins 0.22.1) **[E: docs.rs/base64][C: Cargo.lock:66-74]**. The threshold `BASE64_BLOCKING_THRESHOLD = 128 KiB` was measured with the ignored test `measure_base64_decode` **[C: screencast.rs:33-37,434-462]**; keep it.
- `hitl.rs:363` still does `STANDARD.encode(&image.bytes)` on the Tokio worker **[C]**; for large frames that is CPU on the async thread (RA-STREAM-03 reported as applied, but the HITL encode remains inline). Proposal: encode in `spawn_blocking` above the same threshold and/or `encode_slice` into a pre-allocated `String`.
- `encode_frame` (§4.1 #5) and the stream crop `base64` (`server.rs:152`, inline, without a threshold) are the next cuts.

### 4.5 FFI

- Today there is no C++ FFI on the hot path: CDP is WebSocket, PTY is libc, QuickJS is FFI via `rquickjs` **[C]**.
- `libc` is already used (`browse-cdp/Cargo.toml`, relay) **[C]**; `bindgen` is not needed until a new C header exists.
- `cxx::bridge` is Phase 6 and depends on P6-03; do **not** introduce FFI/CEF before the gate **[C: PHASE-HANDOFF, ARCHITECTURE §4]**.
- QuickJS: the JS↔host bridge carries JSON (`Value`) **[C: host.rs/engine.rs]**, one serialization per operation; it is script cost, not frame cost. Heap cap 64 MiB/stack 1 MiB already exists **[C: engine.rs:21-22]**.

### 4.6 shm/memfd/rtrb and IPC

- `memfd_create` **is allowed** in the default seccomp profiles of Docker and containerd **[E: Docker seccomp docs]**. `rtrb 0.4.1` is a **SPSC** wait-free ring buffer, fixed capacity, no allocation after creation **[E: docs.rs/rtrb]**.
- **Where it does NOT apply today [P]**: the heaviest boundary is Chrome→relay, and Chrome does not expose the pixel buffer to us in shm; only CDP/base64. Shm between Raptors or between relay and human client does not exist: the client is an external browser over loopback WS. Swapping `watch`/`mpsc` for `rtrb` inside the same process removes no copy (the payload is already `Arc`).
- **Trigger to revisit**: Phase 6 (own engine with `//content`) or a separate stream/recording process that must pass large frames. Then: `memfd_create` + `rtrb`/ring in shm, with size, permission and lifecycle validation (fd per lease). Without that trigger, it is complexity and security surface without gain.

### 4.7 io_uring/monoio/glommio/thread-per-core vs Tokio

| Option | 2026 state | Why (not) now |
|---|---|---|
| Tokio (current) | 1.54.1 in the lockfile **[C]**, active | epoll + work-stealing; covers WS, CDP, PTY, timers; mature ecosystem |
| io_uring directly (`io-uring 0.7.17`) | active **[E]**; kernel supports it | blocked by container default seccomp **[E: Docker docs]**; only makes sense with its own profile and measured gain |
| `tokio-uring` | 0.5.0, 2024-05 **[E]** | stalled; do not swap the whole runtime |
| `monoio` | 0.2.4, 2024-08 **[E]** | thread-per-core + uring; stalled; small ecosystem |
| `glommio` | 0.9.0, 2024-03 **[E]** | ditto; Linux-only |
| Thread-per-core in Tokio | `worker_threads` config + pinning | possible without swapping runtime; p99 gain only with migration/throttling measurement |

- **Why WS/TLS/Chrome CDP/PTY probably stay on epoll/Tokio [P]**: loopback sockets and a single DevTools endpoint do not generate disk IOPS; the cost is Chrome's round trip, not the syscall. io_uring shines on deep disk/fsync queues and batching; here I/O is low latency and moderate concurrency.
- **When io_uring would help [P]**: (a) fsync/recording writes at high rate; (b) imprint store with many small files and fsync; (c) batch hashing/encryption of MBs; (d) HAR/network body dump to disk. Even then, the gain must be measured against `spawn_blocking` + page cache.
- **Risks**: seccomp (blocked by default), gVisor, `kernel.io_uring_disabled`, historical container-escape attack surface **[E: Docker docs cites moby#46762]**, kernel portability, crate maturity.

## 5. SIMD and hardware

| Target | Is custom SIMD worth it? | Existing alternative | Evidence |
|---|---|---|---|
| base64 decode/encode | **no** | `base64` crate with the `Simd` engine (AVX2/NEON runtime) **[E: docs.rs/base64]** | it already is SIMD; measure before anything |
| JPEG encode (crop) | **not now** | `jpeg-encoder 0.6` scalar, but runs in `spawn_blocking` **[C: raster.rs:247]** | SIMD JPEG is a big project; gain only measured against the 46 ms floor |
| PNG decode/encode | **no** | `png 0.18` + `fdeflate` + `simd-adler32` with `opt-level=3` **[C: Cargo.toml:53-69]** | already optimized |
| AX prune/parse | **unlikely** | layout/borrow/SmallVec (§3) | JSON parse dominates; SIMD does not walk `Value` pointers |
| sha256 (browse-core) | **maybe** | `sha2` uses SHA-NI/aarch64-sha2 **[E: docs.rs/sha2]** | hand-rolled does not use hardware **[C: sha256.rs:32-63]**; measure 1 MB |
| CDP frame JSON | **maybe** | `serde_json` @ opt-level 3 **[C]**; alternatives `simd-json`/`sonic-rs` | only if the profile shows parse >10% of the frame; one more dep/unsafe |
| CRC/Adler checksums | **no** | `crc32fast`/`simd-adler32` already in the profile **[C]** | there are already optimized crates |

- `std::simd` in 2026: nightly-only **[E: std 1.100.1 simd docs]**, therefore outside the stable 1.99.1 pin **[C]**. On stable: `std::arch::{x86_64,aarch64}` with `unsafe`, `#[target_feature]` and runtime detection (`is_x86_feature_detected!`, `is_aarch64_feature_detected!`) **[P]**.
- Portability: all SIMD code needs a scalar fallback and an aarch64 test; `target-cpu=native` cannot go into the distributed binary **[E: perf-book]**.
- Security/unsafe: intrinsics require `unsafe`; Miri does not model all of them; fuzz + scalar↔SIMD equivalence tests are mandatory **[P]**.

## 6. Cross-reference with Rowser architecture and phases

Current state: phases 0–5 integrated behind a flag, Phase 6 not started (P6-03 gate) **[C: ARCHITECTURE.md §1-§4]**. CDP backpressure already applied in code (`f4312f1`) **[C: ARCHITECTURE.md header]**; RA-STREAM-05/07 appear **implemented in the code** (`network.rs:514`, `console.rs:104`, `server.rs:209-272`) although `RESEARCH-ACTIONS.md` lists them pending **[C: stale docs]**. Re-verify before counting as done. `rowse-part` (cited in the brief) does not exist in the current workspace **[C: rust/crates/]**; nothing to evaluate there.

### 6.1 P0/P1/P2 table

| ID | Item/lane | (a) Expected gain (hypothesis) | (b) Risk/unsafe/portability | (c) Acceptance/measurement | (d) Eff. | (e) Phase |
|---|---|---|---|---|---|---|
| PF-P0-01 | Criterion baseline of the 5 hotspots (`frame_encode`, `base64_decode`, `jpeg_crop_encode`, `ax_prune`, `imprint_encrypt`) + p99 input/frame histogram | makes everything else decidable | none (additive, `benches/`) | benches run in CI/lane; numbers attached | M | F1/F3/F4 |
| PF-P0-02 | Allocation profile (dhat) of 1 screencast frame + 1 drag + 1 AX snapshot | identifies the real malloc/copy cost | none | bytes/op and blocks/op per site | S | F1/F4 |
| PF-P1-01 | Cut `text.to_string()` and move `params` in `browser.rs:425-463` | −1 to −2 payload/frame copies | low; no unsafe | dhat bytes/frame −≥1 payload; p99 without regression | S | F1 |
| PF-P1-02 | `params: Arc<Value>` (or raw `Bytes`) in `CdpEvent` | O(1) fan-out; memory per subscriber drops | medium: changes the event API in several pumps | RSS flat with a slow subscriber; alloc/frame −N | M | F1 |
| PF-P1-03 | `encode_frame` with `BytesMut` + reserved prefix (`protocol.rs:108-115`) | eliminates 1 full copy/frame | low | `frame_encode` bench: 0 extra copy; p99 ok | S | F4 |
| PF-P1-04 | `hitl.rs:363` base64 encode off the worker (threshold) | worker free on large frames | low | CDP command p95 without regression; HITL p99 | S | F4 |
| PF-P1-05 | `opt-level = 3` per hot package (browse-cdp, rowser-stream, browse-core) | 5–20% on hot code **[P]** | bigger binary; measure | ≥1.1× median on the benches; p95 not worse; binary ≤+10% | S-M | F1/F4 |
| PF-P1-06 | Global allocator experiment (mimalloc → tikv-jemalloc) | p99 −X% from malloc contention **[P]** | license ok; bigger binary; RSS may rise | p99 −10% or RSS −10% with equal throughput | M | F1 |
| PF-P1-07 | `AxNode.bounds: Option<Rect>` and `FrameHeader.kind` without `String` | fewer allocations/AX and/frame; smaller type | low | ax_prune bench; bytes/node | S | F3/F4 |
| PF-P1-08 | `MAX_AX_BYTES`/`MAX_AX_NODES` per tab/snapshot + RAII reserve | predictable footprint; typed error | low | overflow test; RSS flat in the soak | S-M | F3 |
| PF-P2-01 | `ax_state`/`ax_text` with `&str`/`SmallVec`; `ax_depths` adjacency without a `Vec` per node | ax_prune −≥20% **[P]** | low | ax_prune bench ≥1.3× | S | F3 |
| PF-P2-02 | FxHash in `Pending` and internal AX indexes | hash disappears from the profile | low (internal keys) | profile before/after | S | F1/F3 |
| PF-P2-03 | sha256: use `sha2` (SHA-NI) instead of hand-rolled + `hex` without `format!` | faster large hashes; fewer allocs | dep already in the workspace | sha256 1 MB bench ≥1.5× | S | F2/F5 |
| PF-P2-04 | Fixed binary header via `zerocopy` | 200 B→~40 B/frame; no JSON | low (fixed fields) | only if header >5% of frame encode | M | F4 |
| PF-P2-05 | `rkyv`+`memmap2` for recording/HAR/fixture index | zero-copy read of large artifacts | new format/unsafe; not on the frame path | concrete case with a load bench | M | P2 |
| PF-P2-06 | bumpalo arena for transient AX/token parsing | fewer alloc/free in the snapshot | `!Sync`, new lifetime | ax_prune ≥1.3× | M | F3 |
| PF-P2-07 | rtrb/memfd for frame IPC **when a separate process exists** | zero-copy between processes | shm is a security boundary; only with a gate | only with Phase 6 or a process split | L | F6 |
| PF-P2-08 | Isolated io_uring spike for recording/imprint store | batched fsync | seccomp blocks by default; runtime crate stalled | ≥10% gain in fsync p99 or no-go | M | P2 |

### 6.2 What NOT to do now

- Swap the whole runtime (Tokio→monoio/glommio/tokio-uring) without a measured trigger and without resolving seccomp.
- Swap the global allocator without a bench; and never expect that to reduce Chrome RSS.
- Write custom SIMD/unsafe (base64, JPEG, hash) when optimized crates already cover it.
- `zerocopy`/`rkyv` for small data or control JSON; they add format and unsafe without gain.
- shm between Raptors/Chrome or relay/client without a security gate and a real separate process.
- FFI/CEF/`//content` before P6-03 (§4.5).
- Convert `Arc<Vec<u8>>` to `Bytes` "because it is modern": the gate is the proven eliminated copy.
- Rayon/`crossbeam`/`flume` without a measured MPMC/CPU-bound case (already the `RESEARCH-SYNTHESIS` rule).

## 7. Cheap experiment plan (P0/P1), in order

1. **E0 — Baseline (P0).** Create `benches/` with criterion 0.8.2 for `encode_frame`, `base64_decode` 15/100 KB, `jpeg_crop_encode` 320×120/1280×720, `ax_prune` 5k nodes, `imprint_encrypt` 1/8 MB; histogram harness (hdrhistogram or own buckets) for input→CDP→paint and frame→ack. Record commit, date, machine, `cpu.stat` and N. **Acceptance**: baseline reproducible in 2 runs with median ±5% (or iai for low variance).
2. **E1 — Allocation (P0).** dhat-rs in the three scenarios; top 10 sites by bytes and blocks. **Acceptance**: report with bytes/frame and bytes/drag; identifies what dominates (expected: base64 String/Value and encode_frame) **[P]**.
3. **E2 — opt-level (P1).** Build with `[profile.release.package.browse-cdp] opt-level = 3` etc.; run E0. **Go**: ≥1.1× median on ≥3 benches, p95 not worse, binary ≤+10%. **No-go**: close and document.
4. **E3 — Allocator (P1).** `mimalloc` as `#[global_allocator]` in a bench binary (not in the product yet); repeat E0 + RSS. **Go**: p99 −10% on input/frame **or** RSS −10%, equal throughput. **No-go**: keep glibc. If go, repeat with `tikv-jemallocator` and choose.
5. **E4 — Copies (P1).** PF-P1-01 + PF-P1-03 in a branch/feature; compare dhat bytes/frame and p99. **Go**: ≥2 fewer copies/frame, p99 without regression >2%.
6. **E5 — Fan-out (P1).** PF-P1-02 (`Arc<Value>`); measure RSS with a slow subscriber and alloc/frame. **Go**: allocations/frame −≥3 and p99 −5%.
7. **E6 — Micro SIMD/hash (P2).** Only with a profile showing ≥5% on the target; compare `sha2` vs hand-rolled, base64 engine, and (only then) `simd-json`/`sonic-rs` in a branch. **Go**: ≥1.3× with equivalence tests.
8. **E7 — AX layout/arena (P2).** PF-P2-01/06; `ax_prune` bench and RSS of 100 snapshots. **Go**: ≥1.3× or −10% RSS.
9. **E8 — io_uring (P2, only with a trigger).** If the fsync p99 of recording/imprint store is a measured target: isolated spike in `/tmp` with a seccomp profile allowing the 3 syscalls, comparing `spawn_blocking+fsync` vs uring. **No-go** by default if seccomp blocks it or the gain is <10%.

Consolidated go/no-go criteria **[P]**: ≥10% gain in the target p99 **without** worsening p95 and **without** security/portability regression; or ≥1 copy/frame eliminated without regression; or RSS −10% flat. Outside that: close as "do not do" with the table attached (lane success, not failure).

## 8. Risks, limits and threats to validity

- **8 GB/8 CPU container with cgroup quota**: CPU throttling (100 ms period) can create a p99 of tens of ms; read `cpu.stat` (`nr_throttled`/`throttled_usec`) on every run **[E: cgroup-v2 docs]**.
- **Neighbor noise**: other lanes, test Chrome and the parallel-work watchdog compete; coordinate windows and record load.
- **Chrome is non-deterministic**: compositor, GC, fonts, network; capture p99 varies per version (pin 159) and per page.
- **Debug vs release measurements**: they invalidate any conclusion; always release.
- **p99 with small N**: report N and CI; do not sell a p99 from 50 samples.
- **Synthetic benchmark**: flat-color frames underestimate bandwidth and overestimate fps; use a real corpus before sizing.
- **perf blocked in the container**: use host/iai/dhat; do not conclude "no profile" means no cost.
- **Hashing/SIMD/allocator**: they may improve throughput and worsen p99 (or vice versa); always compare distributions.
- **Unsafe/UB**: aliasing models are still a research area — Stacked Borrows is the most developed **[E: UCG glossary]** and Tree Borrows is an alternative model under development **[P]**; Miri does not cover intrinsics; code review + fuzz + scalar tests are part of the cost.
- **Maintenance/supply**: `jemallocator` stalled, `monoio/glommio/tokio-uring` stalled, `smallvec 2.0` still RC; any new dep is supply-chain and license surface (check `cargo deny`).
- **Portability**: every gain must be re-measured on aarch64 (the future Hetzner deploy may be ARM CAX11) **[C: ARCHITECTURE.md §6]**; x86-only SIMD needs a fallback.
- **Reading bias**: this document read code at a specific SHA; docs may be stale (e.g. RA-STREAM-05/07) **[C]**.

## 9. Sources (accessed 2026-12-15)

| Source | URL | Use/limitation |
|---|---|---|
| The Rust Performance Book | https://nnethercote.github.io/perf-book/ (heap-allocations, hashing, type-sizes, build-configuration, benchmarking) | [E]; chapters read in full |
| The Rustonomicon | https://doc.rust-lang.org/nomicon/ (aliasing, repr-rust, other-reprs, subtyping, ownership, uninitialized) | [E]; there is no Stacked Borrows chapter in this edition |
| Unsafe Code Guidelines Reference | https://rust-lang.github.io/unsafe-code-guidelines/glossary.html | [E]; aliasing/provenance/UB; Stacked Borrows = most developed model |
| Rust std `simd` docs | https://doc.rust-lang.org/std/simd/index.html | [E]; `portable_simd` experimental (#86656) in 1.100.1 |
| portable-simd | https://github.com/rust-lang/portable-simd | [E]; active project, API still unstable |
| Docker seccomp docs | https://docs.docker.com/engine/security/seccomp/ | [E]; io_uring_* blocked by default; memfd_create allowed |
| containerd default seccomp | https://github.com/containerd/containerd/pull/9320 | [E]; io_uring removed from RuntimeDefault (merged 2023-11) |
| cgroup v2 docs | https://docs.kernel.org/admin-guide/cgroup-v2.html | [E]; `cpu.stat` fields |
| crates.io API | https://crates.io/api/v1/crates/{name} | [E]; versions/dates/licenses of all cited crates (2026-12-15) |
| base64 docs | https://docs.rs/base64/latest/base64/ | [E]; SIMD AVX2/NEON engines, `simd-unsafe` default; `decode_slice`/`encode_slice` without alloc |
| sha2 docs | https://docs.rs/sha2/latest/sha2/ | [E]; SHA-NI x86, aarch64-sha2 backends |
| bytes docs | https://docs.rs/bytes/latest/bytes/ | [E]; `Bytes`/`BytesMut` zero-copy, 1.12.2 |
| bumpalo docs | https://docs.rs/bumpalo/latest/bumpalo/ | [E]; phase bump, `!Sync`, allocator_api nightly/allocator-api2 |
| zerocopy docs | https://docs.rs/zerocopy/latest/zerocopy/ | [E]; 0.8.66, zero-cost conversions, Miri/Kani |
| rkyv book | https://rkyv.org/ | [E]; zero-copy archiving; 0.8.18 |
| memmap2 docs | https://docs.rs/memmap2/latest/memmap2/ | [E]; `Mmap`/`MmapMut`/`MmapOptions`; 0.9.12 |
| rtrb docs | https://docs.rs/rtrb/latest/rtrb/ | [E]; SPSC wait-free, fixed capacity, no alloc after creation; 0.4.1 |
| Criterion book | https://bheisler.github.io/criterion.rs/book/analysis.html | [E]; batched samples, regression, mean/median/MAD; not p99 |
| Gil Tene, How NOT to Measure Latency | https://www.infoq.com/presentations/latency-response-time/ | [E] for the coordinated omission/percentiles concept; the page carries only a summary/bio |
| Rowser docs | `/tmp/opencode/rowser-integration/docs/rowser/*.md` | [C]; local contract |
| Rowser code | `/tmp/opencode/rowser-integration/rust/crates/*` @ `6610597` | [C]; lines cited in the text |
| Sibling research | `stream-research.md`, `rust-research-report.md`, `rust-style-streaming-research.md`, `rust-engines-research.md` | [C]; third-party [E] numbers cited with the original source |
