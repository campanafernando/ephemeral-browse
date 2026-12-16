# Research and evidence notes

Dated research and evidence records for Rowser, kept as written at their commits. Each note
carries a banner with its date; statements about product state may be outdated. **Canonical
current documentation: [`../README.md`](../README.md).**

Markers used across these notes: `[E]` external/measured source, `[C]` local repo/doc at the
commit named in the note, `[P]` proposal, `[M]` measured locally.

## Engine, stream and perception

| Note | Subject |
|---|---|
| [`CDP-LIMITS.md`](CDP-LIMITS.md) | Measured relay/extension `chrome.debugger` limits (P1-11) and the process-per-Raptor decision. |
| [`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md) | Egress, proxy, WebRTC and DNS measurements through the tool path. |
| [`ENGINE-EVAL.md`](ENGINE-EVAL.md) | P6-02: prebuilt CEF vs `//content` evaluation (recommended, no runtime). |
| [`P6-ENGINE.md`](P6-ENGINE.md) | Phase 6 consolidation: P6-01..P6-05 evidence and the honest §12-6 table. |
| [`P6-01-CORPUS.md`](P6-01-CORPUS.md) | Detection matrix over 216 Raptor sessions and Raptors/host capacity. |
| [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) | Headless/CDP tells baseline on one host. |
| [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md) | Token measurements over a 12-page corpus (LA-P0-03 / P3-09). |
| [`PF-P0-BASELINE.md`](PF-P0-BASELINE.md) | Performance baseline PF-P0-01/PF-P0-02 (dhat blocked) and P6-01 state. |
| [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md) | Render/input transport research, measurements and ADRs for native HumanControl. |
| [`IMPRINT-PROFILE-COPY.md`](IMPRINT-PROFILE-COPY.md) | P2-10 stopped-profile copy decision and why it is not wired. |

## Rust, engines and agent stacks

| Note | Subject |
|---|---|
| [`RUST-ENGINES.md`](RUST-ENGINES.md) | Rust engines, FFI, automation and headless options for agents. |
| [`RUST-LLM-AGENTS.md`](RUST-LLM-AGENTS.md) | Rust + LLM/agent stacks: type safety, MCP/SSE streaming, tokens, credential isolation. |
| [`RUST-PERF-LOWLEVEL.md`](RUST-PERF-LOWLEVEL.md) | Extreme performance, memory layout and low-level Rust. |
| [`RUST-STYLE-STREAMING.md`](RUST-STYLE-STREAMING.md) | Style/API guidelines, async streaming/backpressure and zero-copy. |
| [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md) | Cross synthesis of the research: decisions, ADRs, real × proposed. |
| [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) | Actionable `RA-*`/`PF-*`/`LA-*` backlog with applied status. |
| [`RESEARCH-REUSE.md`](RESEARCH-REUSE.md) | How to reuse the research docs in later phases. |

## Human intervention and product UX

| Note | Subject |
|---|---|
| [`RESEARCH-INTERVENTION-BRIDGE.md`](RESEARCH-INTERVENTION-BRIDGE.md) | Minimal human-intervention bridge (visual research). |
| [`RESEARCH-BRIDGE-ARCHITECTURE.md`](RESEARCH-BRIDGE-ARCHITECTURE.md) | Bridge architecture for the same problem. |
| [`RESEARCH-WORKFLOW-LEARNER-UX.md`](RESEARCH-WORKFLOW-LEARNER-UX.md) | Rust × automation × UI/UX for non-experts: state translation, anti-fatigue queue, handoff. |

## Hosting and the modern browser landscape

| Note | Subject |
|---|---|
| [`RESEARCH-INFRA-HOSTING.md`](RESEARCH-INFRA-HOSTING.md) | Dated vendor prices, capacity model, Rust build/CI and hosting recommendation. |
| [`RESEARCH-MODERN-BROWSERS-AGENTIC.md`](RESEARCH-MODERN-BROWSERS-AGENTIC.md) | Dated survey of modern browsers, agentic automation products and orchestration frameworks. |
