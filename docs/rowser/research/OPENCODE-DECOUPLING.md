# OpenCode coupling inventory and decoupling map

> **Research/evidence note.** Read-only inventory taken on 2026-12-16 in lane
> `f10-decouple-inventory` of the EPHEMERAL workspace, on integration tree
> `78754c5` (branch `f10-decouple-inventory`). This note changes **no code, protocol,
> environment variable, package or deploy**; it records what is coupled today and how
> hard each coupling is to undo. Product state statements may age: the canonical docs
> are [`../README.md`](../README.md) and the ones it indexes.
>
> Context: operator directive 2026-12-16 says Rowser is a **pluggable control plane/engine**
> for external agents/models (MCP/CLI/API/adapters), with **no embedded OpenCode**; the next
> top-level directive covers consolidation and decoupling. This note is its factual seed.
>
> **Operator clarification 2026-12-16 (framing that applies to this note):** the Rowser MCP
> **remains based on the OpenCode browse fork** (`anomalyco/browse` / `rowser-mcp`). What
> changes is the **direct coupling to OpenCode as it exists today** in how individual
> products are built. In the Rowser context the MCP is **mostly consumed by agents**
> (external agents/models via MCP), with a possible future evolution to a CLI tool. So the
> note does **not** recommend dropping the fork/upstream base and does **not** recommend
> breaking protocol v3 or environment availability; it separates:
>
> - **(a) fork/upstream compatibility to keep** — `browse-*` crates, protocol v3, the
>   extension, the MCP surface;
> - **(b) direct OpenCode coupling / product assumptions to decouple** — `opencode.json`,
>   the OpenCode client surface and session metadata, embedded/daemon/DB assumptions,
>   operator dev-env paths;
> - **(c) future agent-first MCP → optional CLI evolution seams**.
>
> The same distinction is repeated in the lane report.

## 1. Scope and method

- Baseline: worktree `/tmp/opencode/f10-decouple-inventory`, branch
  `f10-decouple-inventory`, base integration HEAD `78754c5`.
- Method: `git grep -i opencode` over tracked files, then targeted `git grep -n` for each
  identifier family; every claim below cites `path:line` in this tree. Counts are file
  counts from `git grep -il` / `git grep -c`.
- Excluded: `/tmp/opencode` build scratch paths in engine scripts (development
  environment only, not product coupling), and the operator's live OpenCode deployment
  (Railway/dev host) which is outside this repository.
- No secret value is listed; only names of environment variables and packages.

## 2. Summary

| Area | Files mentioning `opencode` (case-insensitive) |
|---|---:|
| `rust/` (relay, CLI, engine, tests) | 108 |
| `cli/src/` (TypeScript CLI/MCP) | 80 |
| `cli/test/` | 56 |
| `src/` (extension: background/content/status) | 21 |
| `docs/` (canonical, research, history, release notes) | 59 |
| `scripts/` + `deploy/` + `.github/` | 17 |
| **Whole tree** | **436** |

Identifier counts:

| Family | Count | Where |
|---|---:|---|
| Distinct `OPENCODE_BROWSER_*` environment names | 78 (79 tokens incl. the `OPENCODE_BROWSER_*` wildcard in comments) | 288 files mention an `OPENCODE_*` name (environment variables or build-time globals) |
| Other `OPENCODE_*` names | 5: `OPENCODE`, `OPENCODE_BIN`, `OPENCODE_CONFIG_DIR`, `OPENCODE_CONFIG_NAMES`, `OPENCODE_SESSION_ID` | `cli/src/setup/agent-config.ts:35`, `cli/src/setup/environment.ts:113-117`, `cli/src/setup/mcp.ts:39`, `rust/crates/browse/src/setup.rs:18` |
| `ROWSER_*` aliases actually read | 3: `ROWSER_PROFILE`, `ROWSER_TOOLS`, `ROWSER_BIN` (the last is a smoke-script input, not a product env) | `rust/crates/browse-relay/src/rowse.rs:191-204`; `scripts/rowse-doctor-smoke.sh:12` |
| Relay wire HTTP headers | 4: `OpenCode-Browser-Client`, `-Tools`, `-Call`, `-Session` | `rust/crates/browse-core/src/lib.rs:1052-1058` |
| MCP `_meta` session key | 1: `ai.opencode/sessionID` | `rust/crates/browse-core/src/lib.rs:1059`, `cli/src/mcp/registry.ts:62` |
| Pairing context strings | 2: `opencode-browser-pairing-v3` (current) and `-v2` (legacy accepted) | `rust/crates/browse-relay/src/pairing.rs:19-20`, `rust/crates/browse-relay/src/protocol.rs:27`, `cli/src/relay/browser-pairing.ts:31-32`, `src/background/pairing.ts:6` |
| Extension protocol versions | version 3, minimum 3 | `rust/crates/browse-relay/src/protocol.rs:17-18` |
| npm `bin` aliases of the CLI | 4: `rowser`, `ephemeral-browse`, `opencode-browser`, `opencode-browser-cli` | `cli/package.json:8-11` |

