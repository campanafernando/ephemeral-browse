# Rowser — Modern browsers and agentic automation: dated research

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> **Status (2026-12-16):** dry research note, documentation only, based on local state
> @ `7e2767c` and public primary sources read on **2026-12-16**. No code, runtime,
> benchmark, or roadmap promise is made here. Rowser remains **pilot 0.0.1**, in
> evolution and awaiting the operator's formal acceptance; V1 consolidation ≠ GA.
> **§12-6 remains NOT closed:** there is no `//content`/CEF runtime executed, and
> [`P6-ENGINE.md`](P6-ENGINE.md) / [`V1-CONSOLIDATION.md`](../history/V1-CONSOLIDATION.md) govern
> that gate. Nothing in this note opens or closes §12-6.
>
> **Tags:** `[E]` external source or measurement quoted with its date; `[C]` local
> repo/doc verified @ `7e2767c` (or named ref); `[P]` proposal/judgement, not a fact.
> Vendor benchmarks and product claims are marked as such and were **not** reproduced.

## 1. Scope, method, limits

- **Question:** what do current public browser automation protocols, agent-facing
  browser products, agent SDKs and durable-execution/orchestration projects establish
  as patterns Rowser should learn from, match, avoid, or explicitly defer?
- **Method:** public HTML docs and raw repository files (README, LICENSE, protocol
  JSON) fetched on 2026-12-16; local claims checked against the pinned repo docs and
  code references listed in §2.3. No live relay/browser/profile was touched; no
  credential, login or private page was accessed. `[E]`
- **Not done:** no independent benchmark, code audit, load test or vulnerability
  scan of third-party products; no paid/private documentation; no attempt to verify
  vendor performance numbers. Where a README says "beta", "archived", "no longer
  maintained" or shows a custom license, that is reported as of the access date.
- **Audience:** Rowser architecture/product owners. Recommendations are `[P]` and do
  not override operator gates or [`V1-BACKLOG.md`](../V1-BACKLOG.md) decisions.

## 2. Source ledger (accessed 2026-12-16)

### 2.1 Protocols, browser platform and docs

