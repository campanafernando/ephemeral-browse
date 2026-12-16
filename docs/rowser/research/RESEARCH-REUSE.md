# Rowser — Reuse of the research in the next phases (addendum)

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> Reuse addendum, **no new decision**. It consolidates where each research already done
> (1–6) should be reused in Phases 1-residual, 2, 3+ and product, without redoing
> measurement or reopening an ADR. Measured code state: integration @ `9bef366`
> (code `eee9661`), docs @ `f70491e`; Phase 1 gates: 1 h soak measured, test8
> **1094 passed / 0 failed / 2 ignored**, fmt/clippy 0 (§12 ROADMAP).
> Next session: `PHASE-1-HANDOFF.md` (session history, not in this repository)
> (Phase 0 gaps first → Phase 1 focus → Phase 2 responsibility). Detailed Phase 2 playbook:
> `PHASE-2-HANDOFF.md` (same session history).
> English prose; ids/paths EN; no secret/PII. Executable backlog:
> [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md); synthesis/ADRs 1–12:
> [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md).

## How to use this addendum

1. Before opening a new lane, look up the research in the §7 table: if already decided/measured, the lane **reuses** it (cites doc/ID/test), it does not re-research.
2. An item with a trigger only opens with the trigger measurement attached; a rejection becomes a documented "do not do" (lane success, `RESEARCH-ACTIONS.md` §8).
3. No reuse breaks: 35 default tools/flag OFF, protocol v3, gates F/G1/G2, token/values never in output/log/audit, **P6-03**.
4. Consumption order: Phase 1 residual (§12 acceptances) → Phase 2 (imprint/store/clone/stream) → Phase 3+ (AX/token/perf) → product (stream/HumanControl); engines only with a trigger.

## 1. stream-research — binary WS, HumanControl, input/coords

**Artifacts:** [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md) (transport, measurements,
ADRs), [`HUMAN-CONTROL.md`](../HUMAN-CONTROL.md) (product/UX), crate
`rowser-stream` + `human_control` tool, `reports/` from the research lane.

**Locked decisions — do not redo:**
- Transport v1 = **binary WS JPEG + `seq` + ack/credit + server-side crop**; WebRTC only with a trigger (ADR-2): real-network p95 >250 ms with WS, mobile bandwidth exceeded with a real corpus, or a continuous-video requirement.
- Human action is a **native engine actor** (`HumanControl`/`SessionLease`, take over/release, same render/input/Flank/pause pipeline); transport is a detail, never "video stream" in the API/UX (ADR-1/addendum §7.2).
- States `running→challenge_detected→paused→human_active→verifying→resumed`, or `failed/expired` with fallback; Hunt siblings never pause (ADR-4).
- Token `rstr1` single-use HMAC/TTL/bind `(raptor,tab,origin,challenge)`, replay/revocation/rate-limit; **token never in output/audit/error/chat/log**
  — out-of-band delivery (`take_pending_token`/webhook/panel) (ADR-3).
- Full input already designed/prototyped: interpolated pointer/drag, wheel,
  keyboard/text, IME, touch/pinch, focus. Single truth of coords:
  client sends a fraction of the crop → server resolves crop→CSS→DPR (DPR metadata only).
  p95 input asserted ≤250 ms (measured 54–71 ms in the evolved prototype).
- Audit metadata only; opt-in recording via `browse-capture`; never a revealed field (ADR-6).
- Crop = privacy/fluidity boundary (~46 ms/clip, poll, not continuous video);
  `full` only with an explicit lease + B10 guard (ADR-5).

**Reuse:**
- **Phase 1 residual:** close the `protocol_send` gate in the relay dispatch and the
  B10 guard (revealed password) in the stream from the research design — without swapping
  transport. Measure real p95 only if formal acceptance requires a non-loopback network.
- **Phase 2:** ask "does clone/imprint change the session?" — clone is state
  (cookies/storage), not stream; **measure** whether the cloned session sustains
  HumanControl without re-arming the lease. Do not couple clone to WS.
- **Phase 3+/product (Phase 4/product §14 ROADMAP):** SDK/UI/mobile/a11y, events/
  webhook, challenge detection (arkose/FunCaptcha), visible states,
  disconnect→`human_disconnected`/resume — all already specified in
  `HUMAN-CONTROL.md` §9–§13/STREAM-RESEARCH §5–§6; implement, do not re-research.
