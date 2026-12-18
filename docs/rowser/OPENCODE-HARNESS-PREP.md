# Rowser — OpenCode first-harness prep and universal multi-connection runbook

> **Status (2026-12-17):** preparation/runbook only. Base tree `e14f51b` (code gate
> `a0ed51e`); pilot **0.0.1** (internal `0.4.0`). Formal acceptance = operator; **§12-6 open**;
> **M3 open**; **35/36 OFF** and **46/47 ON**; protocol **v3**; no `//content`.
> **Operator requirement binding this doc (2026-12-17):** the operator will personally test the
> first testable V1 with **OpenCode as the first harness connected via API key**. Keep the
> multi-connection + universal harness logic intact; **do not hardcode or restrict Rowser to
> OpenCode or a single harness**. No data-bearing UI before gates; secrets never printed.
> **Non-claims:** this lane changed no source, protocol, config, UI, test or workflow; ran no
> live relay, live profile, browser, OpenCode install or provider API call; did not touch
> `:19988`, `opencode.json` or any secret; added no APK/mobile artifact. Canonical status stays
> in [`README.md`](README.md), [`LIMITATIONS.md`](LIMITATIONS.md) and
> [`CONSOLIDATION.md`](CONSOLIDATION.md).
>
> **F16 status note (2026-12-18).** Header above is historical (base `e14f51b`, gate
> `a0ed51e`; integration later at `0ed147d`); current integration is `rowser-integration` @
> **`dc84157`** clean with latest full gate **F16 @ `dc84157`** (F/G1/G2/DOC/G2_fallback/
> `verify_docs`/gscan 0; G2 **1483 passed / 0 failed / 2 ignored**, 139 result lines; debug
> build 0; isolated `check_adapters_local.py` 0). F16 changes: installer adapter entries for
> `opencode`/`codex`/`claude`/`gemini` now carry explicit `--tools plain` (user `--tools`
> preserved; generic adapters unchanged); the exact client-surface map replaces the
> `contains("opencode")` heuristic (`opencode`/`opencode-desktop` → `plain`, unknown →
> `execute`); generic `io.rowser/sessionID` is implemented for the Rust `browse mcp` proxy and
> accepted before legacy `ai.opencode/sessionID` (first valid wins; lease enforcement stays
> off). TS `cli/src/mcp/registry.ts` still reads legacy only. Counts **35/36 OFF**, **46/47
> ON** and protocol **v3** unchanged. Real OpenCode/provider-key run, live install and
> pairing remain operator-gated and unverified; no deploy/push.

## 1. Roles and the two API-key boundaries

