# Rowser — `chrome.debugger` relay limit (P1-11)

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> Spike measured on 2026-12-15 in worktree `/tmp/opencode/p1-limits` (branch `p1-limits` @
> `eedf12d`). Scope: what the extension/relay (`chrome.debugger`) exposes or refuses for
> `Target.createBrowserContext`/`disposeBrowserContext`, per-context proxy, `Fetch` auth,
> screencast/input and sessions/tabs. Nothing here touches the live relay `:19988`, the operator browser,
> `opencode.json`, OpenBao/panel or `/root/.local/bin`.
>
> Marking: **[E]** measured in this spike · **[C]** read in the code (repo or Chromium) ·
> **[P]** recommendation/decision. External Chromium sources: branch `refs/branch-heads/8154`
> (Chrome 159, the same as the harness), paths cited by file:line.

## 1. Method and scope

- **[E] Own harness, no live relay:** Chrome for Testing `159.0.8154.59` headless, with a
  disposable `--user-data-dir` at `/tmp/opencode/target-p1-limits/p1-11-harness/` and a local fake MV3
  extension (`debugger`+`tabs`+`proxy`) that attaches `chrome.debugger` to an `about:blank` tab
  and sends commands via `chrome.debugger.sendCommand`. Each run starts a new Chrome,
  collects the raw errors (`{"code":-32000,"message":"Not allowed"}` etc.) and kills the process.
  Four runs (batches 1–4); central results identical across them.
- **[C] Reading of the production path:** `browse-relay` (guardrails, `relay.debugger`,
  extension protocol), the extension's TS protocol (`src/background/agent-relay/{commands,debugger}.ts`),
  `browse-cdp` (Raptor/browser-level CDP), `browse-page/src/emulate.rs` and the docs
  `ARCHITECTURE/INTEGRATION/SECURITY/TOOLS/ROADMAP`.
- **[C] Existing tests insufficient for this question:** the relay harness
  (`rust/crates/browse-relay/src/tests.rs:222-277`) replies `{}` to any unknown CDP in the
  fake extension, so it validates relay routing/guardrails, **not** what Chrome refuses.
  The context tests (`browse-cdp/tests/flank_hardening.rs:208`, `:285`) use direct browser-level CDP
  (no extension), exactly the path the Raptor uses.
- **[E] Exact commands and results:** §3. Diff of this lane: `docs/rowser/CDP-LIMITS.md` (new) +
  one guardrail test in `browse-relay` (§3.2). The harness stays outside the repo (target directory),
  not in the diff.

## 2. What `chrome.debugger`/the relay allows or blocks (Chrome 159)

