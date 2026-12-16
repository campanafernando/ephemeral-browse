# Rowser — Contract of the 9 target tools

> Surface contract for phases 0–5. **Phase 0 registers no new tool** nor renames
> the current 35 (MCP surface untouched; see [`MCP.md`](MCP.md)). **Later exception:** the
> integration registers 11 tools in the Rowser profile (10 from the relay + the page's
> `vault_totp`; the legacy profile keeps the 35-tool surface) — real state in "Implementation
> status" below and in [`INTEGRATION.md`](INTEGRATION.md); the original contract of the sections
> remains intact as a target. Each section defines target,
> 1:1 mapping to the current tool (or "new — phase N"), args, return, errors, guarantees and an example
> agent call. Identifiers in English; descriptions in English. Secrets only via `vault://`.

## Mapping table

| Target tool | Current tool / base | Status | MCP registration phase |
|---|---|---|---|
| `spawn_raptor` | `tabs new` + `navigate` (no isolation) | partial | 1 |
| `hunt` | `execute` (JS `Promise.all`) + `lease` | new | 1 |
| `navigate` | `navigate` | direct (name already equal) | 0 (already exists) |
| `ax_snapshot` | `snapshot` (DOM/aria) | evolution | 3 |
| `act` | `click`/`fill`/`type`/`press`/`select`/`hover`/`drag`/`scroll`/`dialog`/`upload` | composite | 1/3 |
| `vault_fill` | `fill_secret` | semantic alias | doc 0 / executable 5 (dual-name before) |
| `request_flare` | `handoff` + `hitl` | partial | 4 |
| `imprint_save` | — | new | 2 |
| `imprint_clone` | — | new | 2 |

General conventions:
- Arguments in a single JSON object (`arguments`); return in text/structured JSON as in the
  current tools; snapshot refs (`e12`, `a5`) and tab/group ids keep the prompts' contract.
- Errors never include a secret, field value, captcha or code; a secret error is generic (403 /
  invalid ref / origin not allowed) without an oracle.
- Every tool respects the lease (`OPENCODE_BROWSER_LEASE_ENFORCE=write|all`) and the
  tab/Raptor anti-egress registry when applicable.

## Implementation status (integration @ `3cc43c1`, 2026-12-15; profile updated 2026-12-16)

> The contract below was **preserved**; this section records what the real
> integration (`rowser-integration`; Rowser profile default ON for the `rowser` binary,
> legacy aliases OFF) implemented, what is partial and what does not yet
> exist. Details in [`INTEGRATION.md`](INTEGRATION.md). Each section gained a
> "Current implementation" note with the differences.
>
> **Phase 6 (2026-12-15, Wave 1 @ `b6398f3`): no new tool.** The crate
> `rowser-engine` (`trait Engine`/`CdpEngine`, P6-05) is a library boundary
> **not registered** in the relay/MCP and the `engine/**` scaffold (P6-04)
> is standalone: counts **35/36 OFF and 46/47 ON intact** by construction
> (measured intact at the final gate @ `9f14af6`). Contracts below unchanged; see
> [`P6-ENGINE.md`](research/P6-ENGINE.md).

| Target tool | Real status | Key difference vs the original contract |
|---|---|---|
| `spawn_raptor` | Implemented in the Rowser profile | One **Chromium process per Raptor** (not a context in the profile; 100 browser-contexts browser-level inside the process proven in `browser_context_lifecycle`/`send_browser_command`, `ace2d10` — internal, not a tool); returns `raptor_id` + `tab`; typed `isolated_context_not_available` error without fallback to the user profile; Flank with `geolocation` + `proxyRef` (`vault://…`, binding `https://proxy.invalid`); egress/bypass/WebRTC via tool measured ([`EGRESS-MEASUREMENTS.md`](research/EGRESS-MEASUREMENTS.md)); **authenticated 407 via tool CLOSED** HTTP+CONNECT (`Fetch` pump, `a373bc7`) |
| `destroy_raptor` | New, implemented in the Rowser profile | Was not in the 9; terminates tabs + process by `raptor_id` or `tab` |
| `hunt` | Implemented in the Rowser profile (P1-09, `26b1b09`; `supervise` `dd41727`) | Minimal v1 **without `steps`/`eval`/JS**: validates before spawning; task only spawns an isolated Raptor, opens `url`, reports url/title and destroys the Raptor; `collectAll`/`failFast`/`barrier`/timeout with cleanup; optional `supervise` arg (default `true`, `CollectAll` only, replaces ≤1× `driver_lost` with the remaining deadline — `hunt_kill_supervisor`) (see §2, "Current implementation") |
| `navigate` | Existing, unchanged | Operates on the Raptor tab as a common page tool |
| `ax_snapshot` | Implemented in the Rowser profile | Modes `compact`/`aria`/`ax`; **without `value`** (never emitted, nor textual value descendants); caps `MAX_AX_NODES=20_000`/`MAX_AX_BYTES=2_000_000` with `ResourceExhausted`; `within`/`diff` not implemented; OOPIF measured limitation; p95 5k 375 ms O2/613 ms debug (`a269f65`) |
| `act` | Implemented in the Rowser profile (P3-07) | By AX `ref`/`backendNodeId` (no name/id CSS, no JS, no `secret_ref`); anti-TOCTOU `DOM.describeNode` recheck; text never echoed; lease gate includes `act`; round-trip 58/58=100% measured (`67d0eb5`) |
| `vault_fill` | Implemented in the Rowser profile, partial | **Alias that delegates to `fill_secret`** (raw value; TOTP does not go through it) |
| `vault_totp` | Implemented in the Rowser profile (additional tool) | Same args/guards as `fill_secret`; fills a TOTP RFC 6238 code (6/30/SHA-1) from a base32 seed; output `[hidden: 6 characters]`; seed/code never in the output |
| `request_flare` | Implemented in the Rowser profile, partial | Raptor tab: `HumanControl` lease via `FlareActor` (`8304a9c`), integrated audit; out-of-band token never exposed; non-Raptor tab: legacy `handoff`; return only `{outcome}`, without `resolvedAt` |
| `human_control` | New, implemented in the Rowser profile | Native takeover (`rowser-stream`) on a Raptor tab: paused lease, loopback WS, metadata/audit; token only out-of-band, never in the output; `take_over` on an expired `Paused` lease renews the capability (`view:"renewed"`/`token_renewed`, loose schema, the previous one is superseded); `StreamMetrics` (RA-STREAM-07) exposes drop/coalesce counters in the additive status JSON |
| `imprint_save` | Implemented in the Rowser profile, partial | ChaCha20-Poly1305; crate `rowser-imprint`; 0600 disk store **only with** `OPENCODE_BROWSER_IMPRINT_KEY` (otherwise memory); **IndexedDB not captured** → explicit `PartialCapture` (`partial:true`) |
| `imprint_clone` | Implemented in the Rowser profile, partial | Cookies before navigating + storage after load (isolated world, scope/caps `ResourceExhausted`); ≥2 isolated clones and immutable source proven; best-effort post-clone verification; profile-copy P2-10 exists in the crate but is **not wired** |