| Layer | Owner | What it is | Evidence |
|---|---|---|---|
| Harness (OpenCode first; Codex/Claude/Gemini/generic MCP later) | External agent runtime | Owns model choice, **provider API key**, reasoning loop, permissions UX, session lifecycle. Rowser never provisions or embeds it. | [`research/HARNESS-PLUG-AND-PLAY-FEFO.md`](research/HARNESS-PLUG-AND-PLAY-FEFO.md):21-23,215 |
| Rowser control plane | Rowser install | Loopback HTTP/WS relay + MCP stdio proxy + CLI + Chrome extension protocol v3. No LLM SDK, no OpenCode process/server/DB dependency. | [`research/OPENCODE-DECOUPLING.md`](research/OPENCODE-DECOUPLING.md):102-113; [`ARCHITECTURE.md`](ARCHITECTURE.md):32-42 |
| Provider key (harness-owned) | OpenCode / provider config or secret store | Used only by the harness to talk to its model provider. **Never enters Rowser config, repo, relay, tool output, chat or log.** | `rust/crates/browse/src/relay.rs:227,256-275` (spawned relay gets an env allowlist, never the agent's API keys); `docs/rowser/research/HARNESS-PLUG-AND-PLAY-FEFO.md:215` |
| Rowser relay token (install-owned) | Rowser data root | One random 43-char Bearer credential per install, file mode `0600`, created on first use; every loopback HTTP API request carries it in the `Authorization: Bearer …` **header only**. Not a model key and not per-harness. | `rust/crates/browse-relay/src/secrets.rs:20-55`; `rust/crates/browse-relay/src/paths.rs:3-8,45-46`; `rust/crates/browse-relay/src/serve.rs:614-619` |

The relay token is a local loopback API credential shared by the MCP proxy and CLI clients of
that Rowser install. There is no per-harness API key, no public HTTP MCP transport and no
public API/tenancy today: MCP is **stdio only** (`rowser mcp [serve]`); the loopback REST API
is internal and authorizes by the single install Bearer token. Any remote/hosted harness or
external API audience needs a future bridge/HTTP+OAuth and the open C13/gates
(`docs/rowser/research/HARNESS-PLUG-AND-PLAY-FEFO.md:108,273`).

## 2. How external harnesses connect (mapped at `e14f51b`, read-only)

| Surface | Exact contract | Evidence |
|---|---|---|
| MCP stdio entry | `rowser mcp` / `rowser mcp serve` (newline-delimited JSON-RPC 2.0, serverInfo name `browse`); optional `--tools plain\|execute\|all` per connection. OpenCode spawns it through its config entry; any MCP-capable harness can spawn the same binary. | `rust/crates/browse/src/main.rs:116-119,187-203`; `rust/crates/browse/src/mcp.rs:1-11,77-237` |
| Protocol eras | Speaks `server/discover` modern era `2026-07-28` and legacy `initialize` negotiating `2025-11-25` → `2025-06-18` → `2025-03-26` → `2024-11-05`. | `rust/crates/browse/src/mcp.rs:25-29,130-166` |
| Relay API | Loopback `127.0.0.1:19988` default (+ fallbacks; `OPENCODE_BROWSER_PORT` pins). Routes used by the proxy: `GET /version`, `GET /instructions`, `GET /tools`, `POST /tools/call`, `POST /tools/cancel`. `/version` is the credential-free probe; all other API routes require the Bearer header (`401` otherwise). | `rust/crates/browse-relay/src/protocol.rs:50`; `rust/crates/browse-relay/src/serve.rs:586-619,657-670`; `rust/crates/browse/src/relay.rs:389-470` |
| Wire headers | `OpenCode-Browser-Client` (clientInfo name), `-Tools` (requested surface), `-Call` (per-call key), `-Session` (validated per-call session claim). Names are upstream-compatible; they are transport details, not a harness restriction. | `rust/crates/browse-core/src/lib.rs:1052-1060`; `rust/crates/browse/src/relay.rs:424-448` |
| Pairing / extension | Extension protocol **v3** (`min=3`, `version=3`), pairing context `opencode-browser-pairing-v3` (legacy `-v2` accepted). Pairing stays between relay and browser extension; the harness never receives the pairing key or relay token. | `rust/crates/browse-relay/src/protocol.rs:17-18,27`; `rust/crates/browse-relay/src/pairing.rs:19-20`; [`research/HARNESS-PLUG-AND-PLAY-FEFO.md`](research/HARNESS-PLUG-AND-PLAY-FEFO.md):93 |
| Agent adapters | Installer knows 34 agents (`--agent <name>`, e.g. `opencode`, `claude`, `codex`, `cursor`, `gemini`, …). OpenCode is first/default and has a dedicated pooled writer; all other agents share the generic config writers. `rowser install --agent none` prints a generic MCP entry. This is adapter code, not an embedded runtime. | `rust/crates/browse/src/agents.rs:15-50,279-306,745-752`; `rust/crates/browse/src/install.rs:98-122,329-345,374-405` |

### 2.1 MCP tool surfaces (profile and surface are orthogonal axes)

- Profile: `rowser` binary default = Rowser profile; `browse`/`ephemeral-browse` = legacy.
  Overrides: `--profile rowser|legacy` → `ROWSER_PROFILE` (`OPENCODE_BROWSER_PROFILE` fallback) →
  `OPENCODE_BROWSER_ROWSER_TOOLS`/`ROWSER_TOOLS` → executable name.
  `docs/rowser/QUICKSTART.md:46-68`; `docs/rowser/INTEGRATION.md:11-27`.
- Surface: `plain` = all tools except `execute`; `execute` = fixed 6
  (`execute, status, tabs, lease, job_status, job_cancel`); `all` = everything. Precedence:
  relay `OPENCODE_BROWSER_TOOLS` > `browse mcp --tools …` > client-name map.
  At base `e14f51b` the map was the heuristic `clientInfo.name` containing `opencode` → `plain`,
  otherwise `execute`; **F16 (`a22369e`)** uses the exact map `opencode`/`opencode-desktop` →
  `plain`, unknown → `execute` (no client/CLI → `all`).
  `rust/crates/browse-relay/src/surface.rs:12-57`; `docs/rowser/MCP.md:13-21`.
- OpenCode sends `clientInfo { name: "opencode" }` and therefore gets `plain` by default.
  The canonical counts are `all` Rowser **46 Labs off / 47 Labs on** and legacy **35/36**; `plain`
  Rowser count was documented as derived/not measured at base, then measured **45** (Labs off;
  derived 46−1) on the F12 release binary (§5), legacy 34 documented; canonical axes remain
  46/47 and 35/36.
- Adapter gap at base `e14f51b`/`83fea04` (closed at F16): `rowser install` wrote
  `[<entry>, "mcp"]` with no `--tools`, so non-OpenCode clients got the 6-tool `execute`
  surface unless the user added `--tools plain|all`. **F16 (`a22369e`)** writes explicit
  `--tools plain` for `opencode`/`codex`/`claude`/`gemini` (user `--tools` preserved, generic
  adapters unchanged) and doctor reports the additive `adapters` block / `adapter-surface`
  check; real harness clients remain unverified and operator-gated
  (`docs/rowser/research/HARNESS-PLUG-AND-PLAY-FEFO.md:43,289,299`).

### 2.2 Nothing limits Rowser to one harness or one connection

- The relay is agent-agnostic loopback HTTP/WS: it does not branch on which harness connects;
  the MCP proxy only forwards client name, requested surface and per-request session claim.
  `rust/crates/browse-relay/src/serve.rs:614-670`; `rust/crates/browse/src/mcp.rs:1-11`;
  `docs/rowser/research/OPENCODE-DECOUPLING.md:314-325`.
- The MCP stdio server is explicitly pooled: one process can serve several agent sessions at
  once; tabs are addressed by relay-issued ids so a call works with any tab id/group.
  `rust/crates/browse/src/mcp.rs:10-12,171-190`.
- Multiple MCP connections share the same relay tab registry: connection A opens a tab;
  connection B lists it and closes it by id. Leases coordinate one writer per tab across
  clients and fencing increments across owners.
  `rust/crates/browse/tests/mcp_protocol.rs:259-356,429-537`.
- Session ownership is per request, never sticky connection state: `_meta["ai.opencode/sessionID"]`
  is validated (`[A-Za-z0-9._:-]{1,256}`), sent only on `tools/call`, mapped to the session
  header, used only as lease owner, and never logged. Concurrent pipelined calls on one
  connection do not bleed across sessions. A non-OpenCode client can name an owner directly
  or send the `OpenCode-Browser-Session` header; a generic new session key
  (e.g. `io.rowser/sessionID`) is design-only, not implemented.
  `rust/crates/browse-core/src/lib.rs:1056-1071`; `rust/crates/browse/src/mcp.rs:128,171-190,239-243`;
  `rust/crates/browse-relay/src/serve.rs:624-632,811-845,920-972`;
  `rust/crates/browse/tests/mcp_protocol.rs:540-700,981-1102,1105-1240`;
  `docs/rowser/research/HARNESS-PLUG-AND-PLAY-FEFO.md:129-140,269-270,302`.
- The shared things are deliberate: one install-wide relay token, one relay per home/port, one
  browser profile/extension shared by the relay's tabs, and one MCP server entry per agent
  config named `browse`. Capacity remains bounded (Raptor process-per-tab; Hunt admission
  limits default max 8 tasks, concurrency 1–8, queue 0–8; measured safe ceiling 4 concurrent
  Raptors on the 2026-12-16 test host). `rust/crates/browse-relay/src/rowse.rs:3101-3136`;
  `docs/rowser/LIMITATIONS.md:22-29`.
- Existing tests proving this (static evidence at `e14f51b`, not re-run by this light lane):
  `mcp_speaks_both_eras_and_shares_tabs_across_connections` (`rust/crates/browse/tests/mcp_protocol.rs:259`),
  `lease_tool_coordinates_one_writer_per_tab_across_mcp_clients` (`:429`),
  `lease_binds_to_the_mcp_session_id_per_request` (`:540`),
  `mcp_wire_spy_shows_no_smuggled_or_sticky_session_headers` (`:981`),
  `debug_stderr_and_relay_log_carry_no_session_canaries` (`:1105`),
  `mcp_tools_list_counts_are_measured_per_surface_and_labs` (`:1324`),
  `mcp_profile_env_and_flag_overrides_are_measured_both_ways` (`:1376`),
  `cli_and_mcp_local_paths_honor_profile_defaults_flags_and_env` (`:1447`), plus auth/Bearer
  checks in `rust/crates/browse-relay/tests/ui.rs` and `rust/crates/browse/tests/doctor.rs`.

## 3. Operator runbook — first test with OpenCode as harness via API key

Non-secret setup only. Never paste, print, log, commit or screenshot a provider API key, relay
token, pairing secret or config file containing secrets; refer to **names** only. Never
`cat` a live `opencode.json`, `.env*`, `service.json` or auth file that may contain secrets.
Live relay `:19988`/profile switches, installs, pairing and any mutation remain operator gates.

1. **Harness: OpenCode installed and connected to its model provider via API key.**
   Follow OpenCode's own install/auth flow and put the provider API key only in OpenCode's
   provider config/secret store or the environment it reads (name only; never in this repo,
   Rowser config, chat, log, URL or tool args). Rowser does not read, store or forward model
   provider keys: the detached relay is spawned with an env allowlist, never the agent's API
   keys (`rust/crates/browse/src/relay.rs:227,256-275`), and the product has no LLM SDK or
   OpenCode runtime dependency (`docs/rowser/research/OPENCODE-DECOUPLING.md:102-113`).
   Do not put the provider key in the Rowser MCP entry `environment` block.
2. **Rowser binary ready (gated window).** Build/install/release per operator policy; check
   `rowser --version` (pilot internal `0.4.0`) and `rowser doctor --json` (read-only diagnosis;
   never starts/stops the relay). A live binary swap on the operator host is an operator gate;
   this prep lane installed nothing (`docs/rowser/QUICKSTART.md:26-34,46-68`).
3. **Connect Rowser to OpenCode (adapter path).** On the operator machine, run
   `rowser install --agent opencode` (no auto-install by this prep; `--no-open`/`--no-wait`
   exist per `rowser --help`). The OpenCode adapter reads the first existing global config
   among `opencode.json`, `opencode.jsonc`, `.opencode/opencode.json`,
   `.opencode/opencode.jsonc` under `$XDG_CONFIG_HOME/opencode/` (else creates
   `opencode.json`), preserves unrelated keys/user env/flags and writes one pooled entry
   `mcp.servers.browse` with `type: "local"`, `command: ["<abs rowser path>", "mcp"]`
   (existing `--tools` flags preserved; at base; **F16** installer writes
   `["<abs rowser path>", "mcp", "--tools", "plain"]` unless the user already set flags),
   `cwd` = absolute home, `pool: true`, and
   `environment.OPENCODE_BROWSER_RUNTIME = "auto-update"` (+ optional pinned
   `OPENCODE_BROWSER_PORT`). A foreign entry named `browse` is left unchanged (`Conflict`).
   `rust/crates/browse/src/setup.rs:18,44-46,135-165`; `rust/crates/browse/src/agents.rs:77-115,307-322`.
   Manual entry shape (no secrets; only needed if not using the installer; real OpenCode
   schema acceptance is unverified in this lane):
   ```json
   {
     "mcp": {
       "servers": {
         "browse": {
           "type": "local",
           "command": ["/absolute/path/to/rowser", "mcp"],
           "cwd": "/absolute/home/dir",
           "pool": true,
           "environment": { "OPENCODE_BROWSER_RUNTIME": "auto-update" }
         }
       }
     }
   }
   ```
   Add `"mcp", "--tools", "plain"` to `command` if you want the surface explicit. Only
   `--tools` may follow `mcp`; never put `--profile` there (it makes the entry look foreign);
   profile selection comes from the binary name or env (`rust/crates/browse/src/agents.rs:307-322`;
   `docs/rowser/research/HARNESS-PLUG-AND-PLAY-FEFO.md:45,112-127`).
   Universal path stays intact: other harnesses use `rowser install --agent <name>` or the
   generic `--agent none`/manual MCP entry (`rowser install --agent none` prints a generic
   `mcpServers.browse` shape), or any stdio MCP client that can run `rowser mcp serve`.
4. **Browser/extension connection (operator-owned).** Rowser's relay connects to the paired
   Chrome-family extension (protocol v3, pairing context `opencode-browser-pairing-v3`;
   `rowser pair` prints a one-time code) or Firefox BiDi (beta). Pairing/login/2FA stays
   between operator, browser and relay; the harness never sees the pairing key or relay token
   (`docs/rowser/research/HARNESS-PLUG-AND-PLAY-FEFO.md:93`; `docs/rowser/QUICKSTART.md:26-34`).
   Use the operator-approved profile/browser; do not mutate a live profile from an agent lane.
5. **Check the connection without printing secrets.** Run `rowser status --json` and
   `rowser doctor --json` (read-only; report only names/status, never file contents/tokens).
   In OpenCode, confirm the `browse` MCP server is connected and `tools/list` returns the
   `plain` surface (Rowser tools present, no `execute`). The namespace `tools.browse.*` and
   server key `browse` stay unchanged in this pilot (`docs/rowser/MCP.md:3-9,106-118`).
6. **Verify multiple harness connections (universal/multi-connection check).**
   - Open a second OpenCode session (the pooled entry with fixed `cwd`/`pool:true` serves
     several sessions) **and/or** connect a second MCP-capable harness to the same Rowser
     install (its own adapter entry or a second `rowser mcp serve` process with the same
     home/port). Both are independent connections; no relay branch knows which harness it is.
   - Tab sharing: in connection A call `tabs` (`action:"new"` or `navigate`) and note the tab
     id; in connection B `tabs` must list the same tab and can close it by id. Repeated
     `tabs new` from both creates distinct tabs in the same relay registry.
   - Surface check: OpenCode gets `plain` from its adapter-declared `--tools plain` and/or
     exact client map (`opencode`/`opencode-desktop`); a non-OpenCode connection with
     explicit `--tools plain` gets the same tool list; a non-OpenCode connection with no
     `--tools` currently gets the 6-tool `execute` surface unless its adapter entry writes
     `--tools plain|all` (at base this was the gap; F16 writes `--tools plain` for the
     priority adapters).
   - Lease coordination: A `lease {action:"acquire", tab, owner:"a"}`; B trying a different
     owner is refused naming holder and fencing; A releases; B acquires with fencing 2.
     Enforcement is opt-in (`OPENCODE_BROWSER_LEASE_ENFORCE=write|all`) and advisory by
     default (`docs/rowser/SECURITY.md:32-37`).
   - Session identity: OpenCode requests carry `_meta["ai.opencode/sessionID"]`, validated
     and applied per request only (not sticky, never logged); **F16** the Rust `browse mcp`
     proxy also accepts generic `io.rowser/sessionID` before the legacy key (first valid wins;
     lease enforcement stays off), while TS `cli/src/mcp/registry.ts` still reads legacy
     only; non-OpenCode callers can pass an explicit `owner` or direct
     `OpenCode-Browser-Session` header (`docs/rowser/research/HARNESS-PLUG-AND-PLAY-FEFO.md:129-140`).
   - Concurrency: multiple calls on one pooled connection are handled per request; multiple
     connections share the relay. Keep Hunt/Raptor concurrency inside the bounded admission
     and the host's measured capacity (4 concurrent Raptors safe on the test host; no
     >100/host claim) (`docs/rowser/LIMITATIONS.md:22-29`).