| Command / goal | `chrome.debugger` [E] | Relay today [C] | Consequence for Rowser |
|---|---|---|---|
| `Target.createBrowserContext` | **Not allowed** (-32000) | No tool exposes raw CDP; guardrails do not block on a normal tab; read-only refuses before (`guardrails.rs:20-65,166-256`) | Isolated context **impossible** via the extension path |
| `Target.disposeBrowserContext` | **Not allowed** (real and nonexistent id) | idem | idem |
| `Target.getBrowserContexts` | **Not allowed** | — | Extension does not enumerate contexts |
| `proxyServer`/`proxyBypassList` per context | Exists only as a `createBrowserContext` parameter → unavailable | `spawn_raptor` uses `--proxy-server`/`--proxy-bypass-list` per process (`browse-cdp/src/browser.rs:80-84`) | Proxy per identity **only** on the Raptor (process) |
| `Target.setProxy` | **`wasn't found`** (-32601): method does not exist | — | Not a valid path |
| `Network.setProxy` | **`wasn't found`** (-32601): method does not exist | — | Not a valid path |
| `chrome.proxy` (extension API) | `settings.get` OK; `set` OK on the disposable profile (browser-wide, not per context) | Used neither in `src/` nor in `rust/` | Never expose: it would change the operator browser's whole proxy |
| `Fetch.enable {handleAuthRequests:true}` | **OK** | `Fetch` only via the tab driver (internal CDP) | Proxy auth is useless without a per-tab/context proxy; 407 was not reproduced in this harness |
| `Page.startScreencast` | **OK** (tab must be active/visible: headless in background emitted only `Page.screencastVisibilityChanged{visible:false}`, 0 frames) | Current stream uses capture/operator tab | Screencast of a background tab **does not** deliver frames |
| `Page.captureScreenshot` | OK on an active tab; on a background tab: `Not attached to an active page` | `handoff`/`hitl` use capture on the operator tab | Idem: requires an active/visible tab |
| `Input.dispatchMouseEvent` / `Input.insertText` | **OK** | Read-only refuses at the relay (`guardrails.rs:183-185`) | Tab input OK outside read-only |
| `Page.*`, `Runtime.*`, `DOM.*`, `Accessibility.getFullAXTree`, `Network.*` (headers/cache/emulation), `Storage.getCookies` | **OK** (tab scope) | Used by the current tools | Current perception/action is not limited by Chrome |
| `Emulation.setTimezoneOverride` | **`Timezone override is only available to trusted clients`** | `emulate.rs:29-35` already explicitly refuses TZ/locale | TZ **only** per Raptor (`--lang` + override?) — see §5 |
| `Emulation.setLocaleOverride` | **`Locale override is only available to trusted clients`** | idem | idem |
| `Emulation.setDeviceMetricsOverride`, `setGeolocationOverride`, `setUserAgentOverride`, `setTouchEmulationEnabled`, `setFocusEmulationEnabled` | **OK** | The Raptor's Flank applies it on the session (`INTEGRATION.md:105-110`) | Viewport/UA/geo may be per tab, but they do not provide isolation |
| `Target.getTargets`, `Target.setDiscoverTargets` | **Not allowed** | The relay's read list includes `Target.getTargets` (`guardrails.rs:23-27`), but Chrome refuses | Target enumeration does not exist on the extension path |
| `Target.attachToTarget` | **Not allowed** | idem (`guardrails.rs:23`) | No explicit child session; the relay uses `Target.setAutoAttach` |
| `Target.activateTarget` / `Target.exposeDevToolsProtocol` | **Not allowed** | — | Extension does not activate/expose other targets |
| `Target.setRemoteLocations` | `Cannot set remote locations from untrusted client` | — | idem |
| `Browser.*` (e.g. `Browser.getVersion`) | **`wasn't found`**: the Browser domain does not exist on the tab session | `guardrails.rs` blocks `Browser.close/grantPermissions/...` out of caution | Defense in depth, not a real Chrome limit |
| `Target.getTargetInfo` | **OK** (only its own target) | Used in `tabs.rs:209,234,630,776,1039` | OK |
| `Target.setAutoAttach` | **OK**; no `Target.attachedToTarget` event observed when opening a popup | The relay depends on the event (`observe.rs`), but popups arrive via the extension's `tabs.opened` | Child/OOPIF sessions via Chrome not confirmed in this harness |
| `Target.createTarget` | **OK**: creates a tab in the attached tab's context; `newWindow` OK; existing `browserContextId` OK; nonexistent id → `Failed to find browser context with id ...` | The relay uses the extension's `tabs.create` (`commands.ts`), not `createTarget` | Does not help: only the profile's default context |
| `Target.closeTarget` | **OK only for its own attached tab**; another target → **Not allowed** | — | Does not close third-party tabs |
| Attach by `targetId` (instead of `tabId`) | **OK** for a page target; double attach → `Another debugger is already attached to the target with id ...` | The relay attaches by `tabId` | Does not widen domains: `createBrowserContext` remains **Not allowed** |
| Two tabs at the same time | **OK**, one `chrome.debugger` per tab; a second attach on the same tab → `Another debugger is already attached to the tab with id ...` | The relay keeps 1 attach per tab | Limit: 1 debugger per tab per extension |

**Reading of the table:** the extension path is a **page/tab** CDP session. Chromium only gives
`TargetHandler` in browser mode to a trusted client; an extension (except the Perfetto UI) is not
trusted, so the tab handler is *auto-attach-only* — `createBrowserContext`, `getBrowserContexts`,
`disposeBrowserContext`, `getTargets`, `setDiscoverTargets`, `attachToTarget` and `activateTarget` are
refused by design. Sources: `content/browser/devtools/protocol/target_handler.h:37-49` (modes),
`target_handler.cc:1102` (`setDiscoverTargets`), `:1212` (`attachToTarget`), `:1316` (close only its
own target), `:1465` (`getTargets`), `:1545` (`createBrowserContext` requires `kBrowser`), `:1627`
(`getBrowserContexts`), `:1655` (`disposeBrowserContext`);
`content/browser/devtools/render_frame_devtools_agent_host.cc:479-492` (browser mode only if
`IsTrusted`); `chrome/browser/extensions/api/debugger/debugger_api.cc:290-296,1132` (only the Perfetto extension
is "trusted").