---

## 1. `spawn_raptor`

**Mapping:** partial to `tabs new` (+ optional `navigate`). Real isolation is new — **phase 1**.

**Args**
```json
{
  "url": "https://example.com",
  "id": "job-42-worker-1",
  "group": "job-42",
  "browser": "chrome",
  "allowedOrigins": ["https://example.com"],
  "readOnly": false,
  "flank": {
    "proxy": "http://proxy:8080",
    "proxyRef": "vault://team/proxy/credentials",
    "proxyBypassList": "<-loopback>",
    "timezone": "America/Sao_Paulo",
    "locale": "pt-BR",
    "viewport": { "width": 1280, "height": 720 },
    "userAgent": "optional"
  }
}
```
- `url` optional; `id`/`group` optional (chosen id as in `tabs new`); `flank` optional (phase 1).
- Proxy secret never in plaintext nor inline: `flank.proxyRef` (string `vault://…`,
  optional in the schema) is resolved by the relay via the secret resolver **before launch**, with
  binding to `https://proxy.invalid`; `flank.username`/`flank.password` are refused, userinfo
  in `flank.proxy` with `proxyRef` is refused, and `flank_public`/output report only `"configured"`.

**Return**
```json
{
  "raptor_id": "r-7f3a",
  "tab": 12,
  "url": "https://example.com",
  "title": "Example Domain",
  "status": "ready",
  "group": "job-42",
  "flank": { "proxy": "configured", "timezone": "America/Sao_Paulo", "locale": "pt-BR" }
}
```
- `tab` is the id used in page tools; `raptor_id` identifies the isolated context (phase 1).

**Errors**
- invalid `flank`/proxy refused (407/502) → error with proxy status, without credential.
- origin outside the allowlist/read-only → policy error.
- Phase 0: `flank`/isolation unavailable → explicit `isolated_context_not_available`
  error (do not fake isolation by opening a tab in the user profile).

**Guarantees**
- Phase 1: cookies/localStorage/IndexedDB not shared between Raptors (real test); proxy/TZ/
  locale/viewport applied per context/process; no egress without the Flank proxy.
- Later reads/actions respect the allowlist/readOnly; closing the Raptor discards the context.

**Example**
```text
spawn_raptor({ url: "https://example.com", id: "price-check-1", group: "price-check",
               allowedOrigins: ["https://example.com"] })
```

**Current implementation:** implemented in the Rowser profile via
`browse_cdp::browser::launch_raptor` (P1-08, `38f9559`): **one isolated headless Chromium
process per Raptor** (unique temporary profile created atomically with
`chmod 0700`, ephemeral DevTools port, loopback-only endpoint), registered in the
relay as driver `driver:cdp:<raptor_id>`; the first tab is direct and addressable
by slug. Omitted `id` generates `r-<8 hex>`. Launch failure becomes the typed error
`IsolatedContextUnavailable` (`isolated_context_not_available`) — **no fallback**
to the user profile, no tab opened, profile removed, proxy never in the error.
Return matches the contract
(`raptor_id`, `tab`, `url`, `title?`, `status:"ready"`, `group?`, `flank?` with
proxy only `"configured"`; `flank.geolocation` echoed when configured).
Differences: isolation is **process-per-Raptor**, not
`BrowserContext` in the shared profile (proven only in a prototype; refused by the extension — see [`CDP-LIMITS.md`](research/CDP-LIMITS.md), P1-11); **`flank.proxyRef`
implemented** (`a373bc7`): optional schema `vault://…` (requires `flank.proxy` without userinfo),
resolution via secret resolver before launch with binding `https://proxy.invalid`
(real resolver must bind the ref to that origin; capability-mint fails closed), value
zeroized/redacted `Debug`, never in argv/URL/log/output; `RaptorDriver` arms
`Fetch.enable{handleAuthRequests:true}` pre-navigate and a dedicated pump answers
`Fetch.authRequired` `source=Proxy` with `continueWithAuth` and `Fetch.requestPaused` with
`continueRequest` (origin 401 → `Default`). No PAC; SOCKS5/Digest/NTLM auth not measured;
child session best-effort. Flank `executable` is not exposed by the tool
(resolved by env/`PATH`). Full Flank per Raptor (P1-10): TZ/locale/UA/
viewport/`geolocation` applied in the Raptor session and proven in real Chrome
(`raptor_flank`, `spawn_raptor`, `rowse_e2e`); geolocation `Browser.grantPermissions` is
browser-level **inside the Raptor's dedicated process**.
Egress/bypass/WebRTC through the tool path measured in
[`EGRESS-MEASUREMENTS.md`](research/EGRESS-MEASUREMENTS.md) (`4287ddc` + `a373bc7`); **authenticated
407 via tool CLOSED**: HTTP `proxied-ok` and authenticated HTTPS CONNECT with TLS tunnel bytes>0
(TLS page does not load due to a self-signed cert without an insecure flag — honest limit).

