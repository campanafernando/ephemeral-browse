# Rowser — Cross synthesis of the Rust/engine/stream research (decisions, ADRs, real × proposed status)

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> `research-docs` consolidation (2026-12-15). Primary sources:
> (1) `rust-research-report.md` — styleguides, heavy parallelism, Rust in the browser (phases 1–5);
> (2) `stream-research.md` — render/input transport and native HumanControl;
> (3) `rust-engines-research.md` — engines/FFI/automation/headless;
> (4) `rust-style-streaming-research.md` — style/API, streaming/backpressure, CPU-bound, memory/zero-copy;
> (5) `rust-perf-lowlevel-research.md` — extreme perf/layout/low level (code @ `6610597`);
> (6) `rust-llm-agents-research.md` — Rust+LLMs/agents/MCP/tokens/credentials (code @ `6610597`).
> Notes consolidated in this set: `RUST-ENGINES.md`, `RUST-STYLE-STREAMING.md`,
> `RUST-PERF-LOWLEVEL.md`, `RUST-LLM-AGENTS.md`;
> executable backlog: `RESEARCH-ACTIONS.md`. Verified code base:
> worktree `research-docs` @ `0e3ce14` (P0-R4 merge with p5/hunt/act/imprint lanes);
> research 5–6 read @ `6610597` (see §1A) — **no PF-*/LA-* item applied**.
>
> **Markers of this synthesis** (uniform; note the remapping):
> **[E]** external/measured evidence in a source read · **[C]** local verified code/doc ·
> **[P]** proposal/judgment (not a fact nor a measurement).
> In `rust-research-report.md`, `[V]` = verified in a primary source and `[E]` = **estimate**;
> in the remapping to this synthesis, `[V]`→`[E]` and `[E]`-estimate→`[P]`.
> In (2)/(3)/(4), `[E]/[C]/[P]` already coincide with this synthesis.
>
> **Reading rule**: "Applied" only with [C] in the code @ `0e3ce14` (or a named branch
> when the crate has not been merged yet). Everything else is a **proposal** until a test/
> measurement is attached. No deadline is promised by this note.

## 1. What the 4 research notes agree on (locked core)

| Decision | Sources | Status |
|---|---|---|
| Pinned headless Chromium + process-per-Raptor + own `browse-cdp` + v3 extension/35 default tools OFF are the production target for phases 0–5; no Rust engine replaces that today | (3) §1/§4, (1) §3, (4) §1 | **Applied [C]** — it is the current base; see §4 |
| Human action is a native engine actor (`HumanControl`/`SessionLease`, take over/release, same render/input/Flank/pause pipeline), not an external "broadcast"; `captcha-drag` is a temporary bridge | (2) ADR-1, ADDENDUM §7.2 | **Decided [C]** (operator decision); prototype on a separate branch, integration pending |
| Transport v1 = binary WS JPEG + client ack + credit window + server-side crop by default; WebRTC only with a measured trigger | (2) ADR-2/§1.3, (4) §3.5 | **Prototype [C]** in `rowser-stream`; merge/relay pending |
| Mandatory backpressure: bounded channel at every browser event edge; `watch` = latest-only state, `mpsc` = commands, `broadcast` = small fan-out with `Lagged` handled; browser-event `unbounded_channel` is forbidden | (1) §2.4, (4) §3.4, (2) §6 | **Partial [C]**: applied in the new crates and the stream prototype; **pending on the CDP path** (§5) |
| Actor per Raptor owning the CDP session; Pack/Hunt with structured concurrency (`JoinSet`/`Barrier`/RAII semaphores); tree cancellation; siblings never pause for a Flare | (1) §2.1–2.3, (4) §3.2 | **Applied [C]** in `rowser-raptor`/`rowser-pack` (with its own cancel token, without `tokio-util`) |
| CPU-bound off the Tokio worker (`spawn_blocking`/dedicated thread); Rayon only with a bench ≥1.3× and a dedicated pool; never `par_iter` directly in `async` | (1) §2.2, (4) §4 | **Partial [C]**: the boundary exists (image/ffmpeg/QuickJS); screencast/HITL base64 pending; Rayon is **not** a dependency |
| Memory is an accounted resource: per-structure caps (`MAX_*`), RAII reserve per Hunt/Raptor and a typed error instead of OOM; `Arc<Vec<u8>>` for immutable JPEG, `Bytes` only where there is slicing | (1) §2.5, (4) §5 | **Partial [C]**: imprint/QuickJS caps and `Arc<Vec<u8>>` exist; `MAX_AX_BYTES` and the RAII pool are **proposed** |
| Perception via AXTree + `backendNodeId`, pruning, without a secret field's `value`; stable per-node action, never CSS derived from page name/id | (1) §3.3/§4-F3, (3) §3 phase 3 | **Applied behind a flag [C]** (`ax_snapshot` + `act` P3-07) |
| Honest imprint: cookies via `Storage.*` (CHIPS/partitionKey), localStorage via script, full IndexedDB **or** explicit `PartialCapture` — never silent partial | (1) §4-F2, (3) §3 phase 2 | **Applied behind a flag [C]** (atomic 0600 store + partial declaration; real IDB pending) |
| Engine-independent vault: `vault://`, capability/lease/replay, blind fill, `zeroize`; no evaluated engine replaces the vault/lease | (3) §3 phase 5, (1) §4-F5 | **Applied behind a flag [C]** (P5-02/04/05 merged; see §4) |
| Phase 6 (`//content`/CEF/Servo/…) only with the 3 objective triggers + 1.5–2 FTE C++ + **P6-03 operator go/no-go**; in-tree Chromium Rust does not waive the fork | (3) §4, (1) §3.4, `ARCHITECTURE.md` §4 | **Gate closed [C]**: not started; P6-01/P6-02 are measurement/spike, not engine |
| Mechanical style: edition 2024, single `rustfmt`, core lints in deny, `thiserror` in lib/`anyhow` at the edge, `#[expect(reason)]`, `non_exhaustive` + `# Errors` on public API | (1) §1, (4) §2 | **Partial [C]**: edition/rustfmt/core lints done (P0-R4); MSRV/`non_exhaustive`/`# Errors` pending |

