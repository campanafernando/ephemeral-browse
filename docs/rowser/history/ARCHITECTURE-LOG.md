# Architecture log

Dated integration and measurement updates extracted from [`../ARCHITECTURE.md`](../ARCHITECTURE.md)
when the architecture doc was made canonical (2026-12-16). Kept as written; newer blocks
supersede older ones. **Current truth: [`../ARCHITECTURE.md`](../ARCHITECTURE.md).**

> Measured state: `ephemeral-browse` fork @ `5d70108` (upstream `anomalyco/browse` v0.4.0 merged),

> working branch `rowser-phase0`, version `0.4.0`. Document in English; identifiers and code

> in English. Source of truth for the current code: `rust/crates/*`.

>

> **Integration update (2026-12-15, `rowser-integration` @ `82efabb`):** on top of the base

> above came the phase 1–5 prototypes and an **integration in progress behind a flag**

> (`OPENCODE_BROWSER_ROWSER_TOOLS=1`, default OFF): Raptor's browser-level driver

> (`1defce1`), Rowser tools in the relay (`8530ab0`), `protocol_send` delegation in

> `GuardedTabDriver` (`efddb6c`), the page's `vault_totp` (`27b14f6`), Flank hardening

> (`401b889`), real Chrome E2E with the `ax_snapshot` fix (`2099625`, `c523906`),

> P0-R3 guard for `execute` (`8c63bdb`), crates `rowser-raptor` (`571385d`) and

> `rowser-pack` (`1cce7ff`), CDP limits measured in P1-11 (`a145376`, see

> [`CDP-LIMITS.md`](../research/CDP-LIMITS.md)), typed launch + Flank geo P1-08/P1-10 (`38f9559`),

> `act` P3-07 (`0704832` + lease `48805e8`) and short soak/failpoints P1-12 (`84c6133`). Source of

> truth for that integration: [`INTEGRATION.md`](../INTEGRATION.md). Live relay, `opencode.json`,

> OpenBao and panel untouched.

>

> **HumanControl update (2026-12-15, final merge `3cc43c1`):** human control became a **native actor**

> of the engine, by operator decision (`ADDENDUM-browser-x-brand.md` §7.2). The prototype

> lives in crate `rust/crates/rowser-stream`, merged into the integration @ `3cc43c1`

> (`659309c`; it was `86833c0` P1 on top of P0 `1abf27f`, base `c523906`): `HumanControl`/`SessionLease`,

> `GatedTab`, WS v1, full CDP input, `rstr1` token, E2E with 2 Raptors, coalesced

> input pump with **p95 asserted ≤250 ms** (measured 54–71 ms), disconnect grace

> (`human_disconnected`), multi-operator arbitration (`busy`; resume replaces),

> pixel-crop (`register_tab_cropped` + `captureScreenshot clip`), `WebhookNotifier` and

> CLI/`contract_json`. **No deploy**; the `human_control` tool exists in the relay behind the

> Rowser flag (`browse-relay/src/human_control.rs`) and the default OFF preserves 35 tools/protocol v3.

> Product/UX contract in [`HUMAN-CONTROL.md`](../HUMAN-CONTROL.md), research/ADRs in

> [`STREAM-RESEARCH.md`](../research/STREAM-RESEARCH.md) and phase 7 in [`ROADMAP.md`](../ROADMAP.md).



> **Phase 3 update (2026-12-15, @ `803902f`):** Perception measured end to end in the

> consolidated report [`PERCEPTION.md`](../PERCEPTION.md): real corpus of 12 pages with a

> median **92.30%** token reduction on `o200k_base` (provisional target; `chars/4` error

> 42.88% on AX → LA-P1-03 triggered; [`PERCEPTION-TOKENS.md`](../research/PERCEPTION-TOKENS.md)),

> round-trip **58/58 = 100%**, p95 for 5k nodes **375 ms O2 / 613 ms debug**, caps

> `MAX_AX_NODES=20_000`/`MAX_AX_BYTES=2_000_000` with `ResourceExhausted`, `mode:"aria"`

> byte-identical to `snapshot`, OOPIF as a measured limitation and SoM on demand

> (`screenshot{som:true}`, B10 first; [`SOM.md`](../SOM.md)). None of this declares Phase 3

> formally closed nor opens P6-03. Visual product surface (north star, not implemented UI):

> [`PRODUCT-VISUAL.md`](../PRODUCT-VISUAL.md) and [`ROADMAP.md`](../ROADMAP.md) §15.

>

> **Reuse of the research (2026-12-15, @ `f70491e`):**

> [`RESEARCH-REUSE.md`](../research/RESEARCH-REUSE.md) maps each research (stream,

> style, engines, style-streaming, perf, LLM/agents) to residual Phase 1,

