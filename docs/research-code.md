# Research — code map (upstream pin + fork delta)

> Fork addendum (ephemeral-browse): describes modifications to upstream `anomalyco/browse` @ `8901003`. Upstream code and documentation remain under the MIT License in `LICENSE` (© 2025 opencode). This addendum © 2026 ephemeral-browse contributors, MIT License.

- Upstream pin: `anomalyco/browse` dev @ `890100386ccc4fd6de7d57cdfeebb604e16d7015` (`8901003`)
- Fork head: `bdd22a5` (`ephemeral-v1`)
- Date: 2026-12-10
- Sources: lane `code-research/report.md` (static read @ pin, no build that wave);
  fork delta from `build-f3/report.md`, `build-f4/report.md` @ `71d2a55` and
  follow-up fixes to `bdd22a5` (see §7). Paths below are repo-relative.

One line: Rust is the shipped binary (`serve` relay + `mcp` stdio proxy);
TS `cli/` is legacy/reference; extension `src/` is the only live TS piece.
Fork = Rust engine + (untouched in v1) extension, protocol v3 kept.

## 1. Crates — `rust/crates/*` (9)

Workspace `rust/Cargo.toml:1-37`: members `crates/*`, v0.3.1, edition 2024,
MIT. Release profile `opt-level=z,lto,strip,panic=abort` + opt3 overrides
for hot crates (`:28-37`).

| Crate | Role | Key boundary |
|---|---|---|
| `browse-core` | Contracts: `Browser`, `Tool`, `TabDriver`, `CaptureDriver`, errors, files/time/image | `Browser` `src/lib.rs:266`; `Tool` `:445`; `TabDriver` `src/driver.rs:908`; `CaptureDriver` `:1001`. Zero CDP/BiDi/relay; all depend on it |
| `browse-cdp` | Chromium driver: CDP flatten sessions over `chrome.debugger` | `CdpTabDriver` `src/lib.rs:781`; speaks only via trait `Cdp` |
| `browse-bidi` | Firefox WebDriver BiDi (single session, `__browse` sandbox) | Depends only on `browse-core`, never `browse-cdp` (`src/lib.rs:1-22`) |
| `browse-relay` | Relay: HTTP+WS `/extension`, pairing ECDH/HMAC, tab registry, guardrails, handoff, settings | `serve::start` `src/serve.rs:173` approx; own `tools()` `src/tools.rs:459`. Sole owner of global tab/browser state |
| `browse-page` | Page interaction: snapshot+refs, input, navigate/settle, upload, emulate, webmcp, challenge | `tools()` 16 tools `src/tools.rs:77-97`; injected JS via `js/generate.sh`. Talks only to `TabDriver` trait |
| `browse-capture` | Screenshot (+labels/diff), PDF (Labs), network w/ redaction, console, recording | `tools()` 6 tools `src/lib.rs:35-44`. Downloads explicitly not offered (`src/lib.rs:1-9`) |
| `browse-script` | `execute` tool: QuickJS, calls other tools in-process, Playwright-ish page/locator shim | `tools(others)` `src/lib.rs:23-27`; prelude `src/prelude.js:1` |
| `browse-conformance` | Cross-driver CDP×BiDi sweep vs local fixtures; pinned divergences | Harness only, `publish=false` (`README.md:14-18`) |
| `browse` (bin) | Single binary: `serve`, `mcp` stdio proxy, `install/pair/update/status/<tool>` | `main` `src/main.rs:133`; `local_tools()` `src/relay.rs:453-461` |

Hard seams:

- `browse-core::Browser` is the single tool↔relay seam
  (`open_tab/tabs/tab_driver/state/handoff/read_only/check_input`,
  `src/lib.rs:266-297`). New tool = impl `Tool` + register in `local_tools()`.
- `TabDriver`/`CaptureDriver` (`src/driver.rs:251,908,1001`) are the protocol
  seam: CDP and BiDi interchangeable behind them.
- TS `cli/` is not shipped: "`cli/` is kept as the reference and isn't built
  or released anymore" (`RELEASING.md:6-8`). `@opencode/browse` package =
  launcher `rust/npm/browse.mjs` + Rust binary.

