# Rowser — Rust + LLMs/agents/browser: type-safety, MCP/SSE streaming, exact tokens, credential isolation

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> **`research2-docs` consolidation (2026-12-15).** Full copy/adaptation of the note from research lane `rust-llm-agents-research` (`rust-llm-agents-research.md`, 445 lines + sibling report), preserving sources/URLs/dates, matrix/scorecard, Rowser/FEFO cross-reference/phases 0–6, opencode/Claude/Codex, MCP/`rmcp`/`rust-mcp-sdk`, structured schemas, tokenizers, gateway/redaction, Candle/mistral.rs, P0/P1/P2 recommendations/triggers and risks. Executable backlog: [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md) §7 (`LA-*` IDs, spikes S1–S7); synthesis: [`RESEARCH-SYNTHESIS.md`](RESEARCH-SYNTHESIS.md) §1A. No spike/bench was run in this consolidation; no LA-* item is applied.

> Research lane, 2026-12-15. Research/documentation only: no repo, vault, code,
> live browser, relay, OpenBao, panel or `opencode.json` was touched; no browser MCP was used.
> Markers: **[E]** external evidence read in this lane (URL/date in §7) · **[C]** local code/doc
> verified · **[P]** proposal/judgment of this note. A third-party benchmark is attributed and **not**
> reproduced; no feature/version was invented — what could not be verified in a primary source
> is marked as a limitation (§6/§7).

## 1. Executive summary and criteria

### 1.1 Conclusion in 8 lines

1. **Keep Rowser's own MCP server** (`ephemeral-browse mcp` / `rowser mcp`), stdio,
   compatible with both protocol eras (`2025-11-25`…`2024-11-05` via `initialize` and
   `2026-07-28` via `server/discover` + per-request `_meta`) **[C]** (`browse/src/mcp.rs:1-11,24-38`).
   It is already the single surface serving opencode, Claude Code, Codex and other clients **[C]**
   (`browse/src/agents.rs:1-3,180-184`: the installer knows opencode/claude/codex/cursor/vscode/windsurf).
2. **The real gap is not "adopt an agent framework"**: it is (a) compile-time typed schema
   (today manual `json!` + subset validator in `browse-core`), (b) `outputSchema` missing on key tools
   (`ax_snapshot`, `human_control`, `vault_fill` = `None` **[C]**), (c) heuristic `chars/4` token
   budget without a real tokenizer **[C]**, (d) no remote HTTP/OAuth transport **[C]**.
3. **`rmcp` 3.14.0 (official, Apache-2.0) is the spike reference** for generating `inputSchema`/
   `outputSchema` from structs (`serde` + `schemars`) and for a future Streamable HTTP **[E]**;
   it is **not** a swap of the current server without measured parity (SEP-2640 skills, surfaces, relay headers).
4. **`rust-mcp-sdk` 2.1.1 (MIT)** is the direct competitor: stateless MCP `2026-07-28`, Axum/Actix,
   stdio + Streamable HTTP + SSE compat, OAuth server/client declared **[E-declared by the project]**.
   Worth a comparative spike; the risk is swapping a server that already speaks both eras for one that only speaks the new one.
5. **Rig (MIT, pre-1.0)** solves "multi-provider Rust agent with typed tools/streaming" for whoever
   **writes the agent loop**; Rowser does not write that loop — opencode 2.5.1 orchestrates
   (brief premise) + FEFO/subagents. Rig enters as a test/spike client harness, not as a base **[P]**.
6. **Structured outputs**: `rstructor` 0.6.0 (MIT) generates a schema from structs, validates and retries with
   re-ask on OpenAI/Anthropic/Gemini/Grok **[E]**; `schemars` 1.2.3 only **generates** the schema, it does not validate **[E]**.
   In Rowser this serves the MCP contract (struct→schema) and structured agent responses,
   never to let the page generate a command.
7. **Exact tokens**: HF `tokenizers` (the Rust crate is the reference implementation; 1.0.0-rc.5 read **[E]**)
   for HF/generic models and `tiktoken-rs` 0.5.9 (MIT) for OpenAI (`cl100k_base`/`o200k_base`) **[E]**.
   Swapping `chars/4` for real counting per target model is P1 measured by bench, not a silent swap (§3.4).
8. **LLM gateway (LangDB→vLLora, ELv2 in the main component) does not enter now** **[E]**: a
   source-available license changes Rowser's Apache-2.0/MIT model, and the real need (multi-provider +
   redaction) does not exist in the design yet — opencode is already the client and the relay already does scrub/registry **[C]**.
   Candle/mistral.rs: **outside the browser**; only an offline local-inference spike if there is a real case (§2.4).

### 1.2 Criteria/principles (qualitative weights [P])

| Criterion | What "good" means for Rowser |
|---|---|
| Compile-time type-safety | Rust `struct` → JSON Schema (`schemars`/`rmcp`/`rstructor`); a shape error becomes a compile or typed-validation error, not a loose string. Input **and** output. |
| Low-latency streaming + backpressure | SSE/MCP progress with a bounded channel, `Lagged`/drop counted, timeout and cancellation; never `unbounded` at a browser edge (already decided: `stream-research.md`, RA-STREAM-*). |
| Exact token budget | Count with the target model's tokenizer, cacheable, with measured error vs `chars/4`; explicit AX/snapshot/perception budget. |
| Credential/PII isolation | Provider value and operator secret **never** in the browser, the page, the LLM context nor a log; only `vault://` ref, capability and scrub at the transport layer (relay/gateway). |
| Low lock-in / compat. | One stable MCP contract serves opencode + Claude + Codex; local stdio first, remote HTTP only with OAuth; no proprietary SDK as the only path. |
| Maintainability/cost | New dependency only with a bench or concrete case (RA-PERF rule: ≥1.3× or an eliminated copy; here: measured protocol parity). |
| FEFO | Minimal context, `path:line` evidence, graph/vault, deterministic handoff, subagent parallelism, surfaces without duplication (§3.6). |