---

## 2. `hunt`

**Mapping:** new — **phase 1**. Base: `execute` (Promise.all ≤16) + `lease` + Pack scheduler.

**Args**
```json
{
  "tasks": [
    { "id": "a", "url": "https://example.com/a", "flank": { "timezone": "America/Sao_Paulo" },
      "steps": [ { "tool": "snapshot", "args": {} } ] },
    { "id": "b", "url": "https://example.com/b",
      "steps": [ { "tool": "vault_fill", "args": { "secret_ref": "vault://browser/site/password", "selector": "#pw" } } ] }
  ],
  "concurrency": 8,
  "barrier": true,
  "timeoutMs": 120000,
  "flank": { "locale": "pt-BR" }
}
```
- `tasks[]`: target + optional `steps` (tool calls with `args`; `tab`/`raptor_id` injected
  by the scheduler); `flank` can be global or per task.
- `concurrency` safe default (Pack), host ceiling; `barrier` default `true`.

**Return** (barrier: only returns when all finish/fail)
```json
{
  "hunt_id": "h-01",
  "results": [
    { "id": "a", "raptor_id": "r-1", "tab": 12, "ok": true, "output": "..." },
    { "id": "b", "raptor_id": "r-2", "tab": 13, "ok": false, "error": "origin_not_allowed" }
  ],
  "startedAt": "2026-12-15T00:00:00Z",
  "durationMs": 8123
}
```
- Partial failure ≠ total failure: the Hunt returns complete `results`; `ok:false` per task with a
  generic `error`. If `barrier:false`, returns `hunt_id` and partial results + status via
  `job_status`.

**Errors**
- `tasks` empty/duplicate, `concurrency` outside the cap, global timeout → validation error (before
  firing any Raptor).
- Cooperative cancellation (like the scrape `job_cancel`) terminates pending tasks.

**Guarantees**
- Each Hunt Raptor has an isolated context (phase 1), its own lease/fencing; stored secrets only via
  `vault_fill`/`fill_secret` (never in `steps.args`); same per-tab anti-egress rule; telemetry
  without secret. No sibling stops if a Raptor enters Flare (phase 4).

**Example**
```text
hunt({ tasks: [ { url: "https://example.com/a" }, { url: "https://example.com/b" } ],
       concurrency: 2, barrier: true })
```

**Current implementation (P1-09, `26b1b09`, merge `606c540`):** implemented behind the
profile in `rowse_tools()` on top of `rowser-pack`/`rowser-raptor` (P1-06/07/13). Real
v1 contract — **different from the original example above, which remains preserved as a target**:
`tasks` 1..8, each task only with `id?` (slug; generated `t1`… if omitted), `url?`
(http/https/`about:blank`; `javascript:`/`data:`/credential in the URL/`vault://` refused)
and `flank?` (merged over the global `flank`); `concurrency` 1..8 (default 1);
`mode` `collectAll` (default) | `failFast`; `timeoutSeconds` 1..3600 (default 120);
`barrier` (default `true`, requires `concurrency >= tasks`). **No `eval`/`script`/`steps`/
`expression`** — explicitly refused: hunt v1 does not execute JS nor tool `steps`;
the task spawns the isolated Raptor, opens `url`, reads url/title and destroys the Raptor on
finish. Everything is **validated before spawning any Raptor** (unknown fields, tasks, modes,
flanks, ids in use). Return `{hunt_id, status, mode, concurrency, barrier, results,
durationMs}`; partials come back `ok:false` per task (`collectAll`); `failFast` cancels
siblings without spawning more; global timeout cancels and drains — cleanup destroys the call's
Raptors on error/failure. The `tab` of each result no longer exists when it returns. Scheduler/barrier
of the crate remain validated with fakes in the crate tests (barrier 8 p95 ~0.9–1.2 ms, fake).
**Supervisor (`dd41727`):** optional `supervise` arg (default `true`, effective only in
`collectAll`; `failFast` never replaces) — a `Failed` task with `driver_lost` (liveness
probe: connected entry + tab + bounded `frames()`) is replaced ≤1× with the remaining
deadline and a new `raptor_id` (`replaced:true`, `previous_error:"driver_lost"`);
a refused URL is not retried. Proven in a single test with real Chrome killed mid-Hunt
(`hunt_kill_supervisor`); sibling continues, cleanup 0 processes/profiles. 1 h soak of the `hunt`/pack harness measured @ `9bef366` (485524 hunts/3884192 tasks, RSS slope -0.1 kB/s, 7 passed EXIT:0) — see `INTEGRATION.md` §7.
**Admission control (2026-12-16):** the relay `hunt` now uses one relay-wide weighted
bounded admission gate (queue) and refuses overload with `hunt refused: admission busy: …`
**before any Raptor/Chrome spawns**. Limits are env-clamped and never panic:
`OPENCODE_BROWSER_HUNT_MAX_RAPTORS` (1..=8, default 8), `OPENCODE_BROWSER_HUNT_MAX_INFLIGHT`
(1..=8, default = Raptor cap), `OPENCODE_BROWSER_HUNT_MAX_QUEUE` (0..=8, default 8). The
default hunt contract/schema is unchanged. Real-Chrome bench on the shared host: waves 1/4
clean (4 concurrent Raptors measured safe), wave 6 partial failure at the pid cap (not a
capacity number); no >100/host claim ([`CAPACITY-ADMISSION.md`](research/CAPACITY-ADMISSION.md)).