## 2. Extension `src/` (untouched in v1)

Build `bun run build` = vite main + content (`package.json:10-14`).
Manifest `public/manifest.json:1-43`: MV3, `minimum_chrome_version:125`,
permissions `debugger,tabs,tabGroups,storage,alarms,webNavigation,webRequest,
scripting,notifications` (`:29-39`), `host_permissions:<all_urls>` (`:40-42`),
no `content_scripts` (on-demand injection), `background.js` service worker.

| Area | Role | Evidence |
|---|---|---|
| `src/background/index.ts:1-118` | SW entry: toolbar click → attach/onboarding, port status, badges | — |
| `src/background/agent-relay.ts` (572 ln) | WS owner: reconnect/backoff, keepalive, handshake, dispatch | `:1-10` |
| `agent-relay/commands.ts:167-457` | Method→handler switch (22 methods, §3); oversized reply capped | unknown method → immediate error (`:410-420`) |
| `agent-relay/debugger.ts:110-207` | `sendCommand` via `chrome.debugger`, retry/reattach | debuggee `{tabId,sessionId?}` `:113-134` |
| `debugger-hub.ts:5-46` | Single attach/detach pool per tab (Chrome: 1 attach/ext/tab) | attach `{tabId},"1.3"` `:30` |
| `agent-relay/{handshake,grouping,groups,window,popups,discovery,net-quiet,pending-clicks}.ts` | Pairing WS, tab groups, agent windows, popup adoption, port scan, settle counter | e.g. `grouping.ts:1-25` |
| `src/content/page-status.ts:1-47` | Handoff card, closed shadow DOM, only `isTrusted` click completes | injected only into agent tabs |
| `src/agent-relay/protocol.ts:1-126` | Wire v3 extension↔relay; parity checked vs Rust | `commandMethods` `:81-104` |
| `src/status/*` | Solid onboarding/settings/welcome pages | — |

## 3. Relay protocol v3, ports, auth, limits

Transport: one hyper listener serves `/extension` WS + local HTTP API
(`browse-relay/src/serve.rs:1-2`). Default bind `127.0.0.1`; `0.0.0.0` only
via config (`:164-172`). Non-loopback peer: only WS `/extension` allowed
(`:396-398`).

| Topic | Fact |
|---|---|
| Protocol version | Extension v3, min=max=3 (`browse-relay/src/protocol.rs:15-16`); capabilities `tab-release,tab-windows,keep-open,tab-pages,net-quiet` (`:17-26`) |
| Ports | `OPENCODE_BROWSER_PORT` else 19988; fallbacks 19990–19997, 19989 skipped (`src/port.rs:23-31`); mirror TS `src/agent-relay/protocol.ts:28-38` |
| HTTP auth | `Authorization: Bearer <relay-token>`; token 43 chars, data-root file mode 600, constant-time compare (`src/secrets.rs:15-55`; check `serve.rs:446-452`). Host validated, `Sec-Fetch-Site` blocks cross-origin (`serve.rs:408-421`) |
| Routes (Bearer except `/`,`/version`) | `GET /tools`, `GET /instructions`, `POST /tools/call`, `POST /tools/cancel`, `GET /extension/status`, `POST /extension/revoke\|reload`, `POST /drivers/connect\|disconnect`, `POST /tabs/show`, `POST /shutdown` (`serve.rs:484-592`). Legacy TS paths → 410 (`:599-605`) |
| Pairing (WS) | Origin allowlist {unpacked-id, store-id, `OPENCODE_BROWSER_EXTENSION_ORIGINS`} (`origins.rs:8-20`); `hello→auth.challenge→auth.response\|auth.code→auth.token→ready` (`handshake.rs:4-8`). 8-char Crockford code, PBKDF2-SHA256 100k, TTL 10 min (bundled 60), ≤5 failures/pending (`pairing.rs:20-27`). Ephemeral ECDH P-256 → own browser token; HMAC proof binds endpoint (`pairing.rs:1-7`) |
| Relay→ext methods | Closed list of 22: `ping, debugger.attach/detach/sendCommand, tabs.create/remove/keepOpen/windows/pages/group/ungroup/cleanup, net.quiet, action.setAttached/setBadge, pageStatus.set/clear, runtime.reload, update.notice, relay.settings, settings.get/set` (`src/agent-relay/protocol.ts:81-104`) |
| Ext→relay events | `protocol,hello,auth.*,ready,toolbar.clicked,handoff.completed,debugger.event/attached/detached,tabs.removed/opened,pong,log,pageStatus.requested,settings` (`browse-relay/src/protocol.rs:54-71`; dispatch `src/extension.rs:13-103`) |
| Size caps | HTTP POST ≤16 MiB → 413 before reading (`serve.rs:35,462-475`); WS ≤256 MiB relay / 255 MiB ext cap fails only that command (`serve.rs:36,617`; `wire.ts:58`); pre-auth WS ≤64 KiB (`handshake.rs:33`) |
| Timeouts | RPC default 30 s (env 15–300 s), ping 10 s, debugger 60 s, awaitPromise 300 s, wedged 60 s→reload (`link.rs:56-61`). Typed `RpcError::{NotConnected,Timeout,Remote,Closed,ProtectedUi,Unattachable}` (`link.rs:64-82`) |