## 2. Analysis by category/tool

### 2.1 Orchestration/agent frameworks: Rig, Swarms RS, `llm`

**Rig (`0xPlaygrounds/rig`) [E].** Rust library for writing LLM agents + a terminal coding agent
built on it. README read in this lane: single interface over "more than 20 providers",
tool as a plain Rust function (`#[rig::rig_tool]`), provider swap by changing the model line
(OpenAI/Anthropic/etc.), multi-turn streaming, typed hooks, OpenTelemetry GenAI, `rig-core`/
`rig-agent` compiling to WASM. **MIT** license. State: "Rig is pre-1.0, so releases break APIs"
(needs changelog/migration notes) **[E]**. Version: the installation doc cites `rig = "0.44.0"` and the
crates.io page cites the `0.47.0` example **[E]** — divergence not resolved in a primary source in this
lane (§6); treat as **0.44–0.47, pre-1.0**. What it solves: whoever needs to **be** the agent loop
(prompt → tool calls → streaming → multi-turn) in Rust. What it does not solve for Rowser: Rowser is a
**tool** (MCP server), not the agent; adopting Rig would swap opencode 2.5.1 for a new harness,
duplicate FEFO subagents/plugins/hooks and still pay the pre-1.0 API price. Honest use: **client**
MCP/Rig spike to test Rowser tools outside opencode, and a typed tool-calling reference.

**Swarms RS (`The-Swarm-Corporation/swarms-rs`) [E].** Rust multi-agent framework; crates.io lists
`swarms-rs 0.1.5` and the project site declares 0.3.0, Apache-2.0, with startup/memory claims vs
Swarms Python/LangGraph/CrewAI (vendor benchmark, **not reproduced**) **[E-declared]**.
Same objection as Rig, aggravated: low version and claims not verifiable here; treat as watchlist,
not a dependency. **LLM Chain / crate `llm` [E-partial]:** crates.io describes "multiple LLM backends
in a single project: API and builder style"; version/maintenance/license were **not** confirmed in a
primary source in this lane (§6) — do not recommend without reading the repo. Category conclusion: no
agent framework replaces the opencode (loop) + FEFO (lane/handoff orchestration) pair **[P]**.

### 2.2 Rust MCP: `rmcp` (official) vs `rust-mcp-sdk`

**Protocol in 2026 [E].** MCP `2026-07-28` makes the core **stateless**: no mandatory `initialize`,
each request carries version/client/capabilities in `_meta`, there is `server/discover`, headers
`Mcp-Method`/`Mcp-Name` in Streamable HTTP, full JSON Schema 2020-12 for tools and
`structuredContent` without root-type restriction; Streamable HTTP loses the session (`Mcp-Session-Id`)
and dedicated GET/DELETE. OAuth aligned with OAuth 2.1/OIDC (protected resource discovery,
audience). Sources: the official RC/2026-07-28 blog and AWS AgentCore (technical secondary) (§7).

**`rmcp` 3.14.0 — official SDK [E primary].** Workspace `Cargo.toml` read: version **3.14.0**,
edition 2024, `rust-version = "1.88"`, **Apache-2.0** license, deps `tokio`, `serde`, `schemars "1.0"`
(optional by feature), `reqwest 0.13` (feature), `sse-stream 0.2.4`. README: implements MCP
`2026-07-28` compatible with `2025-11-25` and earlier; macros `#[tool]`/`#[tool_router]`/
`#[tool_handler]` generate `inputSchema`/`outputSchema` from `T` fields (`Deserialize + JsonSchema`);
typed resources/prompts; stdio and Streamable HTTP transports (client and server, optional sessions);
`auth`/`auth-client-credentials-jwt`/`auth-enterprise-managed` features; two well-separated errors:
tool-level (`CallToolResult::error`, visible to the user) vs protocol-level (`McpError`, opaque) **[E]**.
Sampling/roots/logging appear as **deprecated (SEP-2577)** in the README **[E]** — do not build on them.

**`rust-mcp-sdk` 2.1.1 [E via crates.io/docs.rs].** MIT, MSRV 1.89, published 2026-12-14; 2.x = stateless MCP
`2026-07-28`, 1.x LTS = `2025-11-25`. Declares: stdio + Streamable HTTP + SSE compatible,
Axum (`rust-mcp-axum` 2.0.3) and Actix/BYO, OAuth for the server (RemoteAuthProvider/OAuthProxy,
JWKS/introspection verification) and for the client (discovery, CIMD, PKCE, refresh), telemetry
observer, health checks, DNS-rebinding protection, "Tier 1 / 100% conformance" according to the project
itself (vendor claim, not measured here) **[E-declared]**. High recent downloads on
crates.io **[E]**. Risk: fast API maturity too (0.8→2.1 in 2026) and **stateless-only in 2.x**
— for the current client park (1.x line), 1.x LTS is the compatible line.