Three findings drive the decoupling map:

1. **The product already has a pluggable core and no embedded agent.** The MCP remains a
   fork of `anomalyco/browse` (by design); the OpenCode surface on top is mostly a client
   adapter, a naming legacy and a packaging legacy (§3, §4.3, §4.8). There is no OpenCode
   server, database, LLM SDK or model call in the Rowser dependencies.
2. **The hard compatibility layer is the fork/protocol layer** (protocol v3, pairing
   strings, four headers, one `_meta` key, the `OPENCODE_BROWSER_*` env namespace, the
   upstream Chrome Web Store item, the `browse-*` crates). Renaming any of these without a
   coordinated extension/relay release breaks pairing or lease ownership (§4.1, §6).
3. **The soft layer is product identity and product assumptions**: the npm/update identity
   still says `@opencode/browse` in code while the package is `@ephemeral/rowser`, install
   assumes OpenCode first/default and writes `opencode.json`, the MCP surface is chosen by
   an `opencode` substring, the only session-owner key is `ai.opencode/sessionID`, the
   extension is called "OpenCode Browse", the installers are served from `opencode.ai`, and
   the frontend imports `@opencode/ui` (§4.3–§4.6, §4.8). These are the real decoupling
   targets; the fork base and protocol v3 are not.

## 3. Verified pluggable surfaces present today

The claim "pluggable control plane/engine for external agents" is supported by these
surfaces in this tree:

| Surface | Evidence in this tree |
|---|---|
| MCP stdio server | `rowser mcp serve` (`rust/crates/browse/src/main.rs:188`; implementation `rust/crates/browse/src/mcp.rs:77`); serverInfo name `browse` (`mcp.rs:142,159`) |
| MCP tool surfaces | `plain`, `execute`, `all` (`rust/crates/browse-relay/src/surface.rs:22-32`); 35/36 tools on legacy and 46/47 on Rowser profile (`docs/rowser/MCP.md:5`) |
| CLI | `rowser serve`, `mcp`, `status`, `doctor`, `pair`, `install`, `update`, `tools` (`rust/crates/browse/src/main.rs:50-68,187-202`) |
| HTTP/WS relay | loopback `127.0.0.1:19988` by default, fallback 19990–19997 (`rust/crates/browse-relay/src/serve.rs:315-320,324-340`; `protocol.rs:50-52`); `0.0.0.0` only when `relay.json` hostname explicitly says so (`serve.rs:316-319`) |
| Extension protocol | v3 (`rust/crates/browse-relay/src/protocol.rs:17-18`), parity-checked against `src/agent-relay/protocol.ts` (`scripts/release-check.ts:49-89`) |
| Engine adapters | `BrowserDriver`/`TabDriver`/`CaptureDriver` (CDP + BiDi), `trait Engine` with `CdpEngine`/`ContentEngine` over a separate host process (`docs/rowser/ARCHITECTURE.md:1` area; `research/CEF-RUNTIME-SPIKE.md`) |
| External agent adapters | ~20 agents in one list, OpenCode first: `opencode`, `claude`, `cursor`, `codex`, `vscode`, `windsurf`, … (`rust/crates/browse/src/agents.rs:15-30`); install writes MCP entries per agent schema (`agents.rs:282-285`) |
| Generic agent docs | [`../MCP.md`](../MCP.md) §1, [`../INTEGRATION.md`](../INTEGRATION.md), [`../QUICKSTART.md`](../QUICKSTART.md) §5 (tool-call example, no OpenCode-only step) |

### 3.1 No LLM SDK, embedded agent or OpenCode runtime dependency

| Check | Result |
|---|---|
| Rust dependencies | `rust/Cargo.toml` workspace deps are `anyhow`, `async-trait`, `base64`, `serde`, `serde_json`, `thiserror`, `tokio` plus local crates; no `openai`/`anthropic`/`genai`/`rig`/LLM crate in `rust/Cargo.lock` (`git grep -i 'openai\|anthropic\|genai\|rig-core\|llm' rust/Cargo.lock` = no match) |
| CLI npm dependencies | `acorn`, `pixelmatch`, `patchright-core`, `pngjs`, `ws` (`cli/package.json:22-28`); no AI SDK |
| OpenCode runtime | No process is spawned from an `opencode` binary; it is only *detected* at install time (`cli/src/setup/environment.ts:113-117`, `rust/crates/browse/src/install.rs:343`) to write that agent's MCP config |
| Frontend UI kit | The extension status/settings pages import `@opencode/ui` (`package.json:30`; `src/status/settings.tsx:9-15`, `src/status/onboarding.tsx:8-12`) and transitively `@opencode/util` (`bun.lock:130-132`). This is a component library, not an agent runtime, but it is a real dependency on OpenCode's npm scope |

What runs today in the operator environment (OpenCode on Railway/dev host, OpenBao,
panel, Postgres) is **outside** Rowser: the relay is a plain loopback HTTP/WS service
that any MCP/CLI/HTTP client can drive.