## 4. MCP tools — 28 linked / 26 visible (upstream)

Linked: page 16 + relay 5 + capture 6 + `execute` 1 = 28
(`browse/src/relay.rs:453-460`). Surfaces (`browse-relay/src/surface.rs:51-57`):
OpenCode→Plain (all but `execute`), others→Execute (`execute,status,tabs`),
CLI→All. `pdf` is Labs: hidden when off everywhere
(`settings.rs:8-10`; filter `surface.rs:59-62`).
⇒ OpenCode default (pdf off) = **26 visible**; pdf on = 27; `--tools all` = 28.

Transport: `browse mcp` = stdio NDJSON JSON-RPC 2.0 thin proxy to relay HTTP
(`browse/src/mcp.rs:1-8`); speaks pre-2026 `initialize` and 2026-07-28
`server/discover`. No external HTTP MCP. Tool contract:
`ToolSpec{name,description,inputSchema,outputSchema?}` + `call(ctx,args)`
(`browse-core/src/lib.rs:434-449`). Tool text is prompt: do not rename
params/keys without A/B (`crates/AGENTS.md:1-10`).

Tool inventory (name — required/key args; schema/handler file:line in source lane):

- Page (16): `navigate, snapshot, click, fill, type, press, select, hover,
  drag, scroll, eval, wait_for, dialog, upload, emulate, webmcp`
  (registry `browse-page/src/tools.rs:79-94`; shared `TabOptions`
  `browse-core/src/lib.rs:142-153`).
- Relay (5): `tabs` (action list\|new\|close), `handoff`, `demonstrate`,
  `status{}`, `settings` (`browse-relay/src/tools.rs:459-467`).
- Capture (6): `screenshot, screenshot_diff, pdf` (Labs), `network`
  (start\|status\|stop\|cancel), `console`, `recording`
  (`browse-capture/src/lib.rs:35-44`).
- Execute (1, conditional): QuickJS; caps state 1 MiB, result 100k chars,
  20 images (`browse-script/src/lib.rs:29-33,54-74`).

Registering a new tool (pattern already used): (1) impl `Tool` in a crate
module, `ToolContext{browser,file_roots}` (`browse-core/src/lib.rs:316-333`);
(2) expose via crate `tools()`; (3) concat in `local_tools()`. Input tools
must join the readOnly gate (`INPUT_TOOLS`, `browse-page/src/tools.rs:36-38`)
when applicable; `tab` required via `require_tab` (`lib.rs:337-343`);
user errors → `ToolOutput::error`, never panic.

## 5. Concurrency (upstream model)

Tabs are the handle; no sessions. Relay global state under `Mutex<State>`
(incl. `CallTracker`, handoffs ≤1/tab) (`browse-relay/src/relay.rs:482-510,817`).