| Axis | `rmcp` 3.14.0 [E] | `rust-mcp-sdk` 2.1.1 [E] | Rowser today [C] |
|---|---|---|---|
| Governance/license | official MCP · Apache-2.0 | community · MIT | own · MIT (fork) |
| Protocol | 2026-07-28 + compat. 2025-11-25− | 2.x only 2026-07-28; 1.x LTS 2025-11-25 | **both eras** + SEP-2640 skills |
| Transport | stdio, Streamable HTTP cli/srv | stdio, Streamable HTTP, SSE compat | **stdio only** → relay |
| HTTP framework | own tower/hyper | pluggable Axum/Actix | none (internal relay) |
| OAuth | `auth*` features (client/server) | full server+client declared | none (local trust) |
| Schema | `schemars` derive in macros | typed schema objects from the SDK | manual `json!` + loose helper |
| Swap cost | rewrite server keeping the relay | ditto + choose Axum | zero (already works) |

### 2.3 Structured outputs/validation: `rstructor`, `schemars`, SSE

**`schemars` 1.2.3 [E]** generates JSON Schema from Rust types (`#[derive(JsonSchema)]`, serde-compatible).
It is **generation**, not validation: it must be paired with `serde` (typed deserialization) and, when the schema
comes from outside (the client), with a JSON Schema validator. Warning from the crate itself: the exact
schema structure **may change between versions without being a breaking change** **[E]** — i.e. a schema snapshot in a
test is deliberate pinning, not an eternal contract.

**`rstructor` 0.6.0 [E]** (MIT, 2026-08-05): derive `Instructor` generates schema, prompt, parse and
**retry with re-ask** (default 3 retries/4 attempts, configurable) for OpenAI, Anthropic, Gemini and
Grok in one API; custom validations via `#[llm(validate = "...")]`; opt-in features `streaming`,
`tools`, `schemars` (adapter for types already deriving `JsonSchema`), `mock` (offline replay).
A schema-only build (`default-features = false, features = ["derive"]`) dispenses with network/`reqwest` **[E]**.
Honest limit: it is a **single-author** crate, small downloads (12.7 thousand total) **[E]** — good for a
spike/harness, not for a foundation without an ADR. **Provider** structured-output support varies
(OpenAI/Gemini native vs Anthropic via tool/schema): the crate abstracts it, but acceptance must be measured
per provider (§5), never presumed **[P]**.

**SSE/tooling [E].** `eventsource-stream` is a basic SSE parsing block over a byte stream;
`reqwest-eventsource` 0.4.0 is an EventSource wrapper over reqwest. `rmcp` itself depends on
`sse-stream 0.2.4` for the Streamable HTTP client **[E]**. Lesson for Rowser: if an HTTP/SSE
client ever exists, reuse a ready parser with timeout/backpressure; do not write an SSE parser by
hand. LLM providers expose SSE streaming (OpenAI-compatible) or their own WS/SSE (Anthropic/Gemini) — the
common point is: incremental stream of deltas, `: ping`/keepalive, and an error in the middle of the stream; treat a
partial chunk as **untrusted data** until closure validates it (§3.5).

### 2.4 Local inference and tokenization: Candle, mistral.rs, tokenizers/tiktoken-rs

**Candle [E]** (HF; README read): minimalist Rust ML framework, CPU/CUDA (multi-GPU NCCL)/Metal via
kernels/MKL/Accelerate and **WASM** (browser demos), safetensors/ggml/quantized formats in the
llama.cpp style, LLaMA/Mistral/Qwen/Gemma/Phi… models in the examples. Dual MIT/Apache license (badges/licenses
in the repo; one README badge points to the wrong repo — check `LICENSE-MIT`/`LICENSE-APACHE` on the
pinned version) **[E]**. It is an inference/tensor engine, **not** ready serving nor an agent.

**mistral.rs / `mistralrs` [E-secondary]:** Rust LLM inference engine (CUDA/Metal/CPU),
crate `mistralrs` (0.7.0 announced at the end of 2025; secondary listings cite 0.8.1 in 2026) **[E]**,
MIT license declared on crates.io **[E]**. Closer to "serve a local model with an API", still
an inference server, not part of the browser.

**Tokenization [E].** HF `tokenizers`: the Rust crate is the reference implementation; the current README
declares **1.0.0-rc.5** and warns that v1.0 "does not ship every feature of 0.23 yet" — pinning matters;
the new architecture separates `tk-encode` (inference) from `tk-train` (training = batch, off the hot
path), with byte-exact grammars for gpt2/cl100k/o200k/tekken/deepseek/kimi-k2 **[E]**.
`tiktoken-rs` 0.5.9 (MIT): OpenAI models only (`o200k_base().encode_with_special_tokens(...)`); the
README itself says to use HF `tokenizers` for Llama/Gemini/Mistral etc. **[E]**.

Honest costs **[P]**: an exact tokenizer requires (i) choosing the target model (which is, after all, "the" token
of multi-model opencode?), (ii) loading the right vocab/`tokenizer.json` — a versioned external artifact,
(iii) caching per model. Counting Rowser **output** tokens (AX/snapshot) serves the agent's context
budget; counting the whole **prompt** belongs to the client (opencode), not the browser. Local inference
(Candle/mistral.rs) is only justified with a real offline/edge case (classify a page without network,
summarize AX locally) — otherwise it is a heavy dependency (CUDA/Metal/WASM, GB weights) in the wrong
place: the browser must not become a model server (§4-P2).