7. **Security notes (binding).**
   - Relay token: lives in the Rowser data root (`relay-token`; mode `0600`, 43 chars;
     `OPENCODE_BROWSER_HOME` roots all state for isolated use). Send it only as
     `Authorization: Bearer …` on loopback HTTP from the MCP proxy/CLI; never in URL/query
     (the query fallback was removed), chat, prompt, report, commit, log, snapshot, UI or
     env passed to unrelated tools (`rust/crates/browse-relay/src/secrets.rs:20-55`;
     `rust/crates/browse-relay/src/serve.rs:614-619`). Never print or `cat` it; if exposed,
     delete the exposure, record the fact without the value and rotate via operator action.
   - Network posture: relay binds `127.0.0.1` by default; only an explicit `hostname: "0.0.0.0"`
     in the relay config opens it. Local requests must carry a loopback/allowed `Host` header
     and non-cross-site `Sec-Fetch-Site`; non-loopback peers get `{}` 404 on API/UI routes;
     `/extension` is the only upgrade route. No public HTTP MCP transport exists; remote/
     mobile/hosted access is C13-gated (`rust/crates/browse-relay/src/origins.rs:21-28,64-74`;
     `rust/crates/browse-relay/src/serve.rs:315-320,543-580`).
   - UI: `/ui/` is the P0 static, tokenless shell; there is **no data-bearing UI**, no live
     data, no bearer/token/storage/service worker/fetch loop in the page. Do not add
     data-bearing UI before Q2/OP-5, C13, UI/UX-03, OP-6, OP-13 gates
     (`docs/rowser/CONSOLIDATION.md:53-79,87-93`; `docs/rowser/LIMITATIONS.md:31-47`).
   - Browser secrets use `vault://` refs + blind `fill_secret` (`[hidden: N characters]`);
     login/2FA/captcha/payment go to the operator via `handoff`; no bypass/solver, no secret
     in chat/log/snapshot (`docs/rowser/SECURITY.md:8-30,74-85`).