- Busy per tab: background keys + running calls + chosen-hold. Second call on
  a *chosen* id → busy error, no interleave (`relay.rs:472-473,692-708`).
  Chosen-id reservation expires 120 s (`:650-660`).
- `execute`: 1 at a time per tab (`browse-script/src/lib.rs:87-135`).
  Ordinary page tools on a *numeric* tab id can interleave — only chosen-id
  and `execute` serialize. ⇒ scraping rule: **1 tab per job**.
- Snapshot refs per tab (`browse-page/src/state.rs:41-51`); ref invalidates
  on cross-document navigation, survives same-document pushState
  (`snapshot.rs:588-600`).
- CDP flatten sessions: `Target.setAutoAttach{flatten:true}`
  (`browse-cdp/src/lib.rs:165-166`); child = `sessionId`+`targetId`.
- Reconnect: ext backoff 500 ms→15 s, keepalive ping 20 s; relay keeps tabs
  as restorable until re-announced (`relay.rs:498-503`); idle-close default
  10 min, agent tabs only (`src/background/tab-cleanup.ts:1-15`).
  Watchdog: lock stuck >10 s or runtime mute >20 s → exit 70
  (`watchdog.rs:24,63-95`).

## 6. Debugger / download limits (load-bearing)

- **1 debugger per target.** `chrome.debugger` attach is exclusive:
  "Chrome allows a single attachment per extension per tab"
  (`src/background/debugger-hub.ts:5-7`); attach fails if DevTools or another
  debugger is present (`:33-37`). Direct CDP (Playwright/9222) on the *same*
  tab conflicts with the extension; different tabs are fine. Never run
  relay-lane and CDP-lane on one tab simultaneously.
- **Downloads refused by design.** Chrome rejects `setDownloadBehavior`
  via `chrome.debugger` (`browse-capture/src/lib.rs:4-6`). Documented
  workaround: in-page `fetch` + file write. Fork v1 `download` implements
  exactly that (chunked, same-origin, ≤5 MiB; §7) — fork does not remove
  the platform limit.
- **Session data not exportable.** Cookies/storage scoped per tab host;
  global clear/delete blocked by guardrails
  (`browse-relay/src/guardrails.rs:7-19`). No cookie export tool.
- **Network caps:** 1000 entries, body ≤1 MB each / 25 MB total, credentials
  always redacted (`browse-capture/src/network/model.rs:8-38`). Upstream
  output is HAR-*style* JSON, not a `.har` file, no replay.
- **Existing scraping today:** `eval` (100k-char output cap,
  `browse-page/src/tools.rs:1034`), `execute` prelude (`page.content()`,
  locator/allText), `scroll` (scrollY/atBottom for infinite loops),
  `navigate`+`wait_for`. Gaps upstream: no typed `extract`, no
  `paginate/crawl`, no HAR export, no download, no per-domain rate-limit.

## 7. Fork delta @ `bdd22a5` (from F3/F4 + fix lanes)

Initial implementation `71d2a55`, 5 files ≤6 budget, zero new deps
(`build-f3/report.md` §2): new `browse-capture/src/scrape.rs`,
`lib.rs` append, `browse-relay/src/surface.rs` filter, network snapshot
seam in `network/mod.rs`, one test adaptation in `unit_tests.rs`.
Manual HAR 1.2 via serde_json (crate `har` absent from lock/cache);
in-module SHA-256 instead of new `sha2` edge.

New tools (Plain; supervisions also Execute): `extract`, `network_har`,
`download`, `job_status`, `job_cancel`. Job store in relay memory:
registered before run, 1-tab lease for scrape jobs, FIFO prune 128,
sync default + `async:true`, cooperative cancel; lost on restart
(declared). Surfaces after F3: Plain 31 (26+5), Execute 5 (3+2),
all_mcp 32 (27+5); baseline 26 byte-identical by hash on all three
(F3 §5, F4 §6).

Subsequent fork fixes (lane reports): HAR `omissions` surfaced +
actionable `json_ld` error (fix); drain-before-export for the HAR
finalize race (fix2, `f899fa8`); actionable invalid field-selector error
(fix3b, `bdd22a5`; recheck E2E 7/7). Details/evidence: `docs/limits-stress.md` §6.