> Phase 2 and Phase 3+/product, with triggers and "do not do" — no new decision.

> Primary handoff for the next session: `PHASE-1-HANDOFF.md` (session history, not in this
> repository) — Phase 0 gaps → Phase 1 focus → Phase 2 responsibility.

>

> **Consolidated research (2026-12-15):** [`RUST-ENGINES.md`](../research/RUST-ENGINES.md) ·

> [`RUST-STYLE-STREAMING.md`](../research/RUST-STYLE-STREAMING.md) ·

> [`RUST-PERF-LOWLEVEL.md`](../research/RUST-PERF-LOWLEVEL.md) (perf/low-level; `PF-*` backlog) ·

> [`RUST-LLM-AGENTS.md`](../research/RUST-LLM-AGENTS.md) (LLM/agents/MCP; `LA-*` backlog, spikes S1–S7) ·

> [`RESEARCH-SYNTHESIS.md`](../research/RESEARCH-SYNTHESIS.md) (§1A research 5–6) ·

> [`RESEARCH-ACTIONS.md`](../research/RESEARCH-ACTIONS.md). Decision kept: Chromium

> process-per-Raptor until the P6-03 gate; Rust engines only in isolated spikes;

> **@ `eee9661`:** LA-P0-01/02/04/05 applied/audited/measured (`c00ac0f`); PF-* nothing applied; LA-P0-03 pending. *(Superseded on 2026-12-15: LA-P0-03 measured in Phase 3 — see [`PERCEPTION.md`](../PERCEPTION.md) and [`PERCEPTION-TOKENS.md`](../research/PERCEPTION-TOKENS.md).)*

> **CDP path backpressure applied** (`f4312f1`): bounded WS writer

> (`OUTBOUND_QUEUE_CAPACITY=64`, typed timeout), `WS_MAX_MESSAGE_SIZE=128 MiB`,

> latest-only screencast with bounded queue 2 + ack on a single task (queue 64),

> broadcast 512/256, base64 >128 KiB via `spawn_blocking`, `StreamStats`

> (drops/Lagged counted). **Gap-wave update @ `4269f50` (`1f7f178`):**

> RA-STREAM-05 **partial** (`browse-cdp` network bounded 512 + terminal reserve 64,

> console bounded 256 + reserve 1, drop counters; `browse-bidi/src/capture.rs` still

> unbounded, out of scope) and RA-STREAM-07 **applied** (`StreamMetrics`

> frames_sent/dropped_frames/coalesced_frames/status_dropped + additive status JSON +

> ADR-12 ack documented).

> **P6-01 baseline applied** (`e87932d`, [`P6-01-HEADLESS-TELLS.md`](../research/P6-01-HEADLESS-TELLS.md)):

> tells measured on 1 Chrome 159 host; mitigation not applied; formal corpus pending.

>

> **Phase 6 update (2026-12-15, Wave 1 integrated @ `b6398f3`):** the operator

> directive at ~21:25 UTC **records P6-03** (go to execute Phase 6; it is not

> formal acceptance nor proof of the 3 triggers in §4). Measured: **P6-01** corpus of 216

> sessions with 40.1% blocked, but attribution to tells **not proven** and pid ceiling

> ~6 Raptors (memory 22–81) ([`P6-01-CORPUS.md`](../research/P6-01-CORPUS.md));

> **P6-02** CEF prebuilt `156.0.35+…8078.149` measured (wrapper 179/179 in 19.0 s) and

> **recommended, not superseded**, with no runtime executed

> ([`ENGINE-EVAL.md`](../research/ENGINE-EVAL.md)); **P6-04** scaffold `engine/**` + bridge

> `cxx` hello-world 5/5 standalone, no Chromium checkout/build (infeasible on the

> host), Path B CEF recommended; **P6-05** crate `rowser-engine` with

> `trait Engine` + `CdpEngine` + fail-closed `ContentEngine` seam (17 tests,

> rollback at the trait level). **Follow-up `p6-05b` (integrated @ `2716885`,

> commit `46f4406`):** `ContentEngine` drives a **separate host process** over

> closed JSONL v1 (`HostBackend`; `EngineConfig.content_host`;

> `rollback()` resets the host) — crate **26 passed** (lib 6, `conformance_cdp`

> 4 real Chrome, `conformance_memory` 2, `content_host` 9, `selection` 5),

> with **contract parity ×`CdpEngine` and rollback with tripwire proven

> over an in-memory host double** (no `capture()`; `cxx` bridge re-measured

> 5/5 standalone, **not linked** to the workspace). No real CEF/Chromium host

> measured. **§12-6 remains not closed** — consolidation in

> [`P6-ENGINE.md`](../research/P6-ENGINE.md) §6–§7.