## 3. Evidence and commands

### 3.1 Measured harness [E]

Environment: Chrome for Testing `159.0.8154.59`, `--headless=new --no-sandbox`,
new `--user-data-dir`, own MV3 extension; no relay and no operator profile.

```bash
# outside the repo (target dir), 4 runs; JSON report per run
python3 /tmp/opencode/target-p1-limits/p1-11-harness/run.py 60 > report1.json
```

Raw excerpts (identical across runs):

```text
Target.createBrowserContext      {"code":-32000,"message":"Not allowed"}
Target.disposeBrowserContext     {"code":-32000,"message":"Not allowed"}
Target.getBrowserContexts        {"code":-32000,"message":"Not allowed"}
Target.getTargets                {"code":-32000,"message":"Not allowed"}
Target.setDiscoverTargets        {"code":-32000,"message":"Not allowed"}
Target.attachToTarget            {"code":-32000,"message":"Not allowed"}
Target.setProxy                  {"code":-32601,"message":"'Target.setProxy' wasn't found"}
Network.setProxy                 {"code":-32601,"message":"'Network.setProxy' wasn't found"}
Browser.getVersion               {"code":-32601,"message":"'Browser.getVersion' wasn't found"}
Emulation.setTimezoneOverride    {"code":-32000,"message":"Timezone override is only available to trusted clients"}
Emulation.setLocaleOverride      {"code":-32000,"message":"Locale override is only available to trusted clients"}
Target.createTarget              OK {"targetId":"..."}            # also with newWindow and existing browserContextId
Target.closeTarget (other tab)   {"code":-32000,"message":"Not allowed"}
Target.closeTarget (own tab) {"success":true}
Fetch.enable {handleAuthRequests:true}  OK
Page.startScreencast             OK  (0 frames on a background tab; only visibilityChanged{visible:false})
Input.dispatchMouseEvent         OK
Input.insertText                 OK
chrome.debugger.getTargets()     lists 6 targets (pages + service workers); no "browser" target
```

Harness caveats: `about:blank`, headless, no real proxy (407 not exercised), no real OOPIF;
`Page.captureScreenshot` of a background tab fails due to visibility, not a whitelist.

### 3.2 New guardrail test [E]

