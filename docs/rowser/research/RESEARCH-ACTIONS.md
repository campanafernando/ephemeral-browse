# Rowser — Actionable research backlog (engines + style/streaming + perf/low-level + LLM/agents)

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> Translates `RUST-ENGINES.md`, `RUST-STYLE-STREAMING.md`, `RUST-PERF-LOWLEVEL.md` and
> `RUST-LLM-AGENTS.md` (and, through them, the cross research in `RESEARCH-SYNTHESIS.md`)
> into tasks executable per lane.
> **No deadlines and no promised numbers**: effort is relative S/M/L; every gain is a
> hypothesis until the task itself measures it. No task here opens the P6-03 gate,
> swaps the engine, or changes the default surface (35 tools/v3, flag OFF).
>
> Columns: **ID** · activity/lane · scope/likely files · verifiable acceptance ·
> test/measurement · effort · risk/trigger · priority · owner/phase.
> "Owner/phase" = ROADMAP phase where the lane is born; who executes it is defined by
> the phase orchestrator (separate lane contract). Line numbers are current
> @ `0e3ce14` (post-P0-R4); re-locate by symbol before editing.
>
> Common gates (every code lane, cwd `rust/`):
> `cargo fmt --all -- --check` ·
> `cargo clippy --workspace --all-targets --locked -- -D warnings` ·
> `cargo test -p <crate> --locked -- --test-threads=1` (real Chrome when acceptance
> requires it, via the existing harness env) · no secret/PII in the diff.