## 4. Coupling inventory

### 4.1 Wire protocol, pairing and session metadata

| Identifier | Code sites | Why it is coupled |
|---|---|---|
| `opencode-browser-pairing-v3` | `rust/crates/browse-relay/src/pairing.rs:19`, `protocol.rs:27`; CLI `cli/src/relay/browser-pairing.ts:32`; extension `src/background/pairing.ts:6` | Pairing derives a key from this context string on both sides: changing it on one side breaks pairing for every browser/relay pair. `-v2` is still accepted (`pairing.rs:20`, `browser-pairing.ts:31`). |
| Extension protocol 3 / min 3 | `rust/crates/browse-relay/src/protocol.rs:17-18`; extension side `src/agent-relay/protocol.ts:1-2` | Handshake rejects mismatched versions (`protocol.rs:108-128`); the parity check keeps TS and Rust in sync (`scripts/release-check.ts:62-89`). |
| `OpenCode-Browser-Client`, `-Tools`, `-Call`, `-Session` | `rust/crates/browse-core/src/lib.rs:1052-1058`; sent in `rust/crates/browse/src/relay.rs:435-436`; read in `rust/crates/browse-relay/src/serve.rs:599-612,791-844` | Internal HTTP contract between MCP proxy and relay; a rename needs both sides in one release. |
| `ai.opencode/sessionID` | `rust/crates/browse-core/src/lib.rs:1059`; `cli/src/mcp/registry.ts:62`; docs `docs/federation-v1.md:44-57`, `docs/scope-v1.md:262`, `docs/rowser/SECURITY.md:35` | De-facto OpenCode MCP `_meta` key; it is how an OpenCode agent's session becomes the lease owner. Other MCP clients simply do not send it. |
| Ports `19988` + `19990–19997` | `rust/crates/browse-relay/src/protocol.rs:50-52`; state dirs and relay.json keyed by port (`cli/src/relay/port.ts:3,29`) | Extension and CLI discover each other by these ports; changing defaults strands existing installs. |
| Chrome Web Store ids | `PUBLIC_STORE_ID` `mfnicocicmmlkpjnaffgihfjhdgjkdjg` (`rust/crates/browse-relay/src/protocol.rs:49`), `UNPACKED_EXTENSION_ID` (`protocol.rs:48`) | Install sends a pairing code to this extension id; the manifest `key` (`public/manifest.json:7`) fixes the unpacked id. A different store item is a migration, not a rename. |
| Pairing key / extension storage | `public/manifest.json:29-39` (`storage`, `debugger`, `tabs`…); `src/background/pairing.ts` | The browser keeps the relay key; pairing is proof-of-possession. |

### 4.2 Environment variables

- **78 distinct `OPENCODE_BROWSER_*` names** appear in the tree (288 files mention an
  `OPENCODE_*` name). Representative
  families: home/port (`OPENCODE_BROWSER_HOME`, `_PORT`), Chrome launch
  (`_CHROME`, `_CHROME_NO_SANDBOX`), profile/tool surface (`_PROFILE`, `_TOOLS`,
  `_ROWSER_TOOLS`), admittance (`_HUNT_MAX_RAPTORS`, `_MAX_INFLIGHT`, `_MAX_QUEUE`),
  secrets (`_SECRET_RESOLVER_URL`, `_TOKEN`, `_CAPABILITY`, `_CAPABILITY_MINT_URL`,
  `_IMPRINT_KEY`), update (`_AUTO_UPDATE`, `_UPDATE_CHECK`, `_RELEASE_SERVICE`,
  `_NPM_REGISTRY`), guardrails (`_ALLOW_ALL_COOKIES`, `_ALLOW_FOREGROUND`,
  `_ALLOW_ALL_STORAGE`, `_ALLOW_FILE_URLS`, `_LEASE_ENFORCE`).
- **Only 3 `ROWSER_*` aliases exist** and only for profile/tools: `ROWSER_PROFILE` and
  `ROWSER_TOOLS` are read as an alternative to `OPENCODE_BROWSER_PROFILE` /
  `OPENCODE_BROWSER_ROWSER_TOOLS` (`rust/crates/browse-relay/src/rowse.rs:191-204`).
  Every other setting is `OPENCODE_BROWSER_*` only.
- Deploy artifacts use the `OPENCODE_BROWSER_*` names: `deploy/rowser.env.example:11-29`,
  `deploy/systemd/rowser.service:9`, `deploy/docker/compose.yaml:15-18`.
- The extension settings UI shows the variable names to users: `src/status/settings.tsx:167,207,258`.
- Docs: `README.md:58-62`, `docs/rowser/QUICKSTART.md:35`, `docs/rowser/MCP.md:19,107-108`,
  `docs/rowser/INTEGRATION.md:41-47`, `docs/rowser/ARCHITECTURE.md:48`.

### 4.3 MCP client naming and surfaces