| Area | Source | License / status observed |
|---|---|---|
| CDP | [ChromeDevTools/devtools-protocol](https://github.com/ChromeDevTools/devtools-protocol), raw [`browser_protocol.json`](https://raw.githubusercontent.com/ChromeDevTools/devtools-protocol/master/json/browser_protocol.json) / [`js_protocol.json`](https://raw.githubusercontent.com/ChromeDevTools/devtools-protocol/master/json/js_protocol.json), [protocol viewer](https://chromedevtools.github.io/devtools-protocol/) | BSD-3-Clause-style Chromium notice; JSON `version {major: 1, minor: 3}`. De-facto Chrome protocol, not a W3C standard. |
| WebDriver BiDi | [W3C Editor's Draft](https://w3c.github.io/webdriver-bidi/) | Editor's Draft dated **15 December 2026**; browser/session/emulation/network/script/storage modules. |
| Extension debugger | [Chrome `chrome.debugger` API](https://developer.chrome.com/docs/extensions/reference/api/debugger) | Chrome extension API docs; domain allowlist, warning infobar, flat sessions (Chrome 125+), non-recursive auto-attach, enterprise host restrictions. |
| Chrome for Testing | [GoogleChromeLabs/chrome-for-testing](https://github.com/GoogleChromeLabs/chrome-for-testing) | Apache-2.0 (repo); versioned Chrome + ChromeDriver, no auto-update; docs warn it is for trustworthy content. |
| Puppeteer | [puppeteer/puppeteer](https://github.com/puppeteer/puppeteer), [WebDriver BiDi page](https://pptr.dev/webdriver-bidi) | Apache-2.0; CDP and WebDriver BiDi support; BiDi page lists unsupported features. |
| Playwright | [Browser contexts](https://playwright.dev/docs/browser-contexts), [Authentication](https://playwright.dev/docs/auth), [Chrome extensions](https://playwright.dev/docs/chrome-extensions), [`BrowserType`](https://playwright.dev/docs/api/class-browsertype) | Apache-2.0 (repo); `newContext`, `storageState`, `connectOverCDP`, extension support. |
| MCP | [Specification](https://modelcontextprotocol.io/specification/latest) | Current revision **`2026-07-28`**; JSON-RPC 2.0; tools/resources/prompts/elicitation; extension mechanisms. |
| Browserbase docs | [Contexts](https://docs.browserbase.com/platform/browser/core-features/contexts) | Vendor documentation; persisted user-data directory across sessions. |

### 2.2 Products and repositories

| Project | Source | License / notable date-stamped statement |
|---|---|---|
| browser-use | [browser-use/browser-use](https://github.com/browser-use/browser-use) | MIT; v1.0 line in README; Python agent writes Python over raw CDP; README warns sensitive data is not sandboxed. |
| Stagehand | [browserbase/stagehand](https://github.com/browserbase/stagehand) | MIT; browser-agent SDK (`act`/`observe`/`extract`) with local and Browserbase paths. |
| Steel Browser | [steel-dev/steel-browser](https://github.com/steel-dev/steel-browser) | Apache-2.0; README says public beta; local browser API, README warns ports are unauthenticated by default. |
| BrowserOS | [browseros-ai/BrowserOS](https://github.com/browseros-ai/BrowserOS) | AGPL-3.0; Chromium fork with MCP server for coding agents; README says full benchmark write-up is not published. |
| Lightpanda | [lightpanda-io/browser](https://github.com/lightpanda-io/browser) | AGPL-3.0; Zig browser (not a Chromium/WebKit fork), V8 JS, `serve` + CDP, `--protocol webdriver`, MCP. Benchmarks are vendor claims. |
| Chrome DevTools MCP | [ChromeDevTools/chrome-devtools-mcp](https://github.com/ChromeDevTools/chrome-devtools-mcp) | BSD-3-Clause (Chromium Authors); Puppeteer-based MCP + CLI; performance traces/CrUX; usage statistics on by default; disclaimer it exposes browser content to the MCP client. |
| Playwright MCP | [microsoft/playwright-mcp](https://github.com/microsoft/playwright-mcp) | Apache-2.0; accessibility-tree MCP server; `--extension`, `--isolated`, `--cdp-endpoint`, `--storage-state`, proxy/secrets/caps flags; README says it is not a security boundary. |

### 2.3 Agent frameworks, orchestration, sandboxes and interop

| Project | Source | License / status observed |
|---|---|---|
| OpenAI Agents SDK | [openai/openai-agents-python](https://github.com/openai/openai-agents-python) | MIT; agents, handoffs, guardrails, HITL, sessions, tracing, sandbox agents. |
| Claude Agent SDK | [anthropics/claude-agent-sdk-python](https://github.com/anthropics/claude-agent-sdk-python) | Governed by Anthropic Commercial Terms (not MIT); bundled Claude Code CLI, hooks, permission handling, in-process MCP, subagents. |
| LangGraph | [langchain-ai/langgraph](https://github.com/langchain-ai/langgraph) | MIT; low-level stateful orchestration, durable execution, HITL interrupts, memory, observability integration. |
| CrewAI | [crewAIInc/crewAI](https://github.com/crewAIInc/crewAI) | MIT; Crews (role-based) and Flows (event-driven); commercial AMP suite is separate. |
| AutoGen → MAF | [microsoft/autogen](https://github.com/microsoft/autogen) → [microsoft/agent-framework](https://github.com/microsoft/agent-framework) | AutoGen README says archived and points to MAF; MAF MIT; graph workflows, checkpointing, HITL, OpenTelemetry. |
| AG2 | [ag2ai/ag2](https://github.com/ag2ai/ag2), [ag2ai/ag2-classic](https://github.com/ag2ai/ag2-classic) | Apache-2.0; v1.0 is a rewrite (not drop-in); legacy API moved to `ag2-classic`. |
| Temporal | [temporalio/temporal](https://github.com/temporalio/temporal) | MIT; durable execution service/workflows. |
| Dagger | [dagger/dagger](https://github.com/dagger/dagger) | Apache-2.0; container workflow engine, multiple SDKs, caching, OpenTelemetry. |
| Restate | [restatedev/restate](https://github.com/restatedev/restate) | **Business Source License 1.1** (not OSS as of this date; verify terms before adoption); durable execution/actors/workflows. |
| E2B | [e2b-dev/E2B](https://github.com/e2b-dev/E2B) | Apache-2.0; cloud sandboxes for AI code execution, self-hosting available; Desktop APIs. |
| Daytona | [daytonaio/daytona](https://github.com/daytonaio/daytona) | AGPL-3.0; README states repository **no longer maintained**; public repo for forking/as-is use since core development moved private (June 2026). |
| A2A | [a2aproject/A2A](https://github.com/a2aproject/A2A) | Apache-2.0; Linux Foundation project; JSON-RPC 2.0 over HTTP(S), Agent Cards discovery, SSE/push notifications. |

### 2.4 Local Rowser evidence

[`ARCHITECTURE.md`](../ARCHITECTURE.md), [`CDP-LIMITS.md`](CDP-LIMITS.md),
[`ROADMAP.md`](../ROADMAP.md), [`V1-CONSOLIDATION.md`](../history/V1-CONSOLIDATION.md),
[`LIMITATIONS.md`](../LIMITATIONS.md), [`V1-BACKLOG.md`](../V1-BACKLOG.md),
[`SECURITY.md`](../SECURITY.md), [`HUMAN-CONTROL.md`](../HUMAN-CONTROL.md),
[`P6-ENGINE.md`](P6-ENGINE.md), [`INTEGRATION.md`](../INTEGRATION.md).
All `[C]` claims below refer to these docs at `7e2767c`; historical spike numbers
retain their refs in those files.

## 3. Consolidated patterns

### 3.1 CDP and WebDriver BiDi: two layers, not one standard

- **CDP `[E]`:** the JSON protocol is at version **1.3** and spans browser-level
  domains (e.g. `Browser`, `Target`) and page/tab domains (`Page`, `DOM`, `Runtime`,
  `Network`, `Fetch`, `Storage`, `Accessibility`, `Emulation`, `Input`, `WebAuthn`).
  Verified browser-level methods include `Target.createBrowserContext`,
  `disposeBrowserContext`, `getBrowserContexts`, `setAutoAttach`, `createTarget`,
  `attachToTarget`; page/session paths cover `Storage.getCookies/setCookies/clearCookies`,
  `Network.setCookies/deleteCookies` (including `partitionKey`), `Fetch.enable` with
  `handleAuthRequests`, `Accessibility.getFullAXTree/getPartialAXTree`, and
  `Emulation.setTimezoneOverride/setLocaleOverride/setGeolocationOverride`.
  Browser contexts and cross-target control live at the **browser** layer; a single
  tab session does not automatically gain them.
- **WebDriver BiDi `[E]`:** the W3C Editor's Draft (15 December 2026) defines a
  cross-browser, bidirectional protocol with modules including `session`, `browser`
  (`createUserContext`, `setDownloadBehavior`), `browsingContext`, `emulation`,
  `network`, `script`, `storage`, `log`, `input`, `webExtension`. It is a standard
  track, but this access date shows an **Editor's Draft**, not a final Recommendation.
- **Compatibility gap `[E]`:** Puppeteer supports both CDP and WebDriver BiDi, but
  its public BiDi page lists unsupported features (including several emulation and
  CDP-specific capabilities, accessibility/coverage/tracing areas). Playwright's
  protocol/IPC path is not a generic cross-browser CDP guarantee; its Firefox/Zen
  automation uses a patched BiDi path. Protocol support is feature-by-feature.
- **Rowser `[C]`:** the default relay path is Chrome via the extension
  (`chrome.debugger`) plus Firefox/Zen via `browse-bidi` (beta). The Raptor path
  launches a dedicated headless Chromium process driven through `browse-cdp`
  (process-per-Raptor). The protocol seam and conformance crate exist, but they do
  not erase the extension restrictions documented in [`CDP-LIMITS.md`](CDP-LIMITS.md).
- **Takeaway `[P]`:** never describe Rowser as "CDP-compatible" without naming the
  path (extension/tab session vs direct Raptor browser-level vs BiDi). Product
  capability claims must be per-path and per-feature, as `browse-conformance` aims to
  measure.

### 3.2 Isolation, contexts, profiles and state transfer

- **Playwright `[E]`:** `browser.newContext()` creates an isolated, incognito-like
  context with its own cookies/localStorage; contexts are cheap and are the normal
  unit of isolation. `storageState()` exports/restores cookies and origin storage
  (localStorage; IndexedDB opt-in), while the docs note `sessionStorage` is not
  covered by that API. `connectOverCDP` only works with Chromium-based browsers,
  has lower fidelity than Playwright's own `connect()`, and depends on the launch
  arguments of the external browser; current docs also expose `remote-debugging://`
  and `extension://<channel>/<profile>` endpoints for the Playwright extension
  browser-selection flow. Extensions require `launchPersistentContext` with
  Playwright's bundled Chromium/Chrome for Testing-style setup in the documented
  path; Chrome/Edge removed old command-line side-load flags, and MV3 service
  workers can be suspended (~30 s) then restarted.
- **Browserbase Contexts `[E]`:** server-side contexts persist a user-data
  directory across sessions (cookies, login state, localStorage, IndexedDB, Service
  Worker cache), encrypted at rest and selected when creating a session. Vendor docs
  state they do **not** include HTTP cache and do **not** save `sessionStorage`
  automatically. This is a managed-service analogue of Playwright storage state plus
  a persistent profile.
- **Chrome for Testing `[E]`:** provides pin-able Chrome builds and matching
  ChromeDriver, without auto-update; its docs warn it should only be used to consume
  trustworthy content. It is a reproducibility tool, not a security sandbox.
- **Rowser `[C]`:** Raptor uses a dedicated Chromium process per identity
  (`--user-data-dir`), with isolation measured by separate cookies/storage and
  bounded memory (~231–245 MB PSS/Raptor p50) and cgroup pid limits (~6 practical,
  safe wave 4). Direct browser-level CDP measured 100 `createBrowserContext`/
  `disposeBrowserContext` cycles in 512 ms inside a Raptor process. However, the
  extension relay path rejects browser-level context commands (`Not allowed` on
  Chrome 159), so the default extension path remains same-profile tabs. The
  multi-context pool is not wired as a product feature.
- **Rowser Imprint `[C]`:** encrypted snapshot of cookies plus local/session storage;
  IndexedDB is only an explicit `PartialCapture` (real IDB dump not captured);
  profile-copy is crate-only and not wired; the key is sourced only from an env
  variable (no KMS/rotation yet; backlog A1/B1 open).
- **Takeaway `[P]`:** there are two distinct market layers: cheap in-process
  browser contexts (Playwright/Puppeteer/cloud vendors) and persistent identity
  state stores (Playwright storage-state, Browserbase Contexts, Rowser Imprint).
  Rowser currently competes more clearly on the second and on process isolation,
  not on dense multi-context pooling.

### 3.3 Extension-driven control and its trust boundary

- **`chrome.debugger` `[E]`:** allowed domains include Accessibility, Audits,
  CacheStorage, Console, CSS, Database, Debugger, DOM, DOMSnapshot, Emulation, Fetch,
  IO, Input, Log, Network, Overlay, Page, Performance, Runtime, Storage, Target,
  Tracing, WebAudio, WebAuthn. Attaching displays a warning infobar across all
  windows of the profile; Chrome 125+ supports flat sessions with `sessionId`;
  `Target.setAutoAttach` is not recursive. Admin/enterprise policy
  (`runtime_blocked_hosts`) can block hosts and detach debuggers. `chrome.debugger`
  can only attach to existing targets; extension code cannot hide the infobar.
- **Extension-domain refusal `[C]`:** Rowser's measured Chrome 159 harness found
  `Target.createBrowserContext`, `disposeBrowserContext`, `getBrowserContexts`,
  `getTargets`, `setDiscoverTargets`, `attachToTarget`, `activateTarget` and
  `setRemoteLocations` refused as `Not allowed`; `Emulation.setTimezoneOverride`/
  `setLocaleOverride` refused as trusted-client-only; `Browser.*` absent from a tab
  session. `Page.startScreencast` works only on an active/visible page (background
  page produced zero frames); `Fetch.enable` and `Input.*` work. This is a tab-session
  boundary, not a bug Rowser can bypass from extension code.
- **Agent tools around live browsers `[E]`:** Playwright MCP has an `--extension`
  mode to connect to a running browser, plus `--isolated`, `--storage-state`,
  `--user-data-dir`, `--cdp-endpoint`, `--proxy-server` and `--secrets`; its README
  explicitly says it is **not a security boundary**. Chrome DevTools MCP warns that
  browser content is exposed to the MCP client and collects usage statistics by
  default (disable with `--no-usage-statistics`). Cloud/local APIs such as Steel
  Browser note default unauthenticated ports; Browserbase/BrowserOS move identity
  and control into a managed or dedicated profile.
- **Rowser `[C]`:** default operations inherit the operator's live extension
  profile and its warning infobar; HumanControl/revealed-password rule B10 says a
  revealed password is never captured (mask first); blind `vault://` fill resolves
  in the relay and returns only `[hidden: N characters]`. `execute` has a qualified
  guard, not a general OS sandbox. The adaptive separation is real and should be
  documented as a trust boundary, not marketed as "undetectable" or "isolated
  browser" on the extension path.
- **Takeaway `[P]`:** Rowser's secret-fill and human-control contracts are stronger
  than what most browser-agent READMEs state, but they do not make arbitrary page
  content or MCP clients trusted. Keep the infobar and refusal messages explicit in
  operator docs; an enterprise host policy blocking `chrome.debugger` is a hard
  operational failure mode, not a bug to work around.

### 3.4 Agent-facing browser APIs and MCP

- **MCP `[E]`:** current spec revision `2026-07-28` is based on JSON-RPC 2.0 and
  defines MCP servers exposing tools/resources/prompts, elicitation, and extension
  mechanisms (e.g. Tasks, Skills, MCP Apps). The spec emphasizes consent and
  treating tool results/content as untrusted inputs. MCP standardizes the plumbing;
  it does not define browser isolation, credential policy or action semantics.
- **Playwright MCP vs CLI `[E]`:** Playwright MCP drives pages through the
  accessibility tree and exposes observable actions, snapshots, vision/PDF/devtools
  capabilities and WebMCP (on by default, disable with `--no-webmcp`). Its README
  compares MCP with a CLI+skills approach, noting persistent agent loops are a
  better fit for MCP while coding agents may prefer CLI for token efficiency. This
  is a vendor README trade-off statement, not a controlled benchmark.
- **chrome-devtools-mcp `[E]`:** wraps Puppeteer/Chrome with performance traces and
  insights (CrUX by default, `--no-performance-crux` to disable), network/console/
  screenshot inspection, and a CLI mode sharing tool semantics. Useful design cue:
  observability artifacts are first-class tools, with explicit opt-outs for
  telemetry.
- **browser-use `[E]`:** v1.0 README describes an agent with a persistent Python
  REPL that writes Python over raw CDP (`browser-harness`), Pydantic AI integration,
  `Browser('chromium'|'chrome'|profile=...)`, MCP `browser_exec` (`--mcp`), cloud
  and stealth surfaces, and `allowed_domains`/`prohibited_domains`. It explicitly
  warns that `sensitive_data` is not a sandbox. Lesson: code-writing agents are a
  distinct interface from tool-call agents, with a larger trust surface.
- **Stagehand `[E]`:** a browser-agent SDK with `observe`, `act` and schema-validated
  `extract`; README emphasizes using observed selectors so credentials never reach
  the model; examples include local browser launch with `userDataDir` and Browserbase
  integration. Lesson: separating selector discovery from model-issued actions is an
  effective secret/robustness pattern.
- **Steel Browser `[E]`:** open-source API server managing browser sessions via
  Puppeteer/CDP, with session logs/UI/replay, proxies, extensions and a command API
  that returns snapshots/refs. README labels public beta and warns port access lacks
  authentication by default. Lesson: sticky local/remote session APIs are useful,
  but auth defaults must be explicit.
- **BrowserOS `[E]`:** AGPL-3.0 Chromium fork, local-first, MCP server for Claude
  Code/Codex/Cursor/OpenCode, imported/logged-in profile, per-agent tab groups and
  login handoff. Its comparison numbers are vendor README claims and the README
  itself says the full benchmark write-up is not published — do not cite them as
  measured facts.
- **Lightpanda `[E]`:** AGPL-3.0, Zig implementation with V8 JS (not a Chromium or
  WebKit fork). Exposes `fetch`, `serve --port 9222` (CDP), `--protocol webdriver`
  (WebDriver BiDi), native MCP stdio/HTTP, and `--obey-robots`; README benchmarks are
  vendor claims. Lesson: a lighter engine is an option for crawl-like workloads, not
  proof of compatibility for interactive/auth-heavy flows.
- **Rowser `[C]`:** MCP-first relay with protocol v3, `35/36` MCP tools with the
  Rowser flag OFF and `46/47` with it ON (per [`README.md`](../README.md) /
  [`V1-CONSOLIDATION.md`](../history/V1-CONSOLIDATION.md)); tools cover AX snapshot/actions,
  screenshots/recordings/HAR, execute, Vault, HumanControl and Hunt under the flag.
  There is no independent benchmark of token efficiency for the Rowser surface yet
  (tokenizer target remains open, LA-P1-03).
- **Takeaway `[P]`:** Rowser already sits in the dominant architecture
  (MCP tools around a browser control plane + accessibility snapshot + action
  semantics). The differentiators to protect are local-first operation, blind
  secret fill, native human handoff/control, and explicit phase/flag honesty — not
  an ever-larger tool count.

### 3.5 Agent SDKs, orchestration and sandbox projects

| Pattern | Verified examples `[E]` | Relevance to Rowser `[P]` |
|---|---|---|
| Tool permissions, hooks, guardrails | OpenAI Agents SDK guardrails/HITL; Claude Agent SDK hooks, permission modes, auto-approved allowlist and disallowed tools; in-process MCP servers | Rowser already has relay guardrails and human handoff; typed hook-like pre/post-tool contracts could be documented for integrations rather than embedded. |
| Handoffs and subagents | OpenAI handoffs/agents-as-tools; Claude subagents/session forking; MAF sequential/concurrent/handoff/group workflows | Useful client-side patterns for Agent Teams; not a reason to move orchestration into Rowser core. |
| Durable execution / checkpoints | LangGraph durable execution and HITL interrupts; Temporal workflows/retries; Restate durable stateful workflows/actors; MAF checkpointing; Dagger cached container workflows | Rowser's own state is in-memory for OTP replay (B3) and paused sessions are process-bound. If long-lived multi-step tasks become a product promise, study durable journal/checkpoint patterns; note Restate is BSL-1.1 and licensing differs. |
| Execution sandboxing | E2B cloud sandboxes (Apache-2.0, self-host path); Dagger container-local functions (Apache-2.0); OpenAI sandbox agents; Daytona AGPL but unmaintained | Rowser `execute` is not a sandbox. Any untrusted `execute`/browser-content threat model needs a separate container/VM boundary, ADR and measurements before claiming safety. |
| Framework stability/licensing | AutoGen archived → MAF; AG2 v1.0 API break and `ag2-classic`; Claude Agent SDK under Commercial Terms; Restate BSL-1.1; Daytona "no longer maintained" | Re-check current license/status before dependency or integration decisions; do not build core Rowser contracts on moving third-party SDK APIs. |
| Agent-to-agent interop | A2A: Agent Cards, JSON-RPC 2.0 over HTTP(S), SSE streaming/push notifications, tasks/messages across agents; positioned as complementary to MCP | Not needed for the single-user pilot. Watch if Rowser ever exposes browser capabilities to remote multi-agent systems; MCP remains the right tool interface for now. |

## 4. Honest comparison with Rowser @ `7e2767c`

| Dimension | State-of-the-art pattern `[E]` | Rowser measured `[C]` | Difference / caution `[P]` |
|---|---|---|---|
| Engine/control | Chromium CDP (direct or extension), Firefox BiDi, Puppeteer/Playwright wrappers; Lightpanda as alternative engine | Chromium headless Raptor via direct CDP (`browse-cdp`); default extension Chrome tabs (`chrome.debugger`); Firefox/Zen BiDi beta | Rowser spans more explicit paths, but must publish capabilities per path. No `//content` runtime, no CEF host executed, §12-6 open. |
| Multi-context isolation | Playwright contexts cheap/isolated; cloud sessions/contexts managed | Process-per-Raptor isolation proven; 100 browser-level context cycles measured inside a Raptor; extension refuses browser-context commands | Dense in-process pool is unshipped; extension default is same-profile. Capacity bounded by processes/memory on host. |
| Identity/state snapshot | Playwright storage state; Browserbase Contexts; vendor session keep-alive/replay | Imprint: cookies + local/sessionStorage; IndexedDB explicit `PartialCapture`; profile-copy crate-only; env-only key | Do not claim complete browser cloning. A1 (cap edge) and B1 (metadata outside AEAD) are open; IDB real capture, KMS/rotation, profile-copy wiring are gaps. |
| Credential handling | Sensitive-data prompts/warnings in browser agents; some SDKs use selectors to keep secrets from model | Blind `vault://` fill in relay; capability HMAC binding ref/origin/tab/frame hash; no agent reveal tool; B10 no capture while password revealed | Strong contract, but pixels/screenshots are not redacted generally; user must mask revealed passwords. OpenBao/TLS real path not measured; resolver currently fail-closed/partial. |
| Human participation | HITL interrupts in orchestration frameworks; handoff to human in cloud agent products | Native `HumanControl` stream with input ack, takeover/resume, crop, token out-of-band; p95 input 54–71 ms measured | Keep explicit human gates for captcha/2FA/passkey; no solver/bypass. UI remains spec; stream/WebRTC limits documented. |
| Agent surface | MCP servers (Playwright, Chrome DevTools, browser-use, Lightpanda, BrowserOS); some code-REPL or CLI-first agents | MCP tools default `35/36`, `46/47` with Rowser flag ON; protocol v3; `execute` QuickJS guard | Tool-count growth is not a differentiator. Publish tool schemas/ref semantics and compare token cost with the real target tokenizer. |
| Orchestration | Agent SDKs (handoffs/hooks/guardrails), durable engines, sandboxes | Relay control plane + Raptor actor/Pack/Hunt behind flag; HumanControl native; no general sandbox; no durable process-external agent journal | Rowser should stay a browser control plane, integrate with agent SDKs via MCP, and not absorb orchestration frameworks. |
| Security posture | Playwright MCP says "not a security boundary"; chrome-devtools-mcp exposes browser content; browser-use warns not a sandbox; Steel warns unauthenticated ports | Capability/Vault guardrails exist, but extension infobar visible, enterprise policies can block `chrome.debugger`, `execute` guard is qualified, no OS sandbox | Security claims must name assets and trust boundaries, not imply the whole stack is sandboxed. |
| Licensing/project maturity | Mostly MIT/Apache; some AGPL (BrowserOS, Lightpanda, Daytona), BSL (Restate), commercial terms (Claude Agent SDK); archived or rewritten projects | Rowser pilot 0.0.1; existing MIT assumption (D3 open; Apache-2.0 not invented) | License/status of external projects changes; re-verify before reuse. No external framework is a drop-in substitute for Rowser's control plane. |

## 5. Recommendations (prioritized, proposal only)

### P0 — keep truthfulness and trust boundaries intact

1. **Keep the honest pilot story `[P]`:** in README/UI/release copy keep "pilot
   0.0.1, not GA", "§12-6 not closed", "no `//content`/CEF runtime", and measured
   capacity figures only. Do not turn vendor README benchmarks (BrowserOS,
   Lightpanda, browser-use, Steel) into Rowser numbers or comparisons. `[C]` source
   constraints in [`LIMITATIONS.md`](../LIMITATIONS.md) already say this.
2. **Make the trust boundary explicit per path `[P]`:** document that extension
   mode connects to the operator's profile with visible debugger infobar and can be
   blocked by enterprise policy; direct Raptor mode is a separate headless process
   but not an OS sandbox; MCP clients receive page content; `execute` is not a
   general sandbox. Add these to operator-facing security docs/tests before any
   broader release.
3. **Keep secrets blind and out of capture `[P]`:** preserve no-reveal tooling,
   single-use capabilities and the B10 mask-first rule; when documenting integrations
   (browser-use/Stagehand-style patterns), explicitly reject passing credential values
   into prompts, DOM values, screenshots or logs. Do not weaken this for convenience.
4. **No capability expansion without a measured check `[P]`:** any future browser
   context pool, extra extension domain, or tool exposed by default must ship with
   a path-specific test (extension vs Raptor vs BiDi) and an update to
   [`CDP-LIMITS.md`](CDP-LIMITS.md)/[`V1-BACKLOG.md`](../V1-BACKLOG.md). No new
   promise of `//content` or CEF is justified by this research.

### P1 — close gaps that directly affect reliability/security

1. **Imprint contract hardening `[P]`:** fix A1 cap inconsistency and B1 metadata
   authentication, wire or explicitly remove the crate-only profile-copy path, and
   publish an exact per-export manifest of what is captured/partial/excluded
   (cookies, local/sessionStorage, IndexedDB). Evaluate durable key sourcing/KMS
   and rotation as a separate decision; do not describe Imprint as full browser
   cloning until real IDB capture and restore tests exist.
2. **Durable security/auth state `[P]`:** move TOTP/OTP/recovery single-use replay
   out of process-only memory (B3/P1), measure a real OpenBao/TLS resolver path, and
   document session/lease lifetime on disconnect/restart. Playwright/Browserbase show
   persistent auth state is a first-class product feature; Rowser already has the
   storage format, but restart durability and backend realism are still open.
3. **Token/action-surface measurement `[P]`:** resolve LA-P1-03 with a real target
   tokenizer and measure `ax_snapshot`/`act`/ref round-trips on fixed tasks; compare
   MCP-tool vs CLI/skills ergonomics as Playwright MCP's README suggests, without
   copying unmeasured claims. Keep the MCP surface stable unless data justifies a
   change.
4. **Optional execution sandbox study `[P]`:** evaluate a container/local-sandbox
   boundary (Dagger/E2B-style, or plain container hardening) for untrusted
   `execute`/page workloads. This is a spike with threat model, reset path and
   measurement; it is not a claim that Rowser is currently sandboxed.
5. **Crash-safe long-lived sessions `[P]`:** if multi-step tasks/hunts are to
   survive host restarts, study durable checkpointing (LangGraph/Temporal/MAF
   patterns) and persist the pause/Hunt journal; keep this outside the browser CDP
   path and avoid adopting BSL/AGPL dependencies without a licensing decision.

### P2 — watch list / spikes only when triggered

1. **BiDi parity matrix `[P]`:** keep Firefox BiDi marked beta; expand
   `browse-conformance` cases against the W3C Editor's Draft features Rowser
   actually needs, and explicitly record what Puppeteer/Playwright-style cross-
   browser features are unavailable.
2. **In-process multi-context density `[P]`:** if the process-per-Raptor cost
   (~231–245 MB) becomes limiting, prototype a single Raptor process hosting N
   browser contexts via direct browser-level CDP, with isolation/cleanup/crash
   acceptance tests and memory budget. Do not expose it through the extension path.
3. **Alternative engines/products `[P]`:** Lightpanda, BrowserOS, Steel Browser and
   cloud Contexts are reference points for lightweight crawl workloads, visual
   desktop/MCP integration and replay tooling respectively. Any evaluation needs
   reproducible benchmarks on Rowser tasks, license review (AGPL/BSL/commercial)
   and a §12-6 gate check for engine changes.
4. **Agent interop `[P]`:** no A2A adoption now; monitor MCP `2026-07-28`
   extensions (Tasks/Skills/MCP Apps) and agent SDK hook/HITL conventions only if a
   concrete integration asks for them. Keep Rowser as an MCP server, not a
   framework host.
5. **HumanControl UI/transport `[P]`:** the native relay contract and p95 input
   evidence are ahead of the UI spec; build only after operator decisions on UI,
   WebRTC trigger and privacy UX. Do not cite HumanControl as an existing web/mobile
   product.

## 6. Risks, limits and unresolved questions

- **Evidence level:** this is a documentation snapshot dated 2026-12-16. Protocol
  JSON, docs pages, READMEs and licenses change; CDP has no standards freeze and
  Chrome version drift can alter extension allowlists or behavior. Re-check sources
  before turning any item into a roadmap commitment.
- **Vendor claims not reproduced:** BrowserOS benchmark numbers (and missing full
  write-up), Lightpanda speed claims, browser-use/Steel product claims, Playwright
  MCP token-efficiency comparison, and all product marketing are not independent
  measurements. They are intentionally not used as Rowser facts.
- **Local measurements not re-run here:** memory/cgroup numbers, 100-context 512 ms
  lifecycle, input p95, soak, and extension refusals are quoted from Rowser docs /
  prior lanes at named refs; this docs-only lane did not run Chrome or the relay.
- **Open product decisions:** §12-6/CEF and `//content` remain gated; pilot remains
  0.0.1; formal acceptance is the operator's; UI is spec-only; installer/`rowser
  doctor`/runtime pin are plan-only; CI/release workflows are stale (A2); D2–D8
  decisions remain open in [`V1-BACKLOG.md`](../V1-BACKLOG.md). This note does not
  decide them.
- **Security limits:** extension warning infobar is visible; managed browsers may
  block `chrome.debugger`; raw page content/MCP client is an untrusted input path;
  screenshots/pixels are not redacted when a password is revealed (mask first);
  `execute` is not a sandbox; OpenBao/TLS production resolver and OTP mailbox are
  not measured; no claim of resistance to fingerprinting/bypassing bot defenses is
  made or validated here.
- **License caution:** AGPL-3.0 (BrowserOS, Lightpanda, Daytona), BSL-1.1 (Restate),
  Anthropic Commercial Terms (Claude Agent SDK), archived AutoGen and unmaintained
  Daytona are reported as observed. Rowser's own license decision is D3 (currently
  MIT assumption, Apache-2.0 not invented); legal review belongs to the operator.
- **Question for the next update:** should Rowser's next measurable investment be
  (a) rest/identity durability + Imprint completeness, (b) in-process multi-context
  density, or (c) token/tool-surface efficiency? This research recommends (a) as
  P1 reliability work, leaves (b) triggered by measured memory pressure, and (c)
  blocked on the target-tokenizer decision. `[P]`