### 2.5 LLM gateway/proxy: LangDB AI Gateway → vLLora

**Verified fact [E]:** `github.com/langdb/ai-gateway` today redirects to `vllora/vllora`
("Previously known as langdb/ai-gateway until Oct 2025", via the repo history). The current
vLLora README describes **real-time observability/tracing** of agents (OpenAI-compatible on
`:9090`, UI on `:9091`), MCP support as a **client** (HTTP/SSE) and a Rust streaming example;
**Elastic License 2.0 (ELv2)** license on the main component, Apache-2.0 on the internal `llm` package,
Distri (ELv2) as an optional component downloaded at runtime **[E primary]**. LangDB's hosted
documentation (product, not the OSS repo) declares routing with fallback/latency/percentage/script, semantic
cache, virtual keys, rate-limit/cost and guardrails with PII/prompt-injection detection —
attributed here as **[E-secondary/hosted documentation]**, with the warning that the secondary source
consulted: guardrails/cost are features of paid plans in the hosted product **[E-sec.]**.
The old `langdb_core 0.3.2` crate has been stalled since 2025-09 **[E]**.

Reading for Rowser **[P]**: (a) **ELv2 is not OSI open-source** and restricts offering it as a managed
service — it collides with "Apache-2.0/MIT engine + proprietary cloud" if embedded in the public
product; (b) semantic prompt caching is incompatible with Rowser's secret model (the prompt may
contain untrusted page data; caching a response by similarity leaks context between sessions);
(c) what Rowser needs (PII/secret redaction, metadata-only audit) **already exists at the right layer**:
anti-egress registry + post-call scrub in the relay **[C]** (`SECURITY.md` §2). A gateway only reopens with a
trigger: real multi-provider outside opencode + redaction test (§5-S6).

### 2.6 Consolidated scorecard ([P] judgment over [E]/[C])

Scale 0–5 (5 = strong for Rowser). "Overhead" 5 = light.

| Tool | Matur. | Type-safety | Streaming | MCP/SSE | Auth | Extensib. | Lightness | License* |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| Own MCP server (current) | 4 | 2 | 3 | 4 | 1 | 5 | 5 | MIT |
| `rmcp` 3.14.0 | 5 | 5 | 4 | 5 | 4 | 4 | 3 | Apache-2.0 |
| `rust-mcp-sdk` 2.1.1 | 3 | 4 | 4 | 5 | 5 | 4 | 3 | MIT |
| Rig | 3 | 5 | 5 | 2 | 2 | 4 | 2 | MIT |
| Swarms RS / `llm` | 1 | 2 | 2 | 0 | 0 | 3 | 2 | Apache-2.0† |
| `rstructor` 0.6.0 | 2 | 5 | 3 | 0 | 1 | 3 | 4 | MIT |
| `schemars` 1.2.3 | 5 | 5‡ | 0 | 0 | 0 | 5 | 5 | MIT/Apache‡ |
| HF `tokenizers` ρ | 4 | 3 | 1 | 0 | 0 | 4 | 3 | Apache-2.0 |
| `tiktoken-rs` 0.5.9 | 4 | 3 | 1 | 0 | 0 | 2 | 4 | MIT |
| Candle | 4 | 1 | 2 | 0 | 0 | 2 | 1 | MIT/Apache |
| mistral.rs | 3 | 1 | 3 | 0 | 0 | 2 | 1 | MIT |
| LangDB→vLLora | 3 | 1 | 4 | 3§ | 3 | 3 | 3 | **ELv2**¶ |

\* license of the version read. ρ crate in transition 0.23→1.0-rc. ‡ generates schema; validation is the
serde/validator pair. † swarms-rs Apache-2.0 declared; `llm` not verified. § MCP as a client, not
federation of servers. ¶ inner `llm` Apache-2.0; main ELv2 (source-available, not OSI).

## 3. Cross-reference with Rowser/FEFO/phases 0–6 and multi-agent integration

### 3.1 Current MCP surface [C] — what exists (measured in the code)

- **Transport**: stdio newline-delimited JSON-RPC 2.0; the `browse mcp` process only forwards to the relay
  (`browse/src/mcp.rs:1-11`). There is **no** Streamable HTTP/SSE server in Rowser today.
- **Two eras**: `initialize` negotiates `2025-11-25`/`2025-06-18`/`2025-03-26`/`2024-11-05`; a
  `2026-07-28` client uses `server/discover` + `_meta` per request (`resultType`, `ttlMs`, `cacheScope`)
  (`mcp.rs:24-38,129-230`). SEP-2640 skills: a client that declares the extension receives instructions as a
  skill (`skill://browse/SKILL.md` via resources/skills), the others receive `instructions` **[C]**.
  `prompts/list` answers empty; resources only serve the skill.
- **Surfaces**: `surface.rs` decides per client/env: `plain` (everything but `execute` — opencode),
  `execute` (fixed list: `execute,status,tabs,lease,job_status,job_cancel` — other clients),
  `all` (CLI) **[C]**(`surface.rs:12-57`, tests `:90-118`: claude-code→Execute, codex may request plain).
  `OPENCODE_BROWSER_TOOLS` in the relay overrides the client's `--tools`.
- **Counts**: default **35 tools Labs-off / 36 registered** (protocol v3 intact); with
  `OPENCODE_BROWSER_ROWSER_TOOLS=1`: **47 registered / 46 Labs-off** (11 Rowser tools: 10 from the relay +
  `vault_totp`), **derived from reading the code, not measured via a real MCP listing** **[C]**
  (`docs/rowser/MCP.md:8-13,110-143`; vault `state-2026-12-15`).
