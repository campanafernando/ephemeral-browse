# Rowser — MCP surface and Swarm taxonomy

> **Current state (2026-12-16):** the `rowser` binary runs the **Rowser profile by default**;
> the legacy `browse` / `ephemeral-browse` aliases stay on the **legacy profile**. Measured
> with a real `tools/list`: **35 tools (Labs off) / 36 registered on legacy** and
> **46 / 47 on Rowser** — protocol v3 in both. The server key remains `browse` in
> `opencode.json` and the `tools.browse.*` namespace is unchanged (renaming is a coordinated
> cut after the swap). The 9 target names in [`TOOLS.md`](TOOLS.md) are an evolution contract,
> documented in §4; the Rowser tools listed in §5 are the ones implemented today.

## 1. Surfaces

| Surface | Who receives it | Tools |
|---|---|---|
| `all` | CLI/health check; client asking for `--tools all` | all (legacy: 35 MCP with Labs off, 36 with `pdf` Labs enabled; Rowser: 46/47) |
| `plain` | F16 installed adapters `opencode`/`codex`/`claude`/`gemini` declare `--tools plain`; exact client map `opencode`/`opencode-desktop` (default) | all except `execute` (legacy: 34 with Labs off documented; Rowser: **45 measured** with Labs off, derived 46−1) |
| `execute` | other MCP clients (unknown names) | `execute`, `status`, `tabs`, `lease`, `job_status`, `job_cancel` |

`OPENCODE_BROWSER_TOOLS=plain|execute|all` in the relay overrides; `browse mcp --tools <...>`
(and `rowser mcp serve --tools <...>`) requests the surface per connection; precedence is
relay env > per-connection `--tools` > exact client-name map (`opencode`,
`opencode-desktop` → `plain`; unknown → `execute`; no client → `all`). **F16 status
(2026-12-18):** adapters write explicit `--tools plain` for opencode/codex/claude/gemini
(user `--tools` preserved); the substring heuristic was replaced by the exact map; generic
`io.rowser/sessionID` is accepted before legacy `ai.opencode/sessionID` (first valid wins;
lease enforcement stays off; the TS MCP registry still reads legacy only). The server key and
the `tools.browse.*` namespace remain unchanged in Phase 0 (renaming is a coordinated cut after the swap).

## 2. The current 35 tools (Labs off) — Swarm authorship

Registered total 36 (35 with Labs off). `pdf` is Labs.

| # | Tool | Crate / class | Swarm authorship (today) | Guarantee/observation |
|---|---|---|---|---|
| 1 | `status` | relay (session) | Pack (observability) | Relay/extension/tabs/updates; no secret. |
| 2 | `tabs` | relay (session) | Pack / Raptor (tab) | Opens/closes/lists tabs; `new` is still a tab in the single profile. |
| 3 | `handoff` | relay (session) | Flare (partial) | Per-tab pause; human clicks Continue; pauses only that tab. |
| 4 | `demonstrate` | relay (session) | Flare (partial) | Records steps for the operator; redacts only `type=password` (known gap). |
| 5 | `settings` | relay (session) | Pack | Settings/allowlist/read-only/labs. |
| 6 | `lease` | relay (session) | Pack (coordination) | Per-tab lease + fencing; opt-in enforcement (`OPENCODE_BROWSER_LEASE_ENFORCE=write|all`). |
| 7 | `navigate` | page | Raptor (navigation) | Already a target name; allowlist/readOnly/group; https origin. |
| 8 | `snapshot` | page (perception) | Raptor (perception) | Compact DOM/aria snapshot with `eN` refs; basis of the future `ax_snapshot`. |
| 9 | `click` | page (action) | Raptor (Flank/Raptor action) | Action by ref/selector/coords. |
| 10 | `fill` | page (action) | Raptor | Fills fields; **do not** use for secrets. |
| 11 | `fill_secret` | page (secret) | Vault (Phase 5) / Raptor | `vault://` ref; HMAC capability v1; result `[hidden: N characters]`. |
| 12 | `type` | page (action) | Raptor | Typing into a focused element. |
| 13 | `press` | page (action) | Raptor | Keys. |
| 14 | `select` | page (action) | Raptor | Select options. |
| 15 | `hover` | page (action) | Raptor | Hover. |
| 16 | `drag` | page (action) | Raptor | Drag & drop. |
| 17 | `scroll` | page (action) | Raptor | Scroll. |
| 18 | `eval` | page (action) | Raptor | Eval 2 worlds; refused with a filled secret on the tab. |
| 19 | `wait_for` | page (perception) | Raptor | Waits for a condition. |
| 20 | `dialog` | page (action) | Raptor | Accepts/dismisses dialogs. |
| 21 | `upload` | page (action) | Raptor | File upload by allowed roots. |
| 22 | `emulate` | page (partial Flank) | Flank (viewport/UA/geo/offline) | Timezone/locale refused by the extension; no proxy. |
| 23 | `webmcp` | page | Raptor | WebMCP; refused with a secret on the tab. |
| 24 | `hitl` | page (partial Flare) | Flare | Per-tab HITL session (`start/frame/click/status/resume`), rect/crop. |
| 25 | `screenshot` | capture | Raptor (capture) | Revealed-password guard (B10); scrubbing; `som` param (default false, P3-08) draws a numbered overlay + map, viewport PNG only. |
| 26 | `screenshot_diff` | capture | Raptor (capture) | Pixel diff; B10 guard. |
| 27 | `pdf` | capture (Labs) | Raptor (capture) | Labs, off by default; refused with a secret on the tab. |
| 28 | `network` | capture (network) | Raptor (network) | Capture/stop; stop seeds registry redaction. |
| 29 | `console` | capture (network) | Raptor | Read refused with a secret on the tab; scrubbed. |
| 30 | `recording` | capture | Raptor (capture) | MJPEG/MKV; B10 guard; no mandatory ffmpeg. |
| 31 | `extract` | capture (scrape) | Raptor (perception) | CSS/XPath/JSON-LD; `world:"main"` refused with a secret. |
| 32 | `network_har` | capture (network) | Raptor (network) | HAR 1.2 redacted (registry scrub). |
| 33 | `download` | capture (scrape) | Raptor | Same-origin, roots, sha256. |
| 34 | `job_status` | capture (jobs) | Pack (telemetry) | Scrape job status. |
| 35 | `job_cancel` | capture (jobs) | Pack (telemetry) | Cooperative cancellation. |
| 36* | `execute` | script | Hunt (embryo) | Playwright-style QuickJS JS; `Promise.all` up to 16 in flight; **not** MCP plain surface. |