### Post-v1 addendum — federation `lease` (branch `federation-mcp`)

One MCP only: the same `browse mcp` binary/config (no wrapper/service/Docker
change). The generic `lease` tool joins the relay toolset
(`acquire`/`renew`/`release`/`status`/`list`; Plain + Execute surfaces), so
relay tools go 5 → 6 and the counts quoted above are **superseded**:
fork linked 33 → 34, Plain 31 → 32, Execute 5 → 6, all_mcp 32 → 33 (`pdf`
off). The 26 upstream tools (§4) remain intact; `lease` is the 6th fork
addition. Lease state is in relay memory beside the tab registry (§5):
`ttlSeconds` 1–3600 (default 60), `fencing` monotonic per tab on each new
grant, advisory only (no other tool checks it in v0), lost on relay restart,
`owner` an explicit label with no session identity. This does not change the
§5 concurrency model (chosen-id busy guard, numeric-tab interleave) — races
use numeric tab ids. Stress: `lease-race` via the built Rust binary only
(`BROWSE_STRESS_BINARY=<built rust browse> node stress/run-scenarios.ts
--only lease-race`); the default TS CLI has no `lease`. See
`docs/federation-v0.md`.

## 8. License / trademark

MIT permits fork/rename/sublicense keeping copyright + permission notice
in copies/substantial portions (`LICENSE:12-13`). No trademark clause in
the license; "no official branding" is a project rule, treated as mandatory.

Rename inventory (full rename deferred post-v1 — see `docs/scope-v1.md` D1):

- Manifest `name:"OpenCode Browse"`, description, `action.default_title`,
  icons (`public/manifest.json:3-15`).
- Bins `browse,opencode-browser,opencode-browser-cli`, package
  `@opencode/browse` (`rust/npm/package.json:2,6-10,14-17`).
- 40+ env vars `OPENCODE_BROWSER_*`, headers `OpenCode-Browser-*`
  (`browse-core/src/lib.rs:456-459`). Renaming without dual-read breaks
  live scripts; deferred as one block with manifest/ID/bins.
- Manifest `key` pins unpacked extension ID
  `afeafocngkodbmaipcngoamamfmekgfo` (`manifest.json:7`;
  `src/agent-relay/protocol.ts:24`). New key = new ID = relay origin
  allowlist update (`origins.rs:8-20` accepts a 3rd ID without recompile)
  + re-pair + risk of 2 extensions / 1 debugger per tab. Keeping the key
  in v1 = zero profile churn; legal sign-off on that choice is **not**
  verified here — recorded as open item in scope-v1.

Local artifact note (wave0): deployed extension in
`ephemeral-opencode/browser/browse-extension/` was byte-identical
manifest/icons to upstream 0.3.1 — i.e. no local fork divergence at pin.

## 9. Fork vs sidecar verdict (from code-research §9)

Hybrid recommended: thin fork (tools in relay reusing eval + file-roots)
+ optional Rust sidecar later for crawl/download/parallelism on separate
headless Chromium. Full-fork-everything and sidecar-only both lose:
download block and 1-debugger limit are platform constraints, not code
shape; scale-out needs its own browser/profile regardless. Final scope
decision: `docs/scope-v1.md` D1/D5.

## 10. F5 / CP5

Executed: **CP5 = KILL on timing** — agreement 100% (69/69, critical 19/19),
wall −2.9% (13,145 ms upstream vs 13,526 ms fork), lightness not demonstrated
(binary +1.5%, cold/RSS noise-equal). No speed/lightness claim; release =
capacity. Numbers + operator decisions: `docs/scope-v1.md` §2.1/§10.

## 11. Gaps / not verified in source lane

No build/test that wave (no cargo/bun on host then); pairing flow read,
not executed; CDP-vs-debugger same-tab conflict inferred from extension
code + Chrome docs (later proven in lab — see `docs/limits-stress.md`);
`cli/` legacy not audited beyond shipped-status; trademark law beyond
literal MIT not verified.

## 12. Post-v1 addendum — code map for session / resolver / HITL rect