- **Schemas**: `ToolSpec{name,description,inputSchema,outputSchema?}` **[C]**(`browse-core/src/lib.rs:810-825`);
  the `output_schema(props,required)` helper is deliberately loose ("results may carry more keys")
  and `schema_mismatch` validates only the subset (`type/properties/required/items`) **[C]**(`lib.rs:548-562`).
  Result: `content` + `isError` + `structuredContent` when there is an `outputSchema` **[C]**(`lib.rs:791-808`).
  Concrete gaps: `ax_snapshot` `output_schema: None` (`rowse.rs:837`), `vault_fill` `None` (`:3085`),
  `human_control` `None` (`human_control.rs:399`); `act` (`rowse.rs:2001`) and `hunt` (`:3837`) **have** it.
- **Session/lease**: opencode session id comes from `_meta["ai.opencode/sessionID"]`, validated
  (`[A-Za-z0-9._:-]{1,256}`), never logged, never in `tools/list` **[C]**(`lib.rs:837-852`; `mcp.rs:127-128,239-243`);
  per-tab lease with fencing is opt-in (`OPENCODE_BROWSER_LEASE_ENFORCE=write|all`) **[C]**(SECURITY §1).
- **Multi-agent installer**: `agents.rs` already writes Rowser's MCP entry into the configs of
  opencode, Claude (`~/.claude.json`/`.claude`), Codex (`~/.codex/config.toml`, TOML), Cursor, VS Code,
  Windsurf, Kilo etc., preserving other keys **[C]**(`agents.rs:180-193,361,744-759,985-1000`).
  That is: the **discovery/registration** "mega-integration" already exists via MCP stdio; what is missing is
  authenticated remote transport and a uniform typed contract (§3.2).

### 3.2 Exposing Rowser to opencode/Claude/Codex with a stable contract [P, over C/E]

A single surface, three clients, zero SDK per client:

| Decision | Recommendation |
|---|---|
| Local transport (today) | **stdio** — it is what all three clients consume equally; keep it as the P0 path. |
| Remote transport (future) | **Stateless Streamable HTTP (2026-07-28)** behind OAuth 2.1 resource-server (audience = Rowser resource, strict `iss`), only when there is a client off the machine; **not** pure legacy SSE. Spike with `rmcp` or `rust-mcp-sdk` (§5-S1). |
| Tools vs resources/prompts | Tools for action; **resources** only for stable reading (the skill is already the precedent); **prompts** stay empty until there is a versioned template — a server prompt is a prompt-injection surface if the page feeds it. |
| `inputSchema` | Generate from structs (`serde`+`schemars`) in new tools; keep `json!` in legacy ones until per-tool migration with a published-schema parity test. |
| `outputSchema`/`structuredContent` | Complete the 3 missing ones (`ax_snapshot`, `human_control`, `vault_fill`) and validate with the existing `schema_mismatch`; shape error = `isError:true` with generic text, never panic. |
| Progress/events | MCP progress notifications have their own path in the 2026 protocol; do **not** reuse the `rowser-stream` frame channel (binary WS+HITL) as if it were MCP progress — they are different contracts (§3.3). |
| Errors | Tool-level (the user sees it, `isError`) vs protocol-level (JSON-RPC, opaque): adopt the `rmcp` distinction **[E]** in the own server — today everything becomes `ToolOutput::error` or `anyhow` **[C]**. |
| Rate-limit/lease | Per **session/agent** (already validated `_meta` session id) + per-tab/Raptor lease with fencing; remote HTTP also requires throttle per OAuth principal — the current capability does not cover that. |
| Multi-agent | Isolation per Raptor/tab (`spawn_raptor`, `hunt`, lease, HumanControl `GatedTab`): the **state** is the relay's, the MCP client is stateless — aligned with stateless MCP 2026 **[E]**. |

What **not** to do: swap the current server for `rmcp`/`rust-mcp-sdk` just for aesthetics. The current server
already speaks both eras, skills, per-client surfaces and session headers — swap only with parity
measured in a conformance suite (§5-S1) and without touching the 35 default tools/flag OFF.

### 3.3 Multi-agent orchestration: Hunt/Raptors/leases/flare/human_control/rowse-stream [C]

- **`hunt`** (P1-09, behind the flag): tasks 1..8 validated **before** spawning any Raptor,
  without `eval`/`script`/`steps`/secret; `collectAll` returns partials with `ok:false`, `failFast` cancels
  siblings, `supervise` replaces 1× task with `driver_lost` in collectAll **[C]**(`rowse.rs:3100-3119,3811-3871`).
  It is the correct "agent as client": the orchestrator (opencode/FEFO) calls `hunt`, the Pack schedules.
- **Leases**: per tab, fencing number, opt-in enforcement; `act`/`vault_fill`/`vault_totp` enter the lease
  gate **[C]**(vault state/P3-07). Honest gap: default enforcement is advisory — serious multi-agent
  requires turning on `write|all` by operator decision, not by a new lib.
- **Flare/HumanControl**: `request_flare` pauses only the tab via `handoff`; `human_control` (take_over/
  release, lease per Raptor+tab+origin+challenge, token **never** returned by the tool) is the native actor
  of `rowser-stream` (binary WS + ack, ADR-2) **[C]**(`SECURITY.md:213-238`; `stream-research.md` §2/§7).
  Do not confuse the three channels: MCP tools (agent), stream WS (human), `handoff.state` events
  (observability). Mixing a JPEG frame into `structuredContent` would be a contract regression.