- **Do not:** start WebRTC/QUIC/tiles-CODEC without the ADR-2 trigger; expose the token;
  promise 60 fps on crop poll; treat `captcha-drag` (bridge) as an engine.

## 2. rust-research-report — style/API, lints, parallelism, P0-R4

**Artifacts:** `rust-research-report.md` (origin of
`RUST-STYLE-STREAMING.md` §2 and `RESEARCH-SYNTHESIS.md` §1–§2); P0-R4 core delivery
(`8d88f86`): edition 2024/resolver 3, pin 1.99.1, `rustfmt.toml`
160/Max, `[workspace.lints]` core in the 14 crates.

**Reuse as a guardrail for every lane (F/G1/G2):**
- Mechanical style: single fmt, core clippy deny, `thiserror` in lib/`anyhow` at the
  edge, `#[expect(reason)]` instead of a new `#[allow]`, no `Mutex` across `.await`,
  bounded channels, CPU-bound in `spawn_blocking`, typed error instead of panic.
- Gates F (`cargo fmt --all -- --check`), G1 (clippy `-D warnings`), G2
  (workspace `--test-threads=1`, real Chrome, no new skip) apply to
  **every new `rowser-*` crate** and to any Phase 1/2/3+ lane.
- Parallelism (actors/`JoinSet`/RAII semaphores/tree cancel) already applied in
  `rowser-raptor`/`rowser-pack`: reuse the pattern, do not redesign the scheduler.

**Pending (backlog `RA-STYLE-01..08` in [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) §2):**
declared MSRV/`rust-version` (01), `rustfmt` 160×100 only with measurement (02),
`pedantic` per crate wave (03), `missing_docs`+`# Errors`/`# Panics` (04),
`unreachable_pub` per wave (05), `allow_attributes` deny/`expect` policy (06),
`#[non_exhaustive]` on public errors (07), `unwrap`/`expect` audit (08).
Each closes per wave/crate with the lane gate; none blocks Phase 2 if the
new lane is born already clean on the core lints.

**Do not:** enable the lint block on the whole workspace at once (churn
measured ~4186 lines in P0-R4); new `allow` without justification; change the
toolchain pin without measuring MSRV.

## 3. rust-engines-research — Chromium/CDP, alternatives, Phase 6 gate

