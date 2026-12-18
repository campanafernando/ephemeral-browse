# Research and evidence notes

Dated research and evidence records for Rowser, kept as written at their commits. Each note
carries a banner with its date; statements about product state may be outdated. **Canonical
current documentation: [`../README.md`](../README.md).** Active workstreams map:
[`../ACTIVE-BACKLOG.md`](../ACTIVE-BACKLOG.md); F15 local UI note:
[`../PRODUCT-UI-CONSOLIDATION.md`](../PRODUCT-UI-CONSOLIDATION.md).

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
| [`CAPACITY-ADMISSION.md`](CAPACITY-ADMISSION.md) | Hunt admission control (weighted bounded queue, env limits) and real-Chrome capacity waves 1/4/6 with the pid-ceiling reading. |
| [`CEF-RUNTIME-SPIKE.md`](CEF-RUNTIME-SPIKE.md) | CEF runtime spike: headless CEF host speaking HostOp JSONL v1 driven through `ContentEngine`; measurements and limits (§12-6 still open). |
| [`OTP-TLS.md`](OTP-TLS.md) | IMAP implicit TLS 993 transport for the OTP resolver (rustls, verification always on) with loopback TLS test evidence. |
| [`P6-01-EGRESS.md`](P6-01-EGRESS.md) | Controlled-egress readiness for attribution (opt-in harness, host egress inventory, protocol, operator gate). |
| [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) | Headless/CDP tells baseline on one host. |
| [`PERCEPTION-TOKENS.md`](PERCEPTION-TOKENS.md) | Token measurements over a 12-page corpus (LA-P0-03 / P3-09). |
| [`PF-P0-BASELINE.md`](PF-P0-BASELINE.md) | Performance baseline PF-P0-01/PF-P0-02 (dhat blocked) and P6-01 state. |
| [`STREAM-RESEARCH.md`](STREAM-RESEARCH.md) | Render/input transport research, measurements and ADRs for native HumanControl. |
| [`IMPRINT-PROFILE-COPY.md`](IMPRINT-PROFILE-COPY.md) | P2-10 stopped-profile copy decision and why it is not wired. |
| [`ENGINE-PERFORMANCE-PARALLELISM.md`](ENGINE-PERFORMANCE-PARALLELISM.md) | Front 3 synthesis (2026-12-17): capacity/admission, scheduler, Rust latency, AX/tokens/SoM, M3/O2 idle protocol, case catalogs, CDP vs CEF memo, residuals, Railway phase 1. |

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
| [`FRONTEND-MINIMAL-TOUCH.md`](FRONTEND-MINIMAL-TOUCH.md) | Front 1 synthesis (2026-12-17): minimal-touch frontend spec — stack, relay delivery, exception queue, secret-safe surfaces, Flare WS/auth/recovery, Railway containment, operator decisions. |
| [`EXTENSION-HANDOFF-RESOURCES.md`](EXTENSION-HANDOFF-RESOURCES.md) | Front 2 synthesis (2026-12-17): browser-family integration (Chromium/Firefox BiDi), extension bridge/protocol v3, selective handoff/isolation/security, resource alerts/guardrails, profile-copy limits. |
| [`FRONTEND-P0-STATIC-SHELL.md`](FRONTEND-P0-STATIC-SHELL.md) | Implementation note (2026-12-17): F12 P0 static preview shell served at `/ui/` (headers/CSP, fallback, Handoff/Hunts/Vault/Settings IA, disabled static previews), measured budget, `@opencode/ui` removal and extension decoupling, gate evidence and open operator gates; no live data. §10–§11 add F13/F14 baseline and F15 local UI addendum (not deployed). |
| [`../PRODUCT-UI-CONSOLIDATION.md`](../PRODUCT-UI-CONSOLIDATION.md) | F15 local product-style static UI overhaul (2026-12-18): desktop tabs, mobile bottom nav, static intent tile, progressive disclosure, tokens; measured UI 23,138 B / index 8,126 B; kept P0 contract and open gates; not deployed. |

## Hosting and the modern browser landscape

| Note | Subject |
|---|---|
| [`RESEARCH-INFRA-HOSTING.md`](RESEARCH-INFRA-HOSTING.md) | Dated vendor prices, capacity model, Rust build/CI and hosting recommendation. |
| [`LOW-COST-V1.md`](LOW-COST-V1.md) | One-page low-cost pluggable V1 hosting brief (P0 single x86 host, ≈ €6–20/month; operator gate). |
| [`RESEARCH-MODERN-BROWSERS-AGENTIC.md`](RESEARCH-MODERN-BROWSERS-AGENTIC.md) | Dated survey of modern browsers, agentic automation products and orchestration frameworks. |

## Platform, coupling and decoupling

| Note | Subject |
|---|---|
| [`OPENCODE-DECOUPLING.md`](OPENCODE-DECOUPLING.md) | Read-only OpenCode coupling inventory at `78754c5`: fork/upstream compatibility to keep (browse-* crates, protocol v3, extension, MCP env), direct OpenCode product assumptions to decouple (`opencode.json`, client surface, session metadata, dev-env paths, npm identity), and agent-first MCP → optional CLI seams. |
| [`HARNESS-PLUG-AND-PLAY-FEFO.md`](HARNESS-PLUG-AND-PLAY-FEFO.md) | Front 4 synthesis (2026-12-17): harness adapters (OpenCode/Codex/Claude/Gemini), OpenCode-as-product + decoupling path, FEFO low-cost routing/governance, websearch pricing/benchmark engine + trust defenses. |

## Process and operator intent

| Note | Subject |
|---|---|
| [`OPERATOR-PROMPTS-0-12.md`](OPERATOR-PROMPTS-0-12.md) | Provenance record (2026-12-17): operator initial session prompts phases 0–12 and in-session directives for phases 11–12, verbatim with per-session provenance and machine-local path normalization. |
