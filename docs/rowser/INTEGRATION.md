# Rowser — Tool integration and profile selection

> **Current state (2026-12-16):** source of truth for how the Rowser tools are wired into the
> relay. Profile selection: the `rowser` binary runs the Rowser profile by default (46/47
> tools), the legacy `browse`/`ephemeral-browse` aliases stay OFF (35/36); overrides are
> `--profile`, `ROWSER_PROFILE` (`OPENCODE_BROWSER_PROFILE` fallback) and the boolean
> `OPENCODE_BROWSER_ROWSER_TOOLS`/`ROWSER_TOOLS`. Protocol v3 and the legacy surface are
> unchanged. Live relay `:19988`, `opencode.json`, OpenBao and panel were not touched by this
> integration. Dated integration log: [`history/INTEGRATION-LOG.md`](history/INTEGRATION-LOG.md);
> canonical index [`README.md`](README.md).

## 1. How the profile is selected

The tool list is built in the process that serves it (relay/`local_tools`). The effective
profile is resolved with this precedence (highest first):

1. explicit CLI `--profile rowser|legacy` (before or after the command; `firefox --profile`
   remains Firefox's own profile selector);
2. `ROWSER_PROFILE=rowser|legacy` (`OPENCODE_BROWSER_PROFILE` is read as fallback);
3. boolean `OPENCODE_BROWSER_ROWSER_TOOLS`;
4. boolean `ROWSER_TOOLS`;
5. executable basename: `rowser` → Rowser; `browse`/`ephemeral-browse`/unknown → legacy.

Booleans accept `1|true|on|yes` (trimmed, case-insensitive); any other present value is OFF.
An auto-started relay inherits the effective profile (it passes `--profile` when the child
default would differ and propagates `ROWSER_PROFILE`/`ROWSER_TOOLS` in its env allowlist).

- **Legacy profile** (`browse`/`ephemeral-browse` default): `browse_relay::tools()` returns
  exactly the relay's 6 tools (`status, tabs, handoff, demonstrate, settings, lease`) →
  **35 MCP tools with Labs off / 36 registered** (`pdf` Labs off; `execute` depending on surface).
- **Rowser profile** (`rowser` default): `browse_relay::tools()` appends the relay's 10
  Rowser tools (6+10=16) and `browse::relay::local_tools()` appends the page's `vault_totp`
  (§2) — 11 Rowser tools in total → **46 with Labs off / 47 registered**. Explicit
  registration without the resolver: `browse_relay::rowse_tools()` /
  `browse_page::rowse_tools()` (for tests/embedders).

Related variables (all optional, names only — never values in the repo):

| Env | Effect |
|---|---|
| `--profile rowser\|legacy` · `ROWSER_PROFILE` · `OPENCODE_BROWSER_PROFILE` | Explicit profile override (see §1). |
| `OPENCODE_BROWSER_ROWSER_TOOLS=1` / `ROWSER_TOOLS=1` | Boolean profile override (legacy-compatible); Rowser profile enables the 11 Rowser tools (10 from the relay, including `hunt` and `human_control`, + the page's `vault_totp`). |
| `OPENCODE_BROWSER_CHROME` | Explicit Raptor Chromium executable (see §3). |
| `OPENCODE_BROWSER_CHROME_NO_SANDBOX` | Forces `--no-sandbox` (also automatic with euid 0). |
| `OPENCODE_BROWSER_IMPRINT_KEY` | Base64 32-byte key for imprints (§4); without it, a random process-local key. |
| `OPENCODE_BROWSER_TOOLS=plain\|execute\|all` | MCP surface (§6); independent of the Rowser profile. |
| `OPENCODE_BROWSER_HUNT_MAX_RAPTORS` · `OPENCODE_BROWSER_HUNT_MAX_INFLIGHT` · `OPENCODE_BROWSER_HUNT_MAX_QUEUE` | Hunt admission limits (1..=8 default 8 · 1..=8 default Raptor cap · 0..=8 default 8); overload is a typed refusal before spawning. |

## 2. New tools (10 from the relay) + `vault_totp` + existing `navigate` on a Raptor

`rowse_tools()` order (`browse-relay/src/rowse.rs`, checked in the code):
`spawn_raptor, destroy_raptor, ax_snapshot, act, imprint_save, imprint_clone, request_flare, vault_fill, hunt, human_control`
(`act` since P3-07, `0704832`; `hunt` since P1-09, `26b1b09`; `human_control` in the `rowser-stream`
integration @ `3cc43c1`);
`browse_page::rowse_tools()` (`browse-page/src/rowse.rs:53-55`) adds
`vault_totp`.

| Tool | Args (summary) | Return | Main errors |
|---|---|---|---|
| `spawn_raptor` | `url?`, `id?` (slug), `TabOptions` fields (`group`, `allowedOrigins`, `readOnly`, `keepOpen`, …), `flank?` | `{raptor_id, tab, url, title?, status:"ready", group?, flank?}` | invalid id/in use; `isolated_context_not_available` (typed error, no fallback to the user profile); launch/registration/first-tab failure (Raptor terminated, without leaking process/profile) |
| `destroy_raptor` | `raptor_id?` **or** `tab?` (one required) | `{destroyed:true, raptor_id, tab}` (`tab:null` without a tab) | neither given; id/tab nonexistent; not a Raptor tab |
| `ax_snapshot` | `tab!`, `mode?: compact\|aria\|ax`, `interactive?`, `find?`, `depth?`, `maxItems?`, `includeBounds?`, `maxTokens?` | compact text **or** JSON (`ax` mode); `outputSchema` (LA-P0-01) describes the `ax` object — `compact`/`aria` text without `structuredContent`, without error | missing `tab`; driver without AX read; `aria` mode without a registered `snapshot` tool |
| `act` | `tab!`, `action!`, target by `ref` (`eN`) and/or `backend_node_id` (no `selector`/`x`/`y`/JS/`secret_ref`) | `{ok, action, target, backend_node_id, ref?, aftermath, …}` — typed text never echoed | unknown/stale ref (removed node/navigation retires the cache), ref×backend mismatch, invalid target, read-only/lease |
| `imprint_save` | `tab?` **or** `raptor_id?`, `name?`, `origins?` | `{imprint_id, name?, sha256, entries, bytes, encrypted:true, algorithm:"chacha20poly1305"}` | non-Raptor tab (extension/profile refused); invalid env key; capture/encryption failure |
| `imprint_clone` | `imprint_id!`, `count?` (1..8, clamp), `flank?`, `url?` | `{imprint_id, raptor_ids:[…], tabs:[…]}` | unknown id (empty memory/restart); decryption/AAD/sha256; failure in any clone tears down the clones of the call |
| `request_flare` | `tab!`, `message?`, `timeoutSeconds?` (1..3600, default 600) | `{outcome}` — see §5 | missing `tab`; timeout out of range; unusable tab |
| `vault_fill` | same args as `fill_secret` (`tab!`, `secret_ref?`/`ref?`, `target_ref?`/`selector?`, `force?`, `timeout?`) | **identical** to the delegated `fill_secret`; `outputSchema` mirrors `fill_secret` (LA-P0-01) | `fill_secret` not registered in the relay; errors inherited from `fill_secret` |
| `vault_totp` | same args as `fill_secret` | `{ref, target, filled:"[hidden: 6 characters]"}` | seed not base32/empty/&lt;128 bits (generic error, nothing filled); missing `tab`/target; errors inherited from `fill_secret` |
| `hunt` | `tasks!` (1..8; each only `id?`/`url?`/`flank?`), `concurrency?` (1..8, default 1), `mode?` (`collectAll` default \| `failFast`), `timeoutSeconds?` (1..3600, default 120), `barrier?` (default `true`; requires `concurrency >= tasks`), global `flank?`, `supervise?` (bool, default `true`; `CollectAll` only) | `{hunt_id, status, mode, concurrency, barrier, supervise, replacements, replacementAttempts, results:[{id, raptor_id, tab?, ok, outcome, error, url?, title?, flank?, replaced?, previous_raptor_id?, previous_error?, durationMs}], durationMs}` — partials with `ok:false` are data, not a tool error; replacement only for `Failed/driver_lost` ≤1× with the remaining deadline | field/`eval`/`script`/`steps`/`expression` or URL `javascript:`/`data:`/with credential/`vault://` (refused in validation, before spawning); id in use; timeout/fail-fast cancel and destroy the call's Raptors; `FailFast` never replaces, a refused URL is not retried |
| `human_control` | `action!` (`request\|take_over\|release\|status`), `tab?`, `challenge_id?`, `raptor_id?`/`origin?` (check only), `challenge_kind?`, `timeoutSeconds?` (1..300), `region?` | lease metadata (loose schema LA-P0-01, no `required`, the token never has a field) — see §2 `{challenge_id, state, raptor_id, tab_id, origin, expires_unix, ws_url, view, crop?, agent_paused, token_delivery:"out_of_band"}`; `status` includes audit | non-Raptor tab/extension/profile; `raptor_id`/`origin` diverging from the tab; no navigated Raptor tab; lease already active (`busy`); nonexistent/terminal challenge |

`flank` (shared by `spawn_raptor`/`imprint_clone`/`hunt`): `{proxy?, proxyRef?, proxyBypassList?,
timezone?, locale?, viewport?: {width,height}|[w,h], userAgent?, geolocation?: {latitude, longitude, accuracy?}}`.
`geolocation` validates lat −90..=90, lon −180..=180, accuracy ≥0 (default 50) and is
publicly reported in the returned `flank` (it is not a secret). The proxy is
reported only as `"configured"` — value/userinfo/`proxyRef` never echo in the return.
**`flank.proxyRef`** (optional schema, `vault://…`): requires `flank.proxy` without userinfo;
resolved by the secret resolver before any launch with a binding to
`https://proxy.invalid` (the real resolver must bind the ref to that origin;
capability-mint fails closed on that path); formats `username:password` or JSON
`{username,password}`; value zeroized, redacted `Debug`, never in argv/URL/log.
Inline credential (`flank.username`/`flank.password`) is refused without echoing the value.
`RaptorDriver` arms `Fetch.enable{handleAuthRequests:true}` pre-navigate and a dedicated pump
answers `Fetch.authRequired` (`source=Proxy`→`continueWithAuth`;
origin→`Default`) and `Fetch.requestPaused`→`continueRequest`.

### `navigate` (existing) on a Raptor tab

There is no new navigation tool: the `tab` returned by `spawn_raptor` is a relay tab
like any other, and `navigate {tab, url, …}` operates on it through the
existing page tools (`CdpTabDriver` of the Raptor, §3). Same for
`snapshot`, `click`, `fill_secret` etc. The only difference is the tab's origin:
the Raptor's own Chromium process, not the operator's extension/profile.

### Mapping to the 9 target tools (contract in [`TOOLS.md`](TOOLS.md))

| Target | State in the integration |
|---|---|
| `spawn_raptor` | Implemented (isolated process per Raptor, §3) |
| `hunt` | Implemented in the Rowser profile (P1-09, `26b1b09`): validates everything before spawning, no `eval`/JS/`steps`; each task only spawns the Raptor, opens `url` and reports url/title; cleanup destroys the call's Raptors (§3) |
| `navigate` | Direct — existing tool, operates on the Raptor tab |
| `ax_snapshot` | Implemented (`compact`/`aria`/`ax`) |
| `act` | Implemented in the Rowser profile, by `ref`/backendNodeId (§3) |
| `vault_fill` | Implemented as an alias that delegates to `fill_secret` (§5) |
| `request_flare` | Implemented via the current `handoff` (§5) |
| `imprint_save`/`imprint_clone` | Implemented, partial (§4) |
| — `destroy_raptor` | New, outside the original 9; required for the lifecycle |
| — `vault_totp` | New, outside the original 9; TOTP RFC 6238 fill with the blind resolution of `fill_secret` (§5) |
| — `human_control` | New, outside the original 9; native Raptor takeover (`rowser-stream`) in the Rowser profile (§5) |

## 3. Architecture

```text
spawn_raptor ──► browse_cdp::browser::launch_raptor(flank)
                   └─ 1 headless Chromium process per Raptor
                      (--headless=new --remote-debugging-port=0
                       --user-data-dir=<unique temp per Raptor> …)
                      └─ RaptorDriver: WS browser-level, targets flat sessions
                   └─► relay.register_driver(driver, key="driver:cdp:<raptor_id>",
                                              name="Rowser Raptor", local=true)
                   └─► relay.create_tab_direct(entry, url, options, chosen=raptor_id)
                          └─ first direct tab of the Raptor (numeric id + slug)
agent ──► any tool with {tab} ──► CdpTabDriver of that tab (protocol_send included)
```

- **Raptor = process.** `launch_raptor` (`browse-cdp/src/browser.rs:118-127`,
  returning the typed error `IsolatedContextUnavailable`/`isolated_context_not_available`)
  starts its own headless Chromium (`--headless=new`, ephemeral DevTools port
  `0`, unique temporary profile created atomically with `chmod 0700`,
  `kill_on_drop`, loopback-only endpoint). Any launch failure becomes that
  error — **never** a fallback to the user profile/extension, no tab is
  opened and the profile is removed immediately; the error does not carry the proxy/credentials.
  It does not use a shared `Target.createBrowserContext` pool nor the operator's
  `chrome.debugger` extension: P1-11 measured that the extension's tab session
  (Chrome 159) refuses browser-level commands (`Target.createBrowserContext` etc.
  → `Not allowed`) and TZ/locale (`only available to trusted clients`) — decision
  recorded in [`CDP-LIMITS.md`](research/CDP-LIMITS.md), which keeps process-per-Raptor.
  One
  `driver:cdp:<raptor_id>` driver per Raptor in the relay; existing direct tabs are the
  registration mechanism (nothing new in the extension protocol).
- **Executable:** `FlankConfig.executable` (not exposed in the tool schema) →
  `OPENCODE_BROWSER_CHROME` → `/tmp/opencode/chrome/chrome-linux64/chrome` →
  `PATH` (`google-chrome`, `chromium`, `chromium-browser`, `chrome`).
- **Flank in the tab session** (`apply_flank`, on `attach`): timezone
  (`Emulation.setTimezoneOverride`), locale (`setLocaleOverride` + `--lang` +
  `acceptLanguage` in the UA override — needed for `navigator.language`),
  viewport (`setDeviceMetricsOverride`), userAgent (`setUserAgentOverride`),
  geolocation (`Browser.grantPermissions {["geolocation"]}` — browser-level,
  safe because the process is dedicated to that Raptor — +
  `Emulation.setGeolocationOverride` in the session; without `geolocation` in Flank,
  no grant and `permissions.state == "prompt"`). Proxy/bypass on the command
  line (`--proxy-server`, `--proxy-bypass-list`). Real Chrome tests:
  `browse-cdp/tests/raptor_flank.rs` (4), `browse-relay/tests/spawn_raptor.rs` (4)
  and `rowse_e2e` (with `geolocation`).
- **`TabDriver::protocol_send`:** AX/DOM/Storage/Network/Runtime reads from the
  Rowser tools. For direct tabs the raw driver is used (`raw_driver`); guarded
  tabs use `GuardedTabDriver`, which delegates `protocol_send` since
  `efddb6c` (`browse-core/src/driver.rs`). Methods used:
  `Accessibility.getFullAXTree`, `DOM.getBoxModel`/`DOM.getContentQuads`,
  `Storage.getCookies`/`Storage.setCookies` (fallback `Network.getAllCookies`),
  `Runtime.evaluate` (storage and `document.readyState`).
- **Cleanup:** a post-registration failure disconnects with quit; `destroy_raptor` calls
  `disconnect_driver(entry, quit=true)` → `Browser.close` (3 s timeout), kills the
  process and removes the temporary profile (with retry). A launch failure kills the
  process and removes the profile via guard (atomic creation + `chmod 0700`).

### Crates `rowser-raptor` (P1-06) and `rowser-pack` (P1-07/P1-13/P1-12)

Library crates in the workspace (`rust/crates/rowser-raptor/`, `rust/crates/rowser-pack/`):
they are the foundation of `hunt` (P1-09, tool registered in the Rowser profile on top of them — §2/§3);
isolated `spawn_raptor` still uses `launch_raptor` directly.

- `rowser-raptor` (`571385d`): per-Raptor actor — states
  `Ready/Busy/PausedForHuman/Failed/Closed`, bounded `mpsc` channels + `oneshot`
  per command, own parent→child cancellation token (no `Mutex`; no spawned
  watcher), pause/resume only for that Raptor, `Failed{TaskFailed|DriverLost|Panicked}`
  with replacement via `attach`, idempotent graceful shutdown. Serializable snapshot
  **without** executor message (ids/state only). 5 unit + 16 integration.
- `rowser-pack` (`1cce7ff`): `PackLimits {max_raptors, max_contexts, max_cdp_inflight}`
  with separate semaphores and RAII permits (released on drop/error/panic); `PackScheduler`
  over `JoinSet` (max `concurrency` in flight, raptor→context→CDP order without deadlock);
  `Hunt::validate` **before** firing (empty/duplicate ids, concurrency 0 or
  above the cap, timeout 0 → error, zero side effect); modes `CollectAll` (partials
  `ok:false`) and `FailFast` (cancels siblings, does not spawn further); global timeout cancels
  and drains without orphans. Metadata-only telemetry (P1-13): only Swarm ids
  (`hunt/raptor/browser_context/target/task`), outcome and duration — no free-text
  field, so page/secret values cannot leak by construction. 15 unit + 12
  integration; measured p95 of a barrier of 8 (fake, no Chrome): ~0.9–1.2 ms ≪ 50 ms.
- P1-12 (`84c6133`, behind the `fail` feature, zero new deps): short soak default 3 s
  + **300 s measured** (`SOAK_SECONDS=300`: 39,538 hunts/316,304 tasks, RSS 5544→5732 kB
  +188 kB slope 0.63 kB/s, fds 10→10, threads 6→6, zombies 0, permits 0; baseline 30 s);
  `SOAK_FULL=1` = 1 h **measured/closed** (485524 hunts/3884192 tasks, RSS 5500→5108 kB
  slope -0.1 kB/s allowed +8192, fds 10→10, threads 6→6, zombies 0; 7 passed/3601.68 s EXIT:0,
  `p1-soak-ext-3600s.log`); supervisor `driver_lost`→`Failed`→new Raptor in
  `CollectAll` (`FailFast` never replaces); 100 targets create/dispose with `getTargets`
  3→3 and fds 13→13 (`browse-cdp/tests/context_lifecycle.rs`, still valid); kill of real Chrome →
  driver fails without zombie/profile and a substitute relaunch works.
- Gap-wave P1-12 (`dd41727`): `hunt_kill_supervisor` kills the Chrome PID mid-Hunt in a
  real hunt → `driver_lost` probe (bounded/closed frames) → `Failed/driver_lost` →
  `HuntTool` supervisor in `CollectAll` replaces ≤1× with the remaining deadline and a new
  `raptor_id`; the sibling continues; cleanup 0 processes/profiles. Limits: sequential
  sibling (`concurrency:1`, unambiguous PID in `/proc`), replacement after drain, kill at launch
  classified `failed` without retry.
- Gap-wave P1-02 (`ace2d10`): `RaptorDriver::send_browser_command` (raw browser-level CDP
  on the Raptor's own connection; driver/test internal, **not** an MCP tool) +
  `browse-cdp/tests/browser_context_lifecycle.rs`: 100 browser-context create/dispose
  512 ms, `getBrowserContexts` 0→0, `getTargets` 3→3, fds 13→13, `disposeOnDetach`
  cycle 0; 2 contexts isolate cookies/localStorage. Relay/extension remains without
  `createBrowserContext` ([`CDP-LIMITS.md`](research/CDP-LIMITS.md)); process-per-Raptor remains.

### `hunt` (P1-09, `26b1b09`; merge `606c540`)

- Minimal v1 contract without JS: each task only has `id?` (slug, generated `t1`… when omitted),
  `url?` (http/https or `about:blank`; `javascript:`/`data:`/URL with credential/`vault://`
  refused) and `flank?` (merged over the global `flank`). Fields `eval`/`script`/`steps`/
  `expression` — and any field outside `tasks/concurrency/mode/timeoutSeconds/barrier/flank`
  — are refused in validation.
- **Validation before spawning:** tasks 1..8 (`MAX_HUNT_TASKS=8`), `concurrency` 1..8
  (default 1), `mode` `collectAll` (default) or `failFast`, `timeoutSeconds` 1..3600
  (default 120), `barrier` default `true` requiring `concurrency >= tasks`, ids/flanks/URLs.
  Invalid → error before any Raptor/process/tab exists.
- Execution on `rowser-pack`/`rowser-raptor` (RAII limits; raptor/context/CDP semaphores):
  each task spawns its isolated Raptor, opens `url`, reads url/title and **destroys the Raptor on
  finish**; `collectAll` returns partials `ok:false` per task, `failFast` cancels siblings and
  spawns no more, global timeout cancels and drains. Cleanup removes the call's Raptors on
  error/failure/abort. Return `{hunt_id, status, mode, concurrency, barrier, results, durationMs}`
  (the `tab`/`raptor_id` of each result no longer exists when it returns).
- Honest limit: hunt v1 does **not** execute tool `steps` or perception/action inside the task —
  it is spawn+url+title per Raptor. Anyone who needs to act uses the granular tools on the tab returned
  by `spawn_raptor` (or chains outside the hunt).

### `act` (P3-07, `0704832`; lease `48805e8`)

- Target only by `ref` (`eN` from the compact/ax `ax_snapshot`, with a per-tab cache
  `ref -> (backend_node_id, role)`) and/or `backend_node_id`; if both are given,
  they must agree. **No** CSS derived from page name/id/text, no
  `selector`, no loose coordinates, no arbitrary JS, no `secret_ref`.
- Every call rechecks `DOM.describeNode {backendNodeId}` before acting (TOCTOU):
  error, diverging id or `nodeType != 1` → stale/detached, nothing dispatched. A new
  snapshot replaces the cache; navigation retires the refs.
- Actions: `click`/`dblclick` (button, count, modifiers, `force`), `fill`/`setValue`,
  `type`, `press`/`key`, `hover`, `select`, `scroll`/`scrollIntoView`, `focus` —
  validation before any dispatch; typed text **never echoed** (only
  counts) and no entry in the tab's secret registry. `act`, `vault_fill` and
  `vault_totp` are in `LEASE_WRITE_TOOLS` (`browse-relay/src/tools.rs:372`, `48805e8`).
- Limitations: main frame only (OOPIF nodes may fail to resolve), `aria` refs
  (`a5`) do not resolve, no coverage hit-test, no `upload`/`drag`/`dialog` in `act`.
  Evidence: `rowse_tools` 18 (includes the fake `act_*` tests) + `rowse_act_e2e` 1 (real Chrome).

### `ax_snapshot` (verifiable summary)

- `mode:compact` (default): lines `- e12 button "Save" [disabled] @x,y WxH`
  (+ note `(truncated: showing N of M nodes)`).
- `mode:ax`: JSON `{nodes:[{ref, backend_node_id, role, name, state, bounds?}],
  count, truncated}`.
- `mode:aria`: delegates to the registered `snapshot` tool with `mode:"aria"`.
- Filters: `ignored` out; `interactive` (actionable roles); `find`
  case-insensitive on role/name; `depth` via BFS over `childIds/nodeId`.
  Names truncated to 100 chars; budgets `maxItems` (default 200, clamp 1..1000)
  and `maxTokens` (default 2000, clamp 100..20000; `maxTokens*4` declared heuristic —
  LA-P0-03 **measured** in Phase 3 with provisional `o200k`/GPT-4o target; AX error 42.88% →
  LA-P1-03 triggered; see [`PERCEPTION-TOKENS.md`](research/PERCEPTION-TOKENS.md)) with
  `truncated`. Per-node bounds via `DOM.getBoxModel` (fallback
  `DOM.getContentQuads`), `includeBounds` default `true`.
- **Never emits a field `value`:** the collected node does not even carry the value
  (role/name/state/backend id/bounds only), and textual descendants
  (`StaticText`/`InlineTextBox`) under value-carrying roles (`textbox`,
  `searchbox`, `combobox`, `spinbutton`, `slider`) are discarded — Chrome
  mirrors the input value into them (`ax_value_text_nodes`,
  `rowse.rs:551-582`). `nodeId`/`childIds` arrive as strings from Chrome and are
  parsed (`ax_id`, `rowse.rs:509-515`). `within`/`diff` from the original contract are **not** in the current schema.

## 4. Imprint (encrypted; atomic 0600 store when there is a stable key — P2-06)

- Capture (`imprint_save`, direct Raptor tab only): cookies via
  `Storage.getCookies` (fallback `Network.getAllCookies`), filtered by
  `origins` when given (host-suffix match); `localStorage`/`sessionStorage`
  of the main origin via `Runtime.evaluate`.
- Encryption: **ChaCha20-Poly1305**, random 12-byte nonce per save, AAD
  `{imprint_id}|{origin}|1` (first saved origin, main origin or
  `"multi"`), hex `sha256` over the ciphertext. JSON envelope
  `{version:1, imprint_id, name?, created_at, origins, entries, bytes, sha256,
  aad, ciphertext, nonce}` — only ciphertext at rest; plaintext exists only in
  memory between capture/decrypt and is zeroed after use.
- Key (32 bytes): env `OPENCODE_BROWSER_IMPRINT_KEY` (base64; error without leaking
  the value if it does not decode to 32 bytes) **or** a random process-local key
  (lost on restart — the envelopes are also process-local).
- Store (P2-06, `c7cd575`): with `OPENCODE_BROWSER_IMPRINT_KEY` (base64/32B) set,
  persists to disk **atomically and encrypted** (temp 0600 + rename + `chmod 0600`, caps on
  bytes/entries/files; only ciphertext+sha256+metadata); survives a restart with the
  same key+dir (`persisted:true`). Without the env key, process-local key and store only in
  memory (`persisted:false`, restart loses it — detail in [`IMPRINT.md`](IMPRINT.md)).
- Decryption fail-closed: version ≠1, diverging `sha256`, tampered nonce/AAD/ciphertext
  or wrong key → error, no state.
- Clone (`imprint_clone`): per clone, a new process/profile; cookies via
  `Storage.setCookies` **before** navigating; navigates to `url` or to the
  first saved origin; waits for `readyState==complete` (~10 s); restores
  storage via `Runtime.evaluate` (pairs injected as JSON, without string
  splice); best-effort post-restore verification. Failure in any clone
  terminates all clones spawned in the call.
- Out of current scope: **IndexedDB is not captured** — capture declares
  `PartialCapture` explicitly (`partial:true`/`capture`) instead of pretending a complete copy
  (P2-04, `c7cd575`); AAD uses one origin per envelope.

## 5. Flare and Vault

### `request_flare` → current handoff + internal token

On a **Raptor** tab, `request_flare` uses the `HumanControl` lease via `FlareActor` (pauses the
agent, in-tab card as the human surface, `EventLog` of closed fields + `PauseJournal`;
out-of-band token discarded at the end, never in output/audit/log). Legacy `run_handoff` remains only
for non-Raptor/extension tabs; `mint_flare_token` was removed.

- The visible pause is the relay's per-tab `handoff` (card + Continue; siblings do not
  stop). Without a relay: `ctx.browser.handoff`.
- Outcome mapping: `continued→resumed`, `timeout→timeout`,
  `closed|cancelled→cancelled` (unknown also `cancelled`). Return only
  `{outcome}` — without the original contract's `resolvedAt`.
- Each call mints **one internal token** from crate `rowser-flare`
  (`FlareIssuer`/`FlareVerifier`, HMAC-SHA256, bind raptor/tab/origin, TTL
  `clamp(timeout, 1..300s)`, process-local `FlareKey`) and verifies it on the
  spot. The token **is never returned or logged**; a mint failure is best-effort
  (does not break the call). The crate's per-Raptor pause actor
  (`rowser-flare::pause`) is **not** wired — the relay handoff does the pausing.
  WebRTC/QUIC/stream transport: deferred, not implemented.

### `human_control` → native `rowser-stream` takeover (Rowser profile)

> **Phase 7 P0 (2026-12-16, `p7-auth-captcha-handoff`):** `challenge_kind` closed (enum
> `ChallengeKind` in the schema, legacy alias `2fa`→`generic`, internal `flare`; unknown refused),
> optional `AuthFlow`/`Step` in the lease (`flow_steps`/`flow_id`/`stepTimeoutSeconds`, one lease per
> flow, per-step timeout, `advance_step_at` in the engine/actor, tolerant journal v2), static
> `FactorProvider` policy + closed multi-signal evidence + single-use in-memory replay +
> B10 sensitive TOTP window ≤30 s (`browse_page::clear_sensitive_fill`/navigation/TTL), and crop
> tied to the element via optional `selector`/`padding` (DOM/AX/owner-chain fallbacks, follow
> ~300 ms, freeze down/up, stale fail-closed, header `view`/`generation`/`capture_ms`/`age_ms`/
> `image_scale`/`stale`/`crop_source`, zoom/`min(dpr,2)`, input mapped by the last acked frame),
> additive metrics/histograms and a synthetic real-Chrome fixture. **Counts OFF 35/36 and ON
> 46/47 and MCP protocol v3 preserved; no new tool.** **P1 (`p8-auth-p1`, 2026-12-16):** real
> `FactorBackend` via the relay tool invoker + driver evidence, and the `apply` action, are
> delivered; durable replay is opt-in by env, the OTP mailbox and client
> UI/cursor/coalescedEvents remain P1 (see [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) §14).

- Implemented in `browse-relay/src/human_control.rs` (separate module so as not to bloat
  `rowse.rs`), registered by `rowse_tools()`: it only exists with the Rowser profile. Actions
  `request`/`take_over`/`release`/`status`/`apply` (the last runs the factor engine only when the
  lease, capability, binding and quota policy make it automatic; otherwise it returns a closed
  handoff reason with metadata only).
- Mandatory scope of a **Raptor tab** (`driver:cdp:<raptor_id>`, `raptor_for_tab`): extension/profile tab is
  refused; supplied `raptor_id` and `origin` are only checked against the
  tab (divergence = error, the tab is authoritative); the origin comes from the tab URL and must be http(s).
- `request` does `begin_challenge` + `take_over`: the lease pauses (`handoff_requested → paused`),
  the agent is considered paused for that scope and the loopback stream server
  (`127.0.0.1:0`, WS) is created/bound on first use. `register_tab` (screencast) or, with
  `region`, `register_tab_cropped` (`Page.captureScreenshot{clip}`) using the tab's real
  `ViewMapping` (viewport/DPR/zoom read from the driver).
- **Token/capability never leaves in the tool output**, audit, event or error. Delivery is
  out-of-band: `browse_relay::human_control::take_pending_token(relay, challenge_id)` (internal
  panel/test hook, single use) or `WebhookNotifier` when
  `OPENCODE_BROWSER_HUMAN_CONTROL_WEBHOOK` is configured (the webhook sends only metadata; see
  [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md)).
- `status` returns state/lease/audit (metadata) and, via `rowser-stream`'s `StreamMetrics`
  (RA-STREAM-07, `1f7f178`), aggregate frame counters (`frames_sent`/`dropped_frames`/
  `coalesced_frames`/`status_dropped`) in the additive status JSON — drop is never silent. `release` revokes credentials, unregisters the
  stream, stops the server when there is no session and resumes the agent. `request_flare`/`handoff`
  remain intact as fallback.
- Agent pause: the pause gate is closed in relay dispatch, in `GatedTab::protocol_send`, in
  `GuardedTabDriver::protocol_send`/`check_paused` and in `RelayBrowser::check_lease` for nested
  `execute` (`nested_execute_gate`); B10 is in the stream (`FrameGate`); `take_over` on a
  `Paused` lease with an expired capability **renews** the single-use token (`view:"renewed"`/
  `token_renewed`, the previous one is superseded, OOB delivery, pause deadline untouched);
  the audit gained `auth_renewed`/`disconnect` and the terminal is reconciled.
  **Remaining:** real `execute` not linked in the relay tests, `foreground`/`bringToFront` outside
  `check_lease`, in-memory state, single-host journal, WS/JPEG without TLS and WebRTC/QUIC not
  started. Detail in [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8/§8.8.

### `vault_fill` delegates `fill_secret`; `vault_totp` fills TOTP; `rowser-vault` as a lib

- `vault_fill` looks up the `fill_secret` tool registered in the relay and calls it with
  context/args intact: same blind `vault://` resolution, same guards and
  same output (`[hidden: N characters]`). Without a registered `fill_secret` → clear
  error. No new secret path.
- `vault_totp` (browse-page, same profile) uses the same args and the same
  blind resolution/guards as `fill_secret`, but the field receives the TOTP code
  RFC 6238 derived from the resolved base32 seed: 6 digits, 30 s step, SHA-1
  (`Totp::code_at` from `rowser-vault`; `vault_totp_at` is the test hook for the
  RFC vectors). Output `[hidden: 6 characters]`; seed and code never appear
  in output/error/log, and only the code is registered in the tab registry for
  scrub. Invalid seed → generic error, nothing filled.
- `rowser-vault` (`SecretValue` zeroized on drop, without
  `Display`/`Serialize`; TOTP RFC 6238/4226 with injected clock) is a
  dependency of `browse-relay` and `browse-page`.

## 6. Counts and MCP surfaces

| Profile | Relay/page with Rowser | Registered total | Labs off |
|---|---|---|---|
| Legacy (default for `browse`/`ephemeral-browse`) | 6 relay (no Rowser) | 36 | **35** |
| Rowser (default for `rowser`) | 16 (6 relay + 10 relay Rowser, including `hunt` and `human_control`) + 1 page Rowser (`vault_totp`) = 11 Rowser | 47 | 46 — **measured** `tools/list` (`all`, Labs off) |

Counts **measured via real `tools/list`** (LA-P0-04, `c00ac0f`): MCP stdio
`browse mcp --tools all` against a real relay + fake extension, Labs `pdf` enabled by the `settings`
event — OFF 35 (pdf off) / 36 (pdf on), ON 46 (pdf off) / 47 (pdf on); matches the
`local_tools()`/`surface.rs` derivation. OpenCode's `plain` surface has fewer
(`execute` out) and was **not** measured. The `mcp_protocol` test asserts the 11 Rowser names,
absence with the legacy profile, `proxyRef` in the `spawn_raptor` schema and the 3 `outputSchema`s.

Surfaces (`browse-relay/src/surface.rs`): `plain` = everything except `execute`
(OpenCode default — includes the Rowser names with the Rowser profile); `all` = everything;
`execute` = fixed list (`execute, status, tabs, lease, job_status,
job_cancel`) — Rowser names are **not** listed on that surface. The `execute` internal tool map
is built from the process's other tools, but treating it as a public Rowser surface was not
proven in E2E in this delivery; do not count on it without a test.

## 7. Gates / tests (evidence from the integration reports)

Run from `rust/` (build env vars per each report):

| Command | Reported result |
|---|---|
| `cargo test -p browse-relay --test rowse_tools --locked -- --test-threads=1` | 18 passed — `Browser`/`TabDriver` fakes, no Chrome (includes `act_*` and Flank geolocation) |
| `cargo test -p browse-script --test execute_secret_guard --locked -- --test-threads=1` | 1 passed — P0-R3: `page.evaluate`/`locator.evaluate`/`$$eval` refused on a tab with a secret (fake harness, no Chrome) |
| `cargo test -p rowser-raptor --locked -- --test-threads=1` | 5 unit + 16 integration (actor, parent→child cancellation, pause, Failed→replacement) |
| `cargo test -p rowser-pack --locked -- --test-threads=1` | 15 unit + 12 integration — Hunt validate/barrier/CollectAll/FailFast/timeout/drain, metadata-only telemetry; barrier 8 p95 ~0.9–1.2 ms |
| `cargo test -p rowser-pack --features fail --test soak --locked -- --test-threads=1` | 7 passed — short soak (3 s) flat + failpoints/supervisor (P1-12); 300 s soak measured (39,538 hunts/316,304 tasks, RSS slope 0.63 kB/s); **1 h soak measured** (485524/3884192, RSS slope -0.1 kB/s, EXIT:0) |
| `cargo test -p browse-cdp --test browser_context_lifecycle --locked -- --test-threads=1` | 2 passed — 100 browser-context create/dispose 512 ms (getBrowserContexts/getTargets/fds at baseline); 2 contexts isolate cookies/localStorage (`ace2d10`) |
| `cargo test -p browse-relay --test hunt_kill_supervisor --locked -- --test-threads=1` | 1 passed — kill Chrome PID mid-Hunt → `Failed/driver_lost` → replacement ≤1× in `CollectAll`, sibling continues, cleanup 0 (`dd41727`) |
| `cargo test -p browse-relay --test egress_tool --locked -- --test-threads=1` | **4 passed** — distinct A/B egress, bypass, DNS at the proxy, **authenticated 407 via tool HTTP+CONNECT** (`proxyRef`+`Fetch`, `a373bc7`), zero-launch negatives, local WebRTC srflx outside the proxy ([`EGRESS-MEASUREMENTS.md`](research/EGRESS-MEASUREMENTS.md)) |
| `cargo test -p rowser --test mcp_protocol --locked -- --test-threads=1` | 10 passed — conformance: `tools/list` 35/36/46/47 (`all`), unknown tool `isError:true` vs protocol errors `-32700`/`-32601`, `outputSchema` of the 3 tools (LA-P0, `c00ac0f`) |
| `cargo test -p rowser-stream --test stream_drop_metrics --locked -- --test-threads=1` | 1 passed (×3) — `StreamMetrics` coalesced/dropped counted under flood, input continues (`1f7f178`, RA-STREAM-07) |
| `cargo test -p browse-cdp --test context_lifecycle --locked -- --test-threads=1` | 2 passed — 100 create/dispose back to baseline; kill of real Chrome → driver fails without zombie, relaunch ok |
| `cargo test -p browse-cdp --test raptor_flank --locked -- --test-threads=1` | 4 passed — TZ/locale/UA/viewport/geo per Raptor (real Chrome) |
| `cargo test -p browse-relay --test spawn_raptor --locked -- --test-threads=1` | 4 passed — OFF 6 / ON 16 relay (+page `vault_totp`), `isolated_context_not_available` error, 2 real Raptors |
| `cargo test -p browse-relay --test human_control --locked -- --test-threads=1` | 2 passed — surface OFF/ON and real E2E: scope refused, request→status→WS auth/frame/pong→release, token only out-of-band |
| `cargo test -p browse-relay --test rowse_act_e2e --locked -- --test-threads=1` | 1 passed — `act` by ref/backend id in real Chrome (P3-07) |
| `cargo test -p browse-cdp --test raptor --locked -- --test-threads=1` | 6 passed — real Chrome, driver level (launch/navigate/AX/isolation/flank/proxy/quit) |
| `cargo test -p browse-cdp --test flank_hardening --locked -- --test-threads=1` | 5 passed — disposable real Chrome: HTTP proxy+407, HTTPS CONNECT+407→TLS tunnel, SOCKS5, bypass, distinct egress IPs and auth without mixing between contexts |
| `cargo test -p browse-relay --test rowse_e2e --locked -- --test-threads=1` | Real Chrome E2E (see below) — green after `2099625`/`c523906`; 6 runs, 1 failure once under load by the watchdog that killed the test Chrome on the old RSS trigger |
| `cargo test -p browse-page --lib --locked -- --test-threads=1` | 114 passed — includes the 5 TOTP tests and the `vault_totp` schema |
| `cargo test -p browse-relay --lib --locked` | 215 passed, 1 ignored |
| `cargo test -p browse-cdp --lib --locked` | 27 passed |
| `cargo clippy -p browse-relay --all-targets --locked -- -D warnings` / `-p browse-cdp …` | clean |
| `cargo test -p rowser-vault --locked -- --test-threads=1` | 12 unit + 6 integration (RFC 6238 vectors) |
| `cargo test -p rowser-flare --locked -- --test-threads=1` | 25 passed (token + pause, phase 4 prototype) |
| `cargo check -p rowser --locked` | ok (checks `local_tools` with the profile in the build) |

**Real E2E (executed):** `browse-relay/tests/rowse_e2e.rs` starts a temporary relay
with the Rowser tools registered and real headless Chrome:
`spawn_raptor` (with Flank) → `navigate`/`eval` → `ax_snapshot`
(compact/ax, filters, budgets, no field value) → `imprint_save`/
`imprint_clone` (cookie/storage restore and isolation between clones) →
`request_flare` (timeout in headless; siblings keep responding) →
`destroy_raptor` (tabs and Chrome processes terminated). It is the chain via relay
with real Raptors (one headless Chromium process per Raptor; up to 3 alive in the
clone step) and the test's own Chrome; it does **not** cover MCP stdio end to
end, the operator's Chrome, live `vault_fill`/`vault_totp` (no vault in the
harness), proxy in Flank nor OOPIF. Asserts are functional (no p95/latency);
the scenario has a 240 s limit. Known flakes: page tests on real Chrome
(`browse-page --test chromium`) may fail due to timing under load (e.g.:
`fill_secret_checks_the_committed_url_after_a_redirect` failed once;
retry green) and the parallel-work watchdog may kill the test Chrome under
memory pressure.

## 8. Honest limitations and open items

> **Current state:** the pause gate, B10 in the stream and token×pause renewal are closed
> (see §5 and [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8/§8.8). Still valid are the
> memory/durability limits, WS without TLS, OOPIF/IME/real touch, WebRTC not started and real
> `execute` not linked in the relay tests.

- **No shared multi-context pool:** one Chromium process per Raptor.
  `Target.createBrowserContext` was proven in a prototype (phase 1) and is refused
  by the extension's tab session (P1-11, [`CDP-LIMITS.md`](research/CDP-LIMITS.md)); it is not
  used in the integrated driver. The `hunt` tool (P1-09) is registered in the Rowser profile
  on top of `rowser-pack`/`rowser-raptor` with real Chrome executors (§3), but
  v1 does not execute per-task `steps`/JS — only spawn+url+title+destroy per Raptor.
- **No extension for the Raptor:** the Raptor does not use `chrome.debugger`/the extension;
  it is direct CDP from its own process (local WS on the DevTools endpoint printed
  by Chromium; no TLS on this channel).
- **Imprint:** without the env key the store is in memory and dies on restart; with the env key
  it persists atomically 0600 ciphertext-only (P2-06). **No real IndexedDB** — explicit
  `PartialCapture` (P2-04); best-effort clone verification; session/storage only on the restored
  origin.
- **OOPIF/Flank:** Flank emulation is applied only to the tab's base session;
  OOPIF/worker children have events routed, but do not receive the emulation — and
  `ax_snapshot` reads the main session (OOPIF content may be left out, as in the
  phase 3 prototype).
- **Proxy:** `--proxy-server`/`--proxy-bypass-list` per process + **407 auth via tool**
  (`a373bc7`): `flank.proxyRef` (resolver, binding `https://proxy.invalid`) + `Fetch` pump
  in `RaptorDriver` (`Fetch.enable` pre-navigate, `authRequired` Proxy→`continueWithAuth`,
  `requestPaused`→`continueRequest`). Measured **via tool** in [`EGRESS-MEASUREMENTS.md`](research/EGRESS-MEASUREMENTS.md)
  (`egress_tool` 4 tests): distinct A/B egress, real IPv4 bypass, DNS at the proxy, authenticated HTTP 407
  → `proxied-ok`, authenticated HTTPS CONNECT → TLS tunnel bytes>0 (TLS page does not
  load: self-signed cert, no insecure flag); zero-launch negatives/canary absent;
  userinfo → `ERR_NO_SUPPORTED_PROXIES`, output `configured` without secret. No PAC.
  Limits: the real resolver must bind to `https://proxy.invalid`, capability-mint fails
  closed, SOCKS5/Digest/NTLM auth not measured, child session best-effort; public
  egress/public STUN/formal DNS interception still not measured.
- **Flare:** WebRTC/QUIC/stream deferred; the internal token is best-effort per
  call (minted and verified in the same call, never leaves the process — the
  current wiring's replay cache is not shared between calls/processes);
  the crate's pause actor is not wired.
- **TOTP:** `vault_totp` wired in the Rowser profile. Strict Base32 from
  `rowser-vault` (uppercase, no internal spaces/wrong padding); no skew
  beyond the current step and no single-use code guarantee (the 30 s step is the
  window); in-memory replay cache by default (durable store opt-in by env since
  `p8-auth-p1`).
- **`P0 execute` closed with qualification (P0-R3, `8c63bdb`):** the `browse-script`
  host refuses `eval`/`page.evaluate`/`locator.evaluate`/`query`
  (`$$eval`/`evaluateAll`) on a tab with a filled secret registry — same error
  as `eval`, without value — **before** attaching to the page; test
  `browse-script --test execute_secret_guard`. Fixed internal script tools are not
  blocked by this guard (each has its own refusal/scrub). Saying only
  "P0 execute open" without that qualification is outdated (see
  [`SECURITY.md`](SECURITY.md) §2/§6). Registry/capability remain default off as before.
- Raptor `TabOptions`: the driver ignores options at open (group/readOnly/
  keepOpen are policy above the driver, in the relay); double attach to the same tab
  not tested.
- **`human_control`:**
  - The `GatedTab` gate covers the semantic `TabDriver` surface and the relay
    dispatch, `GuardedTabDriver::protocol_send`/`check_paused` and nested `execute`
    `check_lease` also refuse writes during a pause (proven in crate/relay tests).
    It is still not a total agent sandbox: reads are free and `foreground`/
    `bringToFront` stay outside `check_lease`.
  - Token delivery is out-of-band: the tool never returns it. Without an integrated
    panel/notifier, the operator needs `take_pending_token` (internal hook) or
    the configured webhook; the webhook sends metadata, not the capability.
  - `timeoutSeconds` is the initial capability TTL (1..300); the lease pause
    deadline comes from the engine (`OPENCODE_BROWSER_HUMAN_CONTROL_PAUSE_TIMEOUT`,
    default 600 s).
  - B10 (revealed password blocks capture) is wired in the stream (`FrameGate`);
    pixels are still not redacted by design.
  - Controller, grace and replay cache state is in memory (restart loses it);
    the HMAC key is process-local.
  - Loopback WS without TLS; no WebRTC/QUIC; crop is a poll of
    `captureScreenshot` (~46 ms floor), not continuous video.
  - OOPIF/captcha in a cross-origin iframe, real OS IME and touch/pinch on a
    real device were not exercised.
- **Phase 6 (Engine) does not change this integration (Wave 1 @ `b6398f3` + `p6-05b`
  @ `2716885`):** the `rowser-engine` crate (P6-05 `e3f16ad`; `p6-05b`
  `46f4406`) exposes `trait Engine`/`CdpEngine` as a library boundary,
  without tool registration, without a profile switch (the profile controls only
  the 11 Rowser tools) and without coupling phases 1–5 to `cxx`;
  `ContentEngine` drives a host process over JSONL (`HostBackend`) with
  contract/rollback parity proven over a **host double** (crate
  26 tests) — `launch()` without a host remains fail-closed and no real
  CEF/Chromium host is wired in this integration (the 2026-12-16 CEF runtime spike is a
  standalone host experiment, [`CEF-RUNTIME-SPIKE.md`](research/CEF-RUNTIME-SPIKE.md)). The `engine/**` scaffold (P6-04) is standalone
  (hello-world bridge 5/5 re-measured by `p6-05b`, without a Chromium build).
  Production surface/parity remain on the current CDP path; counts
  35/36 OFF and 46/47 ON intact (measured at the final gate @ `9f14af6`). Detail and caveats
  in [`P6-ENGINE.md`](research/P6-ENGINE.md).
