# Rowser — Rust engines, FFI, automation and headless for agents

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> Consolidated note (lane `research-docs`, 2026-12-15), from
> `rust-engines-research.md` (333 lines) + `rust-engines-research-report.md`.
> Documentation only: no code, Cargo, test, live browser or relay was touched.
> Public sources accessed on **2026-12-15** (URLs in §6).
> Markers: **[E]** evidence from an external source read · **[C]** local Rowser code/doc ·
> **[P]** proposal/judgment of this note (not a fact nor a measurement).
> Third-party numbers are attributed to the source; RSS/latency of alternatives were **not**
> measured in this consolidation. Brand/product state: see `RESEARCH-SYNTHESIS.md`.

## 1. Summary, methodology and scorecard

### 1.1 Conclusion in 5 lines

1. **Do not swap the production engine now.** The current path — pinned headless Chromium,
   process-per-Raptor via our own `browse-cdp` driver, protocol v3 extension and 35 default
   tools preserved — remains the only one with web fidelity, deep CDP
   (AX/`backendNodeId`, Storage, Input, screencast) and locally measured evidence in phases 0–5 **[C]**.
2. **No evaluated Rust alternative delivers, today, the whole set** low memory +
   process/context isolation + real JS/CSS fidelity + actionable AX + HITL input/stream +
   proven Flank/egress + production maturity **[E]** (the scorecard is a judgment **[P]**).
3. **Obscura and OxiBrowser are the most relevant competitors/inspirations for agents**:
   CDP-compatible and light according to their own benchmarks **[E]**, but with their own engine
   evolving, AX/emulation/input gaps to verify on a pinned version and without Rowser's
   Flank/vault/lease model **[E][P]**.
4. **Servo and Ladybird are real, active engines** (Servo 0.9.0 on 2026-12-11 **[E]**;
   Ladybird public alpha on 2026-11-23 **[E]**), yet neither is an automation drop-in:
   no equivalent CDP and, in Servo, AX is still unidirectional/without iframes **[E]**; in
   Ladybird, the alpha had a high volume of crash reports in the first week **[E]**.
5. **Phase 6 remains gated.** An own engine (Chromium fork `//content`, CEF, Servo or
   another) only with the 3 objective triggers + 1.5–2 FTE C++ and the operator decision (P6-03);
   this note does not open that gate **[C]**.

### 1.2 Methodology and criteria

Brief-mandated sources read in full or in the decisive parts and cross-checked with
`ARCHITECTURE.md`/`ROADMAP.md`/`TOOLS.md`/`INTEGRATION.md`, vault
`docs/vault/fronts/rowser/*`, `PHASE-HANDOFF.md`, ADDENDUM §7/§7.1/§7.2, `stream-research.md`
and `rust-research-report.md` **[C]**.

Scorecard weights (sum 100, **[P]** judgment calibrated on the Rowser intent): web/JS/CSS
fidelity 14 · agent integration (AX/snapshot/input/stream/HITL) 14 · low RSS 12 ·
process/context isolation 12 · CDP/WebDriver/BiDi/MCP 12 · security/Flank/egress 10 ·
real headless 8 · maturity/ecosystem 8 · license 4 · cost/maintenance 3 · adoption
effort 3. Score 5 = strong for Rowser, 0 = absent/contraindicated. Protocol clients
(§2.3) are not engines and appear separately.

### 1.3 Qualitative scorecard ([P] judgment over [E]/[C] evidence from §2)