- **Agents as clients**: today they are MCP clients (opencode plain / others execute). A Rust SDK
  (`rmcp` client) or TS only makes sense for a test harness and for embedders outside the three CLIs —
  **not** as the primary path, because each new SDK is surface to maintain (§4-P1).
- **opencode as the base (2.5.1, brief premise)**: plugins/commands/agents/subagents and the `plain`
  surface already compose the loop; `execute` (QuickJS in `browse-script`, host with `MAX_INFLIGHT_TOOLS=16`
  **[C]**`host.rs:19-25,115-124`) is code mode for clients without named tools — keep it, with the P0-R3 secret
  guard (refuses `page.evaluate` with a full registry) **[C]**. Improvements feasible before
  Phase 6 **without swapping the base**: typed schemas, complete `outputSchema`, real token counting,
  progress notifications, metadata-only audit per session — all behind the flag, default intact.

### 3.4 Local token counting [C+E+P]

**Today [C]:** `ax_snapshot` estimates `char_budget = max_tokens * 4` (`rowse.rs:722`), estimates per node
`ref+role+name+state+24` (`:732`), clamps `maxTokens` 100..20000 default 2000 (`:502,833`, the text says
"heuristic"). Typical `chars/4` error: underestimates in CJK/code/emoji and overestimates in PT/EN prose —
here **[P]** a qualitative estimate, without a local bench; the P3-09 acceptance already required a "real
tokenizer" and a corpus ≥10 pages (PHASE-HANDOFF phase 3) — **not closed**.

**Design [P]:** benchmarking lane (§5-S3) comparing, on the same real AX corpus: (a) current `chars/4`,
(b) `tiktoken-rs` `o200k_base`/`cl100k_base`, (c) HF `tokenizers` with the `tokenizer.json` of the declared
target model. Metrics: % error vs provider count (reported usage), p95 latency per snapshot,
RSS of the loaded vocab. Rules: counting is **offline/cacheable per model** (load 1 tokenizer at a
time, off the hot frame path); never block `collect_ax` waiting for network; if the target model
is multi-model (opencode runs several), the Rowser budget uses **one** documented reference
tokenizer + margin, and the client remains the owner of the final prompt count. A heavy dependency
is justified only if the error drops measurably and latency stays < ~1% of the snapshot.

### 3.5 Security/isolation: credentials and PII at the transport layer [C+E+P]

Current model **[C]** (preserve in any integration): secret only via `fill_secret`
(`vault://…`), resolved **inside the relay** (origin/frame pair-check, single-use HMAC v1 capability
bound to `(ref,origin,tab,fh)`, TOCTOU recheck); the agent sees only `[hidden: N characters]`. Per-tab
anti-egress registry in memory refuses/redacts `eval`, `extract world:"main"`, `pdf`, console reading,
`webmcp` and HAR with a filled secret; every result/log goes through scrub (raw/JSON/
URL-encoded) **[C]**(`SECURITY.md:13-65`; `technical-nuances.md` §6). `ax_snapshot` never reads a field
value (discards `StaticText` under editable, `rowse.rs:697-701`) and `act` never echoes text **[C]**(`:1969`).

Threats and mitigations when crossing with LLMs/MCP [P]:

| Threat | Mitigation (layer) |
|---|---|
| LLM provider credential leaks to page/context | The provider key lives in the operator's client/gateway, **never** in a tool arg, AX, snapshot or Rowser log; Rowser does not know an LLM key. |
| Prompt injection via page content (AX/text = untrusted) | Delimit data vs instruction in the client; `act` by `backendNodeId` with recheck, without CSS/page name, without JS coming from the model beyond the guarded `execute`; `hunt` without `steps`/`eval`. |
| Wrong schema becomes a wrong command | Complete `outputSchema` + the existing subset validation; future: struct→schema at compile time (`schemars`/`rmcp`) for new tools. |
| PII/secret in gateway log/audit | Gateway (if one ever exists) with redaction **before** persisting and metadata-only audit (ids, counts, outcome) — same pattern as the relay; semantic cache **forbidden** for prompts with page data. |
| Weak remote OAuth (audience/iss) | Resource-server with Rowser's own `aud`, strict `iss`, scopes per surface (`plain`≠`execute`); local stdio remains without OAuth (child-process trust). |
| Multi-tenant cross-session | Lease per tab/Raptor + validated session id (§3.1); OAuth principal ≠ session id — do not confuse the two in future HTTP. |

### 3.6 FEFO, phases 0–6 and brand [C+P]

FEFO is already the orchestration/lanes/handoff framework (graph, vault, `fefo handoff`, subagents in
waves) **[C]**(workspace AGENTS; `PHASE-HANDOFF.md` §2) — that is why Rust agent frameworks
(Rig/Swarms) would **duplicate** what FEFO/opencode already do with `path:line` evidence and deterministic
handoff. Per phase **[P]**:

- **F0–F1 (now)**: keep the own server + 35 default tools/flag OFF; complete the missing
  `outputSchema`; tokenizer bench (S3). No new agent/MCP lib in the workspace.
- **F2–F3**: Imprint/Perception consume the real budget if S3 approves; `ax_snapshot` with `outputSchema`.
- **F4**: HumanControl/Flare outside structured MCP (own channel, already decided); `handoff.state` metadata-only
  events may become an MCP resource/notification **later**, with a separate contract.