## 4. Isolated local verification helper

[`scripts/harness/check_local.py`](../../scripts/harness/check_local.py) is a
standard-library-only local check (no browser, no live config/profile, no port `19988`). It
launches an existing `rowser` binary's isolated relay with temp `OPENCODE_BROWSER_HOME`/XDG
roots, reads the temp `relay-token` without printing it, and verifies `/version` (protocol v3),
`401` for missing/wrong Bearer, one Bearer token serving concurrent harness identities
(`opencode` plain; `claude-code` with explicit `--tools plain`; `claude-code` default
`execute`), two concurrent `rowser mcp serve` stdio sessions matching the HTTP plain surface,
clean SIGTERM/port close/temp removal, Chrome 0, no added zombies and live `:19988` pid 558
untouched when present. Run:

```bash
PYTHONDONTWRITEBYTECODE=1 python3 scripts/harness/check_local.py --binary /path/to/rowser
```

It defaults `--binary` to the lane host's existing F12 release binary and refuses port `19988`;
the temp root is created under the pre-created scratch parent and removed in `finally`. Do not
run it against the live relay/profile; it never needs `opencode.json`, `.env*`, `service.json`
or Chrome.

## 5. What is verified vs not verified

**Verified statically in the tree (`e14f51b`, read-only, this lane):**
- MCP stdio entry/eras, relay routes and Bearer header-only auth, loopback/Host/Fetch-Site
  posture, protocol v3/pairing context, OpenCode config writer/entry shape, 34-agent adapter
  list, env allowlist for detached relay, per-request session header semantics and
  multi-client/multi-session tests are present at the paths cited above.