| Option | RSS | Isol. | Headless | Fidelity | Proto/MCP | Agent/HITL | Flank/Sec | Matur. | License | Rowser verdict |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|---|
| **Current headless Chromium (baseline)** | 2 | 5 | 5 | 5 | 5 | 5 | 4 | 5 | BSD-3* | Keep in production (phases 0–5) |
| Servo (embedder/WebView) | 3 | 2 | 3 | 3 | 2 | 2 | 2 | 3 | MPL-2.0 | Watch + prototype outside production |
| Ladybird (C++/Rust, alpha) | 3 | 4 | 2 | 3 | 3 | 2 | 2 | 1 | BSD-2 | Watch; BiDi/headless spike only if measured |
| Blitz (HTML/CSS, no-JS) | 4 | 1 | 2 | 1 | 0 | 1 | 1 | 2 | MIT/Apache (+MPL in `stylo_taffy`) | Future no-JS previews/UI only |
| Obscura (V8 Rust + CDP) | 5 | 3 | 5 | 2 | 4 | 3 | 2 | 2 | Apache-2.0 | Competitor/inspiration; cheap spike |
| OxiBrowser (Boa/Blitz + CDP) | 5 | 3 | 5 | 2 | 4 | 4 | 3 | 1 | MIT | Competitor/inspiration (Ghost HITL); cheap spike |
| Wry/OS WebViews | 2 | 1 | 1 | 4 | 1 | 1 | 1 | 4 | MIT/Apache | Product UI/embed only, never an agent engine |
| CEF (P6-02 comparator) | 2 | 4 | 4 | 5 | 3 | 3 | 3 | 4 | BSD-3* | First spike if the Phase 6 gate fires |
| chromiumoxide / chromey (CDP clients) | n/a | n/a | n/a | n/a | 5 | 3 | 2 | 3 | MIT/Apache | Reference/fallback behind a trait |
| thirtyfour / fantoccini (WebDriver clients) | n/a | n/a | n/a | n/a | 4 | 2 | 1 | 4 | MIT/Apache | Conformance harness, not the main driver |

\* Chromium/CEF: BSD-3 license on the project, with `third_party/` of mixed licenses — notices
audit mandatory before distributing **[C]**.

## 2. Analysis by category/technology

### 2.1 Native engines: Servo, Ladybird, Blitz