**Artifacts:** [`RUST-ENGINES.md`](RUST-ENGINES.md) (scorecard, 0–6 cross
§3, promotion criteria §4, spikes S1–S6 §5); baseline
[`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md); P6-01/02/03 gates in
[`ROADMAP.md`](../ROADMAP.md) §9.

**Locked decisions — do not swap the engine now:**
- Production target phases 0–5 = **pinned headless Chromium + process-per-Raptor +
  our own `browse-cdp` + v3 extension/35 tools** (flag OFF intact).
- `chromiumoxide`/`chromey`: only **reference/fallback** behind the `Engine` trait
  (minimal features); spike S6 measures types/backpressure, it does not replace the driver.
- `thirtyfour`/`fantoccini`: only a WebDriver/BiDi **conformance harness**
  against `browse-bidi`/`browse-conformance`, never the main driver.
- Wry/wasm-bindgen/Blitz: only future surfaces (panel UI, no-JS preview,
  Wasm logic in the stream client) — never a Raptor/agent engine.
- **CEF enters as the 1st comparator in P6-02** (alongside `//content`), never a
  product before the gate. Servo/Ladybird/Obscura/Oxi = watch/spikes S1–S5.
- P6-01 baseline done (1 host, tells measured); formal corpus ≥200 sessions only
  with a trigger. **P6-03 = operator go/no-go — Phase 6 does not start without it.**

**Reuse:**
- **Phases 1–2 as a guardrail:** any proposal to "swap the automation driver/lib"
  goes through the `RUST-ENGINES.md` §3–§4 screen (what the phase requires ×
  what the alternative proves). Kill/egress/407/AX already proven on the pinned Chromium
  are the baseline; an alternative without parity does not reopen the decision.
- **P6-01 tells as a reusable baseline:** the baseline corpus/method
  (`headless_tells`) is the seed of the formal corpus; a new flake/tell enters as a
  measurement compared to the baseline, not as a new opinion.
- **Backend promotion criteria (all, same pinned corpus):** action
  parity ≥95% (P3-10 target); distinct egress + 407 proven; AX without exposing
  `value`; HumanControl without latency regression; **and** RSS −50% at equal
  parity **or** >100 Raptors/host within budget. Without that, a spike does not become a dep.
- **Do not:** rewrite Raptor/CDP/extension out of enthusiasm; spike with a
  secret/live browser/relay; promise a Rust engine as a replacement today.

## 4. rust-style-streaming-research — channels, blocking, zero-copy

**Artifacts:** [`RUST-STYLE-STREAMING.md`](RUST-STYLE-STREAMING.md) §2–§5;
RA-STREAM application in [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) §1/§3.

**Already applied (reuse, do not re-implement):** bounded WS writer 64 + typed
timeout, `max_message_size` 128 MiB, latest-only screencast (queue 2 + single-task
ack), base64 >128 KiB in `spawn_blocking`, broadcast 512/256, `StreamStats`
(RA-STREAM-01..04/06, `f4312f1`); RA-STREAM-05 **partial** (network 512+reserve
64, console 256+reserve 1, drop counters; `browse-bidi/src/capture.rs` still
unbounded); RA-STREAM-07 applied (`StreamMetrics`, advisory ack ADR-12).

**Reuse in the next phases:**
- **Phase 2 (store/crypto/soak/clone):** bounded channels with a justified cap
  + drop/`Lagged` counted at every new edge (clone pump, store GC/events,
  soak metrics); `spawn_blocking` for crypto/base64/JPEG above the threshold;
  `watch`=latest-only state, `mpsc`=command, small `broadcast`.
- **Phase 2 metrics/soak:** metadata-only counters (`frames/dropped/coalesced/
  status_dropped` + imprint analogues) as an observability contract —
  measure RSS/fds with the counters on, as in the Phase 1 1 h soak.
- **Phase 3+ (AX):** RAII pool/`MAX_*` (§5 of the note) enters together with AX
  caps (PF-P1-08 ≡ RA-PERF-05); bench `ax_prune` before any Rayon.
- Remaining named items: close RA-STREAM-05 (`browse-bidi/src/capture.rs` bounded or
  documented reason) and rerun the 2 min RSS soak without the RA-STREAM-02 consumer
  only if formal acceptance requires it — do not repeat the 1 h soak already measured.

**Do not:** `unbounded_channel` for browser events; `tokio::spawn` per
frame; lock across `.await`; add **Rayon/crossbeam/flume** without a bench
(criterion ≥1.3× median, dedicated pool, no worse p95 in `jpeg_crop_encode`/
`ax_prune`/`imprint_encrypt`/`base64_decode`); broad `Bytes` without proven copy
elimination (RA-PERF-01/02/03).

## 5. rust-perf-lowlevel-research — baseline, copies, caps

**Artifacts:** [`RUST-PERF-LOWLEVEL.md`](RUST-PERF-LOWLEVEL.md) §6–§7;
`PF-P0/P1/P2` backlog in [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) §6.
**No PF item applied** — everything is a measurement order, not a promised gain.

**Facts:** the bottleneck is Chrome/compositor (`captureScreenshot` p50 ~46 ms, input p50 16.6 ms [E]; HumanControl p95 54–71 ms [C]), not Rust/JSON. Release already has LTO+codegen 1+panic abort+strip; workspace at `opt-level="z"`. Frame copies are the cheap target, only after the baseline.

**Reuse:**
- **Phase 2 — PF-P0 first:** criterion baseline of the 5 hotspots + p99 histogram (PF-P0-01 ≡ RA-PERF-01) and dhat frame/drag/AX (PF-P0-02) precede any cut; they are the ruler for the 100-clone soak (P2-09) and the imprint budgets (same harness as Phase 1: RSS slope, fds, p95/p99).
- **Phase 2 — PF-P1 with go/no-go per item:** copy cuts (PF-P1-01 parse
  `&text`/move `params`; PF-P1-02 `Arc<Value>` fan-out; PF-P1-03 `encode_frame`
  `BytesMut`; PF-P1-04 base64 HITL off the worker), `opt-level=3` per hot
  package (PF-P1-05, ≥1.1×), global allocator mimalloc→jemalloc (PF-P1-06,
  p99 −10% **or** RSS −10%), typed AX layout/`FrameHeader.kind` without `String`
  (PF-P1-07), `MAX_AX_BYTES`/`MAX_AX_NODES` + RAII reserve (PF-P1-08).
  Imprint enters the same benches (`imprint_encrypt`, clone soak).
- **Phase 3:** AX budgets (§12 Phase 3: p95 <500 ms/5k nodes, caps per tab/
  snapshot) measured with PF-P0-01/PF-P1-08; a cap without a P3 corpus becomes a guess — calibrate.
- **Phase 4/stream:** PF-P1-03/04 and PF-P0-02 (frame dhat) before touching the
  frame path; `Arc<Vec<u8>>` remains correct for immutable JPEG.
- **PF-P2 only with a profile/trigger:** internal `SmallVec`/FxHash, `sha2` SHA-NI
  instead of hand-rolled, `zerocopy` (only if the header is >5% of the frame), `rkyv`/`bumpalo`
  for transient/large artifacts, `rtrb`/memfd shm only with a separate
  process + security gate, isolated io_uring spike in `/tmp` (seccomp blocks
  it by default in the container [E]).

**Do not:** new `unsafe` outside `rowser-ffi` (Phase 6); allocator/SIMD/
io_uring/arena/shm without measuring; expect Chrome RSS to drop via the relay
allocator (Chromium RSS is a separate process); `Bytes` by inertia.

## 6. rust-llm-agents-research — own MCP, outputSchema, tokens

**Artifacts:** [`RUST-LLM-AGENTS.md`](RUST-LLM-AGENTS.md) §3–§5; `LA-P0/P1/P2`
backlog + spikes S1–S7 in [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) §7.

**Locked decisions:**
- **Keep our own MCP server** stdio 2 eras (`2025-11-25`…`2024-11-05` +
  `2026-07-28` discover/_meta) + SEP-2640 skills + opencode/Claude/Codex/etc.
  installer (LA-P0-05). Rowser is an MCP tool; Rig/Swarms/`llm`
  do not replace opencode+FEFO (the agent loop stays outside).
- `rmcp` 3.14.0 (S1/LA-P1-01) and `rust-mcp-sdk` 2.1.1 (S2/LA-P1-02): only **isolated
  spikes**, choose **0 or 1** HTTP SDK, never both, only with parity.
- Real tokenizer (LA-P1-03/S3) only with a measured error >15% (note threshold).
  `rstructor` only as a derive harness (LA-P1-04); gateway only multi-provider+redaction
  with an approved license (LA-P1-05/S6 — note ELv2≠OSI for LangDB→vLLora).
- **Do not:** Candle/mistral.rs in the browser/relay; semantic cache with page
  data; LLM provider key in context/log/tool arg; break P6-03/change the
  default 35/flag OFF; build on deprecated sampling/roots/logging (SEP-2577);
  hand-rolled SSE without a parser/backpressure.

**Already applied @ `eee9661` (reuse as contract):**
- LA-P0-01: `outputSchema` in `ax_snapshot` (object only in `mode:"ax"`;
  `compact`/`aria` text without `structuredContent`), `vault_fill` (mirrors
  `fill_secret`), `human_control` (loose, no `required`, no token field).
- LA-P0-02: audited without change — tool failures are already `isError:true`;
  only parse/method/URI become protocol errors (`-32700`/`-32601`), with a
  `mcp_protocol` test covering unknown tool × protocol.
- LA-P0-04: counts **measured** via real stdio `tools/list` `--tools all` +
  fake extension — OFF **35/36**, ON **46/47** (Labs `pdf` off/on; the OpenCode
  `plain` surface has fewer, not measured).

**Reuse:**
- **Phase 2:** new tools (`imprint_save`/`imprint_clone` and the like) are born with
  `outputSchema` in the LA-P0-01 pattern (shape error = generic `isError:true`,
  never panic; loose schema "may carry more keys") and join the
  `mcp_protocol`/real `tools/list` conformance suite — a new count is always measured,
  never derived in a doc.
- **Phase 2/3 token budget:** **LA-P0-03 measured (2026-12-15, `2a20502`):** AX corpus of 12
  real pages, median reduction **92.30%** in `o200k_base` (GPT-4o **provisional** target;
  DeepSeek 1214 without a public tokenizer, final decision = operator/client); `chars/4` vs `o200k`
  on AX: median error **42.88%** → **LA-P1-03 triggered** (>15%). Before promising a token number
  for Hunt/AX snapshots, the target must be decided and (if the trigger is accepted) the real
  tokenizer adopted in the perception budget. Today `maxTokens*4` remains a declared heuristic.
- **Phase 3+/product:** FEFO/opencode/Claude/Codex consume the same own
  server; any S1/S2 spike runs in the S7 harness (eras, skills, `plain`/`execute`/`all`
  surfaces) with a go/no-go table — without parity, it does not promote.

## 7. Master table: artifact/research → use per phase

| Artifact / research (doc) | IDs | Phase 1 residual | Phase 2 | Phase 3+ / product | Trigger | Do not |
|---|---|---|---|---|---|---|
| stream-research — [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md), [`HUMAN-CONTROL.md`](../HUMAN-CONTROL.md), crate `rowser-stream` | ADR-1..6/12, H7-* (ROADMAP §14) | close `protocol_send`/B10 from the design; p95 only if acceptance requires a real network | measure the cloned session under HumanControl (do not couple clone↔WS) | SDK/UI/mobile/a11y/webhook, arkose/FunCaptcha detection, multi-operator | WebRTC: ADR-2 (real p95>250 ms, mobile bandwidth, continuous video) | expose token; promise crop=video; WebRTC without trigger |
| rust-research-report (style) — synthesis §1/§2 in [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md) | P0-R4, RA-STYLE-01..08 | F/G1/G2 gates in every formal-acceptance lane | same guardrail in `rowser-imprint`/store crates | per-crate waves (`pedantic`/`missing_docs`/`non_exhaustive`/`# Errors`) | MSRV measured (RA-STYLE-01) before changing the pin | block lint across the workspace; new `allow` without reason |
| rust-engines-research — [`RUST-ENGINES.md`](RUST-ENGINES.md), [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) | RA-ENG-01..08, S1–S6, P6-01/02/03 | §3–§4 screen for any driver swap; tells baseline as the ruler | "do not swap the engine" guardrail in imprint/clone | P6-01 formal → P6-02 (CEF 1st) → P6-03 operator | trigger 2: >30% blocked **or** >100 Raptors/host unreachable | break P6-03; spike with a secret/live relay |
| rust-style-streaming-research — [`RUST-STYLE-STREAMING.md`](RUST-STYLE-STREAMING.md) | RA-STREAM-01..07, RA-PERF-01..06 | remaining RA-STREAM-05 (`browse-bidi`) only if acceptance requires it | bounded channels+counters in store/clone/soak; `spawn_blocking` crypto/base64 | AX caps + RAII pool (RA-PERF-05/06) | Rayon ≥1.3×; `Bytes` with a copy eliminated; crossbeam/flume with an MPMC case | unbounded event; spawn per frame; lib without bench |
| rust-perf-lowlevel-research — [`RUST-PERF-LOWLEVEL.md`](RUST-PERF-LOWLEVEL.md) | PF-P0-01/02, PF-P1-01..08, PF-P2-01..08 | ruler for formal caveats (do not repeat the 1 h soak) | PF-P0 baselines before the 100-clone soak; `imprint_encrypt` in the benches | AX budgets (p95<500 ms/5k), caps, typed layout | alloc/SIMD/io_uring/rkyv/shm only with a profile (PF-P2) | `unsafe`/allocator/io_uring without measuring; expect Chrome RSS to drop |
| rust-llm-agents-research — [`RUST-LLM-AGENTS.md`](RUST-LLM-AGENTS.md) | LA-P0-01..05, LA-P1-01..06, LA-P2-01..04, S1–S7 | real `tools/list` conformance as surface evidence | `outputSchema` in `imprint_*`; `mcp_protocol` tests | LA-P0-03 **measured** (92.30% o200k; LA-P1-03 triggered) → real tokenizer only with a decided target | S1/S2 spikes (≤1 SDK) only with S7 parity | rmcp+SDK together; Candle/mistral in the browser; semantic cache with page data |

## 8. Links

- Synthesis/ADRs: [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md) (§1A research 5–6).
- Executable backlog/IDs: [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) (RA-*/PF-*/LA-*).
- Phases/§12: [`ROADMAP.md`](../ROADMAP.md); design: [`ARCHITECTURE.md`](../ARCHITECTURE.md).
- Stream/HumanControl: [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md) · [`HUMAN-CONTROL.md`](../HUMAN-CONTROL.md).
- Engines/P6: [`RUST-ENGINES.md`](RUST-ENGINES.md) · [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md).
- Next session (contract): `PHASE-1-HANDOFF.md`; Phase 2 playbook: `PHASE-2-HANDOFF.md`
  (session history, not in this repository).