- **F5**: vault stays in the relay; the LLM gateway does **not** replace `rowser-vault`.
- **F6**: untouched — operator P6-03 gate; nothing in this note opens an own engine (§4). Brand:
  the public surface is `rowser`/`ephemeral-browse` (org `ephemeral.co`, SPEC-GEMINI), third-party
  libs stay in `Cargo.toml`, never in the tool name **[C]**(business-nuances §1-4).

## 4. Actionable recommendations (P0/P1/P2)

### P0 — adopt now (without swapping platform)

1. **Keep the own MCP server** (stdio, two eras, skills, surfaces) as the public contract for
   opencode/Claude/Codex; do **not** adopt Rig/Swarms/`llm` as the orchestration base.
2. Complete the **`outputSchema`** of `ax_snapshot`, `human_control`, `vault_fill` (today `None` **[C]**)
   reusing `browse_core::output_schema` + `schema_mismatch` test; keep default 35/flag OFF.
3. Adopt the **error distinction** tool-level vs protocol-level (reference `rmcp` **[E]**) in the own server:
   invalid request shape ≠ a tool that ran and failed.
4. Record the **target token model** (operator/client decision) and open the S3 bench (§5);
   until then, keep `chars/4` declared as a heuristic in the schema (it already is **[C]**`rowse.rs:833`).

### P1 — with a measured trigger (spike before dependency)

1. **`rmcp` 3.14.0 spike** (§5-S1): generate schemas for 2–3 Rowser tools via structs+`schemars` and a minimal
   Streamable HTTP behind a flag; promote only with protocol parity + published schema.
2. **`rust-mcp-sdk` 2.1.1 spike** (§5-S2) on the same harness, if S1 shows a high cost of HTTP/OAuth
   integration; choose **one** HTTP SDK, never both.
3. **Real tokenizer** (§5-S3) if the `chars/4` error > the threshold defined in the bench (suggestion [P]: median
   error >15% on the AX corpus) — start with the target model's `tokenizers`, not generic `tiktoken-rs`.
4. **`rstructor` only in a harness** for structured agent responses (extraction/classification off the
   command path), `derive`-only build first; never as a page content parser.
5. **Gateway only if** there are ≥2 providers outside opencode **and** the redaction test §5-S6 passes;
   even then, evaluate the Apache component (inner `llm`) vs the ELv2 main one with license review.

### P2 — never / out of scope now

1. **Never** embed Candle/mistral.rs in the browser/relay as a production dependency without a measured
   offline case; local inference, if ever, is a separate process with weights outside the binary.
2. **Never** break P6-03/Phase 6 through this note; **never** swap the 35 default tools or the flag OFF;
   **never** a semantic prompt cache with page data; **never** an LLM provider key in a tool/page/log
   context.
3. Do not build on MCP sampling/roots/logging (deprecated SEP-2577 **[E]**); do not write an own
   SSE parser if an HTTP client is born (§2.3).

## 5. Experiment/spike backlog and measurable acceptance criteria

All isolated (worktree/`/tmp`, no secret, no live browser), with a table + go/no-go decision **[P]**:

| ID | Spike | Measurable acceptance |
|---|---|---|
| S1 | `rmcp` 3.14.0: structs→schema for `act`+`hunt`; minimal stdio server + local Streamable HTTP | published schema byte-comparable to the current one; `initialize`+`server/discover`; tool/protocol error parity; `tools/list` p95 latency without regression vs own server |
| S2 | `rust-mcp-sdk` 2.1.1 (same S1 harness, Axum) | same S1 items + local OAuth handshake (aud/iss) rejecting a token from another audience; decision: choose 0 or 1 SDK |
| S3 | Tokenizer: `chars/4` vs `tiktoken-rs` vs HF `tokenizers` (declared target model) on a versioned AX corpus | % error vs provider usage (median/p95), p95 latency/snapshot, RSS; go only if median error >15% **and** p95 <1% of the snapshot |
| S4 | `rstructor` derive-only: extract a structured plan from agent text (fixture, no real page) | % valid on the 1st attempt and after retry (explicit cap), token cost of the re-ask; no-go if retry becomes a loop without a cap |
| S5 | Prompt-injection fuzz: fixture pages with instructions in AX/text against `act`/`hunt`/guarded `execute` | 0 commands derived from page text (without a valid `backendNodeId`/recheck); any execution = no-go and fix before promoting a new schema |
| S6 | Redaction (only if a gateway is considered): PII/secret fixture in prompt+response through the candidate | 0 occurrences in persisted trace/log; cache off with page data; license of the component used approved |
| S7 | MCP conformance of the own server (eras + skills + surfaces) in a fixed suite | green case list before/after any SDK swap; counts 35/36 and 47/46 checked via real `tools/list` (today derived **[C]**) |

## 6. Risks, limits and threats to validity

- **Moving ecosystem**: stateless MCP 2026-07-28 changes transport/session; `rmcp` is already at
  3.14 and `rust-mcp-sdk` went from 0.8 to 2.1 in 2026 **[E]** — pin the version and run S7 on every upgrade.
- **Vendor claims not reproduced**: "100%/Tier 1" conformance (rust-mcp-sdk), Swarms RS benchmarks,
  numbers from hosted LangDB and from vLLora's inner `llm` are **[E-declared]**; none was
  executed in this lane.