**Servo** — Rust embedder engine, Linux Foundation Europe governance, WebView API,
monthly releases **[E](https://servo.org/)**. Solves: Rust-native embedding without bundling
all of Chromium nor an inconsistent OS WebView **[P]**; partial: growing fidelity —
0.9.0 (2026-12-11) loads Google Docs with an experimental flag, shows the Cloudflare widget but
"verification doesn't pass yet" **[E](https://servo.org/blog/2026/12/11/servo-0.9.0-release/)**,
that is, the case that matters most to Flare still fails **[P]**. Does not solve automation: there is no
equivalent CDP; `servodriver` (classic WebDriver) exists with recent improvements in load
wait/new windows **[E](https://servo.org/blog/2026/12/11/servo-0.9.0-release/)**. AX: the
Servo Book exposes `TreeUpdate` via AccessKit to the embedder, but records "we don't yet support
`ActionRequest`s" and there are no accessibility trees in iframes
**[E](https://book.servo.org/design-documentation/accessibility/for-embedders.html)** — without
per-node action, it does not replace `act` by `backendNodeId` **[P]**. Memory reported by the
team itself on Speedometer 3.1 (average 2,833→1,063 MB, peak 4,883→1,255 MB between 0.6.0 and
0.9.0, same laptop) **[E](https://servo.org/blog/2026/12/11/servo-0.9.0-release/)** — whole-engine
benchmark cost, **not** per-session RSS comparable to the Raptor **[P]**.
MPL-2.0 license (per-file copyleft) **[E](https://github.com/servo/servo)** — compatible
with commercial use, but it changes Rowser's Apache-2.0/MIT model **[C]** and calls for legal
review **[P]**.

**Ladybird** — independent engine written from scratch (C++ with growing Rust parts:
LibJS runtime, Wasm engine, style, DOM/IDB/Streams and, in Nov/2026, more than half of the web
interfaces in Rust) **[E](https://ladybird.org/newsletter/2026-10-31/)**. Solves:
the deepest process isolation among the alternatives — renderer per cross-origin site,
network per site, audio/image decoders per renderer
**[E](https://ladybird.org/newsletter/2026-10-31/)**; WPT reported 2,184,722 subtests
passed in Oct/2026 **[E](https://ladybird.org/newsletter/2026-10-31/)**. Does not solve
(yet): it left pre-alpha for public alpha on 2026-11-23 (macOS/Linux)
**[E](https://ladybird.org/newsletter/2026-11-30/)** and, in the first 8 days, received 3,762
volunteer reports (2,315 broken sites, 1,447 crashes)
**[E](https://ladybird.org/newsletter/2026-11-30/)** — insufficient maturity for agent
production **[P]**. The Nov/2026 UI/Hub split records that neither process is
sandboxed yet **[E](https://ladybird.org/newsletter/2026-11-30/)**. Headless/automation:
`--headless=terminal` (terminal rendering via the Kitty graphics protocol)
**[E](https://ladybird.org/newsletter/2026-11-30/)** and WebDriver BiDi cited among the APIs
added in Oct/2026 **[E](https://ladybird.org/newsletter/2026-10-31/)**; CDP is not the primary
route. AX: initial VoiceOver/Orca support in Oct/2026
**[E](https://ladybird.org/newsletter/2026-10-31/)**, without evidence of an agent-actionable
AX snapshot **[P]**. Memory: Nov/2026 started sharing a process between tabs of the same
origin (configurable), discarding background tabs and fixing pages that consumed GBs (accounts
of 13 GB→0.3 GB on one page, Google Docs 2.5 GB→0.3 GB)
**[E](https://ladybird.org/newsletter/2026-11-30/)** — volatility, not per-Raptor RSS; sharing
per origin, if enabled, conflicts with "1 Raptor = 1 process/context"
**[P]**. BSD-2-Clause license **[E](https://ladybird.org/newsletter/2026-10-31/)**; a
2026-06 announcement of no longer accepting public PRs from non-maintainers (secondary source) —
supply/governance to confirm before any dependency **[P]**.

**Blitz** — modular HTML/CSS engine in Rust (own DOM, Stylo for CSS, Taffy for
layout, Parley for text, html5ever) **[E](https://github.com/DioxusLabs/blitz)**.
Solves: no-JS rendering of sites and previews and own UI surfaces via Dioxus
**[E](https://github.com/DioxusLabs/blitz)**. Does not solve agent: it is in **beta** and explicitly
declares that it does **not** provide WebRTC, WebSockets, Bluetooth, localStorage etc. (opt-in
crates from the host) and still has no bindings for other languages
**[E](https://github.com/DioxusLabs/blitz)** — without page JS, storage or browser
networking, there is no Raptor **[P]**. Accessibility is a goal via AccessKit
**[E](https://github.com/DioxusLabs/blitz)**, not a delivered agent AX channel **[P]**.
Dual Apache-2.0/MIT license, with `stylo_taffy` also under MPL-2.0
**[E](https://github.com/DioxusLabs/blitz)**. Plausible role: preview/markdown and product
UI embeds, never the automation engine **[P]**.

### 2.2 FFI in traditional browsers and the CEF comparator

**Chromium Rust in-tree** — Rust is "just another tool", without special approval; the standard
bridge is **cxx**, with **Crubit** for C++ calling Rust (with limitations) and **Mojo** as a
service alternative that avoids direct interop; tests use gtest via
`rust_gtest_interop` (no `#[cfg(test)]` in the common model), unstable features require
approval from the Rust-in-Chrome team, and `unsafe` is opt-in per GN target
**[E](https://chromium.googlesource.com/chromium/src/+/main/docs/rust/README.md)**, cross-checked
with local research **[C]**. For Rowser: Rust inside Chromium **does not** waive the C++
`//content` fork nor make Phase 6 cheaper; it would only enter as a late `rowser-ffi` behind the gate
**[P]**. **Firefox Oxidation** — Rust mandatory since FF54; first large components
`encoding_rs` (FF56) and Stylo (Servo origin, FF57), plus WebRender from Servo
**[E](https://wiki.mozilla.org/Oxidation)** (direct fetch blocked by a bot-wall; via search
— limitation in §6). Relevance: provenance and the existing BiDi/Firefox driver **[C]**,
not a new dependency path **[P]**. **CEF (P6-02 comparator, not a Rust engine)** —
BSD framework for embedding Chromium with stable APIs, pre-built binaries per branch
and off-screen rendering **[E](https://github.com/chromiumembedded/cef)**. The first alternative
to evaluate if the gate fires (build/CI/binary/license cost vs own fork) **[C]**
(`ROADMAP.md` P6-02); the spike must measure request contexts, DevTools/CDP and sandbox on the
pinned version **[P]**.

### 2.3 Automation by protocols: CDP and WebDriver/BiDi clients

**chromiumoxide** — high-level async API over CDP (Tokio runtime only), types generated
from the Chromium PDLs (~60 thousand generated lines, slower compilation), a `Handler` that must
be driven continuously and an optional fetcher
**[E](https://github.com/mattsse/chromiumoxide)**. Solves: PDL type reference and
quick CDP client fallback **[P]**. Does not solve: it is a client of the same Chromium — it does
not reduce CDP/headless tell nor RSS **[P]**; our own `browse-cdp` already covers browser-level
launch, flat sessions, input/screencast and `protocol_send` with relay guards
**[C]**, so swapping the driver now is a rewrite without an engine gain **[P]**.
**chromey** — chromiumoxide fork (spider-rs) that claims to keep CDP up to date and
add SIMD (`sonic-rs`), a parallel handler per page, adblock/firewall/cache and
`io_uring` as features **[E](https://github.com/spider-rs/chromey)**. Every extra feature
(disk cache, firewall, fetcher) is unnecessary supply surface; if used in a
spike, enable the minimum (`simd`) and turn off the rest **[P]**. MIT/Apache-2.0 licenses on
both **[E]**. **thirtyfour / fantoccini** — Selenium/WebDriver clients: thirtyfour
declares all W3C WebDriver/WebElement methods, typed CDP (default) with events via
`cdp-events` and opt-in WebDriver BiDi via the `bidi` feature, MSRV Rust 1.88 and MIT OR
Apache-2.0 license **[E](https://github.com/stevepryde/thirtyfour)**; fantoccini is the classic
WebDriver client (via an external driver such as chromedriver/geckodriver)
**[E](https://docs.rs/fantoccini/latest/fantoccini/)** (current maintenance not verified in
depth — limitation in §6). Solves: cross-protocol conformance harness (the fork
already has `browse-bidi` and `browse-conformance`) **[C]**; does not solve: classic WebDriver does not
expose AX with `backendNodeId`, partitioned Storage, per-context emulation, screencast with
crop at the same level as direct CDP **[P]**. BiDi is the future portable route, but in current
Chromium part of the ecosystem still maps to CDP — do not assume CDP independence without
measuring on the pinned version **[P]**.

### 2.4 Native headless for agents: Obscura and OxiBrowser

**Obscura** — Rust headless engine with JavaScript via V8 (`deno_core`), own DOM,
CDP server for Puppeteer/Playwright and stdio/HTTP MCP server
**[E](https://github.com/h4ckf0r0day/obscura)**; a secondary MindStudio analysis
(2026-09-05) describes a single binary, markdown conversion and ~30 MB / ~85 ms according to
the project's own benchmarks, against >200 MB for headless Chrome
**[E](https://www.mindstudio.ai/blog/obscura-headless-browser-scraping)**; the upstream README
reports 51/84/78 ms (static/JS+XHR/dynamic) vs ~500–800 ms for Chrome
**[E](https://github.com/h4ckf0r0day/obscura)**. Treat as a vendor benchmark: an independent
secondary test reported ~38 MB/session vs 532 MB of Chromium on the same page, with
possible real-page divergences — not reproduced here
**[E](https://dev.to/chikitins/what-obscura-is-the-rust-headless-browser-for-ai-agents-49fc)**.
Solves: light scraping/extraction of JS pages to markdown, with
`createBrowserContext`/`disposeBrowserContext`, Storage cookies, Fetch interception,
screenshot/PDF and screencast listed in CDP **[E](https://github.com/h4ckf0r0day/obscura)**;
SSRF by default (blocks private IPs, with a flag for local dev) and multi-process workers
with recycling by RSS/age/connections **[E](https://github.com/h4ckf0r0day/obscura)**.
Does not solve (yet proven): rendering declared an "evolving independent engine" — long
CSS tail, some Web APIs, media and font rasterization "may differ from Chromium"
**[E](https://github.com/h4ckf0r0day/obscura)**; the CDP table read does not list the
Accessibility domain, and issue #12 (closed on 2026-04-27 with the `getFullAXTree` PR) shows that
clients like Playwright MCP failed due to a response without `nodes`
**[E](https://github.com/h4ckf0r0day/obscura/issues/12)** — actionable AX
(`getPartialAXTree`, `backendDOMNodeId`, bounds) must be measured on the pinned version **[P]**;
no evidence of full Flank emulation (TZ/locale/geo), proxy auth 407, wheel/IME/touch
in Input, IndexedDB or HITL lease **[E][P]**. Apache-2.0, open engine without feature
gating, Obscura Cloud hosted and under construction
**[E](https://github.com/h4ckf0r0day/obscura)** — usage privacy in
production/self-host remains our decision **[P]**.

**OxiBrowser** — Rust headless for agents: pure-Rust JS via `boa_engine` (no V8), HTML
via html5ever, rendering via the Blitz/Stylo/Taffy/Parley pipeline, a CDP server with 12 domains
and an agent-first CLI (`fetch --json`, `session`, `repl`, `agent`, MCP)
**[E](https://github.com/project-oxi/oxibrowser)**; the README claims ~44 MB binary,
~50 ms cold start and ~8 MB base memory **[E](https://github.com/project-oxi/oxibrowser)**
— self-declared, not reproduced. Solves: the HITL design closest to Rowser outside
the fork — Ghost mode (`serve --mcp --ghost`) uses an inherited AF_UNIX socketpair as a
local supervisor, blocks agent operations during human ownership, invalidates refs on
epoch change and requires a fresh snapshot of all tabs on resume
**[E](https://raw.githubusercontent.com/project-oxi/oxibrowser/main/docs/ghost-handoff.md)**;
`native_observe`/`native_act` with snapshot-bound refs and token budgets in the `repl`
**[E](https://github.com/project-oxi/oxibrowser)**. Does not solve: the Ghost doc itself says
that scripts/network do **not** freeze, that human events are synthetic
(`human_input:false`, `isTrusted:false`) and that "a human browser surface … [is] not
implemented here" **[E](https://raw.githubusercontent.com/project-oxi/oxibrowser/main/docs/ghost-handoff.md)**
— command ownership, not native human control in the same pipeline as Rowser's §7.2
decision requires **[C]**. The 12-domain CDP table does not list Accessibility nor
`Target.createBrowserContext` (it lists `createTarget`/`getTargets`/`attachToTarget`)
**[E](https://github.com/project-oxi/oxibrowser)**; the cookie jar declares CHIPS/
partitioning **[E](https://github.com/project-oxi/oxibrowser)**, but IndexedDB,
full Flank emulation and screencast with crop/lease were not evidenced in the README
**[P]**. Inconsistency to investigate: "About" says "Servo-powered", while the documented
architecture uses Boa+Blitz/Stylo **[E](https://github.com/project-oxi/oxibrowser)**.
MIT license, low adoption in the reading **[E](https://github.com/project-oxi/oxibrowser)**.
Role: strong inspiration for Ghost/HITL and snapshot-bound refs; production dependency only
after a spike with the §5 criteria **[P]**.

### 2.5 WebViews and Rust↔JS on the client: Wry and wasm-bindgen

**Wry** — cross-platform WebView (Tauri): WebKitGTK on Linux, WKWebView on macOS,
WebView2 on Windows, child webviews and a `devtools` flag
**[E](https://github.com/tauri-apps/wry)**. Solves: embedded desktop/mobile UI with the
OS engine **[P]**. Does not solve: each OS is an engine (fidelity and security vary),
requires a window/event loop, no automation CDP nor agent isolation
**[E][P]**. Apache-2.0/MIT **[E](https://github.com/tauri-apps/wry)**. Role: future
product surfaces (panel/client), never the Raptor **[P]**. **wasm-bindgen** — Rust↔JavaScript/Wasm
bridge (`web-sys` for DOM), with the page noting that the documentation
moved from `rustwasm.github.io` to `wasm-bindgen.github.io`
**[E](https://rustwasm.github.io/docs/wasm-bindgen/)**. Solves: Rust modules inside
a client page (e.g. stream/panel UI) **[P]**. It is not an engine nor automation **[P]**.

## 3. Cross-reference with Rowser, phases, Human Control, 35 tools and the Phase 6 gate

Current base **[C]**: phases 0–5 over CDP/extension; integrated Raptor = **1 headless Chromium
process per Raptor** (`launch_raptor`, temporary profile, loopback endpoint), because the
extension session (`chrome.debugger`) measured `Not allowed` for browser-level commands
such as `Target.createBrowserContext` (P1-11) while the direct prototype proved
isolation/proxy/407; default surface of 35 tools/protocol v3 intact, Rowser tools
behind the `OPENCODE_BROWSER_ROWSER_TOOLS` flag (default OFF).

| Rowser phase | What the phase requires today [C] | Fit of the alternatives [P] |
|---|---|---|
| **0** CLI/docs/35 tools | Nothing changes (done) | No swap. Wry/wasm-bindgen only in a future client, without touching the surface |
| **1** Raptor + Flank | Process-per-Raptor, distinct egress, 407, TZ/locale/UA/viewport/geo per session | Obscura declares `createBrowserContext` and a global proxy, but does not prove egress/407/WebRTC/DNS per context; Servo/Ladybird/Blitz do not deliver that acceptance; current Chromium remains the only proven route |
| **2** Imprint/IDB | Cookies `Storage.*` (CHIPS/partitionKey), storage per origin, explicit/partial IDB | Obscura lists Storage cookies and Oxi declares a CHIPS cookie jar **[E]**, but full IDB/partitionKey not evidenced — keep the current design and measure in the spikes |
| **3** Perception + `act` | `ax_snapshot` (AXTree+bounds, without `value`) and action by `backendNodeId` with recheck | Servo: unidirectional AX, without iframe/`ActionRequest` **[E]** — does not replace it; Obscura: `getFullAXTree` closed in issue #12, actionability to be proven **[E]**; Oxi: internal snapshot refs **[E]**, without CDP Accessibility in the table **[E]**; Ladybird: initial OS AX **[E]**, agent channel not evidenced |
| **4** Flare/HumanControl | Native actor in the same render/input/Flank/pause pipeline; binary WS+ack/crop recommended; WebRTC deferred with a trigger | Oxi Ghost is the most useful mirror (supervisor, epoch, fresh snapshot) but without freeze, with synthetic input and without a human surface **[E]**; Obscura has CDP screencast **[E]** without an evidenced HITL lease; Servo/Ladybird could host native input via the embedder, without a delivered lease/token/audit product **[P]** |
| **5** Vault zero-trust | `vault://`, capability/lease, blind fill, `rowser-vault`/TOTP | No engine solves it: it is control plane + relay. Obscura/Oxi README credentials do **not** replace Rowser's vault/lease **[P]** |
| **6** Engine `//content` | Only with 3 triggers + 1.5–2 FTE C++ + operator decision (P6-03); CEF evaluated first | Servo/Ladybird/Blitz/Obscura/Oxi/CEF are candidates to **evaluate inside** P6-01/P6-02 if the triggers fire — none breaks the gate **[C][P]** |

Relations with named pieces **[C]**: `browse-cdp` browser-level remains the driver (do not
migrate to chromiumoxide/chromey now); imprint/IDB remains honestly partial (without pretending
a transactional snapshot); `rowser-stream`/HumanControl remains on the binary WS+ack design of the
stream research (Oxi's Ghost informs ownership/epoch, not the transport);
`rowser-vault` remains engine-independent. What **not** to do now: rewrite
Raptor/CDP/extension, swap Chromium for an immature engine in production, or start any
engine without P6-03 **[P]**.

## 4. P0/P1/P2 recommendations, triggers and backend promotion

### P0 — now, without an engine swap

1. **Keep** pinned headless Chromium + process-per-Raptor + own `browse-cdp` +
   v3 extension/35 tools as the production target for phases 0–5 **[C][P]**.
2. **chromiumoxide/chromey only as reference/fallback**: compare PDL types; spike behind the
   `Engine` trait without swapping the driver; features beyond the minimum off **[P]**.
3. **thirtyfour/fantoccini only for conformance**: WebDriver/BiDi harness compared with the
   existing `browse-bidi`/`browse-conformance`, never the main path **[P]**.
4. **Design the P6-01 measurement already** (corpus and CDP/headless tell criteria), without starting
   the engine: record % of blocked sessions and Raptors/host within budget **[C]**.
5. **Cheap, isolated Obscura/OxiBrowser spikes** (§5): fetch/markdown, AX, input and
   isolation on a fixture/public corpus, without secrets and without a live relay **[P]**.

### P1 — when there is a measured signal of the right problem

1. Open **P6-01 formal** if any term of trigger 2 appears measured: >30% of sessions
   blocked by CDP/headless tells **or** >100 Raptors/host unreachable within budget
   **[C]** (`ARCHITECTURE.md` §4).
2. Open **P6-02** with CEF mandatorily in the comparison (binaries, off-screen, request
   contexts, CDP/DevTools, build/CI cost), alongside `//content`, Servo-embedder,
   Ladybird (BiDi/headless) and Obscura/Oxi as alternative backends **[P]**.
3. **Servo** only becomes a serious prototype when, on a pinned version: (a) AX covers iframes and
   there is per-node action; (b) it passes the real corpus including the Cloudflare challenge (today the
   widget appears and verification fails **[E]**); (c) MPL-2.0 terms are accepted **[P]**.
4. **Ladybird** only when it leaves the early-adopter alpha: sustained crash drop,
   headless/BiDi stable on the corpus and per-Raptor isolation proven with per-origin process
   sharing off or compensated **[P]**.
5. **Blitz/Wry/wasm-bindgen** only for future surfaces (no-JS preview, desktop panel
   UI, Wasm logic in the stream client) — never a Raptor engine **[P]**.

### P2 — watchlist and periodic re-evaluation

- **Chromium Rust FFI**: only worth it inside upstream `//content` after P6-03 **[P]**.
- **Obscura/OxiBrowser**: re-evaluate quarterly or on each relevant release along the
  §5 axes (actionable AX, Flank/emulation, proxy auth, full input, IDB, screencast
  crop, multi-process isolation, license/model) **[P]**.
- **Ladybird/Servo**: re-evaluate when a release closes the named gaps **[P]**.

**Objective promotion criteria for any alternative backend [P]** (all, measured
on the same pinned corpus): action parity ≥95% of actionable nodes (same target as P3-10
**[C]**); distinct egress + 407 proven; AX without exposing `value`; HumanControl
drag/input without latency regression vs baseline; **and** (RSS −50% at equal parity
**or** >100 Raptors/host within budget — trigger 2 already decided **[C]**). Without that, the spike
does not become a dependency.

## 5. Experiment roadmap (spikes S1–S6)

All isolated (worktree/`/tmp`, binary only in the spike, no secrets, no live browser),
with a short artifact (table + decision) in a vault note and, if it affects a phase, in
`ROADMAP.md`/`ARCHITECTURE.md` **[P]**.

| ID | Spike (cheapest first) | Measures / go-no-go criterion |
|---|---|---|
| S1 | **Obscura fetch+CDP** on a local fixture and a small public corpus | Peak RSS (`/proc`), startup, load; fidelity vs pinned Chromium (visible DOM, screenshots); `getFullAXTree`/`getPartialAXTree` with `backendDOMNodeId`; acceptance: read parity without deserialization error **[P]** |
| S2 | **OxiBrowser fetch+Ghost** on the same corpus | Same as S1 + `native_observe/act`, Ghost ownership (agent blocking, fresh snapshot, invalidated refs); no-go if input/screencast cannot sustain the fixture drag **[P]** |
| S3 | **Proxy/egress** of both via local HTTP/HTTPS/SOCKS fixture | Distinct egress IPs per context/session, bypass, 407; WebRTC/DNS = declared limitation, same as the current criterion **[C]** |
| S4 | **Minimal Servo embedder** (servoshell/WebView) | Loads the corpus; AX via AccessKit (without iframe/action today **[E]**); Cloudflare challenge as an explicit test; only advances if §4-P1.3 is satisfied **[P]** |
| S5 | **Ladybird alpha headless/BiDi** in a throwaway VM/worktree | Stability (no crash on the corpus), basic BiDi, per-origin process disableable; any recurring crash = no-go until it leaves alpha **[P]** |
| S6 | **CDP clients** (chromiumoxide vs minimal chromey) against pinned Chromium and against S1 | Generated-type build time, command rate, handler/backpressure; decision only for fallback, not for swapping `browse-cdp` **[P]** |

Benchmarks to standardize (same harness): versioned corpus (local fixtures + public pages
without login), per-session RSS p50/p95, cold startup, time to `networkidle`, retained
AX nodes and tokens estimated by the same P3-09 method **[C]**, action round trip,
screencast fps and CPU, and kill test (a worker crash does not bring down siblings) **[P]**.

## 6. Sources, dates and limitations

Access to all external URLs on **2026-12-15**, unless stated otherwise.

| Source | URL | Type |
|---|---|---|
| Servo (home, WebView API) | https://servo.org/ | [E] primary |
| Servo 0.9.0 (2026-12-11) | https://servo.org/blog/2026/12/11/servo-0.9.0-release/ | [E] primary |
| Servo Book — accessibility | https://book.servo.org/design-documentation/accessibility/for-embedders.html · https://book.servo.org/design-documentation/accessibility/webview-internals.html | [E] primary |
| Servo (repo, MPL-2.0) | https://github.com/servo/servo | [E] primary |
| Ladybird October/2026 | https://ladybird.org/newsletter/2026-10-31/ | [E] primary |
| Ladybird November/2026 | https://ladybird.org/newsletter/2026-11-30/ | [E] primary |
| Blitz (beta, no JS/localStorage/WebRTC) | https://github.com/DioxusLabs/blitz | [E] primary |
| Chromium Rust README | https://chromium.googlesource.com/chromium/src/+/main/docs/rust/README.md | [E] primary (via base64 + local cross-check) |
| Firefox Oxidation | https://wiki.mozilla.org/Oxidation | [E] via search (bot-wall on direct fetch) |
| chromiumoxide | https://github.com/mattsse/chromiumoxide | [E] primary |
| chromey | https://github.com/spider-rs/chromey | [E] primary |
| thirtyfour | https://github.com/stevepryde/thirtyfour | [E] primary |
| fantoccini | https://docs.rs/fantoccini/latest/fantoccini/ | [E] docs.rs via search |
| Obscura MindStudio (2026-09-05) | https://www.mindstudio.ai/blog/obscura-headless-browser-scraping | [E] secondary |
| Obscura repo | https://github.com/h4ckf0r0day/obscura | [E] primary |
| Obscura issue #12 | https://github.com/h4ckf0r0day/obscura/issues/12 | [E] primary |
| Obscura secondary RSS test | https://dev.to/chikitins/what-obscura-is-the-rust-headless-browser-for-ai-agents-49fc | [E] secondary |
| OxiBrowser repo | https://github.com/project-oxi/oxibrowser | [E] primary |
| OxiBrowser Ghost handoff | https://raw.githubusercontent.com/project-oxi/oxibrowser/main/docs/ghost-handoff.md | [E] primary |
| Wry | https://github.com/tauri-apps/wry | [E] primary |
| wasm-bindgen | https://rustwasm.github.io/docs/wasm-bindgen/ | [E] primary |
| CEF repo | https://github.com/chromiumembedded/cef | [E] primary (identification only) |

Local sources **[C]**: `PHASE-HANDOFF.md` (0–6 table, P6-03 gate),
ADDENDUM §7/§7.1/§7.2, `stream-research.md`, `rust-research-report.md`;
`docs/rowser/{ARCHITECTURE,ROADMAP,TOOLS,INTEGRATION,CDP-LIMITS}.md`;
vault `docs/vault/fronts/rowser/{00-INDEX,technical-nuances,business-nuances,state-2026-12-15}.md`.

**Limitations**:

- No binary was downloaded, built or executed: RSS, latency, parity and AX of
  Obscura/Oxi/Servo/Ladybird were **not** measured; cited numbers are from the
  vendors/secondary sources **[P]**.
- Direct fetch of `wiki.mozilla.org/Oxidation` blocked by a bot-wall (Anubis); content
  via search of the same URL **[E]**.
- Chromium README in base64 from googlesource; reading cross-checked with local research **[C]**.
- Obscura discrepancy: CDP table without Accessibility vs issue #12 closed with
  `getFullAXTree` — only a pinned run (S1) resolves it **[E]**.
- OxiBrowser discrepancy: "Servo-powered" in About vs documented Boa+Blitz **[E]**.
- Not verified in a primary source: W3C state of BiDi, fantoccini maintenance,
  Ladybird PR policy, post-alpha crashes, CEF detail — they become spike/reading (§5) **[P]**.
- "Chromey" treated from `spider-rs/chromey` (declared chromiumoxide fork) **[E]**.