- `rowser mcp` proxy comments/tests prove pooled multi-session use, per-connection client/surface
  headers and non-sticky session claims; tests cited in §2.2 exist in the tree.

**Verified by isolated local check in this lane (existing F12 release binary; temp root,
ephemeral port, no browser/live config):**
- `/version` 200 unauthenticated: `runtime:"rust"`, `extensionProtocol {min:3, version:3}`,
  pairing present, `managed:true`; temp `relay-token` mode `600`.
- `/tools` unauthenticated → `401` (`code:"unauthorized"`); wrong Bearer → `401`.
- Tool counts with default Rowser profile/Labs off: `all` **46**, `opencode` default **45**
  (no `execute`, Rowser tools present), `claude-code` + explicit `--tools plain` **45** equal to
  OpenCode's list, `claude-code` default **6** (`execute,status,tabs,lease,job_status,job_cancel`).
- 24 concurrent authenticated `/tools` requests across 4 workers and 2 identities
  (`opencode`, `claude-code+plain`): 0 failures.
- Two concurrent `rowser mcp serve` stdio sessions (`opencode` default; `claude-code
  --tools plain`): both `initialize` as server `browse`, both `tools/list` 45 tools matching
  HTTP plain, `execute` excluded.
- Cleanup: isolated relay SIGTERM exit `0`, port closed, temp root removed; Chrome 0 before/after,
  zombies 0 before/after, live relay `:19988` pid 558 still alive.