---

## 3. `navigate`

**Mapping:** direct to `navigate` (name already equal); **phase 0** already exists.

**Args**
```json
{
  "url": "https://example.com",
  "tab": 12,
  "action": "goto",
  "waitUntil": "domcontentloaded",
  "timeout": 30000,
  "group": "task-x",
  "allowedOrigins": ["https://example.com"],
  "readOnly": false,
  "keepOpen": false,
  "browser": "chrome"
}
```
- `action`: `goto` (default) | `back` | `forward` | `reload`; `tab` optional (without a tab it opens a new one);
  `allowedOrigins`/`readOnly`/`group` for session/tab.

**Return**
```json
{
  "tab": 12,
  "url": "https://example.com/",
  "title": "Example Domain",
  "status": "ok",
  "navigated": true,
  "from": "about:blank",
  "redirects": [],
  "newTabs": [],
  "challenge": null
}
```
- Optional fields present when applicable (redirects/newTabs/warning; `challenge` in a challenge
  detector).

**Errors**
- Invalid URL / origin outside the allowlist / network block / timeout → structured error; never
  echoes a secret in the URL (`vault://` URLs are not accepted here; use `vault_fill`).

**Guarantees**
- Same as the current tool: tab in a group (outside the user's path), read-only when requested,
  https origin allowlist; lease `all` gates `navigate` when enabled.

**Example**
```text
navigate({ url: "https://example.com", group: "task-x", waitUntil: "domcontentloaded" })
```

**Current implementation:** no new tool — it is the existing `navigate`. On a tab
returned by `spawn_raptor`, it operates as on the relay's other tabs (the driver
is the Raptor process's `CdpTabDriver`). Contract unchanged.

---

## 4. `ax_snapshot`

**Mapping:** evolution of `snapshot` (today a DOM/aria outline with refs); CDP AXTree with
`backendNodeId`+bounds is new — **phase 3** (current snapshot preserved).

**Args**
```json
{
  "tab": 12,
  "within": "main",
  "interactive": true,
  "find": "Sign in",
  "depth": 8,
  "maxItems": 200,
  "mode": "compact",
  "includeBounds": false,
  "diff": false
}
```
- `mode`: `compact` (default; filtered AXTree) | `aria` (compatible with the current snapshot) |
  `ax` (JSON with role/name/state/bounds/backend_node_id). `includeBounds` and `diff` on demand
  (SoM/checkpoint).

**Return**
- Outline text with stable `eN` refs (e.g. `e12 button "Sign in" [bounds=...]`) and, in `mode:ax`,
  JSON `{ nodes: [{ ref, backend_node_id, role, name, value?, state?, bounds? }], truncated }`.
- `diff:true` returns only differences since the tab's previous snapshot (persistent refs).

**Errors**
- nonexistent `tab` / detached node / timeout → error; a large tree without `maxItems` is truncated and
  signals `truncated: true` (never dumps raw HTML).

**Guarantees**
- Ref `eN` remains the contract; ignores invisible/hidden nodes; OOPIFs covered via the frame session or
  documented limitation; acceptance target: ≥80% fewer tokens than raw HTML, with the current
  `snapshot` unchanged for `mode:"aria"`.

**Example**
```text
ax_snapshot({ tab: 12, interactive: true, maxItems: 100 })
```

**Current implementation:** implemented in the Rowser profile in `rowse.rs`, via
`TabDriver::protocol_send` (`Accessibility.getFullAXTree`). Modes: `compact`
(default; lines `- e12 button "Save" [disabled] @x,y WxH`), `ax` (JSON
`{nodes:[{ref, backend_node_id, role, name, state, bounds?}], count,
truncated}`) and `aria` (delegates to the registered `snapshot` tool). Differences vs the
contract: **never emits `value`** — not even redacted, the value is not collected
(names truncated to 100 chars); bounds `DOM.getBoxModel` with fallback
`DOM.getContentQuads` (`includeBounds` default `true`); budgets `maxItems`
(default 200, clamp 1..1000) and `maxTokens` (default 2000, clamp 100..20000,
`maxTokens*4` chars heuristic — real tokenizer/target model: LA-P0-03 measured (`o200k` provisional; 42.88% error on AX → LA-P1-03), `maxTokens*4` continues) with
`truncated`; `output_schema` declared (LA-P0-01, `c00ac0f`): describes the JSON object of
`mode:"ax"`; `compact`/`aria` remain plain text without `structuredContent` (never become
`schema_mismatch`/error); **`within`/`diff` not implemented** and
outside the current schema. OOPIF content may be left out (main session; see
[`INTEGRATION.md`](INTEGRATION.md)).

**Measured limits (P3-11, `a269f65`; prune bench `e49b9fb`) — detail in
[`PERCEPTION.md`](PERCEPTION.md):**
- Fail-closed caps: `MAX_AX_NODES = 20_000` on the raw tree before processing and
  `MAX_AX_BYTES = 2_000_000` on the projected output **before serializing**; overflow →
  `ResourceExhausted:` + cap name, never a node/value. 5k fixture = 5007 nodes; default output
  measured 186 nodes/7,959 bytes; fake tests of 20,001 nodes and a 2 MB role.
- `prune_ax_nodes` pruning: focused never pruned; actionable role with backend id never pruned
  (even if `ignored`); `ignored` outside that is discarded; textual descendants of a value-carrying role
  discarded. Name ≤100 chars. Deterministic proptest: 2 tests/300 trees (`ax_props`).
- Bounds: `DOM.getBoxModel` per node, fallback `DOM.getContentQuads`, window of 16 concurrent
  calls; `includeBounds` default `true`.
- p95 5k nodes loopback: **375 ms** (O2, n=30, default compact+bounds) / 613 ms debug; gate budget
  500 ms O2, 1000 ms debug. Isolated prune bench in release: p50 2.87 ms/p95 9.37 ms.
- `mode:"aria"` is **byte-identical** to the current `snapshot` (real Chrome, canaries; `snapshot`
  untouched).
- OOPIF: `ax_oopif_limitation` measured a same-origin iframe **outside** the main AX
  (`snapshot`/`aria` reach it) → documented limitation; do not promise OOPIF coverage.
- Tokens: corpus of 12 real pages, median reduction **92.30%** on `o200k_base`
  (provisional target); `maxTokens` remains a `chars/4` heuristic (measured error 42.88% on AX →
  LA-P1-03 triggered). See [`PERCEPTION-TOKENS.md`](research/PERCEPTION-TOKENS.md).

---

## 5. `act`

**Mapping:** composite over `click`, `fill`, `type`, `press`, `select`, `hover`, `drag`,
`scroll`, `dialog`, `upload` — **phase 1/3** (keeps the granular ones).

**Args**
```json
{
  "tab": 12,
  "action": "click",
  "ref": "e12",
  "selector": null,
  "x": null,
  "y": null,
  "text": null,
  "key": null,
  "url": null,
  "files": [],
  "waitAfter": "auto"
}
```
- `action`: `click|dblclick|fill|type|press|select|hover|drag|scroll|dialog|upload`.
- Target by `ref` (preferred), `selector` or `x,y`; sub-action-specific parameters in the same
  object (`text` for fill/type, `key` for press, `values`/`value` for select, `to` for drag,
  `files` for upload).

**Return**
```json
{
  "ok": true,
  "action": "click",
  "target": "e12",
  "aftermath": { "urlChanged": false, "navigated": false, "dialog": null, "challenges": [] }
}
```
- Sub-action result + `aftermath` (what changed on the page); on error, preserves the granular tool's
  error.

**Errors**
- unknown `action`, missing/ambiguous target, expired ref, non-interactive element → clear error;
  lease/secret refusal propagates the inner tool's error.

**Guarantees**
- Delegates to the granular tools, inheriting guards: `fill`/`type` never carry a secret (use
  `vault_fill`); `eval`/`webmcp`/captures remain blocked with a secret on the tab; lease `write`
  gates the action on the tab.

**Example**
```text
act({ tab: 12, action: "click", ref: "e12" })
```

**Current implementation:** implemented in the Rowser profile (P3-07, `0704832`; lease gate
`48805e8`). Differences vs the original contract above (preserved as a target): the target is
**only** `ref` (`eN` from `ax_snapshot`) and/or `backend_node_id` — `selector`, loose `x`/`y`,
JS and `secret_ref` are **refused** before dispatch; no CSS derived from page
name/id. Every call rechecks `DOM.describeNode` on the backend id (TOCTOU:
detached/navigation → stale, nothing dispatched). Actions: click/dblclick/fill-setValue/
type/press-key/hover/select/scroll/focus; typed text is never echoed (only
counts) and nothing enters the tab's secret registry. `act` is in the write lease
together with `vault_fill`/`vault_totp`. Limitations: main frame (OOPIF may fail),
`aria` refs do not resolve, no hit-test, no upload/drag/dialog. Evidence:
`rowse_tools` 18 + `rowse_act_e2e` 1 (real Chrome).
**Measured round-trip (P3-10, `67d0eb5`):** `ax_roundtrip` **58/58 = 100%** ≥95% across 16 roles
(button/link/textbox/searchbox/spinbutton/slider/checkbox/radio/combobox/switch/tab/menuitem/
menuitemcheckbox/menuitemradio/option/listbox), denominator fixed by the 1st snapshot with 9
`<option>` of a closed select excluded by `no_box` and counted; initial probe 91.23%. It is a benign
loopback fixture (no SPA/re-render/navigation) — it does not promise the same rate on the real web.

---

## 5a. `screenshot{som:true}` (additional option, P3-08)

**Mapping:** not a new tool; it is a boolean `som` param (default `false`) of the existing
`screenshot` tool. Count unchanged: `browse-capture::tools()` = 11; relay 35/36 OFF and
46/47 ON unchanged.

- **Viewport PNG only**: refuses `format` jpeg/webp, `fullPage`, `clip`, `ref`/`selector`;
  incompatible with `labels`; `scale`/`path` are valid.
- Output: PNG with a numbered overlay + `som: [{n, backend_node_id, role, name, bounds}]`
  (1..N, reading order, cap 80, name ≤80 chars, viewport CSS bounds).
- **B10 first:** a revealed password refuses before capturing/reading AX (no image and no map);
  re-masked it works again.
- It is not primary perception (`snapshot`/`ax_snapshot` remain the main path).
- Limits: main frame/OOPIF, fixed cap 80, tags may overlap, up to 80 sequential bounds without
  measured p95. Evidence: 6 `som` tests (5 Chrome) + 72 lib + 91 regression. Detail in
  [`SOM.md`](SOM.md).

---

## 6. `vault_fill`

**Mapping:** direct semantic alias of `fill_secret` — **doc in phase 0**, executable dual-name
when `rowser-vault` arrives (phase 5).

**Args**
```json
{
  "tab": 12,
  "secret_ref": "vault://browser/media/password",
  "ref": "e5",
  "selector": null,
  "timeout": 10000
}
```
- Requires `secret_ref` (pattern `vault://browser/<media>/<field>`) and target `ref` (snapshot ref) or
  `selector`/`target_ref`; `force`/`timeout` optional (without exposing a value).

**Return**
```json
{ "ref": "vault://browser/media/password", "target": "e5", "filled": "[hidden: 21 characters]" }
```
- `[hidden: N characters]` is the **only** size information allowed.

**Errors**
- Ref outside the `vault://` format / origin not allowed / diverging field-hash (`fh`) /
  invalid/replayed capability / resolver unavailable → generic error (403/502), without value and without
  an oracle that distinguishes a wrong secret.

**Guarantees**
- Resolution inside the relay (adapter/OpenBao); bind `ref/origin/tab/fh`; HMAC capability v1
  single-use + replay cache; TOCTOU recheck of frame/generation at fill time; resolves 1×
  even with retry; frame origin ∈ ref origins and tab allowlist; text only in `type` of an accepted
  field; per-tab secret registry activates anti-egress guards; no reveal/log/snapshot;
  secret zeroized in the core (phase 5 reinforces with `rowser-vault`).
- Proxy/OTP secrets follow the same ref; TOTP is resolved in the `vault_totp` tool and OTP has
  crate-level `resolve_before_flare` (P5-07, [`OTP.md`](OTP.md)) — the wiring in `request_flare`
  has not been done yet; real mailbox = `handoff`.

**Example**
```text
vault_fill({ tab: 12, secret_ref: "vault://browser/media/password", selector: "#password" })
```

**Current implementation:** implemented in the Rowser profile as an **alias that delegates**:
it looks up the `fill_secret` registered in the relay and calls it with context/args intact
(same blind resolution, capability/lease/guards and output
`[hidden: N characters]`). `output_schema` mirrors `fill_secret`'s
(`browse-page`; LA-P0-01, `c00ac0f` — duplicated because the original is `pub(crate)`,
with an equality test). Without a registered `fill_secret` → clear error; no new
secret read path. The `rowser-vault` crate (`SecretValue`
zeroized; TOTP RFC 6238 with injected clock) is a relay/page dependency;
the TOTP fill is the separate `vault_totp` tool below.

### `vault_totp` (additional tool beyond the 9, in the same profile)

**Mapping:** it is not in the 9 target tools; it is the TOTP case of the Vault pillar (phase 5)
exposed as its own tool.

**Args:** identical to `fill_secret` (`tab!`, `secret_ref?`/`ref?` when
`vault://`, `target_ref?`/`selector?`, `force?`, `timeout?`).

**Return:** `{ref, target, filled: "[hidden: 6 characters]"}`.

**Differences vs `vault_fill`/`fill_secret`:** the resolved seed is decoded from
base32 and the field receives the TOTP RFC 6238 code (SHA-1, 6 digits, 30 s step) of the
current step instead of the seed. Same blind resolution, capability/lease/origin,
TOCTOU recheck and retry. Seed and code never appear in the output, errors or
logs; only the code is registered in the tab registry for scrub. Invalid seed
(not base32, empty, <128 bits) → generic error and nothing filled. Strict Base32
from `rowser-vault`: uppercase, no internal spaces.

---

## 7. `request_flare`

**Mapping:** partial to `handoff` (+ `hitl` start/frame/click); per-Raptor pause
`PausedForHuman` + single-use tunnel is **phase 4**.

**Args**
```json
{
  "tab": 12,
  "message": "Solve the captcha and click Continue",
  "timeoutSeconds": 600
}
```
- Pauses **only** the tab/Raptor that asked; blocks the call until the human finishes, it expires
  (`timeoutSeconds`, default 600) or cancels.

**Return**
```json
{ "outcome": "resumed", "resolvedAt": "2026-12-15T00:00:00Z" }
```
- `outcome`: `resumed` | `timeout` | `cancelled`; the agent resumes on the same tab. No captcha,
  code, password or frame is returned as text.

**Errors**
- nonexistent `tab` / already in another HITL session / invalid timeout → error; if the operator disconnects,
  `cancelled`/error without bringing down Pack siblings.

**Guarantees**
- Pack/Hunt siblings keep executing; ephemeral single-use tunnel with short TTL, destroyed on
  resolve/timeout; current stream in the first delivery (WebRTC/QUIC later); revealed-password
  guard (B10) prevents capture with a visible field; logs without secret/code. Granular `hitl` can
  be used as a structured fallback.

**Example**
```text
request_flare({ tab: 12, message: "Log in/complete 2FA on the site and click Continue" })
```

**Current implementation (`8304a9c`, p4-relay):** implemented in the Rowser profile. On a
**Raptor** tab it uses the native `HumanControl` lease via `FlareActor` (`run_flare`): creates a
lease, audits `opened`/`paused`, shows the in-tab card and resolves once
(`continued→resumed`, `timeout→timeout`, `cancelled/closed/released/revoked→cancelled`);
the token stays out-of-band and is discarded at the end, **never** in the result/error/audit.
A non-Raptor/extension tab uses the legacy `handoff` (explicit adapter), and without a relay it falls
back to `ctx.browser.handoff`. Return only `{outcome}` (**without `resolvedAt`** from the original
example); `timeoutSeconds` 1..3600 (default 600). The phase 4 WebRTC/QUIC transport was
**not** started. Detail in [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8.3.

---

### `human_control` (additional tool beyond the 9, in the same profile)

**Mapping:** it is not in the 9 target tools; it is the product surface of
HumanControl/Flare Handoff (phase 7, [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md))
wired to the relay in the Rowser profile. `request_flare`/`handoff` remain as
fallback.

**Args**
```json
{
  "action": "request",
  "tab": 12,
  "challenge_kind": "captcha",
  "timeoutSeconds": 60,
  "region": { "x": 0, "y": 0, "width": 320, "height": 200 }
}
```
- `action!`: `request` | `take_over` | `release` | `status` | `apply` (`apply` runs the
  factor engine: only when lease+capability+binding+quota policy proves it automatic, else a
  closed handoff reason; metadata only, no ref/code/value in the output).
- `tab` required for `request`/`take_over`; `release`/`status` accept
  `challenge_id` or `tab`.
- `raptor_id`/`origin` are optional and only **checked** against the tab
  (divergence = error; the tab is authoritative).
- `challenge_kind`: **closed** label (enum in the schema; 2026-12-16 P0): `password`,
  `username`, `sso_redirect`, `totp`, `hotp`, `recovery_code`, `passkey`,
  `security_key`, `sms_otp`, `email_otp`, `magic_link`, `push_approval`,
  `sudo_step_up`, `device_verification`, `consent`, `terms_acceptance`, `captcha`,
  `slider`, `press_hold`, `interstitial`, `secret_fill_approval`, `totp_approval`,
  `generic` (default; legacy alias `2fa` → `generic`) and `flare` (internal legacy).
  Unknown value is refused (`bad_request`); the agent declares, the engine does not infer.
- `flow_steps`: optional (1..8 kinds) — opens **one** lease/token for a multi-step
  flow; closed metadata `flow_id`/`step_index`/`step_kind`/`flow_state`
  optional in the lease/journal v2 (no seed/code/value). `flow_id` optional;
  `stepTimeoutSeconds` 1..3600 (default 600) per step.
- `timeoutSeconds`: initial capability TTL (1..300, default 60); the lease
  pause deadline belongs to the engine (default 600 s).
- `selector` + `padding` (optional; P0 2026-12-16): ties the crop to the challenge
  element (`challenge::target_crop` with DOM/AX/iframe-owner fallbacks; padding
  clamped 8–24 CSS px, default 12; follow ~300 ms; freeze between pointerdown/up;
  missing target = `stale` at the last rect, 3 misses/terminal end the stream;
  unresolvable selector refuses before opening the stream). `region` remains optional
  for a fixed CSS crop; the default is the whole viewport.
- Frame header (WS binary v1, additive): `view` (`crop`/`full`),
  `generation`, `capture_ms`, `age_ms`, `image_scale` (`min(dpr,2)` on crop),
  `stale`, `crop_source?` besides `crop`/`device_pixel_ratio`; input uses the crop
  of the last acked frame; free 2D drag and optional `coalesced`; explicit touch
  enables `Emulation.setTouchEmulationEnabled`; additive metrics/histograms in
  `StreamMetrics` (age/capture/input p95, bytes/frame, fps, coalesced/drop).
  **Counts unchanged: OFF 35/36 and ON 46/47** (no new tool).

**Return (metadata, never the token)**
```json
{
  "challenge_id": "…", "state": "paused", "raptor_id": "r-e2e-1",
  "tab_id": "12", "origin": "https://example.com", "expires_unix": 0,
  "agent_paused": true, "ws_url": "ws://127.0.0.1:PORT/",
  "view": "crop", "crop": { "x": 0, "y": 0, "width": 320, "height": 200 },
  "token_delivery": "out_of_band"
}
```
- `status` returns `{sessions, ws_url, challenges:[{…, audit:[…]}]}` with metadata-only
  audit; `release` returns the final lease (`resumed`) and
  `agent_paused:false`.

**Errors**
- A tab that is not a Raptor (extension/profile) → scope error; Raptor tab without a navigated
  http(s) origin → error; diverging `raptor_id`/`origin` → error.
- Lease already active for the session (`busy`); nonexistent/terminal `challenge_id`;
  unknown action.

**Guarantees**
- Token/capability **never** in the tool output, audit, event or error; the error's
  `Display` is generic. Out-of-band delivery (metadata webhook or
  internal panel/test hook).
- Scope per Raptor + tab + origin + challenge; the server only authenticates the
  session it registered itself; single-use token with TTL, replay cache,
  revocation and rate-limit.
- `GatedTab` refuses the agent's semantic writes during the lease (reads
  pass); the `protocol_send`/dispatch gate was closed in p4-relay and the
  driver/`check_lease` one in p4-core (see "Current implementation"; the real `execute`
  is not linked in the relay tests).
- `request`/`take_over` pause the agent; `release` resumes. Siblings do not pause.

**Example**
```text
human_control({ action: "request", tab: 12, challenge_kind: "captcha" })
→ { challenge_id, state: "paused", ws_url, … }   # token goes out-of-band
human_control({ action: "release", challenge_id })
→ { state: "resumed", agent_paused: false, … }
```

**Current implementation:** merged into the integration @ `3cc43c1` (`659309c`):
`browse-relay/src/human_control.rs` on top of the `rowser-stream` crate (StreamServer
loopback `127.0.0.1:0`, lease pause/resume, pixel crop by `register_tab_cropped`
when `region` is given). The token is **never** in the output/audit/error: delivered
out-of-band via `take_pending_token` (internal panel/test hook, single use)
or `WebhookNotifier` (metadata only). **Post-p4-core (`00ddb3e`):** `take_over` on a
`Paused` lease without a controller and with an expired capability renews the single-use token and
returns `view:"renewed"` + `token_renewed:true` (loose schema; OOB delivery; the previous
token is superseded; the pause deadline does not change). Honest limits: the `GatedTab` gate
covers the semantic surface and, **since `8304a9c` (p4-relay)**,
`protocol_send` checks the lease, dispatch refuses page tools during the pause
(minimal allowlist) and B10 is in the stream (`FrameGate`); **since `00ddb3e`
(p4-core)** `GuardedTabDriver::protocol_send`/`check_paused` and
`RelayBrowser::check_lease` close raw CDP and nested `execute`
(`nested_execute_gate`). Remaining: real `execute` not linked in the relay tests,
`foreground`/`bringToFront` outside `check_lease` (pre-existing), in-memory
state, WS/JPEG without TLS and separate token×pause TTL knobs (renewal on
demand). See [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) and
[`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8/§8.8.

---

## 8. `imprint_save`

**Mapping:** new — **phase 2**.

**Args**
```json
{
  "raptor_id": "r-7f3a",
  "tab": 12,
  "name": "site-logged-in",
  "origins": ["https://example.com"]
}
```
- Identifies the Raptor/tab; `origins` optional to scope cookies/storage (default: the Raptor's
  relevant origins); `name` is a non-secret label.

**Return**
```json
{
  "imprint_id": "imp-91",
  "name": "site-logged-in",
  "sha256": "<ciphertext hex>",
  "entries": 42,
  "bytes": 18123,
  "encrypted": true,
  "algorithm": "age"
}
```
- State encrypted at rest; disk/log receive only ciphertext + sha256/metadata. Cookies via
  `Storage.*`, localStorage via JS; IndexedDB via custom dump or dedicated profile (limitation
  documented in phase 2).

**Errors**
- nonexistent Raptor/tab, origin outside the scope, encryption/key failure → error without a state dump;
  never serializes a cookie/token in an error.

**Guarantees**
- Nothing in plaintext in the snapshot/log/result; key outside the snapshot; buffer `zeroize`;
  the snapshot belongs to the session/project that saved it (access to `imprint_id` is explicit).

**Example**
```text
imprint_save({ raptor_id: "r-7f3a", tab: 12, name: "site-logged-in" })
```

**Current implementation:** implemented in the Rowser profile, partial. Capture only on a
direct Raptor tab (extension/profile refused): cookies (`Storage.getCookies`,
fallback `Network.getAllCookies`, filter by `origins`) + local/sessionStorage
via `Runtime.evaluate`. **ChaCha20-Poly1305** encryption (not age, as in the original
example), random 12-byte nonce, AAD `{imprint_id}|{origin}|1`, `sha256`
of the ciphertext; return matches (`algorithm:"chacha20poly1305"`). Differences:
the envelope stays **in process memory** (`Mutex<HashMap>`), not on disk —
restart loses imprints; the key is `OPENCODE_BROWSER_IMPRINT_KEY` (base64, 32
bytes) or a random process-local one; **IndexedDB is not captured** — capture declares
explicit `PartialCapture` (`partial:true`) instead of a silent copy (P2-04).
With a stable env key the envelope persists atomically 0600 ciphertext-only (P2-06, `persisted:true`);
without it, only process memory (`persisted:false`). See [`IMPRINT.md`](IMPRINT.md).

---

## 9. `imprint_clone`

**Mapping:** new — **phase 2**.

**Args**
```json
{
  "imprint_id": "imp-91",
  "count": 2,
  "flank": { "timezone": "America/Sao_Paulo", "locale": "pt-BR" },
  "url": "https://example.com/account"
}
```
- `count` default 1 (Pack cap); `flank` optional per clone (or a list); `url` optional to open
  already on the target page.

**Return**
```json
{
  "imprint_id": "imp-91",
  "raptor_ids": ["r-8a", "r-8b"],
  "tabs": [21, 22]
}
```
- Raptors ready/logged in, **isolated from each other** (distinct cookies/storage after the clone).

**Errors**
- nonexistent `imprint_id`/decryption failed → generic error without state; `count` above the cap →
  validation; untrusted origin/missing authorization → refusal.

**Guarantees**
- Hydrates each isolated Raptor (own context/process); never shares a cookie jar between
  clones; respects Flank (proxy/TZ/locale/viewport) and the allowlist; secrets/tokens never leave the
  process to the model nor to logs; clone only from an explicitly named Imprint (the agent does not
  inherit another task's session).

**Example**
```text
imprint_clone({ imprint_id: "imp-91", count: 2, url: "https://example.com/account" })
```

**Current implementation:** implemented in the Rowser profile, partial. Strict lookup by
`imprint_id` **in memory** (unknown id → error before spawning; restart
loses it). Per clone: new process/profile, cookies via `Storage.setCookies`
**before** navigating, navigation to `url` or the 1st saved origin, waits for
`readyState==complete` (~10 s), storage restored after navigation and best-effort
verification. `count` default 1, clamp 1..8. Failure in any clone terminates the
call's clones. The lookup also reads the 0600 store when configured (P2-06):
a present-but-corrupt disk entry is an error, never "not found".

**New tools outside this contract:** `destroy_raptor` (implemented behind a
flag; `{raptor_id?|tab?}` → `{destroyed:true, raptor_id, tab}`; terminates the Raptor's tabs and
process via `disconnect_driver` with quit, required so processes do not leak after
`spawn_raptor`/`imprint_clone`) and `vault_totp` (above).