Added at `rust/crates/browse-relay/src/guardrails.rs:308-330`
(`context_and_stream_commands_are_chrome_limited`). It pins the relay side: on a normal tab
`Target.createBrowserContext`/`disposeBrowserContext`/`createTarget`/`Fetch.enable`/
`Page.startScreencast`/`Input.dispatchMouseEvent` are **not** blocked by the guardrail (the limit is
Chrome's, §2); on a read-only tab the same commands (except `createTarget`) are refused; and
`Target.getTargetInfo` remains allowed in read-only.

```bash
cd /tmp/opencode/p1-limits/rust
CARGO_TARGET_DIR=/tmp/opencode/target-p1-limits cargo test -p browse-relay --lib guardrails::
# running 3 tests ... test result: ok. 3 passed; 0 failed; 214 filtered out
CARGO_TARGET_DIR=/tmp/opencode/target-p1-limits cargo clippy -p browse-relay --all-targets -- -D warnings
# exit 0 (Finished dev profile)
```

### 3.3 Why the existing tests did not answer [C]

- `browse-relay/src/tests.rs` uses a fake extension that replies `{}` to any CDP method
  (`tests.rs:222-277`), so a `Target.createBrowserContext` "would pass" the test even though Chrome
  refuses it.
- `browse-cdp/tests/flank_hardening.rs:208,285` proves `createBrowserContext`/`disposeBrowserContext`
  over **browser-level** CDP (direct Chrome socket), not via `chrome.debugger`; that is the
  Raptor's path, not the extension's.
- The phase-1 prototype (`ARCHITECTURE.md:107-114`) already listed "whether the user's `chrome.debugger`/relay
  exposes `Target.createBrowserContext` (treat as a likely limit)": this spike closes the
  question with **no**.

## 4. Decision: process-per-Raptor, not `createBrowserContext` in the relay

**[C] What the code already does:** `spawn_raptor` starts **one headless Chromium per Raptor**
(`browse-cdp/src/browser.rs:62-92`: `--headless=new`, `--remote-debugging-port=0`,
unique `--user-data-dir`, `--proxy-server`/`--proxy-bypass-list`, `--lang`) and registers a
`driver:cdp:<raptor_id>` driver in the relay (`docs/rowser/INTEGRATION.md:94-101`). The Raptor does **not** use
`chrome.debugger` nor the extension (`INTEGRATION.md:236-239`); the tab tools speak browser-level CDP
and receive flat sessions via `Target.attachToTarget`/`setAutoAttach` on the socket of
its own process.

**[E] Why it cannot be swapped for a context in the relay:** `Target.createBrowserContext` and
`disposeBrowserContext` are **browser-target-only** and reply `Not allowed` on the tab session of
`chrome.debugger` (Chrome 159, §2/§3); with no new context, there is no per-Raptor `proxyServer`,
no per-context cookie/storage isolation and the extension does not enumerate/attach targets. The accepted
`Target.createTarget` does not solve it: it only creates a tab in the operator profile's default context.

**[C] What remains possible via the extension:** everything that is the tab's — `Page.*`, `Runtime.*`, `DOM.*`,
`Accessibility.*`, `Network.*` (headers/cache/emulation), `Storage.getCookies`, `Fetch` (auth),
screencast/input, `Target.getTargetInfo`, `Target.setAutoAttach`, `Target.createTarget` (default
context), `Target.closeTarget` of its own tab, `Emulation` of UA/viewport/geo/touch (no TZ/locale).

**Only via the Raptor (browser-level CDP):** browser contexts and per-context `proxyServer`/`proxyBypassList`;
`Target.getTargets`/`attachToTarget`/`activateTarget` and child sessions; TZ/locale
(`Emulation.setTimezoneOverride/setLocaleOverride` with a trusted client); end-to-end proxy 407
with `Fetch`/`continueWithAuth`; real process and profile isolation; egress/proxy per
identity (SOCKS5/auth); closing arbitrary targets.

**[P] Decision for phase 1:** keep the **process-per-Raptor** route (`launch_raptor`) and **do not**
add a `createBrowserContext` path via the extension/relay. The flag
`OPENCODE_BROWSER_ROWSER_TOOLS` stays OFF by default; `spawn_raptor` must fail explicitly
(`isolated_context_not_available`/equivalent error) when there is no isolable Raptor, never open a
tab in the user's profile (`ROADMAP.md:65`).

## 5. Risks and pending items for promotion (flag ON / phase 1)

- [P] **Proxy/egress not yet publicly proved in this spike:** the harness did not exercise a real 407
  nor public egress; that is Raptor (browser-level) acceptance, not the extension's. Pending:
  prove HTTP/HTTPS CONNECT + 407, SOCKS5 auth, bypass and WebRTC/DNS leak on the Raptor (real Chrome,
  own worktree), as already requested in `ROADMAP.md:24` and `PHASE-HANDOFF.md` §1.
- [P] **TZ/locale:** do not try via the extension; the relay already refuses (`emulate.rs:29-35`) and Chrome
  refuses with "trusted clients". On the Raptor, TZ/locale enter at launch (`--lang` etc.);
  confirm `Emulation.setTimezoneOverride/setLocaleOverride` in the browser-level driver before
  promising Flank parity.
- [P] **Screencast/stream:** `Page.startScreencast` only delivers frames with an active/visible tab;
  headless in background = 0 frames. The Flare/Raptor stream needs an active tab or another
  transport (frame ack/crop already researched in `stream-research.md`), not passive screencast of a
  hidden tab.
- [P] **Sessions/tabs:** 1 debugger per tab per extension; no `getTargets`/`attachToTarget` on the
  extension path. Do not build features that depend on enumerating/attaching targets outside the tab;
  popups continue via the extension's `tabs.opened`.
- [P] **Guardrail cleanup:** `Target.getTargets`/`Target.attachToTarget` are in
  `READ_ONLY_ALLOWED` (`guardrails.rs:23-27`) but Chrome refuses them via `chrome.debugger`; keep
  for now (compatibility/history) and remove only in a cleanup with a test, without changing behavior.
- [P] **Reproducibility:** this spike's harness is disposable (outside the repo). If phase 1 wants
  continuous regression, add an `#[ignore]`/env test that starts its own Chrome + fake extension
  (never the operator browser) — pending, not included here so as not to touch CI/real Chrome.
- [P] **No secret/PII:** no proxy/credential value was used; the doc cites only variable names
  and protocol errors.