Divergences between research notes (resolved here, not reopened):

- **Crop token budget**: (2) proposes a floor of ~46 ms per `captureScreenshot{clip}` ⇒
  crop ~15–20 fps [E]; (4) §3.5 recommends keeping the pipeline with a latest-only `FrameHub`.
  Compatible: crop is a privacy/limited-fluidity mode; `view=full` (screencast) is the
  fluid mode. Neither promises 60 fps on crop.
- **Ack as credit**: (2) designs ack+window as end-to-end credit [P]; (4) ADR-12
  proposes treating the current ack as audit/latency until the chaos test requires real
  credit [P]. **Decision of this synthesis**: implement counters/drop policy first
  (P0-5); blocking credit only if the chaos/backpressure test fails without it.
- **rustfmt `max_width`**: Rust guide = 100 [E]; P0-R4 pinned 160 after measuring churn
  (5118 hunks at 100 × 1740 at 160+Max) [C]. The measured pin applies; revisit only with a new
  measurement (RA-STYLE-02).
- **Pin `1.99.1` × MSRV**: P0-R4 pinned toolchain 1.99.1 [C]; (4) observes stable
  1.100.1 on 2026-12-15 and recommends declaring MSRV instead of pinning latest [E/P].
  Pending: declare `rust-version` and test on it; the current pin is provisional (RA-STYLE-01).

## 1A. Research 5–6 (perf/low-level and LLM/agents/MCP) — consolidated @ `6610597`

`research2-docs` consolidation (2026-12-15) of the notes [`RUST-PERF-LOWLEVEL.md`](RUST-PERF-LOWLEVEL.md)
(343 useful lines; `PF-*` backlog in `RESEARCH-ACTIONS.md` §6) and
[`RUST-LLM-AGENTS.md`](RUST-LLM-AGENTS.md) (445 lines; `LA-*` backlog, spikes S1–S7,
in §8). Code read in both: `rowser-integration` @ `6610597` [C]; external sources
accessed on 2026-12-15 in the §9 tables of the notes [E]. **Real status: nothing of PF-*/LA-*
applied, no bench/spike run in this consolidation** — everything below is a decision/
proposal [P] over [E]/[C] until the task itself measures it.