Section 1's tool counts and seam notes are the v1 record (`browse-page`
16 tools then). On this branch (one `browse mcp`, no new service):

- **Session:** validator + `SESSION_HEADER`/`SESSION_META_KEY` in
  `browse-core`; per-request `_meta` extraction in `browse/src/mcp.rs`;
  `call_keyed_session` header push (tool calls only) in
  `browse/src/relay.rs`; relay `SessionClaim` task-local + generic lease
  logging in `browse-relay/src/serve.rs`; `lease_effective_owner`
  (Valid/Invalid/Absent) in `browse-relay/src/tools.rs`. Chosen over a
  `ToolContext.session` field to avoid constructor churn in non-relay
  crates; nested `execute` inherits the scope.
- **Secrets:** `secrets` module in `browse-core` (`SecretRef`,
  `SecretValue`, `ResolvedSecret`, `SecretResolver`, per-tab
  `SecretRegistry` in tab state); `browse-page/src/secret.rs`
  (`fill_secret`, registered in `tools.rs` — page tools 16 → 17) with
  snapshot/eval scrubbing wired in `tools.rs`; relay frame/pair checks in
  `browse-relay/src/domain.rs` + `browser.rs` hooks, process-wide resolver
  slot (`set_secret_resolver`) + post-call scrub in `serve.rs`; capture
  seeding (`add_redactions_only`, network `finish(entries, seed)`, HAR/
  extract) in `browse-capture`. No provider HTTP anywhere in the fork.
- **HITL rect:** `browse-page/src/challenge.rs` only (`RectCss`,
  first-visible selection, `locate`/`target` via `element_rect_in_page`,
  origin-only `Outcome.url`). No relay/transport change, no
  `DOM.getBoxModel`.

Verified counts (`pdf` off): relay 6 + page 17 + capture 11 + `execute` 1 =
linked 35; Plain 33; Execute 6 (`EXECUTE_SURFACE` in
`browse-relay/src/surface.rs` unchanged — `fill_secret` not added there);
all_mcp 34. The frozen ephemeral-v1 binary (`bdd22a5`) has none of this.
Detail/residuals: `docs/federation-v1.md`.

## 13. Post-v1 addendum — code map for the federation close-out

Section 12's map is the v1-plus-session/resolver/rect record. The close-out
slice adds, still on one `browse mcp`, no new service:

- **HITL S4b–S4d:** `browse-page/src/hitl.rs` (session types, fraction →
  CSS px, DIP clip conversion, fresh target via `challenge::locate`) + per-tab
  `hitl`/`hitl_completed` in `browse-page/src/state.rs`, registered in
  `browse-page/src/tools.rs` (page tools 17 → 18) with schemas in
  `schemas.rs`. Raster crop uses the existing `browse-cdp/src/raster.rs`
  path (no CDP `clip` on a visible tab).
- **Lease enforcement:** `LeaseEnforce` mode parse, gated sets
  (`LEASE_WRITE_TOOLS`, `LEASE_ALL_EXTRA_TOOLS`), `lease_write_refusal` and
  `lease_call_refusal` in `browse-relay/src/tools.rs`; the dispatch check in
  `browse-relay/src/serve.rs` (`call_tool_with_session`, after tab
  resolution, before busy marking). Tests in `lease_tests.rs` and
  `browse/tests/mcp_protocol.rs`.
- **HTTP resolver:** `browse-relay/src/http_resolver.rs` (`HttpSecretResolver`,
  `URL_ENV`/`TOKEN_ENV`, 5 s timeout, 64 KiB cap) installed at startup from
  `serve.rs`; `SecretResolver::resolve_in_context` + the frame-origin argument
  in `browse-core`/`browse-page/src/secret.rs`. The private adapter is not in
  this repo.

Verified counts (`pdf` off): relay 6 + page 18 + capture 11 + `execute` 1 =
linked 36; Plain 34; Execute 6 (`EXECUTE_SURFACE` unchanged); all_mcp 35.
The frozen ephemeral-v1 binary (`bdd22a5`) has none of this.
Detail/residuals: `docs/federation-v1.md`, `docs/federation-close.md`.