- **Secondary versions**: Rig 0.44 (doc) vs 0.47 (crates.io); mistralrs 0.7.0 (announcement) vs 0.8.1
  (secondary listing); `llm`/`llm-chain` without a primary source read — treat as unverified (§7).
- **Supply-chain**: each new SDK (rmcp/rust-mcp-sdk/tokenizers) pulls large trees (axum/hyper/
  reqwest/oauth); `cargo deny`/license audit is part of the acceptance of any promoted spike.
- **Licenses**: ELv2 (vLLora main) is not OSI; Candle badges diverge in the README — check the
  LICENSE on the pinned version; `schemars` may change the generated schema between versions without a breaking change.
- **Models/tokens**: the exact tokenizer is per model/version; the opencode target model may change and
  invalidate the bench — record model, tokenizer and date with the measurement.
- **Privacy/security**: any remote HTTP without strict OAuth aud/iss becomes a new surface;
  redaction in a gateway does not replace the relay registry/scrub nor the blind fill.
- **Limit of this lane**: documentary research, without compiling spikes, without measuring SDK latency and without
  touching the live server — latency/error numbers are future acceptance criteria, not results.

## 7. Sources (URL · access date 2026-12-15 · type/limitation)

| Source | URL | Type/limit |
|---|---|---|
| Rig (README: providers, tools, pre-1.0, MIT) | https://github.com/0xPlaygrounds/rig | [E] primary · doc version 0.44 vs crates 0.47 |
| Rig installation | https://rig.rs/docs/installation/ | [E] primary |
| Swarms RS repo + crates.io 0.1.5 + site 0.3.0 | https://github.com/The-Swarm-Corporation/swarms-rs · https://crates.io/crates/swarms-rs · https://www.swarms.ai/swarms-rs | [E-declared] vendor benchmarks |
| crate `llm` (crates.io) | https://crates.io/crates/llm | [E-partial] snippet only; version/license not confirmed |
| `rmcp` workspace/Cargo + README (3.14.0, Apache-2.0, MSRV 1.88, features) | https://raw.githubusercontent.com/modelcontextprotocol/rust-sdk/main/Cargo.toml · https://github.com/modelcontextprotocol/rust-sdk | [E] primary |
| `rust-mcp-sdk` 2.1.1 / `rust-mcp-axum` 2.0.3 (crates.io/docs.rs) | https://crates.io/crates/rust-mcp-sdk · https://github.com/rust-mcp-stack/rust-mcp-sdk | [E] via listing; project Tier1/conformance claims |
| MCP 2026-07-28 RC (stateless, headers, schema) | https://blog.modelcontextprotocol.io/posts/2026-07-28-release-candidate/ · https://blog.modelcontextprotocol.io/posts/2026-07-28/ | [E] official |
| AWS AgentCore MCP 2026-07-28 (technical secondary) | https://aws.amazon.com/blogs/machine-learning/how-agentcore-gateway-supports-the-mcp-2026-07-28-spec/ | [E-sec.] |
| `rstructor` 0.6.0 (crates.io/docs.rs/README) | https://crates.io/crates/rstructor · https://github.com/clifton/rstructor | [E] primary via listing |
| `schemars` 1.2.3 (crates.io) | https://crates.io/crates/schemars | [E] primary via listing |
| `eventsource-stream` / `reqwest-eventsource` 0.4.0 | https://docs.rs/eventsource-stream/ · https://crates.io/crates/reqwest-eventsource/0.4.0 | [E] docs.rs |
| Candle (README: CUDA/Metal/WASM/quant.) | https://github.com/huggingface/candle · https://huggingface.github.io/candle/guide/installation.html | [E] primary · check pinned LICENSE |
| mistral.rs / `mistralrs` | https://github.com/EricLBuehler/mistral.rs · https://crates.io/crates/mistralrs | [E-sec.] divergent 0.7.0/0.8.1 version |
| HF `tokenizers` (1.0.0-rc.5, tk-encode) | https://github.com/huggingface/tokenizers | [E] primary (raw README) |
| `tiktoken-rs` 0.5.9 (README: OpenAI-only) | https://github.com/zurawiki/tiktoken-rs · https://crates.io/crates/tiktoken-rs/0.5.9 | [E] primary via search |
| LangDB→vLLora (redirect, ELv2, MCP tracing) | https://github.com/langdb/ai-gateway → https://github.com/vllora/vllora | [E] primary · hosted ≠ OSS |
| Hosted LangDB docs (routing/guardrails) + secondary profile | https://docs.langdb.ai · https://apio.sh/apis/langdb · https://unicornfactories.com/tools/langdb | [E-sec.] paid plans; not the OSS repo |
| Rowser local: MCP/surface/tools/security | `/tmp/opencode/rowser-integration/docs/rowser/{MCP,TOOLS,SECURITY,INTEGRATION,RESEARCH-ACTIONS}.md` · `rust/crates/browse/src/{mcp,agents}.rs` · `browse-relay/src/{surface,rowse,human_control}.rs` · `browse-core/src/lib.rs` · `browse-script/src/host.rs` | [C] read in this lane |
| Rowser vault + handoffs | `docs/vault/fronts/rowser/{00-INDEX,technical-nuances,business-nuances,state-2026-12-15,research-synthesis}.md` · `PHASE-HANDOFF.md` · `ADDENDUM §7/7.1/7.2` · `SPEC-GEMINI.md` · `stream-research.md` · `rust-*-research.md` (siblings) | [C] |