- `rust/crates/browse-relay/src/surface.rs:1-5` documents the rule: OpenCode composes
  plain tools in its own code mode; other clients get `execute` plus `status`, `tabs`.
  The decision is `client.to_ascii_lowercase().contains("opencode")` at
  `surface.rs:46-47` (OpenCode sends `clientInfo { name: "opencode" }`).
- The MCP server key stays `browse` and the tool namespace is `tools.browse.*`
  (`docs/rowser/MCP.md:7`; `rust/crates/browse/src/mcp.rs:142`).
- The `plain` surface is documented as "OpenCode (default)" (`docs/rowser/MCP.md:16`;
  `README.md:35`).
- `browse mcp --tools plain|execute|all` and `OPENCODE_BROWSER_TOOLS` override the
  heuristic (`rust/crates/browse/src/mcp.rs:55-71`; `surface.rs:36-44`).
- Measured counts: 35/36 legacy OFF/ON, 46/47 Rowser OFF/ON
  (`rust/crates/browse/tests/mcp_protocol.rs` via the gate; `docs/rowser/MCP.md:5`).

### 4.4 Extension identity and store metadata

| Item | Evidence |
|---|---|
| Manifest name `"OpenCode Browse"` | `public/manifest.json:3` |
| Toolbar title `"OpenCode Browse · Click to let agents use this tab"` | `public/manifest.json:15`; `src/background/index.ts:102` |
| Native messaging host `ai.opencode.browser` (legacy cleanup) | `cli/src/setup/environment.ts:36`; registry check `cli/test/uninstall.test.ts:12` |
| Legacy MCP name `opencode-browser` | `cli/src/setup/environment.ts:35`; `rust/crates/browse/src/setup.rs:17` |
| Legacy plugin file `opencode-browser.ts` | `cli/src/setup/environment.ts:65` |
| Extension internal ids | relay alarm `opencode-browser-relay` (`src/background/agent-relay/wire.ts:49`), tab cleanup alarm (`src/background/tab-cleanup.ts:17`), handoff/toolbar/debugging-bar prefixes (`src/background/handoff-notice.ts:18`, `toolbar-notice.ts:9`, `debugging-bar-notice.ts:12`), page-status global (`src/content/page-status.ts:19,30-31`), status port `opencode-browser.status` (`src/shared/protocol.ts:260`) |
| Store listing / privacy text naming OpenCode | `store/listing.md:15,23-24,48`; `store/privacy-policy.md:5,11,15-16,18,22` |
| Frontend design system | `@opencode/ui` (`package.json:30`), used by `src/status/*.tsx`, styled on top of it (`src/status/pages.css:1-7`, `settings.css:2,181`) |

These internal extension ids are not an external protocol: both extension pages and the
service worker ship together, so they can be renamed in one extension release (tests
pin some of them).

### 4.5 CLI, npm packaging and update channel