\* 35 MCP with Labs off = the 35 rows without `pdf`; `execute` enters depending on surface.

## 3. Swarm × current tools map (honest)

| Primitive | Correspondence today | Verdict |
|---|---|---|
| **Pack** | `browse-relay` + `rowser` binary: HTTP/WS relay, tab registry, settings, lease, jobs | Embryo; missing queue/scheduler/gRPC/UDS and `Pack` as a new crate. |
| **Raptor** | `tabs new`/`navigate` (tab in the profile) or Firefox process with a dedicated profile | Tab alias; isolated Raptor (`BrowserContext`) is Phase 1. |
| **Hunt** | `execute` with `Promise.all` (≤16 in flight) + `lease` | Script pattern; barrier/telemetry/`hunt` is Phase 1. |
| **Flank** | `emulate` (viewport/UA/geolocation/offline) + Firefox profile | Partial; proxy/timezone/locale/coherence are Phase 1. |
| **Imprint** | nothing (registry only stores tab ids) | Phase 2. |
| **Flare** | per-tab `handoff` + `hitl` + `demonstrate` + stream with single-use token | Partial 1:1 conceptual; per-Raptor pause/WebRTC is Phase 4. |
| **Perception / AX** | `snapshot` DOM/aria | `ax_snapshot` with AXTree/bounds is Phase 3. |
| **Vault** | `fill_secret` + capability + lease | `rowser-vault` + TOTP/OTP is Phase 5. |

## 4. 1:1 mapping to the 9 target tools

Args/returns/errors/guarantees/examples in [`TOOLS.md`](TOOLS.md).

| Target tool | Current tool | Status |
|---|---|---|
| `spawn_raptor` | `tabs new` + `navigate` (no isolation) | implemented in the Rowser profile (isolated process) — see §5 |
| `hunt` | `rowser-pack`/`rowser-raptor` | implemented in the Rowser profile (P1-09; v1 without `steps`/JS) — see §5 |
| `navigate` | `navigate` | direct (name already equal); also operates on a Raptor tab |
| `ax_snapshot` | `snapshot` (DOM/aria) | implemented in the Rowser profile (`compact`/`aria`/`ax`) |
| `act` | `click`/`fill`/`type`/`press`/`select`/`hover`/`drag`/`scroll`/`dialog`/`upload` | implemented in the Rowser profile by `ref`/backendNodeId (P3-07) — see §5 |
| `vault_fill` | `fill_secret` | implemented in the Rowser profile as an alias that delegates to `fill_secret` |
| `request_flare` | `handoff` + `hitl` | implemented in the Rowser profile via the current `handoff` |
| `imprint_save` | — | implemented in the Rowser profile, partial (crate `rowser-imprint`; 0600 disk only with env key; IndexedDB explicit `PartialCapture`) |
| `imprint_clone` | — | implemented in the Rowser profile, partial (same; isolated clone with scope/caps before spawning) |

Rule: aliases only enter the MCP surface when they are semantically true (do not expose
`spawn_raptor` as `tabs new`). Old names remain preserved (alias/dual-name) during the
prompt/automation migration.

## 5. Rowser surface (profile-selected)

§3 describes Phase 0; this section is the current integrated state. Full source:
[`INTEGRATION.md`](INTEGRATION.md).