> **Measured applied status @ `4269f50` (2026-12-15; supersedes the @ `3cc43c1` snapshot below):**
> - **RA-STREAM-01/02/03/04/06 applied** in `f4312f1` (merge `6ffbb2e`): bounded CDP WS
>   writer (queue 64, typed timeout), `max_message_size` 128 MiB (was 512 MiB),
>   latest-only screencast (bounded queue 2, ack in a single task), base64 >128 KiB in
>   `spawn_blocking`, broadcast 512/256 with `Lagged` counted, `StreamStats`.
>   **Limit:** the 2 min RSS soak without a consumer (RA-STREAM-02 acceptance) **was not rerun**
>   in this lane (the P1-12 300 s soak is the pack harness, not this acceptance).
> - **RA-STREAM-05 PARTIAL** in `1f7f178` (merge `d591169`): `browse-cdp` network bounded
>   512 + terminal reserve 64, console bounded 256 + reserve 1, drop counters
>   (`network_dropped`/`network_terminal_dropped`/`console_dropped`) in `StreamStats`;
>   `browse-bidi/src/capture.rs` still a production `unbounded_channel` — out of the lane scope.
> - **RA-STREAM-07 APPLIED** in `1f7f178`: `StreamMetrics`
>   (`frames_sent`/`dropped_frames`/`coalesced_frames`/`status_dropped`) aggregated in
>   `StreamServer`, additive JSON status with the counters and documented ack (ADR-12:
>   audit/latency + soft window of 8, not flow-control credit). Drop never silent.
> - **Soak:** 300 s measured in P1-12 (39,538 hunts/316,304 tasks, RSS slope 0.63 kB/s flat
>   fds/threads, 0 zombies/permits); **1 h soak `SOAK_FULL=1` measured/closed @ `9bef366`**
>   (485524 hunts/3884192 tasks, RSS 5500→5108 kB slope -0.1 kB/s, 7 passed EXIT:0;
>   closes RA-P2-04 in the P1-12 scope).
> - **RA-STYLE (P0-R4 core) applied** in `8d88f86` (merge `0e3ce14`): edition 2024,
>   toolchain/rustfmt, core lints. **Pending** RA-STYLE-01..08: MSRV/`rust-version`,
>   `pedantic`, `missing_docs`, `unreachable_pub`, `allow_attributes`, `#[non_exhaustive]`,
>   `# Errors`, `unwrap`/`expect` audit (none marked applied without new measurement).
> - **RA-ENG-07 (P6-01 baseline) applied** in `e87932d`: tells measured on 1 Chrome 159 host
>   ([`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md)); formal corpus ≥200 sessions
>   **pending**; mitigation not applied. RA-ENG-01..06/08, RA-PERF-* and RA-P2-* remain
>   **pending/triggers** (§3–§5). **P6-03 untouched** — nothing here opens the Phase 6 gate.
> - **Research 5–6 consolidated @ `6610597` (2026-12-15, lane `research2-docs`):**
>   [`RUST-PERF-LOWLEVEL.md`](RUST-PERF-LOWLEVEL.md) (IDs `PF-*`, §6) and
>   [`RUST-LLM-AGENTS.md`](RUST-LLM-AGENTS.md) (IDs `LA-*`, spikes S1–S7, §7).
>   **Update @ `eee9661` (2026-12-15, lane `la-p0` `c00ac0f`):** LA-P0-01 **applied**,
>   LA-P0-02 **audited without change** (tool errors already `isError:true`; MCP test for
>   unknown tool vs protocol errors), LA-P0-04 **measured** (real `tools/list` via MCP stdio
>   `--tools all` + fake extension: OFF 35/36, ON 46/47 — matches the docs), LA-P0-05 **kept**
>   (own server). **PF-* nothing applied**; LA-P0-03 (real tokenizer/target model+bench)
>   still pending — `maxTokens*4` continues. RA-STREAM-05 remains **partial** and RA-STREAM-07
>   **applied** (checked against the current docs @ `4269f50`/`6610597`; keep — do not promote 05 to
>   applied without closing `browse-bidi/src/capture.rs`).
> - **Phase 3 measured LA-P0-03 (2026-12-15, lane `p3-corpus` @ `2a20502`):** corpus of 12 real
>   public HTML pages (offline, hashes in the manifest), 4 counters. **Provisional target model: GPT-4o
>   `o200k_base`** (DeepSeek V4.1 Flash 1214 does not expose a public tokenizer; final decision by the
>   operator/client). AX reduction vs HTML: median **92.30%** (`o200k`; chars4 95.17%, cl100k
>   92.25%, hf_gpt2 94.71%). `chars/4` vs `o200k` on AX: median error **42.88%** (p95 46.01%) →
>   **LA-P1-03 trigger FIRED** (>15%). Production budget **did not** change: `maxTokens*4`
>   remains a declared heuristic. Doc: [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md).
> - **PF-P0-01 baseline measured / PF-P0-02 blocked (`4556f9c`):** 5 hotspots with p50/p95/p99
>   in release and N recorded ([`PF-P0-BASELINE.md`](PF-P0-BASELINE.md)); `dhat` is not in the
>   offline cache and there is no valgrind/heaptrack/perf in the container → only a labeled proxy, **never**
>   called dhat. Nothing from PF-P1 applied.
> - **AX caps wired (`a269f65`):** `MAX_AX_NODES=20_000`/`MAX_AX_BYTES=2_000_000` with
>   `ResourceExhausted` before serializing (fake tests 20,001 nodes / 2 MB role), closing the
>   acceptance of `RA-PERF-05`/`PF-P1-08` (without a new RAII reserve).

## 1. P0 — stream/backpressure hardening (CDP path)

| ID | Activity/lane | Scope/files | Verifiable acceptance | Test/measurement | E | Risk/trigger | Pri | Owner/phase |
|---|---|---|---|---|---|---|---|---|
| RA-STREAM-01 | Bounded CDP WS writer | `browse-cdp/src/browser.rs` (`WsConnection`, `out` queue @ ~351) | no production unbounded socket queue; command uses `send().await` with timeout; ack/telemetry uses `try_send` with a counter | slow-socket test (blocked writer): RSS/queue do not grow; command gets a typed timeout error, no panic | S | changing command delivery semantics — mitigate with a normal + slow command test | P0 | F1 (`browse-cdp`) |
| RA-STREAM-02 | Latest-only screencast + ack without spawn per frame | `browse-cdp/src/screencast.rs` (@ ~23,41); consumer in `browse-cdp`/`rowse-stream` (separate branch) | bounded frames or latest-only `watch`; zero `tokio::spawn` per frame; CDP reader never blocked by a stopped consumer | 2 min of animation without a consumer: RSS flat (±5%), `dropped>0` observable, ack keeps going without task explosion | M | frame loss on a slow consumer is acceptable by design — record the policy | P0 | F1/F4 |
| RA-STREAM-03 | Base64/JPEG screencast+HITL in `spawn_blocking` | `browse-cdp/src/screencast.rs` decode @ ~93; `browse-page/src/hitl.rs` encode @ ~363 | frame CPU > ~64 KiB off the Tokio worker; the small path may stay inline with justification in the code | CDP command p95 without regression vs the lane baseline; `base64_decode` bench before/after recorded | S | handoff overhead on small frames — documented threshold | P0 | F1/F4 |
| RA-STREAM-04 | Reduce `broadcast` and `max_message_size`; count `Lagged` | `browse-cdp/src/browser.rs:345,352,737`; `lib.rs:665` (`broadcast(2048)`) | new capacities justified by a worst-case calculation per event type in the PR; `Lagged` counted/logged, never silently ignored | calculation attached (bytes/event × capacity × subscribers); slow-subscriber + big-event test: memory ceiling respected | M | reducing too much drops legitimate events — separate control × frame/volume (§3.4 of RUST-STYLE-STREAMING) | P0 | F1 |
| RA-STREAM-05 | Audit remaining unbounded channels (**PARTIAL @ `1f7f178`: `browse-cdp` network/console bounded; `browse-bidi/src/capture.rs` still unbounded, out of scope**) | `browse-cdp/src/network.rs:462`, `console.rs:76`; `browse-script/src/host.rs:115`; `browse-relay/src/handshake.rs:340`, `link.rs:434`; `browse-bidi/src/transport.rs`, `capture.rs` (only if production) | each production channel: bound+policy OR documented anti-deadlock reason with a byte/log cap (QuickJS host case) | final grep without unjustified production `unbounded_channel`; test: noisy page/slow consumer without growth | M | a cap on the QuickJS host may deadlock the JS thread — the cap is on content, the synchronous reply is preserved | P0 | F1/F3/F5 |
| RA-STREAM-06 | Channel caps + metrics | channel constants in `browse-cdp`, `browse-relay`, `rowse-stream` (when merged) | every capacity constant with a justification comment + `dropped`/`Lagged`/`coalesced` exposed in metadata-only status/log | stream backpressure test: client that does not ack ⇒ `dropped>0`, input never blocked by a frame (criterion already designed in stream-research §6) | S | metric with page text/secret — counters and ids only | P0 | F1/F4 |
| RA-STREAM-07 | Silent drop in the stream (**APPLIED @ `1f7f178`**) | `rowser-stream/src/server.rs` (`StreamMetrics`: `frames_sent`/`dropped_frames`/`coalesced_frames`/`status_dropped`), `protocol.rs` `contract_json` | `dropped` counted in the status event (additive fields); ack semantics documented (audit × credit, ADR-12) | unit (`enqueue_frame_counts_sent_and_dropped`, `status_text_carries_frame_counters`) + `stream_drop_metrics` integration (3 green runs) | S | done; ack window 8 < queue 32 separates `coalesced_frames` from `dropped_frames` by design | P0 | F4 |

Dependency (outside this backlog, own lane): merge/integration of `rowser-stream`
into the relay/MCP behind a flag — **done** @ `659309c`/`3cc43c1`. RA-STREAM-06 landed on the
CDP path (`f4312f1`); RA-STREAM-07 **applied** in the crate (`1f7f178`, `StreamMetrics`);
RA-STREAM-05 **partial** (`browse-cdp` bounded; `browse-bidi/src/capture.rs` unbounded remains out).

## 2. P0 — style/lint/MSRV (P0-R4 core already done)

Done and **not** to be redone: edition 2024, `rust-toolchain.toml` (pin 1.99.1),
`rustfmt.toml` (160/Max by measured churn), core lints in deny, global fmt — commit
`8d88f86`, merge `0e3ce14`. The tasks below are only the remainder measured as deferred.

| ID | Activity/lane | Scope/files | Verifiable acceptance | Test/measurement | E | Risk/trigger | Pri | Owner/phase |
|---|---|---|---|---|---|---|---|---|
| RA-STYLE-01 | Declare MSRV (`rust-version`) | `rust/Cargo.toml` `[workspace.package]`; CI/release lane | MSRV = lowest version that compiles+tests the workspace, measured (not "latest"); toolchain pin revisited against the MSRV with a recorded decision | `cargo msrv` (or manual matrix); green `cargo +<MSRV> test` recorded; pin×MSRV divergence (§1 of RESEARCH-SYNTHESIS) resolved in text | S | a current dep requiring a higher MSRV than desired — measure before fixing a number | P0 | cross-cutting F1 |
| RA-STYLE-02 | Revisit `rustfmt` 160 × 100 (only with measurement) | `rust/rustfmt.toml` | keep 160/Max OR migrate to 100 with measured churn and explicit acceptance; never per-crate config | diff hunk count under both configs attached (P0-R4 method) | S | merge churn in active lanes — window without a hot code lane | P0* | cross-cutting (*only if RA-STYLE-01 reopens the toolchain) |
| RA-STYLE-03 | `pedantic` per crate wave | `[workspace.lints.clippy]` + `rowser-*` crates first | `pedantic = warn` active in the target crates with zero new warnings under the lane gate `-D warnings` | `cargo clippy -p <crate> --all-targets --locked -- -D warnings` | M | hundreds of warnings (measured in P0-R4) — per crate wave, never the whole workspace at once | P0 | cross-cutting |
| RA-STYLE-04 | `missing_docs` + `# Errors`/`# Panics` | `rowser-*` crates; then public `browse-*` | `#![warn(missing_docs)]` in the target crates; every public `fn` with `Result` has `# Errors`; where there is `expect`, `# Panics` | `cargo doc --workspace --no-deps` without new warnings; grep `# Errors` > 0 in targets | M | docs becoming noise — public API only, minimal example where it fits | P0 | cross-cutting |
| RA-STYLE-05 | `unreachable_pub` per wave | `rowser` bin + test-support first (largest measured noise) | lint warn active in targets with `pub` removed/correct `pub(crate)`; public API still compiles the same | `cargo clippy -p <target> --all-targets -- -D warnings`; crate tests green | M | breaking a re-export used by another crate — verify with `cargo check --workspace` | P0 | cross-cutting |
| RA-STYLE-06 | `allow_attributes` deny + `expect` policy | workspace; remaining: 3× `#[allow]` in `browse-page/src/secret.rs` + 1× `unused_imports` | only closes when the owning lane's `secret.rs` is merged and the `unused_imports` case is resolved (cfg-gated re-export or equivalent); from then on a new `#[allow]` = review fail | grep `#[allow` = 0 in production (tests with justification); `expect` without `reason` = 0 | S | `expect` does not cross lib+test — do not force an impossible site; document the exception | P0 | cross-cutting (dep. secret lane) |
| RA-STYLE-07 | `#[non_exhaustive]` on public error enums | `rowser-raptor`, `rowser-pack`, `rowser-vault`, `rowser-flare` and the like | every target public error enum with `#[non_exhaustive]`; external consumer matches keep compiling via wildcard | `cargo check --workspace`; `cargo semver-checks` if adopted in the lane | S | breaking internal exhaustive matches — fix call sites in the same lane | P0 | cross-cutting |
| RA-STYLE-08 | Production `unwrap`/`expect` audit | all crates; start with request paths (`browse-relay`, `browse-cdp`, `rowse-stream`) | per-crate list: production × init/test; remaining production `unwrap`/`expect` with `reason` and `# Panics`, or a typed error | audited grep attached; no `panic!` on user input (test with invalid input) | M | `panic=abort`: a loose expect aborts — prioritize input/network paths | P0 | cross-cutting/F1 |

## 3. P1 — measurement first: Bytes, Rayon, memory

| ID | Activity/lane | Scope/files | Verifiable acceptance | Test/measurement | E | Risk/trigger | Pri | Owner/phase |
|---|---|---|---|---|---|---|---|---|
| RA-PERF-01 | Base criterion benches (no new lib) | `rust/crates/*/benches/` (new, additive) | `base64_decode`, `jpeg_crop_encode`, `ax_prune`, `imprint_encrypt`, `frame_encode` benches run on the existing harness; baseline recorded | green `cargo bench -p <crate> --bench <name> --locked`; numbers attached to the lane | M | bench becoming ceremony — only the 5 named hotspots | P1 | F1/F3/F4 |
| RA-PERF-02 | `bytes::Bytes`/`BytesMut` on the frame path (only if RA-PERF-01 approves) | `rowse-stream/protocol.rs` (encode_frame), then `CdpEvent` if proven | ≥1 copy per frame eliminated; zero p95 latency regression; `Arc<Vec<u8>>` kept where the payload is immutable without slicing | `frame_encode` bench before/after on the same machine; stream frame test green | M | `Bytes` by inertia without slicing — the gate is the eliminated copy, not the swap | P1 | F4 |
| RA-PERF-03 | Dedicated Rayon pool (only with bench ≥1.3×) | new pool in the perception/stream crate; `spawn_blocking` as the boundary | gain >1.3× median without worse p95 in RA-PERF-01; dedicated pool (physical cores), `max_cpu_jobs` in `PackLimits`, no `par_iter` on the worker | bench before/after; CPU job cancel/timeout test | M | saturating the blocking pool / competing with I/O — a separate pool is a requirement, not optional | P1 | F3/F4 |
| RA-PERF-04 | `crossbeam`/`flume` | — (only with a concrete case) | short ADR with an MPMC case or a real blocking↔async bridge; without a case, the task closes as "do not do" | ADR review in the lane | S | lib out of enthusiasm — trigger in RESEARCH-SYNTHESIS §3 | P1 | cross-cutting |
| RA-PERF-05 | AX caps (`MAX_AX_BYTES`/`MAX_AX_NODES`) — **APPLIED @ `a269f65`** | `browse-relay/src/rowse.rs` (`MAX_AX_NODES:645`, `MAX_AX_BYTES:649`, `collect_ax:836`) | overflow becomes a typed `ResourceExhausted` error (not OOM nor silent truncation of an actionable node); cap per snapshot (there is no persistent AX cache per tab; only refs) | fake tests 20,001 nodes / 2 MB role; normal 5k fixture without regression ([`PERCEPTION.md`](../PERCEPTION.md) §3.5) | S | cap too low cuts a legitimate page — calibrated with a P3 corpus | P1 | F3 |
| RA-PERF-06 | RAII memory pool per Hunt/Raptor | `rowser-pack` (`PackLimits`), reserves in imprint/AX/buffers | reserve released on drop (test); overflow = typed `ResourceExhausted`; Chromium RSS remains outside the pool (separate process, counted as a fixed reserve if measured) | overflow test + short flat soak; fds/tasks baseline | L | pool becoming fake accounting — reserve only what the lane actually allocates | P1 | F1 |

## 4. P1 — engines: spikes S1–S6, P6-01 and the path to P6-02

Precondition for all: binary only in a throwaway worktree/`/tmp`, no secrets, no
live browser/relay, versioned corpus (local fixtures + public pages without
login). Each spike delivers a short table + go/no-go decision — never a direct
dependency in the workspace. Promotion criterion for any backend: see
`RUST-ENGINES.md` §4 (parity ≥95%, egress+407, AX without `value`, no
HumanControl regression, **and** RSS −50% **or** >100 Raptors/host).

| ID | Activity/lane | Scope | Verifiable acceptance | Test/measurement | E | Risk/trigger | Pri | Owner/phase |
|---|---|---|---|---|---|---|---|---|
| RA-ENG-01 (S1) | Obscura fetch+CDP spike | pinned Obscura binary in `/tmp`; small public corpus | peak RSS, startup, `networkidle`; fidelity vs pinned Chromium; AX (`getFullAXTree`/`getPartialAXTree`+`backendDOMNodeId`) without deserialization error in a pinned run | single harness §5 of RUST-ENGINES; table + go/no-go | M | vendor numbers not reproducing — that is what the spike measures | P1 | F6-prep (no engine) |
| RA-ENG-02 (S2) | OxiBrowser fetch+Ghost spike | same as S1, same corpus | same as S1 + `native_observe/act`, Ghost ownership (blocking, fresh snapshot, invalidated refs); fixture drag via input/screencast | same harness; "Servo-powered"×Boa/Blitz divergence recorded | M | synthetic input/without freeze ≠ HumanControl §7.2 — do not sell it as equivalent | P1 | F6-prep |
| RA-ENG-03 (S3) | Obscura+Oxi proxy/egress | local HTTP/HTTPS/SOCKS fixture + egress echo | distinct IPs per context/session, bypass, 407; WebRTC/DNS declared as a limitation or proven | egress test equal to the ROADMAP P1-04 acceptance | S | global proxy ≠ per context — measure, do not assume | P1 | F6-prep/F1 |
| RA-ENG-04 (S4) | Minimal Servo embedder | servoshell/WebView in a VM/worktree | loads the corpus; AX via AccessKit recorded (no iframe/action today); explicit Cloudflare test | table vs corpus; only advances if Servo conditions in RUST-ENGINES §4-P1.3 are met | M | MPL-2.0 + volatile API — legal review is part of acceptance | P1 | F6-prep |
| RA-ENG-05 (S5) | Ladybird alpha headless/BiDi | throwaway VM | no crash on the corpus; basic BiDi; process-per-origin disableable; any recurring crash = no-go | short corpus soak; crash log attached | M | early-adopter alpha — no-go is a valid result | P1 | F6-prep |
| RA-ENG-06 (S6) | CDP clients chromiumoxide×chromey minimal | spike behind a trait, without swapping `browse-cdp` | type build time, command rate, handler/backpressure compared; decision only fallback | same pinned Chromium; features beyond the minimum off | S | supply surface (cache/firewall/fetcher) — minimum first | P1 | F1/F6-prep |
| RA-ENG-07 (P6-01) | **Baseline applied; formal measurement pending** (re-measured @ `07b2f3c`: 1 passed 0.92 s, `4556f9c`) | `browse-cdp/tests/headless_tells.rs` + `P6-01-HEADLESS-TELLS.md` (`e87932d`) → formal corpus | % of sessions blocked by tells and Raptors/host within budget, with a corpus ≥200 sessions (ROADMAP P6-01 risk) — **current baseline is 1 Chrome 159 host, does not satisfy the corpus** | measured report; without a corpus, do not publish a number | M | sample too small/too fixture-heavy — declare the corpus in the report | P1 | F6-prep |
| RA-ENG-08 (P6-02) | CEF × `//content` × alternatives comparison | `ENGINE-EVAL`-style document (only with measured trigger 2) | build/CI/FTE/binary/license cost of the paths; CEF mandatorily in the comparison; request contexts/CDP/sandbox measured on the pinned version | doc review with numbers from spikes RA-ENG-01..07 | M | opening without trigger 2 = breaking the Phase 6 design; P6-03 remains the operator decision | P1 | F6-prep |

## 5. P2 — watchlist, trust and re-evaluation

| ID | Activity/lane | Scope | Verifiable acceptance | Test/measurement | E | Risk/trigger | Pri | Owner/phase |
|---|---|---|---|---|---|---|---|---|
| RA-P2-01 | Quarterly engine re-evaluation | Obscura/Oxi/Ladybird/Servo on the RUST-ENGINES §5 axes | short dated note: what changed (AX, Flank, input, IDB, license) and whether any spike reopens | release reading + cheap re-run of the affected spikes | S | watchlist becoming endless reading — only a release closing a named gap reopens | P2 | F6-prep |
| RA-P2-02 | `loom`/`proptest` of the stream state | `rowse-stream/src/state.rs` (separate branch) | state model without deadlock; invalid transitions rejected in a property test | `cargo test -p rowser-stream` with the new tests | M | model diverging from the code — extract from the code, do not redesign in the test | P2 | F4 |
| RA-P2-03 | Criterion baselines in CI/trend | RA-PERF-01 benches | per-PR trend visible; hot-path regression requires attached measurement in the PR | CI runs the bench in smoke/trend mode per lane | S | heavy CI — ≤4 heavy lanes at once (phase rule) | P2 | cross-cutting |
| RA-P2-04 | Long soak with memory gates | 1 h soak (existing `SOAK_FULL=1`) + RA-STREAM-06 counters | RSS slope flat (±5% proposed), fds flat, `JoinSet` empty, `Target.getTargets` at baseline; no production unbounded channel growing | soak report with measured numbers (not fake fixture) | M | fake soak sold as real — separate the halves (kill × supervisor) as already recorded | P2 | F1 |
| RA-P2-05 | Reconnection/rotating ticket + per-lease metrics (product) | `rowser-stream` + relay when integrated | chaos: no duplicated frame, single lease, old ticket dies on use; metadata-only per-lease metrics | network chaos test from stream-research §6 | M | ticket replay — single-use by rotation is the acceptance | P2 | F4 |
| RA-P2-06 | Chromium Rust FFI inside `//content` | only post-P6-03 | — | — | — | **do not execute** without P6-03; the item only records the prohibition so it does not become enthusiasm | P2 | F6 (gate) |

## 6. P0/P1/P2 — perf/low-level (research 5: `RUST-PERF-LOWLEVEL.md`)

> **Status @ `4556f9c` (2026-12-15, lane `research-pf`):** **PF-P0-01 measured** (release
> baseline of the 5 hotspots with p50/p95/p99/p999, N and fixture; [`PF-P0-BASELINE.md`](PF-P0-BASELINE.md)) and
> **PF-P0-02 blocked** (`dhat` outside the offline cache; no valgrind/heaptrack/perf in the container;
> labeled retained-bytes proxy + analytical count [C] — never called dhat). **Nothing from
> PF-P1/P2 applied.** `PF-*` IDs are born from reading the code @ `6610597` and from the
> note's external sources (accessed 2026-12-15). The measured bottleneck is Chrome/compositor (capture p50 ~46 ms, input p50
> 16.64 ms) [E/C], not JSON/Rust nanoseconds — so baseline/allocation (P0)
> precede any swap. Release already has LTO fat + codegen-units 1 + panic abort +
> strip; workspace at `opt-level="z"` is a P1 experiment, not a certainty. `rowse-part`
> from the brief does not exist in the current workspace [C]. Honest overlap: PF-P1-03 ≈
> RA-PERF-02 (`frame_encode`/`BytesMut`), PF-P1-08 ≈ RA-PERF-05 (`MAX_AX_*`),
> PF-P0-01 ≈ RA-PERF-01 (5 hotspots) — execute once, close both with the measurement.

### PF-P0 — measure first (nothing enters without a baseline)

| ID | Activity/lane | Scope/files | Verifiable acceptance | Test/measurement | E | Risk/trigger | Pri | Owner/phase |
|---|---|---|---|---|---|---|---|---|
| PF-P0-01 | **MEASURED @ `4556f9c`** — criterion baseline of the 5 hotspots + p99 input/frame histogram | additive `benches/`: `browse-cdp`, `rowse-stream`, AX, imprint; hdrhistogram or own buckets (criterion does not give p99) | benches run in the lane/CI; reproducible baseline (median ±5% in 2 runs or iai); commit/date/machine/`cpu.stat`/N recorded | `cargo bench` E0 of note §7; p50/p95/p99/p999 with N≥1000 for p99 | M | none (additive); noisy/throttled container — coordinate the window | P0 | F1/F3/F4 |
| PF-P0-02 | **BLOCKED @ `4556f9c`** — dhat allocation profile: 1 screencast frame + 1 drag + 1 AX snapshot | dhat-rs harness (`dhat 0.3.3` [E]) in the 3 scenarios | bytes/op and blocks/op per site (top 10); identifies what dominates malloc/copy | dhat report attached (expected [P]: base64 `String`/`Value` + `encode_frame`) | S | none | P0 | F1/F4 |

### PF-P1 — cheap cuts, each with a measured go/no-go

| ID | Activity/lane | Scope/files | Verifiable acceptance | Test/measurement | E | Risk/trigger | Pri | Owner/phase |
|---|---|---|---|---|---|---|---|---|
| PF-P1-01 | Cut `text.to_string()` and move `params` | `browse-cdp/src/browser.rs:425-463` (parse `&text` via `Utf8Bytes` deref; `remove`/`take` of the owned `Value`) | −1 to −2 payload/frame copies proven by dhat; p99 without regression | dhat bytes/frame before/after (PF-P0-02) + `browse-cdp` tests | S | low; no `unsafe` | P1 | F1 |
| PF-P1-02 | `params: Arc<Value>` (or raw `Bytes`) in `CdpEvent` | `browse-cdp/src/browser.rs:444-463` + consumer pumps (screencast/network/console) | O(1) fan-out: alloc/frame −≥3 and p99 −5% with a slow subscriber, RSS flat | PF-P0-01 bench/histogram + slow-subscriber test | M | medium: changes the event API across several pumps | P1 | F1 |
| PF-P1-03 | `encode_frame` with `BytesMut` + reserved prefix | `rowse-stream/src/protocol.rs:108-115` (decode JPEG after the header, fill in place, `freeze`) | 0 extra full copy/frame; p99 without regression (closes RA-PERF-02 with this measurement) | `frame_encode` bench before/after | S | low | P1 | F4 |
| PF-P1-04 | HITL base64 off the worker above the threshold | `browse-page/src/hitl.rs:363` (`STANDARD.encode` inline today); same 128 KiB threshold as the screencast | worker free on large frames; CDP command p95 without regression; HITL p99 recorded | encode bench + hitl/stream tests | S | handoff overhead on small frames — documented threshold | P1 | F4 |
| PF-P1-05 | `opt-level=3` per hot package; measure the binary | `[profile.release.package.*]` for `browse-cdp`, `rowser-stream`, `browse-core` (workspace `"z"` today; hot deps already at 3) | ≥1.1× median on the named benches, p95 not worse, binary ≤+10%; otherwise a documented no-go | E2 of note §7 (build × PF-P0-01) | S | bigger binary; `"z"` may cost runtime [E] — measure, do not presume | P1 | F1/F4 |
| PF-P1-06 | Global allocator experiment (mimalloc → tikv-jemalloc) | bench binary first (`#[global_allocator]`), product only with go | p99 −10% **or** RSS −10% with equal throughput; otherwise keep glibc | E3: PF-P0-01 + RSS per process (Rust ≠ Chrome RSS) | M | RSS may rise (jemalloc purge/THP [E]); never expect Chrome RSS to drop | P1 | F1 |
| PF-P1-07 | `AxNode.bounds: Option<Rect>`; `FrameHeader.kind` without `String` | `rowse.rs:527-535` (`Option<Value>` map today); `protocol.rs:91-106` (`kind: String="frame"`) | fewer alloc/AX and/frame; `ax_prune` bench bytes/node without format regression | ax_prune bench + snapshot/stream tests | S | low; serialize `Rect` only on output | P1 | F3/F4 |
| PF-P1-08 | `MAX_AX_BYTES`/`MAX_AX_NODES` per snapshot + RAII reserve — **caps APPLIED @ `a269f65`** (closes RA-PERF-05); RAII reserve **not done** | `rowse.rs` (`collect_ax`); `PackLimits`-style reserve if measured | overflow = typed error (no OOM/silent truncation of an actionable node); RSS flat in the soak | large-fixture overflow test + normal snapshot without regression | S | cap calibrated with a P3 corpus, not by guess | P1 | F3 |

### PF-P2 — only with a profile/trigger (closing as "do not do" is success)

| ID | Activity/lane | Scope/files | Verifiable acceptance | Test/measurement | E | Risk/trigger | Pri | Owner/phase |
|---|---|---|---|---|---|---|---|---|
| PF-P2-01 | `ax_state`/`ax_text` with `&str`/`SmallVec`; `ax_depths` adjacency without `Vec`/node | `rowse.rs:545-565,585-591`; `coords.rs:81-96`; `server.rs:824-832` | `ax_prune` ≥1.3× (hypothesis −20% [P]) | PF-P0-01 bench | S | `SmallVec` may be slightly slower [E] — bench mandatory | P2 | F3 |
| PF-P2-02 | FxHash in `Pending`/internal AX indexes | `browser.rs:353`, `rowse.rs:578,617,883-895` | hash gone from the profile; external page keys keep a quality hasher (HashDoS) | profile before/after | S | internal trusted keys only | P2 | F1/F3 |
| PF-P2-03 | sha256 via `sha2` (SHA-NI) instead of hand-rolled + hex without `format!` | `browse-core/src/sha256.rs:32-63`; `sha2` dep already in the workspace | sha256 1 MB bench ≥1.5× | micro bench | S | low | P2 | F2/F5 |
| PF-P2-04 | Fixed binary header via `zerocopy` | `rowser-stream/protocol.rs` `FrameHeader` JSON ~200 B today | only open if the header is >5% of `frame_encode` (today ~0.2% of a ~100 KB frame [C]) | PF-P1-03 profile | M | new format/unsafe without a measured gain = do not do | P2 | F4 |
| PF-P2-05 | `rkyv`+`memmap2` for recording/HAR/AX-fixture index | large immutable on-disk artifacts (never the frame path nor encrypted imprint) | concrete case + load bench; truncatable file = SIGBUS risk, immutable only | load bench vs current JSON | M | new format + `unsafe`; P2 with a real case | P2 | cross-cutting |
| PF-P2-06 | bumpalo arena for transient AX/token parsing | 100% transient parsing (token/filter estimate); **not** for a surviving AX cache | `ax_prune` ≥1.3× | PF-P0-01 bench | M | `!Sync`/new lifetime; `serde_json` without a custom allocator on stable [E] | P2 | F3 |
| PF-P2-07 | `rtrb`/memfd frame IPC **only** with a separate process | future stream/recording ↔ relay boundary (today Chrome does not expose shm; payload is already `Arc`) | only with Phase 6 or a process split + security gate (size/permissions/fd per lease validation) | design + cross-process bench | L | shm = security boundary; without a trigger, do not do | P2 | F6 |
| PF-P2-08 | Isolated io_uring spike for recording/imprint store | `/tmp` with its own seccomp profile; compare `spawn_blocking`+fsync | ≥10% p99 fsync gain or **no-go** (default) | spike E8 of note §7 | M | `io_uring_*` blocked by default Docker/containerd seccomp [E]; `tokio-uring`/`monoio`/`glommio` stalled in 2024 [E] | P2 | cross-cutting |

**Do not do now (PF):** swap the runtime for io_uring/monoio/glommio; global allocator
without a bench/expecting Chrome RSS to drop; SIMD/custom `unsafe` where a crate already covers it
(`base64` Simd AVX2/NEON, `sha2` SHA-NI, `png`/`fdeflate`/`simd-adler32`/`crc32fast`
at opt-level 3; `std::simd` still nightly in 2026 [E]); `zerocopy`/`rkyv` for small
JSON; shm between Raptors/Chrome without a gate; FFI/CEF/`//content` before P6-03;
`Arc<Vec<u8>>`→`Bytes` by inertia; Rayon/crossbeam/flume without a measured case.

## 7. P0/P1/P2 — LLM/agents/MCP (research 6: `RUST-LLM-AGENTS.md`)

> **Status @ `803902f` (2026-12-15): LA-P0-01/02/04/05 applied/audited/measured; LA-P0-03 measured
> (corpus 12 pages, provisional `o200k` target; `chars/4` errs 42.88% on AX → LA-P1-03 fired).**
> Own MCP server already stdio 2 eras (`2025-11-25`…`2024-11-05` + `2026-07-28`
> discover/_meta) + SEP-2640 skills via the opencode/Claude/Codex/etc. installer; no
> HTTP/OAuth. Default counts 35/36 and flag ON 46/47 **measured via real `tools/list`**
> (stdio `--tools all` + fake extension, Labs `pdf` off/on; the OpenCode `plain` surface
> has fewer — `execute` out — and was not measured). No S1–S7 spike compiled. Remaining:
> `chars/4` budget (`maxTokens*4`) without a real tokenizer/target model (LA-P0-03).

### LA-P0 — adopt now (without swapping platform)

| ID | Activity/lane | Scope/files | Verifiable acceptance | Test/measurement | E | Risk/trigger | Pri | Owner/phase |
|---|---|---|---|---|---|---|---|---|
| LA-P0-01 | **APPLIED @ `c00ac0f`** — complete the missing `outputSchema` (`ax_snapshot`/`vault_fill`/`human_control`) | `browse-core` helper `output_schema`/`schema_mismatch` (`lib.rs:548-562,810-825`); `ax_snapshot` `rowse.rs:837`, `vault_fill` `:3085`, `human_control` `human_control.rs:399` (`None` today; `act`/`hunt` already have it) | `structuredContent` validated on the subset (type/properties/required); shape error = generic `isError:true`, never panic; default 35/flag OFF intact | schema test per tool (`schema_mismatch`) + existing relay suite | M | schema too strict rejecting a legitimate extra key — keep the loose semantics ("may carry more keys") | P0 | F3/F4/F5 |
| LA-P0-02 | **AUDITED without change @ `c00ac0f`** — already separated: every tool failure becomes an `isError:true` result; only parse/method/URI become JSON-RPC errors; MCP test covers unknown tool vs protocol errors — separate tool-level ≠ protocol-level error | `browse-core` `ToolOutput`/`isError` (`lib.rs:791-808`) + dispatch `browse/src/mcp.rs` (`rmcp` reference [E]) | invalid request ≠ tool that ran and failed: one becomes an opaque protocol error, the other an `isError:true` visible to the user | unit: malformed request vs tool with error; no regression in current clients | M | a client that today reads every error as a tool may change its reading — test per surface | P0 | F1 |
| LA-P0-03 | **MEASURED @ `2a20502`** (2026-12-15) — **provisional** target model `o200k_base`/GPT-4o + S3 bench on the P3-09 corpus; final target decision = operator/client; `maxTokens*4` continues until then | recorded operator/client decision; versioned 12-page AX corpus (P3-09); compare `chars/4` vs `tiktoken-rs` vs HF `tokenizers` | % median/p95 error: AX `chars/4` 42.88%/46.01% vs o200k; HTML 10.48%; median reduction 92.30% — [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md) | S3 bench of LLM note §5 (same corpus, 3 counters) | M | multi-model target/target swap invalidates the bench — record model+tokenizer+date | P0 | F3 (P3-09) |
| LA-P0-04 | **MEASURED @ `c00ac0f`** — S7 conformance + real counts via `tools/list` (stdio `--tools all`: OFF 35/36, ON 46/47, Labs off/on; matches the docs; `plain` has fewer, not measured) | fixed suite: `initialize` eras + `2026-07-28` discover/_meta, SEP-2640 skills, `plain`/`execute`/`all` surfaces | green cases; **35/36 OFF and 47/46 ON checked via real listing** (today derived [C]); prerequisite of LA-P1-01/02 | S7 suite before/after any SDK swap | M | without it, an SDK swap has no measurable parity | P0 | F1 |
| LA-P0-05 | **KEPT @ `c00ac0f`** — keep the own server as the public contract (decision guard); no SDK promoted | no new agent/MCP SDK in the workspace (`rmcp`/`rust-mcp-sdk`/Rig/Swarms/`llm` only in LA-P1-* spikes) | no dep promoted without spike+parity; 35 default/protocol v3/flag OFF intact; third-party libs never in the tool name | diff review + green LA-P0-04 | S | swapping for aesthetics rewrites relay/skills/surfaces already working | P0 | cross-cutting |

### LA-P1 — with a measured trigger (spike before dependency; choose ≤1 HTTP SDK)

| ID | Activity/lane | Scope/files | Verifiable acceptance | Test/measurement | E | Risk/trigger | Pri | Owner/phase |
|---|---|---|---|---|---|---|---|---|
| LA-P1-01 | `rmcp` 3.14.0 spike (S1) | isolated worktree/`/tmp`: serde+`schemars` structs for `act`+`hunt`; minimal stdio + local Streamable HTTP (Apache-2.0, MSRV 1.88 [E]) | published schema byte-comparable to the current one; `initialize`+`server/discover`; tool/protocol error parity; `tools/list` p95 latency without regression vs own server | S1/S7 harness (LA-P0-04) | M | cost of rewriting while keeping relay/skills; promote only with measured parity | P1 | F1 |
| LA-P1-02 | `rust-mcp-sdk` 2.1.1 spike (S2) | same S1 harness, Axum (MIT, MSRV 1.89 [E-declared]; 2.x only `2026-07-28` stateless, 1.x LTS `2025-11-25`) | same as S1 + local OAuth handshake rejecting a token from another audience/jail (`aud`/`iss`); decision: choose **0 or 1** SDK, never both | S1/S2/S7 harness | M | fast API (0.8→2.1 in 2026); "Tier1/100% conformance" claims are the vendor's, not measured [E-declared] | P1 | F1 |
| LA-P1-03 | Real tokenizer **TRIGGER FIRED** (AX error 42.88% >15%, `2a20502`) — **not started**; only with a target-model decision (S3→promotion) | HF `tokenizers` of the target model (preferred) or `tiktoken-rs` 0.5.9 if OpenAI; cache 1 tokenizer at a time, off the hot frame path; never network in `collect_ax` | go only if median error >15% on the AX corpus **and** p95 <~1% of the snapshot ([P] threshold of the note); measured RSS of the versioned `tokenizer.json` | LA-P0-03 result attached | M | external artifact/versioning; final prompt count remains the client's | P1 | F3 |
| LA-P1-04 | `rstructor` only derive-only harness (S4) | agent text extraction/classification on a fixture (no real page); build `default-features=false, features=["derive"]` first (MIT 0.6.0 [E]) | % valid on 1st attempt and after retry with an explicit cap; token cost of the re-ask; no-go if retry becomes a loop | offline/mock S4 harness | S | 1-author/low-downloads crate; structured-output support varies per provider — measure per provider; never a page/command parser | P1 | cross-cutting (harness) |
| LA-P1-05 | LLM gateway **only** multi-provider + redaction (S6) | candidate outside opencode; PII/secret fixture in prompt+response; license review of the component used | trigger: ≥2 providers outside opencode **and** 0 occurrences in persisted trace/log; semantic cache off with page data; license approved (note ELv2≠OSI) | S6 test of LLM note §5 | M | LangDB→vLLora: ELv2 in the main one [E]; relay redaction (`SECURITY.md` §2) already exists at the right layer — a gateway does not replace `rowser-vault` | P1 | cross-cutting |
| LA-P1-06 | Prompt-injection fuzz (S5) | fixture pages with instructions in AX/text against guarded `act`/`hunt`/`execute` | 0 commands derived from page text (without a valid `backendNodeId`/recheck); any execution = no-go/fix before promoting a new schema | fixture + `act`/`hunt_tool`/`execute_secret_guard` suites | M | the page is untrusted data — delimit data×instruction in the client | P1 | F1/F3 |

### LA-P2 — never / only with an external trigger

| ID | Activity/lane | Scope/files | Verifiable acceptance | Test/measurement | E | Risk/trigger | Pri | Owner/phase |
|---|---|---|---|---|---|---|---|---|
| LA-P2-01 | Candle/mistral.rs outside the browser/relay | local inference, if ever, separate process with weights outside the binary | — (prohibition recorded; reopen only with a measured offline case) | — | — | heavy dependency (CUDA/Metal/WASM, GB weights) in the wrong place; divergent mistralrs versions [E] | P2 | — |
| LA-P2-02 | Never break P6-03 / swap the default / leak context | 35 default tools + flag OFF; semantic prompt cache with page data; LLM provider key in tool arg/page/log | — | diff review | — | each item is a contract/secret regression documented in LLM note §3.5/§4-P2 | P2 | cross-cutting |
| LA-P2-03 | Do not build on deprecated MCP; do not write an own SSE parser | sampling/roots/logging (deprecated SEP-2577 [E]); future SSE via a ready parser (`eventsource-stream`/`sse-stream`) | — | — | — | dead protocol surface / hand-rolled parser without backpressure | P2 | F1 |
| LA-P2-04 | Remote Streamable HTTP + OAuth only with an external client | `2026-07-28` stateless, OAuth 2.1 resource-server (`aud`=Rowser, strict `iss`, scope per surface `plain`≠`execute`); never pure legacy SSE | depends on LA-P0-04 + single choice LA-P1-01/02 | S2 handshake | M | HTTP without OAuth aud/iss = new surface; MCP session-id ≠ OAuth principal | P2 | F1 |

## 8. How to use this backlog

1. The phase orchestrator creates a `CONTRACT.md` per lane pointing to the RA-*
   IDs of the task, with owned files and the common gates above; the result comes back as a
   report + test named in the acceptance.
2. A task without attached measurement does **not** close if the acceptance is numeric
   (RSS flat, ≥1.3×, `dropped>0`, % of tells, parity ≥95%).
3. If the measurement rejects the proposal (e.g. bench <1.3×, spike with a recurring
   crash), close it as "do not do" with the table attached — that is a lane
   success, not a failure.
4. IDs RA-PERF-02/03 and RA-ENG-04..08 have a trigger: without the trigger from
   `RESEARCH-SYNTHESIS.md` §3, they stay queued, not executing.
5. `PF-*` (§6) and `LA-*` (§7) IDs likewise: PF-P0 and the rest of LA-P0 (LA-P0-03
   tokenizer/target model) are cheap measurement/decision and precede PF-P1/LA-P1; a PF/LA spike without an attached go/no-go table does not close, and
   a rejection becomes a documented "do not do" (lane success). Overlaps
   PF-P1-03↔RA-PERF-02, PF-P1-08↔RA-PERF-05 and PF-P0-01↔RA-PERF-01: one measurement,
   two IDs closed with the same evidence.