| Axis | Finding applicable to Rowser | Decision (do not reopen without measurement) |
|---|---|---|
| Perf: bottleneck | `captureScreenshot` floor ~46 ms p50 and CDP input p50 16.64 ms [E]; HumanControl p95 54–71 ms vs 250 ms gate [C]. The Rust/JSON backend is not the bottleneck | Measure before swapping: criterion baseline of 5 hotspots + p99 histogram (PF-P0-01) and dhat frame/drag/AX (PF-P0-02) precede allocator/SIMD/unsafe/io_uring |
| Perf: copies | Chain `text.to_string()` → `Value` parse → `params.cloned()` → base64 decode → `encode_frame` copies the JPEG; `broadcast` of `CdpEvent{Value}` clones per subscriber [C] | Safe cuts without `unsafe`: PF-P1-01 (parse `&text`/move `params`), PF-P1-02 (`Arc<Value>` O(1) fan-out), PF-P1-03 (`BytesMut`+prefix), PF-P1-04 (HITL base64 off the worker) — each with dhat/p99 |
| Perf: build/allocator | Release already LTO fat+codegen-units 1+panic abort+strip; workspace at `opt-level="z"` (hot deps at 3) [C]; the RSS bottleneck is Chrome per Raptor, not the relay allocator [C] | `opt-level=3` per hot package (PF-P1-05) and global allocator (PF-P1-06) only with measured ≥1.1×/−10%; `Arc<Vec<u8>>` JPEG remains correct, `Bytes` only with slicing; `std::simd` nightly in 2026 [E], custom SIMD where `base64`/`sha2`/`png` already cover it = waste; io_uring blocked by default seccomp [E] |
| LLM/MCP: platform | Own stdio server 2 eras + SEP-2640 skills + opencode/Claude/Codex installer is already the single surface [C]; no HTTP/OAuth; counts 35/36 and 47/46 **measured** via real `tools/list` `all` (LA-P0-04, `c00ac0f`; `plain` has fewer, not measured) | **Keep the own server** (LA-P0-05); Rig/Swarms/`llm` do not replace opencode+FEFO (Rowser is an MCP tool, not the agent loop) [P]. Isolated spikes `rmcp` 3.14.0 (LA-P1-01/S1) and `rust-mcp-sdk` 2.1.1 (LA-P1-02/S2): choose 0 or 1 HTTP SDK, never both, only with LA-P0-04/S7 parity |
| LLM/MCP: contract | **LA-P0-01 applied** (`outputSchema` in the 3 tools, `c00ac0f`); **LA-P0-02 audited** (tool errors already `isError:true`); **LA-P0-04 measured** (`tools/list` 35/36/46/47 via stdio `all`); **LA-P0-03 measured @ `2a20502`** (corpus 12 pages, provisional `o200k` target; median reduction 92.30%; `chars/4` AX error 42.88%) — `maxTokens*4` continues until the target decision ([`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md)) | LA-P0-03 measured; real tokenizer (**LA-P1-03**) **trigger fired** (>15%) — only with the target model decided and p95 <~1% of the snapshot; `rstructor` only as a derive harness (LA-P1-04); gateway only multi-provider+redaction (LA-P1-05/S6) |
| LLM/MCP: never | LangDB→vLLora ELv2≠OSI, semantic cache incompatible with secret/page data [E]; Candle/mistral.rs are inference engines, not browsers [E]; sampling/roots/logging deprecated (SEP-2577) [E] | LA-P2-*: never break P6-03, never change the 35 default/flag OFF, never an LLM provider key in context/log, never a semantic cache with page data; Candle/mistral outside the browser without a measured offline case |

Applied × pending map (updated; supersedes the @ `0e3ce14`/`3cc43c1` snapshots where they diverge):

- **Applied [C] (keep, checked against the current docs @ `4269f50`/`6610597`):**
  RA-STREAM-01/02/03/04/06 (`f4312f1`) and RA-STREAM-06 kept; **RA-STREAM-07 applied**
  (`StreamMetrics`, `1f7f178`); **RA-STREAM-05 partial** (`browse-cdp` network/console
  bounded + drop counters; `browse-bidi/src/capture.rs` unbounded remains **pending**,
  out of the lane scope — do not promote to applied); P6-01 baseline (`e87932d`).
- **Pending PF [P]:** PF-P0-01/02 (baseline+dhat), PF-P1-01..08, PF-P2-01..08 —
  see §5 and `RESEARCH-ACTIONS.md` §6. Overlaps with RA-PERF-01/02/05 close with
  the same measurement (one evidence, two IDs).
- **Pending LA [P]:** LA-P0-01..05, LA-P1-01..06 (spikes S1/S2/S4/S5/S6 + tokenizer
  S3), LA-P2-01..04 (never/external trigger) — see §5 and `RESEARCH-ACTIONS.md` §7.

## 2. Adopt now (without new engine/lib measurement)

These are design decisions already closed by the research and cheap to apply as a review/lane
rule — "adopt" here means they hold as a contract for the next lanes,
not that the code is already ready (per-item state is in §4/§5):

1. **Channel policy (ADR-7)**: every browser event edge bounded, with
   justified capacity + drop policy + counter next to the constant.
   State→`watch`, command→bounded `mpsc`, telemetry→small `broadcast` with
   `Lagged` counted. [from (1) §2.4, (4) §3;
   — see the RA-STREAM-* backlog]
2. **CPU boundary (ADR-9)**: CPU > ~1 ms or blocking I/O in `spawn_blocking`/
   a dedicated thread; `std::sync::Mutex` only in a short section without `.await` (lint
   `await_holding_lock` already deny [C]).
3. **Payload (ADR-8)**: `Arc<Vec<u8>>` for an immutable frame; `Value` only for a small
   event; `Bytes`/`BytesMut` only where there is demonstrated slicing.
4. **Native HumanControl behind a flag**: keep 35 default tools and protocol v3
   intact; `rowser-stream` enters the integration behind a flag, never swapping the
   default surface. Transport is a detail; API/UX say "take over/hand back control".
5. **P6-01 measurement designed already** (corpus + % blocked + Raptors/host), without starting
   the engine; S1–S6 spikes isolated and cheap when there is a free lane [from (3) §4-P0/§5].
6. **Review checklist** from `RUST-STYLE-STREAMING.md` §2.4 as a PR/lane gate
   (bounded channel? lock across await? CPU off the worker? secret in Debug?).

## 3. Defer — with an objective trigger (not out of enthusiasm)

| Item | Trigger to open | Source |
|---|---|---|
| P6-01 formal (measure tells) | design it now; formalize when there are measured production sessions or a concrete suspicion of tell-based blocking | (3) §4-P0.4/P1.1, `ROADMAP.md` P6-01 |
| P6-02 (CEF vs `//content` and alternatives) | measured trigger 2: >30% sessions blocked by tells **or** >100 Raptors/host unreachable within budget | (3) §4-P1.1/1.2, `ARCHITECTURE.md` §4 |
| Servo as a serious engine prototype | AX with iframes + per-node action; pass corpus with Cloudflare; MPL-2.0 accepted | (3) §4-P1.3 |
| Ladybird as a candidate | leave alpha: sustained crash drop, stable headless/BiDi, per-Raptor isolation proven | (3) §4-P1.4 |
| WebRTC in HumanControl | (i) real-network p95 >250 ms with binary WS, or (ii) mobile bandwidth > budget with a real corpus, or (iii) continuous-video requirement | (2) ADR-2 |
| Dedicated Rayon pool | criterion bench ≥1.3× median without worse p95 (`jpeg_crop_encode`, `ax_prune`, `imprint_encrypt`, `base64_decode`) | (4) §4.5 |
| `bytes` on the whole frame path | `frame_encode` bench showing ≥1 copy eliminated without latency regression | (4) §5.2/P1-1 |
| Blocking end-to-end credit in the ack | chaos/backpressure test failing with advisory ack + drop policy | (4) ADR-12, (2) §1.3 |
| `crossbeam`/`flume` | concrete MPMC need or a blocking↔async bridge on the same channel | (4) §4.4 |
| RAII memory pool per Hunt/Raptor | measure aggregate RSS per Hunt in a soak; introduce together with `MAX_AX_BYTES` | (1) §2.5, (4) §5.3 |
| `pedantic`/`missing_docs`/`unreachable_pub`/`allow_attributes` lints as a block | clear them per group/crate in their own wave (P0-R4 measured ~3,340 unique warnings in lib) | (4) §2.3, P0-R4 report |
| chromiumoxide/chromey as driver | only a fallback behind the `Engine` trait if spike S6 proves a gain; minimal features | (3) §4-P0.2 |
| thirtyfour/fantoccini as main driver | never as main; only a BiDi/WebDriver conformance harness | (3) §4-P0.3 |

## 4. Never do (with the why, short)

1. **Do not break the P6-03 gate.** Without the 3 signed triggers + operator decision,
   `//content`, CEF-product, Servo-product or a C++ fork are not started. P6-01/P6-02 are
   measurement and a comparative spike — they are not Phase 6. [C: `ARCHITECTURE.md` §4,
   `ROADMAP.md` P6-03, `PHASE-HANDOFF.md` §1–§2]
2. **Do not swap Chromium/process-per-Raptor now.** No alternative delivers
   fidelity + actionable AX + proven Flank + HITL today; Obscura/Oxi are spikes,
   Servo/Ladybird are watch, Blitz/Wry/wasm-bindgen are not agent engines. [E/P: (3)]
3. **Do not add Rayon/`bytes`/a new channel without measurement.** A new lib without a bench is
   supply surface without a proven gain; the gate is criterion ≥1.3× or an eliminated copy. [P: (4)]
4. **Do not break the default surface**: 35 tools, protocol v3 and the
   `OPENCODE_BROWSER_ROWSER_TOOLS` flag default OFF intact until an explicit product
   gate. A new tool enters behind a flag. [C]
5. **Do not use `unbounded_channel` for browser events** nor `tokio::spawn` per
   frame; do not block the CDP reader on a slow consumer. [P: (1)(4)]
6. **Do not hold a lock across `.await`**, do not share `Arc<Mutex<State>>`
   as a global registry, do not `par_iter` on the Tokio worker, do not use
   `block_in_place`. [E/P: (1)(4)]
7. **Do not fake completeness**: Imprint without IDB is an explicit `PartialCapture`; crop is not
   continuous video; AX without `value`; a fake soak does not measure Chromium RSS. [C]
8. **Do not expose a secret through a new engine/lib**: Obscura/Oxi/readmes' own
   credentials do not replace `vault://`+capability+lease; no value in
   log/Debug/error/stream. [C]
9. **Do not treat BrowserContext as a security boundary** nor assume a per-context
   proxy covers WebRTC/DNS/preconnect — validate with an egress test on the
   pinned version; the fallback is process-per-identity. [E/P: (1) §3.2, (3) §3 phase 1]
10. **Do not start a new WebRTC/tiles-CODEC** without the ADR-2 trigger: the measured bottleneck
    is capture/ack/crop (~46 ms/clip, input p50 16.6 ms loopback), not codec. [E: (2)]

Recommendations **already applied in the code** (verification @ `0e3ce14`, [C]):

| Area | Applied | Evidence |
|---|---|---|
| P0-R4 toolchain/rustfmt/core lints | `rust-toolchain.toml` pin 1.99.1, `rustfmt.toml` 160/Max, `[workspace.lints]` core (`correctness`/`suspicious` deny, `await_holding_*` deny, `perf` warn…) in the 13 crates; global fmt | commit `8d88f86`, merge `0e3ce14`; `rust/Cargo.toml`, `rust/rust-toolchain.toml`, `rust/rustfmt.toml` |
| `rowser-raptor` (P1-06) | actor per Raptor: bounded `mpsc` + `oneshot`, `watch` snapshot/exit, `JoinSet`, own parent→child cancel, zero `Mutex` | `571385d`; `rowser-raptor/src/actor.rs:204-209` |
| `rowser-pack` (P1-07/P1-13) + soak (P1-12) | RAII semaphores 16/32/128, `JoinSet`/`Barrier` scheduler, `CollectAll`/`FailFast`, timeout/drain, metadata-only telemetry; short soak + failpoints/supervisor | `1cce7ff`, `84c6133` |
| `rowser-stream` bounded/latest-only (**merged @ `3cc43c1`**) | `FrameHub` `watch` latest-only, output 32 `try_send`, pointer `mpsc(8)`+`MoveSlot`, ack 8; stream-evolve evolution: deadline pump, real crop, disconnect grace, multi-operator busy/resume, webhook notifier, CLI; `human_control` tool behind the flag (`659309c`) | merge `659309c`/`3cc43c1` (was branch @ `1abf27f`+`86833c0`); RA-STREAM-07 later **applied** via `StreamMetrics` (`1f7f178`, see §1A/§5) |
| P0-R3 guard | `browse-script` refuses `eval`/`page.evaluate`/`locator.evaluate`/`query` on a tab with a secret registry, before attach, without the value | `8c63bdb` |
| P1-09 hunt | MCP `hunt` tool behind a flag on the pack scheduler (validation before spawn, cleanup on timeout/partial/failfast) | `26b1b09`, merge `606c540`; `browse-relay/src/rowse.rs` §Hunt |
| P2 store (P2-06/P2-04) | atomic 0600 imprint store, ciphertext-only, survives restart with the key; uncaptured IDB declared as explicit `PartialCapture` | `c7cd575`, merge `467b61a`; `rowse.rs` imprint store |
| P5 vault (P5-02/04/05) | OpenBao KV v2 client in the crate, capability/lease/replay, blind fill adapter | `2b6cc8f`, merge `9584d49` |
| P1-11/process-per-Raptor, Flank, `act` | extension refuses browser-level (`Not allowed`) ⇒ process-per-Raptor; typed `launch_raptor` without fallback; `act` by `backendNodeId` with anti-TOCTOU recheck behind a flag | `a145376`, `38f9559`, `0704832`/`48805e8` |

## 5. Pending — proposal not yet applied (do not count as done)

### P0 stream/backpressure hardening (CDP path) **[P with C presence]**

**Update @ `3cc43c1`:** items 1–5 were **applied** in `f4312f1`
(RA-STREAM-01/02/03/04/06: bounded writer 64, screencast queue 2 + single-task ack,
base64 `spawn_blocking` >128 KiB, broadcast 512/256, `max_message_size` 128 MiB,
`StreamStats`). The 2 min RSS soak without a consumer **was not done**, so the numeric
acceptance of RA-STREAM-02 remains without measurement. Still pending:

6. RA-STREAM-05 **partial** (`1f7f178` @ `4269f50`): `network`/`console` events
   now bounded in `browse-cdp` with drop counters; remaining is `browse-bidi/src/capture.rs`
   production unbounded (out of the lane scope); engine→QuickJS host unbounded —
   `host.rs:115` (keep only with a byte/log cap); relay WS output —
   `handshake.rs:340`, `link.rs:434` to be re-audited by the remaining RA-STREAM-05 lane.
7. In `rowser-stream` (already merged): RA-STREAM-07 root **applied** —
   `StreamMetrics` counts drops (`1f7f178`), never silent; `encode_frame` remains in the
   measurement backlog (RA-PERF-02 ≡ PF-P1-03).

### P0 remaining style/lint **[P]**

- `rust-version`/MSRV missing; pin `1.99.1` provisional without a declared MSRV.
- `pedantic`, `missing_docs`, `unreachable_pub`, `allow_attributes` not enabled
  (measured and deferred in P0-R4). 4 documented `#[allow]` remain (3× `secret.rs`
  from an active lane + 1× `unused_imports`).
- `#[non_exhaustive]` = 0 and `# Errors` = 0 in the `rowser-*` crates (grep @ `0e3ce14`).
- Production `unwrap`/`expect` audit per crate (the pre-P0-R4 count included tests).

### P1 measurement/lib gates **[P]**

- `Bytes`/`BytesMut` on the frame path: no `frame_encode` bench yet.
- Rayon/crossbeam/flume: no bench ≥1.3×; no dependency added (correct).
- `MAX_AX_BYTES`/`MAX_AX_NODES` per tab/snapshot and RAII memory pool: proposed.
- Criterion baselines (base64, crop JPEG, AX prune, imprint encrypt): proposed.

### Research 5–6 — PF/LA **[P]** (status @ `4556f9c`/`803902f`: PF-P0-01 measured, PF-P0-02 blocked; LA-P0-03 measured, LA-P1-03 trigger fired)

- **PF-P0:** baseline of the 5 hotspots p50/p95/p99/p999 **measured @ `4556f9c`** (`PF-P0-01`:
  [`PF-P0-BASELINE.md`](PF-P0-BASELINE.md); `jpeg_crop_encode` 1280×720 p50 12.28 ms,
  `ax_prune` 5k p50 3.04 ms, `frame_encode` 1 MiB p50 21.41 µs); **PF-P0-02 (dhat) blocked**
  (crate outside the offline cache, no valgrind/heaptrack/perf; labeled retained-bytes proxy,
  never called dhat) — without it, any PF-P1-* that depends on allocation does not open. **PF-P1:** frame copies
  (PF-P1-01..04), `opt-level=3` hot package (PF-P1-05), measured global allocator
  (PF-P1-06), AX/header layout (PF-P1-07), AX caps+RAII (PF-P1-08). **PF-P2:**
  SmallVec/FxHash/sha2-SHA-NI/zerocopy/rkyv/bumpalo/rtrb-memfd/io_uring — only with a
  profile/trigger; see `RESEARCH-ACTIONS.md` §6.
- **LA-P0:** LA-P0-01 `outputSchema` **applied**, LA-P0-02 **audited without change**,
  LA-P0-04 **measured** (real `tools/list` 35/36/46/47) and LA-P0-05 **kept** (`c00ac0f`);
  **LA-P0-03 measured @ `2a20502`** (corpus 12 pages, provisional `o200k` target, median 92.30%,
  `chars/4` error 42.88% on AX; `maxTokens*4` continues until the target decision). **LA-P1:** `rmcp` S1 spikes (LA-P1-01) and `rust-mcp-sdk` S2
  (LA-P1-02, choose ≤1), real tokenizer (LA-P1-03, **trigger fired** >15%, only with the target decided), `rstructor`
  derive harness (LA-P1-04), gateway only multi-provider+redaction (LA-P1-05), prompt-injection
  fuzz S5 (LA-P1-06). **LA-P2:** never Candle/mistral in the browser,
  never break P6-03/change the default/semantic cache/key in context, nothing on
  deprecated sampling/roots/logging, remote HTTP only with an external client+OAuth;
  see `RESEARCH-ACTIONS.md` §7.

### Engines/gate **[P]**

- Spikes S1–S6 (Obscura/Oxi/Servo/Ladybird/CDP clients): **not executed**.
- P6-01 formal and P6-02 (CEF mandatory in the comparison): **not opened**; P6-03 untouched.

### HumanControl/stream integration **[C/P]**

- `rowser-stream` outside the integration tree: merge + relay/MCP/UX wiring behind
  a flag pending; `arkose` detector missing; mobile/a11y/SDK/webhook are product
  P1 (part already prototyped in the stream-evolve evolution, without deploy/relay).

## 6. ADRs applicable to Rowser (consolidation)

Status: **decided** = holds as a contract; **proposed** = awaits acceptance from the
operator/orchestrator before becoming a lint/gate. No ADR below reopens P6-03.

| ADR | Decision | Status |
|---|---|---|
| 1 | Human action is a native actor (`HumanControl`/`SessionLease`); transport is a detail; `captcha-drag` = temporary bridge | decided (operator, ADDENDUM §7.2; (2) ADR-1) |
| 2 | Transport v1 = binary WS JPEG + ack/credit + server crop by default; WebRTC only with a measured trigger | decided ((2) ADR-2); blocking credit = see ADR-12 |
| 3 | Token/lease: single-use short TTL, bind `(lease,raptor,tab,origin,challenge,capability)`, rotating ticket, immediate revocation, metadata-only audit | decided ((2) ADR-3) |
| 4 | States `running→challenge_detected→paused→human_active→verifying→resumed\|failed/expired`; siblings never pause | decided ((2) ADR-4) |
| 5 | Crop is a privacy and fluidity boundary; default `crop`, `full` only with an explicit lease + B10 | decided ((2) ADR-5) |
| 6 | Audit = per-lease metadata; opt-in recording via `browse-capture`; never a revealed field | decided ((2) ADR-6) |
| 7 | Channel policy: bounded edge; `watch` state, small `broadcast`, `mpsc` commands; drop policy + counter mandatory | **proposed** ((4) §7) — apply via RA-STREAM-* |
| 8 | Payload: `Arc<Vec<u8>>` immutable frame; `Bytes` where there is slicing; `Value` only for small events | **proposed** ((4) §7) |
| 9 | CPU boundary: `spawn_blocking` always; Rayon only with bench ≥1.3× + dedicated pool | **proposed** ((4) §7) |
| 10 | Toolchain/lints: declared MSRV, single rustfmt, lints per crate wave | **partial**: core decided/applied (P0-R4); the rest proposed |
| 11 | Memory as a resource: RAII reserves per Hunt/Raptor + per-structure caps | **proposed** ((1) §2.5, (4) §7) |
| 12 | Stream ack = audit/latency first; real credit only if chaos requires it | **proposed** ((4) §7) — resolves the divergence with (2), see §1 |

## 7. Quick map per phase (what each research changes)

| Phase | Already applied [C] | Main pending [P] |
|---|---|---|
| 1 Raptor/Flank | process-per-Raptor, typed `launch_raptor`, Flank TZ/locale/UA/viewport/geo, `rowser-raptor`/`rowser-pack`, hunt behind a flag | CDP channel hardening under load (RA-STREAM-*); manual 1 h soak |
| 2 Imprint | encrypted envelope, atomic 0600 store, explicit `PartialCapture` | real IDB or dump; caps validated with a corpus |
| 3 Perception/`act` | `ax_snapshot`, `act` by `backendNodeId` behind a flag | `MAX_AX_BYTES`; `ax_prune` bench before Rayon |
| 4 Flare/HumanControl | Flare token/actor; `rowser-stream` prototype on a separate branch with full input and evolved p95 (54–71 ms in the evolution E2E) | merge + relay/MCP behind a flag; drop counters; `arkose`; WebRTC only with a trigger |
| 5 Vault | OpenBao KV2, capability/lease/replay, blind fill, TOTP | (out of scope of this consolidation) OTP IMAP/webhook before Flare |
| 6 Engine | gate closed; P6-01 measurement design proposed | P6-01/P6-02 only with a trigger; P6-03 is the operator decision |

## 8. Sources per research (summary; full tables in the notes)

- (1) `rust-research-report.md` §5: Rust Style/API Guidelines, Clippy, Edition Guide
  2024, Tokio sync/`select!`/`JoinSet`, `CancellationToken`, Rayon, DataFusion
  `memory_pool`, Servo Book, CDP `browser_protocol.json`, BiDi W3C, Playwright
  contexts, chromiumoxide/fantoccini docs [E].
- (2) `stream-research.md` §8: ADDENDUM §7–7.2, `docs/rowser/*`, code
  `browse-cdp/browse-page/browse-capture/rowser-flare`, current forwarder, local
  Chrome 159 loopback measurement (60 fps/876 KB/s synthetic, clip p50 46 ms) [E/C].
- (3) `rust-engines-research.md` §6: Servo/Ladybird/Blitz/Chromium Rust/Oxidation/
  chromiumoxide/chromey/thirtyfour/fantoccini/Obscura/Oxi/Wry/wasm-bindgen/CEF,
  accessed 2026-12-15 [E].
- (4) `rust-style-streaming-research.md` §8: Style/API Guidelines, Google Rust
  Style, Tokio streams, Biriukov backpressure, Rayon/crossbeam/flume/bytes docs.rs,
  Dantalion, tokio-tungstenite/hyper, Rust Blog 1.100.1/1.99.x [E].
- (5) `rust-perf-lowlevel-research.md` §9: Rust Performance Book, Nomicon, UCG,
  `std::simd` (nightly/#86656), Docker seccomp, cgroup-v2, crates.io/docs.rs pinned
  2026-12-15, code `browser.rs`/`protocol.rs`/`rowse.rs` @ `6610597` [E/C].
- (6) `rust-llm-agents-research.md` §7: `rmcp` 3.14.0, `rust-mcp-sdk` 2.1.1, MCP
  2026-07-28, Rig/Swarms RS, `rstructor`/`schemars`, HF `tokenizers`/`tiktoken-rs`,
  Candle/mistral.rs, LangDB→vLLora (ELv2) + MCP/surface/rowse code @ `6610597` [E/C].

Local verification of this consolidation [C]: `git log`/`ls`/`grep` in
`/tmp/opencode/research-docs` @ `0e3ce14` (lines and absences cited in §4/§5);
research 5–6 consolidated in lane `research2-docs` @ `6610597` without running code.
Limitation: no binary, bench or test was run in these documentation lanes.