**Not verified in this lane (do not claim):**
- Real OpenCode client E2E against Rowser: config schema acceptance for the installed
  OpenCode version, negotiated era/clientInfo name, `tools.browse.*` namespace visibility,
  pooling across real OpenCode sessions, and two real OpenCode connections sharing tabs.
- Real provider API-key connection/API call (no live key/provider network used).
- Live relay `:19988`, live `opencode.json`, real extension pairing/2FA/login, real Chrome
  extension flow, live profile; any install/update/binary swap; Windows/macOS behavior.
- Public/staging ingress/edge/TLS/auth/tenancy (C13), Railway, APK/mobile/device, data-bearing
  UI, release signing/publishing, GitHub workflow run/Actions.
- Existing Rust test suite was not re-run here (light lane, no build); results above come from
  the isolated check only.

## 6. Open gates and residuals (unchanged, never self-approved)

- Operator binding requirement: first test with OpenCode as harness via API key, preserving
  universal multi-connection logic; no data-bearing UI before gates; secrets never printed.
- Acceptance/formal §12-6/GA/M3; workflow `workflow` scope + publishing workflows; release
  signing/publishing; token rotation of the exposed local OpenCode token (operator action;
  never print/cat secret configs or values); live relay/profile/tokens/restarts; pairing/2FA;
  backups deletion; Railway cost/hard limit/mutations (OP-11); low-cost V1 provider/purchase/
  DNS/deploy.
- UI/UX gates: UI/UX-03, C13 (hostname/auth/tenancy, remote/mobile/PWA), OP-3 budget, OP-4
  assets, OP-10 copy/nav/i18n, Q2/OP-5, OP-6, OP-13; P0 `/ui/` stays static/tokenless.
- Known universal-harness follow-ups: **delivered F16 locally (`a22369e`)** — explicit
  `--tools plain` for opencode/codex/claude/gemini (user flags preserved), exact client
  surface map, generic `io.rowser/sessionID` for the Rust `browse mcp` proxy (TS registry
  still legacy-only); **still open/gated** — Streamable HTTP MCP transport only behind a C13
  gate, MCP annotations, env fallbacks/namespace decision, real-client verification window
  (`docs/rowser/research/HARNESS-PLUG-AND-PLAY-FEFO.md:289-293,299-306`).
- APK/mobile: not in this lane; Java/Gradle/SDK absent on the host; TWA/PWA conditional only
  (open questions in `docs/rowser/research/HARNESS-PLUG-AND-PLAY-FEFO.md` and mobile prep
  lane); no built APK and no data-bearing UI.