The profile is chosen by the executable name (`rowser` = Rowser, `browse`/`ephemeral-browse` =
legacy) and can be overridden, highest first, by `--profile rowser|legacy`, `ROWSER_PROFILE`
(`OPENCODE_BROWSER_PROFILE` fallback), `OPENCODE_BROWSER_ROWSER_TOOLS` or `ROWSER_TOOLS`
(booleans; `1|true|on|yes` is true, any other present value is false). In the Rowser profile,
`browse_relay::tools()` appends 10 tools to the relay's 6 (16) and
`browse::relay::local_tools()` appends the page's `vault_totp`: 11 Rowser tools
(relay 16, page 18+1=19, capture 11, `execute` 1; registered total 47;
46 with Labs off). **Counts measured via real `tools/list`** (LA-P0-04, `c00ac0f`;
profile lane `p9-rowser-profile`): MCP stdio `--tools all` + fake extension: legacy
35/36, Rowser 46/47 Labs off/on — matches the derivation; OpenCode's `plain` surface has
fewer (`execute` out): Rowser **plain = 45 measured** with Labs off (derived 46−1; legacy 34
documented), per F16 status above. **Legacy profile: surface intact — 6 relay tools,
35 MCP with Labs off / 36 registered.** An auto-started relay inherits the effective
profile (flag and env).

| New tool | What it does | Surfaces |
|---|---|---|
| `spawn_raptor` | Isolated headless Chromium process (Raptor) + first tab; optional `flank.proxyRef` (`vault://…`, resolver+binding `https://proxy.invalid`, no inline credential) | `plain`, `all` |
| `destroy_raptor` | Terminates the Raptor (tabs + process) — new, outside the original 9 | `plain`, `all` |
| `ax_snapshot` | AX tree via CDP (`compact`/`aria`/`ax`), without field values | `plain`, `all` |
| `act` | Action by AX `ref`/`backendNodeId` (no CSS/JS/`secret_ref`); anti-TOCTOU recheck; text never echoed | `plain`, `all` |
| `hunt` | Parallel wave (1..8 tasks) of isolated Raptors via `rowser-pack`: validates before spawning, no `eval`/JS/`steps`; each task opens `url`, reports url/title and destroys the Raptor; partials `ok:false`, `failFast`/timeout with cleanup | `plain`, `all` |
| `imprint_save` | Encrypted snapshot (cookies + storage) on 0600 disk only with env key (otherwise memory); explicit partial IndexedDB | `plain`, `all` |
| `imprint_clone` | Clones an imprint into new isolated Raptors (scope/caps validated before spawning) | `plain`, `all` |
| `request_flare` | Per-tab human pause via the current `handoff`, outcome `resumed`/`timeout`/`cancelled` | `plain`, `all` |
| `human_control` | Native takeover of a Raptor tab (`rowser-stream`): paused lease, loopback WS, metadata without token (out-of-band delivery); P0 2026-12-16: `challenge_kind` closed in the schema, optional `flow_steps`/`flow_id`/`stepTimeoutSeconds` (flow/journal v2 metadata), optional `selector`/`padding` for element-tied crop (follow/freeze/stale); schema remains loose, no token field; no new tool | `plain`, `all` |
| `vault_fill` | Alias that delegates to `fill_secret` (same args/output) | `plain`, `all` |
| `vault_totp` | TOTP RFC 6238 code (6/30/SHA-1) from a base32 seed, with the same args/guards as `fill_secret`; output `[hidden: 6 characters]` | `plain`, `all` |
| `navigate` (existing) | Operates on the Raptor tab returned by `spawn_raptor` like on the other tabs | already existed |

**`outputSchema` (LA-P0-01, `c00ac0f`):** `ax_snapshot` describes the JSON object of
`mode:"ax"` (`compact`/`aria` are plain text, without `structuredContent`, without becoming an error);
`vault_fill` mirrors `fill_secret`'s schema; `human_control` has a single, loose schema
(no `required`, the token never has a field). **Post-p4-core (`00ddb3e`):** in
`take_over` of a `Paused` lease with an expired capability the metadata output gains
`view:"renewed"` and `token_renewed:true`; the schema remains loose and **no new tool**
enters — counts OFF 35/36 and ON 46/47 intact. A tool error is always a result
`isError:true`; only protocol errors (parse `-32700`, method `-32601`, resource
`-32602`) are JSON-RPC errors (LA-P0-02 audited, `mcp_protocol` test).

Surfaces (`surface.rs`): `plain` = everything except `execute`; `all` = everything;
`execute` = fixed list (`execute, status, tabs, lease, job_status,
job_cancel`) — Rowser names **do not** appear listed on it. The `hunt` tool
(P1-09) is registered in the Rowser profile (`plain`/`all`): args
`tasks/concurrency/mode/timeoutSeconds/barrier/flank`, full validation before
spawning, without `eval`/`script`/`steps`; return
`{hunt_id, status, mode, concurrency, barrier, results, durationMs}` with
partials `ok:false` and cleanup of the call's Raptors. Schemas/returns/errors of each tool and open items
(memory, no IndexedDB, TOTP limits, real E2E executed but not via MCP
stdio) in [`INTEGRATION.md`](INTEGRATION.md) and [`TOOLS.md`](TOOLS.md).