| Item | Evidence | State |
|---|---|---|
| Package name | `cli/package.json:2` `@ephemeral/rowser` | Correct/Rowser-branded |
| Package name in code | `cli/src/setup/environment.ts:32` `PACKAGE = "@opencode/browse"`; `cli/src/update/auto-update.ts:32` `PACKAGE_NAME = "@opencode/browse"`; `cli/script/compile.ts:116` `@opencode/<target>`; `cli/src/paths.ts:94-96` platform package | **Stale**: points the updater/installer at the upstream package |
| Lockfile workspace name | `cli/bun.lock:6` `"name": "@opencode/browse"` | Stale vs `cli/package.json:2` |
| `bin` aliases | `cli/package.json:8-11` (`rowser`, `ephemeral-browse`, `opencode-browser`, `opencode-browser-cli`) | Compatibility; `opencode-browser*` are legacy names |
| Release service | `cli/src/paths.ts:269-270` `https://anoma.ly/release` (Anomaly's service); override `OPENCODE_BROWSER_RELEASE_SERVICE` (`rust/crates/browse/src/update.rs:230`) | External Anomaly infrastructure |
| Homepage | `package.json:35` and `cli/package.json` `https://rowser.ephemeral.co` | Already Rowser-branded |
| CLI command text | `cli/src/paths.ts:216-227` prints `npx @opencode/browse`; `README.md:49`; `src/shared/protocol.ts:126,163-164` | Stale user-facing text |

### 4.6 Installer and hosted scripts

- `install:4` says it is served at `https://opencode.ai/browse/install`; `install.ps1:3`
  the same for `.ps1`; `src/status/install.ts:3-5` prints those URLs and
  `npx @opencode/browse install`. The canary bootstrap curls the same URL
  (`stress/canary/bootstrap.sh:6`).
- The installer downloads `@opencode/browse-<target>` tarballs (`install:263-264`;
  `install.ps1:143-144`) and honours `OPENCODE_BROWSER_RELEASE_SERVICE` (`install:423-427`;
  `install.ps1:173-175`).
- `rust/crates/browse/src/install.rs` can install itself and also writes agent configs.

### 4.7 Deploy, CI and release scripts

- `deploy/rowser.env.example:11-29`, `deploy/systemd/rowser.service:9`,
  `deploy/docker/compose.yaml:12,15-18` (binary path `${ROWSER_BIN:-…}`);
  `deploy/README.md:32,36,40,46,58`.
- `.github/release/*.sh` are upstream-derived and still publish/expect `@opencode/browse`,
  `opencode-browse-*` tarballs and `anomalyco/browse` (`RELEASING.md:73-77`;
  `.github/release/publish-npm.sh:3-4,44-54`, `plan-release.sh:104`,
  `publish-github-release.sh:26`, `publish-release-service.sh:12`, `publish-cws.sh:46,73-92`).
- `.github/ISSUE_TEMPLATE/config.yml:4,7` links to `github.com/anomalyco/browse`.
- `.github/workflows/*.yml` contain **no** `opencode` mention after the A2 fix
  (`docs/rowser/V1-BACKLOG.md:15`).
- `scripts/release-check.ts:49-89` enforces extension/Rust protocol parity;
  `:111-118` compares the built-in store id with `OPENCODE_BROWSER_STORE_ID`.
- `scripts/check-artifacts.ts:185` requires the four `bin` names; `:29-33,218-221`
  uses the `OPENCODE_BROWSER_*` test envs.
- `scripts/rowse-doctor-smoke.sh:9-20` takes `ROWSER_BIN` and sets
  `OPENCODE_BROWSER_HOME/PORT/...`.

### 4.8 Agent setup adapters (external agents, not embedded runtime)

OpenCode is one of ~20 agents, but it is privileged in the setup code:

- First in the agent list: `rust/crates/browse/src/agents.rs:15-17`.
- Default when nothing identifies the caller: `rust/crates/browse/src/install.rs:116-122`
  ("OpenCode stays the default"); OpenCode is even prepended in the interactive picker
  (`install.rs:121-126`; `cli/src/setup/agent-picker.ts:62,68`).
- Runtime detection of the agent environment: `cli/src/setup/agent-config.ts:35`
  (`OPENCODE=1` or `OPENCODE_SESSION_ID`).
- OpenCode config is handled by a dedicated writer rather than the generic agent edit:
  `rust/crates/browse/src/setup.rs:135` `configure_opencode`; `cli/src/setup/mcp.ts:130-153`
  (pooled local server, absolute home `cwd`, `OPENCODE_BROWSER_RUNTIME` env).
- OpenCode config names: `cli/src/setup/mcp.ts:39`, `rust/crates/browse/src/setup.rs:18`.

This is adapter code for a client, comparable to the Claude/Cursor/Codex writers; no
OpenCode process is required by the relay or MCP server.

### 4.9 Docs, history, tests and baselines

- Canonical docs: `docs/rowser/ARCHITECTURE.md:48,407`, `MCP.md:7,16`,
  `INTEGRATION.md:6-8,19-21`, `QUICKSTART.md:35,59-62`, `SECURITY.md:35`,
  `LIMITATIONS.md:27,38,68`, `V1-BACKLOG.md:15,21,30,46-56`, `ROADMAP.md:50,190`.
- Older docs outside `docs/rowser/`: `docs/federation-v1.md:44-57`,
  `docs/scope-v1.md:262`, `docs/release-notes-ephemeral-v1.md:282`,
  `docs/limits-stress.md` (9 mentions).
- History (kept as written): `docs/rowser/history/{ARCHITECTURE-LOG,INTEGRATION-LOG,ROADMAP-LOG,V1-CONSOLIDATION}.md` (9 mentions total).
- Changelog (historical): 7 files (`changelog/0.0.4.md` … `0.1.5.md`).
- Tests pinning identifiers (must change with the code): `cli/test/mcp-callers.test.ts:24`
  (`ai.opencode/sessionID`), `cli/test/relay.integration.test.ts:53` (pairing v3),
  `rust/crates/browse/tests/doctor.rs:13` (pairing v3 in relay JSON),
  `cli/test/auto-update.test.ts` (81 mentions, `@opencode/browse`), `cli/test/migration.test.ts`
  (29), `cli/test/relay-port.test.ts` (54), `rust/crates/browse/tests/package_update.rs` (40),
  `rust/crates/browse/tests/mcp_protocol.rs` (58).
- Baseline capture: `baseline/tools-list.json:50-64` records `OPENCODE_BROWSER_*` env and
  `clientInfo.name=opencode`.

## 5. Classification (operator framing, 2026-12-16)

The primary split is the operator's: **(a) fork/upstream compatibility to keep**, **(b) direct
OpenCode coupling / product assumptions to decouple**, **(c) future agent-first MCP →
optional CLI evolution seams**. The secondary "comments and docs only" bucket is noted at
the end.

### (a) Fork/upstream compatibility to keep (do not drop or break)

The MCP remains based on the OpenCode browse fork (`anomalyco/browse` → `rowser-mcp`).
Keep, with no rename unless a coordinated migration says otherwise:

1. `browse-*` Rust crate names and module layout (kept explicitly to preserve upstream
   merges: `README.md:20`, `RELEASING.md:21`).
2. Extension protocol `version = min = 3` and the handshake compatibility window
   (`rust/crates/browse-relay/src/protocol.rs:17-18`).
3. Pairing contexts `opencode-browser-pairing-v3` (and `-v2` accepted)
   (`rust/crates/browse-relay/src/pairing.rs:19-20`).
4. Headers `OpenCode-Browser-Client/-Tools/-Call/-Session` and the MCP `_meta` key
   `ai.opencode/sessionID` **as an accepted input** (`rust/crates/browse-core/src/lib.rs:1052-1059`).
5. The `OPENCODE_BROWSER_*` environment namespace as read by relay/CLI/extension and used
   by deploy units, docs and tests (78 names). Additive aliases only.
6. The extension, its manifest `key`, the Chrome Web Store ids and the default relay port
   `19988` + fallbacks 19990–19997.
7. The MCP surface and server key `browse` (`docs/rowser/MCP.md:7`), with the measured
   counts 35/36 legacy and 46/47 Rowser preserved.
8. `opencode-browser*` `bin` aliases, the legacy shim/native host identifiers and the old
   data root for one migration window.
9. MIT upstream attribution in `LICENSE:3` and `NOTICE:9-14,26,34` (legal).

**Do not** in this decoupling: rename the `browse-*` crates, bump or remove protocol v3,
delete `OPENCODE_BROWSER_*` reads, change pairing strings, or drop the fork.

### (b) Direct OpenCode coupling / product assumptions to decouple

These assume OpenCode is the host, the owner or the default; they are not the fork base:

| Assumption | Evidence | Decoupling direction |
|---|---|---|
| `opencode.json` is the primary agent config: dedicated writer, config-name list, install default | `rust/crates/browse/src/setup.rs:18,43-46,135`; `cli/src/setup/mcp.ts:39,130-153`; `install.rs:116-122`; `cli/src/setup/agent-config.ts:35,63` | Treat it as one adapter among ~20; no implicit default when the caller is unknown |
| OpenCode client gets the `plain` surface by name substring | `rust/crates/browse-relay/src/surface.rs:46-47`; `docs/rowser/MCP.md:16` | Explicit client mapping or `--tools`; keep current behavior as the default until cut |
| `ai.opencode/sessionID` is the only session-owner mechanism | `rust/crates/browse-core/src/lib.rs:1059`; `cli/src/mcp/registry.ts:62` | Keep accepting it unchanged; add a generic client-provided session path for non-OpenCode agents |
| Embedded/daemon/DB assumptions | Product has none: no OpenCode process spawned, no LLM SDK, no OpenCode server/DB in deps (§3.1). Docs/dev env still describe OpenCode daemon/DB as the environment (`docs/rowser/LIMITATIONS.md:106-110`; `docs/rowser/V1-BACKLOG.md:46-56`) | Keep dev-env docs clearly separated from the product; never make the product depend on them |
| Operator dev-env paths and binary detection | `/tmp/opencode` in engine scripts and docs; `opencode` detected on PATH (`cli/src/setup/environment.ts:113-117`; `rust/crates/browse/src/install.rs:343`) | Namespaced scratch dirs and explicit `--agent`/`--opencode` flags instead of implicit PATH detection |
| npm/update identity is `@opencode/browse` while the package is `@ephemeral/rowser` | `cli/src/setup/environment.ts:32`; `cli/src/update/auto-update.ts:32`; `cli/script/compile.ts:116`; `cli/bun.lock:6`; `cli/package.json:2` | Point the updater/installer at the Rowser package, with a legacy read for one window |
| Installer scripts hosted at `opencode.ai/browse/install` | `install:4`; `install.ps1:3`; `src/status/install.ts:3-5`; `stress/canary/bootstrap.sh:6` | Self-host or redirect under a Rowser domain |
| Frontend imports `@opencode/ui` (and transitive `@opencode/util`) | `package.json:30`; `src/status/*.tsx`; `bun.lock:130-132` | Vendor or replace with Rowser-owned components |
| Extension display name "OpenCode Browse" and toolbar title | `public/manifest.json:3,15`; `src/background/index.ts:102` | Rename in the same store item, user-visible only |
| Internal extension ids `opencode-browser-*` | `src/background/agent-relay/wire.ts:49`; `src/background/tab-cleanup.ts:17`; `src/background/handoff-notice.ts:18`; `src/background/toolbar-notice.ts:9`; `src/background/debugging-bar-notice.ts:12`; `src/shared/protocol.ts:260` | One extension release, tests updated together |
| Release scripts and links to `@opencode/browse` / `anomalyco/browse` | `.github/release/*.sh`; `.github/ISSUE_TEMPLATE/config.yml:4,7`; `RELEASING.md:73-77` | Retire or retarget; they are documented as not runnable |
| Update channel is Anomaly's release service | `cli/src/paths.ts:269-270`; `rust/crates/browse/src/update.rs:230` | Decide `anoma.ly` vs self-hosted; keep the env override |

### (c) Future agent-first MCP → optional CLI evolution seams

Current reality: MCP is the primary external surface and the CLI is a first-class client
of the same relay. The operator's direction is "mostly consumed by agents via MCP, with a
possible future evolution to a CLI tool". Seams to preserve:

1. **MCP stdio entry is the stable contract**: `rowser mcp serve` (`rust/crates/browse/src/main.rs:188`; `mcp.rs:77`) must stay usable with no CLI state and no TUI.
2. **Every CLI command should be a client of the same relay**, not a private path: `serve`, `status`, `doctor`, tools already go through the relay (`rust/crates/browse/src/relay.rs`, `serve.rs`).
3. **Surfaces stay explicit and client-driven**: `plain` (code-mode clients), `execute` (clients without code mode), `all` (CLI/health), plus `--tools` (`rust/crates/browse-relay/src/surface.rs:22-44`).
4. **Tool contracts are agent-first**: JSON Schemas and `outputSchema`, structured content where declared, no CLI-only formatting assumptions (`rust/crates/browse-relay/src/serve.rs:1176` area; `docs/rowser/MCP.md`).
5. **Session identity is generic underneath**: keep accepting `ai.opencode/sessionID`, but a non-OpenCode agent must be able to name its session (header/tool parameter) without the OpenCode key.
6. **The relay is agent-agnostic**: loopback HTTP/WS, extension pairing and browser control do not know which agent connects (`rust/crates/browse-relay/src/serve.rs:315-340`).
7. **The CLI is optional, not removed**: keep it working while the MCP path grows; no new tool should require the CLI.

### Secondary: comments and docs only

Everything that only mentions OpenCode in prose or historical text: the 59 files under
`docs/` (canonical, research, history, release notes), 7 changelog files, `README.md`,
`RELEASING.md`, `NOTICE`/`LICENSE`, stress and engine READMEs, and the inline comments in
Rust/TS that explain upstream origin or the OpenCode client behavior. These carry no
runtime coupling and can be updated at will.

## 6. Prioritized decoupling map

### P0 — fork/upstream invariants (a): keep exactly as they are

1. **Protocol v3 bundle** (version, pairing strings, headers, `_meta` key): any change needs
   a version bump with a min/max window, extension-first rollout and rollback. No
   recommendation to break the default now.
2. **`OPENCODE_BROWSER_*` reads**: keep every name working; aliases are additive only.
3. **Extension/store identity**: keep the manifest `key`, the store item and the unpacked
   id; a display-name change is cosmetic, a key/id change is a re-pairing migration.
4. **MCP server key `browse` and `tools.browse.*` namespace**: renaming is "a coordinated
   cut after the swap" (`docs/rowser/MCP.md:7`). Keep for now.
5. **`browse-*` crates and upstream merge layout**: keep (`README.md:20`; `RELEASING.md:21`).
6. **Tests that pin strings**: any rename must update `cli/test/*` and
   `rust/crates/browse/tests/*` in the same commit or the gate goes red.

### P1 — decouple direct OpenCode coupling (b), in compatible stages

Each step keeps the old read/write for one migration window:

1. **npm/update identity**: make the updater/installer resolve `@ephemeral/rowser` with a
   legacy fallback for `@opencode/browse`; regenerate `cli/bun.lock` (today the updater can
   install the upstream package instead of Rowser).
2. **Env aliases**: read `ROWSER_*` first where an alias exists (`PROFILE`, `TOOLS`) and
   add aliases incrementally for high-traffic names (`HOME`, `PORT`, `CHROME`, hunt limits,
   resolver), always falling back to `OPENCODE_BROWSER_*`, with a docs table.
3. **Agent setup neutrality**: no implicit OpenCode default when the caller is unknown;
   keep `opencode.json` as one adapter (`--agent opencode` still works).
4. **Explicit MCP surface mapping**: named clients or `--tools`, instead of the
   `contains("opencode")` heuristic; preserve today's behavior as default until cut.
5. **Generic session identity**: keep `ai.opencode/sessionID` accepted; add a
   client-provided session id path for other agents.
6. **Internal extension ids**: rename `opencode-browser-*` alarms/prefixes/status port,
   `opencode-browser-execute` process name, `opencode-browser-files-` temp prefix and
   `opencode-browser-cli/*` service tags in one extension/CLI release with tests.
7. **Installer hosting**: keep `opencode.ai/browse/install` working via redirect, or
   publish the same script under a Rowser-controlled domain.
8. **Frontend**: vendor or replace `@opencode/ui` if the status pages should not depend on
   OpenCode's npm scope.
9. **Update channel**: decide `anoma.ly` vs a self-hosted release service.
10. **Display text**: extension name/toolbar, store listing and privacy policy.

### P2 — agent-first seams (c) plus documentation/package cleanup

1. Strengthen the seams in §5(c): explicit surfaces, generic session id, CLI as a pure
   relay client, MCP-first tool contracts, no CLI-only requirement for new tools.
2. Update canonical docs, README and RELEASING to the Rowser names; keep history and
   changelog as written.
3. Retire or retarget upstream-derived release scripts and issue-template links
   (`anomalyco/browse`).
4. Do not touch `LICENSE`/`NOTICE` attribution.

## 7. Railway kept note and operator gates

Per operator directive 2026-12-16, **Railway remains for now as the development/operator
environment** (OpenCode, browser, panel, OpenBackup etc). It is **not** part of the
product V1 low-cost cost: product V1 target is the **pluggable single-host P0** described
in [`RESEARCH-INFRA-HOSTING.md`](RESEARCH-INFRA-HOSTING.md) §14 and
[`LOW-COST-V1.md`](LOW-COST-V1.md) (one x86_64 host, relay/engine co-located, external
agent via MCP/CLI, ≈ €6–20/month). This lane made **no Railway mutation**.

Pending operations that remain operator gates (from the Phase 9 handoff; unchanged here):

- Railway cost: estimated $39.85 > hard $30 / soft $15 exceeded — raise hard cap, sleep
  serverless bridges or reduce memory.
- `opencode-data` volume at 93.8% (4689.3/5000 MB) — prune only via the guarded script
  outside the backup burst.
- Live OpenCode DB VACUUM (~167 MB recoverable) — needs a consistent backup + restore
  test + no-lane window.
- Receiver retention 2500 → 48 after verifying Drive.
- Healthchecks R5 (ordering in the report; deploy in a window with rollback).
- Deploy of the hardening branch `69dcb84` in a window with rollback.
- OpenBao audit rotation/HUP in a window; `browser/github/totp_secret` recovery-code
  replacement via the panel.
- GitHub `workflow` scope (`gh auth refresh -s workflow`) before publishing
  `.github/workflows/{ci,perf,release}.yml`.
- Product decisions D2/D3/D5/D6/D7/D8, formal acceptance, §12-6 and GA.

## 8. Open questions for the operator's next directive

1. **Store identity**: does Rowser keep shipping through the upstream Chrome Web Store item
   (`PUBLIC_STORE_ID`), or will it get its own item and a re-pairing migration? (This note
   assumes keep for V1.)
2. **Env namespace**: alias-first (`ROWSER_*` canonical, `OPENCODE_BROWSER_*` legacy) or
   keep the current namespace indefinitely? How long is the alias window? (No break.)
3. **Package identity**: confirm `@ephemeral/rowser` as the one npm identity and whether
   the `@opencode/browse` legacy read should stay for one release.
4. **MCP naming**: keep the `browse` server key and `tools.browse.*` namespace for V1 (the
   note's assumption), and only revisit a coordinated cut after the swap? Is
   `opencode-browser` still needed as a `bin` alias?
5. **Frontend**: is `@opencode/ui` acceptable as a dependency, or should the status pages
   move to Rowser-owned components?
6. **Update channel**: Anomaly's release service (`anoma.ly`) vs a self-hosted one; who
   hosts the installer scripts after decoupling?
7. **Agent adapter priority**: should OpenCode stay first-class and default, or become one
   adapter among equals (Claude Code, Codex, Cursor, generic MCP)?
8. **GitHub identity**: which repos are canonical (`ephemeral-co/rowser`,
   `ephemeral-co/rowser-mcp`, `campanafernando/*`, the `anomalyco/browse` fork)?
9. **Extension name**: when does "OpenCode Browse" become "Rowser" in the manifest and
   toolbar, and does that need a store review window?
10. **Agent-first evolution**: is the target "MCP only, CLI optional" or "MCP primary, CLI
    kept first-class"? Which CLI commands must stay guaranteed while the MCP path grows?
11. **Protocol**: confirm v3 frozen for the V1 pilot; any future change follows the
    min/max compatibility window and extension-first rollout (no break now).

## 9. Evidence commands

```sh
cd /tmp/opencode/f10-decouple-inventory
git grep -il opencode | wc -l                     # 436 files
git grep -il opencode -- rust | wc -l             # 108
git grep -il opencode -- cli/src | wc -l          # 80
git grep -il opencode -- cli/test | wc -l         # 56
git grep -il opencode -- src | wc -l              # 21
git grep -il opencode -- docs | wc -l             # 59
git grep -il opencode -- scripts deploy .github | wc -l  # 17
git grep -n 'opencode-browser-pairing'            # pairing strings
git grep -n 'ai\.opencode'                        # session meta key
git grep -n 'OPENCODE_BROWSER_' | wc -l           # env name sites
git grep -n '\bROWSER_PROFILE\b\|\bROWSER_TOOLS\b' # the only Rowser aliases
git grep -n 'EXTENSION_PROTOCOL_VERSION' rust/crates/browse-relay/src/protocol.rs
```

Counts are from this tree at `78754c5`; re-run them after any rename lane and update the
table rather than editing history.
