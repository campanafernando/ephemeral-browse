# Rowser — Harness adapters, FEFO ops and next hardening (Topics 8–9)

> **Status (2026-12-17):** consolidation and prioritization note only. Base tree **`83fea04`**;
> isolated code gate GREEN **1460 passed / 0 failed / 2 ignored**; pilot **0.0.1** (internal
> `0.4.0`). **§12-6 open**; **M3 open**; no GA; formal acceptance = operator; `//content` not
> built; protocol **v3**; **35/36 OFF** (legacy Labs off/on) and **46/47 ON** (Rowser Labs
> off/on); `/ui/` is the static, tokenless P0 shell and no data-bearing UI exists or may be added
> before gates; measured safe concurrency is **4 concurrent Raptors** on the shared test host.
> **Non-claims:** this note is design/status documentation, not a product or benchmark claim.
> The only new executable added by this lane is
> [`scripts/harness/check_adapters_local.py`](../../scripts/harness/check_adapters_local.py)
> (isolated adapter-config verification); no Rust/TS source, protocol, manifest, UI, workflow,
> deploy, relay configuration, browser profile or secret was changed. No browser, live relay or
> live config was touched. Canonical state stays in [`README.md`](README.md),
> [`LIMITATIONS.md`](LIMITATIONS.md), [`CONSOLIDATION.md`](CONSOLIDATION.md) and
> [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md).
>
> **Evidence markers:** `[C]` code/test/doc contract verified in this tree · `[V]` verified by the
> isolated local check in this lane · `[P]` design/plan/operator decision · no invented metrics.
>
> **F16 status addendum (2026-12-18):** base tree above is historical (`83fea04`); current
> integration is `rowser-integration` @ **`dc84157`** clean, latest full gate **F16 @
> `dc84157`** (F/G1/G2/DOC/G2_fallback/`verify_docs`/gscan 0; G2 **1483 passed / 0 failed /
> 2 ignored**, 139 result lines; debug build 0; isolated `check_adapters_local.py` 0). F16
> closed the adapter surface gap locally (`a22369e`): install writes explicit `--tools plain`
> for `opencode`/`codex`/`claude`/`gemini`, preserves user `--tools` without duplication, and
> keeps generic adapters unchanged; doctor adds the additive `adapters` block and the
> `adapter-surface` check id; `check_adapters_local.py` and new `tests/adapters.rs` cover it.
> The exact client-surface map (`opencode`/`opencode-desktop` → `plain`, unknown → `execute`)
> and generic `io.rowser/sessionID` (accepted before legacy `ai.opencode/sessionID`, first
> valid wins, lease enforcement off) are also implemented locally. Counts **35/36 OFF** and
> **46/47 ON** and protocol **v3** are unchanged. Real harness clients, default-surface choice
> per harness, provider keys and live config stay unverified/operator-gated; no deploy/push.

## 1. What the 2026-12-16 dossier got right, stale or already delivered

The uploaded Topics 8/9 dossier was written without repo access. Reconciled against `83fea04`:

| Dossier item | Current state | Where |
|---|---|---|
| "Plug-and-play adapters for OpenCode/Codex/Claude/Gemini" | **Already implemented** as 34 installer adapters (aliases included): 4 requested harnesses write their user config through `rowser install --agent …`; OpenCode has a dedicated pooled writer, the others use the shared JSON/JSONC/TOML/YAML writers. | [C] `rust/crates/browse/src/agents.rs:15-66,126-236,251-293,363-397`; `rust/crates/browse/src/setup.rs:18,44-47,135-163`; `rust/crates/browse/src/install.rs:329-411` |
| "OpenCode decoupling / OpenCode as product" | Research inventory exists; staged P1 items remain **design/open** and mostly unchanged in code (npm/update identity, installer hosting, manifest display name, session key, surface substring rule). `@opencode/ui` is already absent from the current root `package.json`. | [C] `docs/rowser/research/OPENCODE-DECOUPLING.md:268-325`; `docs/rowser/research/HARNESS-PLUG-AND-PLAY-FEFO.md:142-172`; current `package.json:29-33`; `cli/src/setup/environment.ts:32`; `cli/src/update/auto-update.ts:32`; `install:4`; `public/manifest.json:3` |
| "FEFO low-cost routing + websearch of prices/benchmarks" | **Design only** in the F11 research note; no catalog, routing policy, ledger, snapshot store, pricing fetcher or websearch trust engine exists in Rowser. Correct placement in V1 is an external FEFO/operator job, not a Rowser crate/service, and Rowser embeds no LLM. | [C] `docs/rowser/research/HARNESS-PLUG-AND-PLAY-FEFO.md:174-258,260-280`; no LLM SDK in workspace/CLI deps (`rust/Cargo.lock`, `cli/package.json`) |
| "Structured logging with tracing + ring buffer; doctor --json" | `doctor [--json]` is **implemented read-only**; the relay file log rotates at 1 MB to `.log.1`; `tracing` is **not** in the workspace dependency graph; Pack telemetry is a plain in-memory struct collector, not wired to a persistent sink. | [C] `rust/crates/browse/src/doctor.rs:1-40,412-434`; `rust/crates/browse-relay/src/log.rs:1-50`; `rust/crates/rowser-pack/src/telemetry.rs:1-15,150-192`; `rust/crates/browse-relay/src/rowse.rs:3722` |
| "Sandboxing, indirect prompt injection, egress allowlist" | Process-per-Raptor isolation, per-tab domain allowlists, secret fill fail-closed origin checks, authenticated proxy 407 (HTTP+CONNECT, loopback measured) exist; `execute` is **not** an OS sandbox; prompt-injection fuzz suite is planned, not built; no bubblewrap/nsjail/seccomp wrapper; systemd unit has read-only hardening with stronger candidates deliberately off. | [C] `docs/rowser/SECURITY.md:39-78,129-152,235-260`; `rust/crates/browse-relay/src/domain.rs:1-3,223-234`; `deploy/systemd/rowser.service`; `docs/rowser/research/RESEARCH-ACTIONS.md:238` |
| "`rowser init`, APK QR pairing, onboarding wizard" | Current CLI has `install`, `pair`, `extension`, `firefox`, `set`, `status`, `doctor`, `uninstall`, `serve`, `restart`, `mcp`, `tools`, `show` — **no `init` command** and no APK/QR pairing flow. Mobile prep is TWA/PWA conditional, no APK/toolchain. | [C] `rust/crates/browse/src/main.rs:49-67,75-138,172-212`; `docs/rowser/MOBILE-PREP.md:20-45` |
| "Tunneling and license" | No public ingress today: relay is loopback by default; remote pairing is an explicit `--remote`/`set hostname 0.0.0.0` path (plaintext `ws://` remote pairing is flagged as an open decision); V1 guidance is SSH tunnel/VPN. License remains MIT with attribution; open-core Apache-2.0 was not invented. | [C] `docs/rowser/OPENCODE-HARNESS-PREP.md:195-215`; `docs/rowser/research/RESEARCH-INFRA-HOSTING.md:773`; `docs/rowser/SUPPORT-PRIVACY.md:37-46`; `docs/rowser/V1-BACKLOG.md:108-109` |

Also already delivered before this lane: E8 harness prep
([`OPENCODE-HARNESS-PREP.md`](OPENCODE-HARNESS-PREP.md) and
[`scripts/harness/check_local.py`](../../scripts/harness/check_local.py)) and the F11 research
note ([`research/HARNESS-PLUG-AND-PLAY-FEFO.md`](research/HARNESS-PLUG-AND-PLAY-FEFO.md)).
This note reconciles them with the current code instead of re-running or duplicating them; see
the user-facing runbook in `OPENCODE-HARNESS-PREP.md` for the operator test flow and
[`MCP.md`](MCP.md) for the tool surfaces.

## 2. Universal harness adapters (Tópico 8) — code map and isolated verification

### 2.1 Adapter matrix at `83fea04` (historical; F16 surface update in the cells)

| Harness | User-level config (temp HOME/XDG during checks) | Format and entry | Detection markers | Surface the installed entry gets (`83fea04` → F16) |
|---|---|---|---|---|
| **OpenCode** (first/default) | `$XDG_CONFIG_HOME/opencode/opencode.json(c)`; first existing of `opencode.json`, `opencode.jsonc`, `.opencode/opencode.json(c)` else creates `opencode.json` (`setup.rs:18,44-47`) | JSONC `mcp.servers.browse` with `type:"local"`, `command:["<abs rowser>","mcp", …kept --tools]`, absolute `cwd` (home), `pool:true`, `environment` with `OPENCODE_BROWSER_RUNTIME:"auto-update"` + pinned `OPENCODE_BROWSER_PORT` when set (`setup.rs:126-163`) | `OPENCODE=1` or `OPENCODE_SESSION_ID` (`agents.rs:108-110`) | `plain` by client-name heuristic at `83fea04`; **F16:** entry writes `--tools plain` unless user flags exist, and exact client map `opencode`/`opencode-desktop` → `plain` |
| **Codex** | `$CODEX_HOME/config.toml` else `~/.codex/config.toml` (`agents.rs:166,184`) | TOML `[mcp_servers.browse]` with string `command`, `args:["mcp"]`; pinned port in `[mcp_servers.browse.env]` (`agents.rs:251-293`; `edit_toml` `:529-591`) | `CODEX_THREAD_ID` (`agents.rs:86-88`) | 6-tool `execute` at `83fea04` (no `--tools`); **F16:** `args = ["mcp","--tools","plain"]` → plain 45 |
| **Claude Code** | `$CLAUDE_CONFIG_DIR/.claude.json` else `~/.claude.json` (`agents.rs:171,182`) | JSON `mcpServers.browse` with `type:"stdio"`, `command`, `args`, optional `env` (`agents.rs:262,286-292`) | `CLAUDECODE=1` or `CLAUDE_CODE_ENTRYPOINT` (`agents.rs:83-85`) | 6-tool `execute` at `83fea04` (no `--tools`); **F16:** `args = ["mcp","--tools","plain"]` → plain 45 |
| **Gemini CLI** | `$GEMINI_CLI_HOME/.gemini/settings.json` else `~/.gemini/settings.json` (`agents.rs:196`) | JSON `mcpServers.browse` with `command`, `args`, optional `env` (default JSON shape `agents.rs:262,287-292`) | `GEMINI_CLI=1` (`agents.rs:95-97`) | 6-tool `execute` at `83fea04` (no `--tools`); **F16:** `args = ["mcp","--tools","plain"]` → plain 45 |
| **Generic / unknown** | `rowser install --agent none` prints a manual `mcpServers.browse` shape; `--agent <unknown>` errors listing all 34 names (`agents.rs:745-752`; `install.rs:62-65,412-425`) | stdio MCP: `rowser mcp serve` | — | explicit `--tools` or client map; unchanged by F16 |

Common adapter behavior [C]:

- 34 names in `AGENTS`, 13 aliases (`claude-code`→`claude`, `gemini-cli`→`gemini`, …)
  (`agents.rs:15-66,73-76`); install selection is explicit (`--agent …`, `*`, `none`) or detected
  from calling-agent env markers (`install.rs:51-127`; `agents.rs:80-115`).
- Config edits preserve unrelated keys/comments and other MCP servers; ownership is checked so a
  foreign server named `browse` is left untouched (`Conflict`); updates keep user `mcp` flags
  (only `--tools <surface>` may follow `mcp`); writes are atomic and keep file mode/symlink target
  (`agents.rs:305-320,324-349,363-397,442-453`; `setup.rs:160-199`).
- `--profile` after `mcp` is deliberately rejected/foreign; profile comes from binary name or env
  (`agents.rs:305-320`; `docs/rowser/QUICKSTART.md:46-68`).
- No LLM SDK or embedded agent runtime is linked; adapters only write MCP config entries
  (`docs/rowser/research/HARNESS-PLUG-AND-PLAY-FEFO.md:25-27,83-96,144-149`).

### 2.2 Highest-severity gap at `83fea04` (closed at F16): explicit surface per adapter

**F16 status (2026-12-18): closed locally @ `dc84157` (`a22369e`).** `rowser install` now
writes explicit `--tools plain` for `opencode`, `codex`, `claude` and `gemini` (user
`--tools` kept verbatim; no duplicate flag on rerun); generic adapters keep no default.
Doctor adds the additive `adapters` block and the `adapter-surface` check id (reports
`agent`/`file`/`owned`/`declaredSurface`/`effectiveSurface`/`source`; never echoes raw env or
invalid token). `scripts/harness/check_adapters_local.py` asserts the declared plain surface
and isolated run exit 0; `rust/crates/browse/tests/adapters.rs` covers install/rerun/flags/
foreign entries. Counts remain **35/36** and **46/47** and protocol v3; real harness clients
are still unverified and the operator still owns the default-surface/live decisions. The
following paragraph records the historical gap at `83fea04`:

`rowser install` built `command = [entry, "mcp"]` with **no `--tools`**
(`rust/crates/browse/src/install.rs:337`). The relay surface selector then gave
`plain` only when `clientInfo.name` contains `"opencode"`, and the 6-tool `execute` surface
(`execute,status,tabs,lease,job_status,job_cancel`) to every other client
(`rust/crates/browse-relay/src/surface.rs:13,42-55`). Consequently Codex/Claude/Gemini entries
written at that baseline did not expose the 46-tool Rowser/35-tool legacy surface until the
user edited the entry to add `--tools plain|all` (or set `OPENCODE_BROWSER_TOOLS`). The E8
isolated check measured this exact behavior: OpenCode default **45**, `claude-code --tools
plain` **45**, `claude-code` default **6** (`OPENCODE-HARNESS-PREP.md:49-64,252-260`). This was
an adapter contract gap, not a multi-connection limit; the F16 change closes it by explicit
adapter-declared surface + doctor-visible effective surface while preserving canonical counts
`35/36` and `46/47` and protocol v3. The exact client map (`opencode`/`opencode-desktop` →
`plain`, unknown → `execute`) and generic `io.rowser/sessionID` are also implemented at F16
(the TS MCP registry remains legacy-only).

### 2.3 Verified in this lane: `check_adapters_local.py`

The new stdlib-only helper runs the real `rowser install` code path for
`opencode codex claude gemini` against the pinned release binary from `83fea04`, inside a fresh
temp HOME/XDG/`OPENCODE_BROWSER_HOME` under the pre-created scratch parent, with an allowlisted
environment, synthetic non-secret canary env values, an ephemeral port (never `19988`), and
`OPENCODE_BROWSER_AUTOSTART=0`. **Why the autostart block is deliberate:** `install` writes
agent configs first and only then calls `connect_extension`, which calls `relay::ensure`
(`install.rs:374-441,455-460`; `relay.rs:71-94`). Disabling autostart lets the helper exercise
and verify config generation without starting a relay/detached daemon, pairing, opening a
browser or touching a live profile; the install command therefore exits 1 with the explicit
`automatic relay startup is disabled` error after writing the four configs. That refusal is
recorded honestly, not treated as a successful browser connection. A real operator install
without that env var would continue into the extension-connect flow (still operator-gated).

**Verified by the isolated run `[V]`** (exit 0, `ok:true`, no secret values printed):

- Unknown `--agent` error lists `opencode`, `codex`, `claude`, `gemini`; all four are recognized.
- Writes four configs in the same temp root without overwriting each other or the pre-seeded
  unrelated keys/other MCP servers:
  - OpenCode: `mcp.servers.browse` `type:"local"`, `command:["<temp-binary>","mcp"]`,
    absolute temp `cwd`, `pool:true`, `environment` keys exactly
    `{OPENCODE_BROWSER_RUNTIME:"auto-update", OPENCODE_BROWSER_PORT:"<ephemeral>"}`;
  - Codex: TOML `[mcp_servers.browse]` `command="<temp-binary>"`, `args=["mcp"]`, plus
    `[mcp_servers.browse.env] OPENCODE_BROWSER_PORT="<ephemeral>"`;
  - Claude: JSON `mcpServers.browse` `type:"stdio"`, string `command`, `args:["mcp"]`, `env`;
  - Gemini: JSON `mcpServers.browse` string `command`, `args:["mcp"]`, `env`.
- Entries point to the isolated temp binary plus `mcp`; no synthetic canary env value or
  secret-bearing env name is written; browse entry env keys are only the whitelisted names.
- No relay-token, pairing, relay.json or browser state was created; no relay/pair/browser was
  started.
- Second identical `install` run: all four config SHA-256 hashes unchanged, 4×
  `already has browse` reported (idempotent).
- `status --json`: `installed:true`, four configured agents, OpenCode MCP configured, relay not
  running. `doctor --json`: schema 1, `ok:true`, `profile:"rowser"`, relay `absent`, extension
  detected profiles 0; check IDs `version, profile, path-*, chrome, relay, extension, updates`.
  Both queries left the isolated tree byte-for-byte/file-list unchanged (read-only).
  **F16 update:** doctor check ids now add `adapter-surface` (with additive `adapters`
  block); isolated `check_adapters_local.py` at F16 exits 0.
- Cleanup: temp root removed, temp port closed, no process referencing the temp root, live
  `:19988` pid 558 alive before/after, live config/browse metadata unchanged, Chrome count
  unchanged (0 before/after in the clean run), zombies 0 before/after.

**Not verified by this helper (do not claim):** real harness clients (OpenCode/Codex/Claude/
Gemini) reading the config, negotiated MCP era/clientInfo name, `tools.browse.*` namespace,
pooling across real sessions, provider API-key calls, extension pairing or any browser flow.
The helper also never tests the connect/browser phase because it refuses relay startup by
design.

### 2.4 Operator binding: OpenCode first via API key in loopback E2E

The binding operator requirement is: OpenCode is the **first harness** connected via API key,
while universal multi-harness/multi-connection logic stays intact (no hardcode to one harness;
no data-bearing UI before gates; secrets never printed). Current evidence and next steps:

- **Two separate credential boundaries.** The harness/OpenCode owns the model-provider API key
  (kept only in OpenCode's provider config/secret store or its env; never in Rowser config,
  prompt, tool args, relay or log); Rowser owns one install-wide random relay Bearer token in the
  Rowser data root (`0600`, header only) shared by its local MCP proxy/CLI clients. Rowser has no
  per-harness API-key field and no public HTTP MCP transport; MCP is stdio only
  (`OPENCODE-HARNESS-PREP.md:16-30`; `rust/crates/browse-relay/src/secrets.rs:20-55`).
- **Loopback E2E path (active priority).** A harness spawns `rowser mcp serve` from its config
  entry; the stdio proxy dials the loopback relay on the isolated/operator port with the relay
  token header and forwards client name/surface/session claim; Rowser connects the browser via
  the paired extension protocol v3 (or a direct Firefox BiDi driver for beta). For isolated
  checks, a throwaway relay on an ephemeral port with temp `OPENCODE_BROWSER_HOME` and the
  pinned binary exercises `/version`, auth `401`, tool counts, concurrent authenticated clients
  and concurrent `rowser mcp serve` stdio sessions without any live profile or relay. E8's
  `check_local.py` proved 46 `all`, 45 OpenCode plain, 45 explicit plain other client, 6
  execute; 24 concurrent requests over 2 identities with 0 failures; 2 concurrent MCP stdio
  sessions with 45 tools each; clean shutdown/cleanup; Chrome 0; pid 558 alive
  (`OPENCODE-HARNESS-PREP.md:238-262`). This lane confirmed the config side of that path with
  `check_adapters_local.py` (above). Container-loopback browser E2E with real headless Chrome
  is the active priority; the earlier remote-Chromium tab could not reach container loopback
  (Phase A blocked) and remains a separate blocked path needing an operator decision/host that
  can reach loopback.
- **Universal multi-connection preserved.** Relay is agent-agnostic; tab registry is shared
  across MCP connections; leases coordinate one writer per tab with fencing; session ownership
  is per request (OpenCode `_meta["ai.opencode/sessionID"]`, validated and never logged;
  non-OpenCode callers can use explicit `owner`/header today, generic key is design only).
  Do not add harness-specific branches to the relay; keep the `browse` server key and
  `tools.browse.*` namespace for the pilot (`OPENCODE-HARNESS-PREP.md:66-104`; `MCP.md:3-21`).
- **What remains for the real OpenCode client (operator personal run).** Install/use the
  operator's OpenCode with its own provider API key (never pasted in chat or Rowser config);
  run `rowser install --agent opencode` on the operator machine (gated window), pair the
  operator browser/extension or use the in-container headless path; verify OpenCode accepts the
  `mcp.servers.browse` schema for its version, sends clientInfo `opencode`, sees the plain
  surface, and a second OpenCode session or second harness shares tabs/leases. This real
  client/provider call is **not** verified by this lane and no live test was run. The provider
  key remains an operator gate; no secret was read or printed.

## 3. OpenCode-as-product recommendation and decoupling status

- **Recommendation [P]:** keep OpenCode and Rowser as complementary layers, not substitutes and
  not an embedded pair. OpenCode (or any harness) owns model/provider keys, reasoning, session
  state, permissions UX and user workflow; Rowser owns browser isolation, secret-blind
  `vault://` fills, handoff/HITL, leases, audit and page execution. The only seam is the MCP
  entry named `browse` (stdio). Use pure OpenCode browser tooling for simple single-profile
  checks; use Rowser for headless/isolated/concurrent/secret-blind/handoff/multi-harness work;
  use both for coding-agent + persistent browser work; never run two `browse` servers
  (`research/HARNESS-PLUG-AND-PLAY-FEFO.md:142-155`).
- **Keep frozen (P0):** fork/upstream compatibility: `browse-*` crates, protocol v3/pairing v3,
  `OpenCode-Browser-*` headers, `ai.opencode/sessionID` accepted input, `OPENCODE_BROWSER_*` env
  namespace (aliases additive only), store id/manifest key/ports, `browse` key / `tools.browse.*`
  namespace, MIT attribution (`research/OPENCODE-DECOUPLING.md:268-292`).
- **Decoupling status at `83fea04` (historical; F16 update below):** research inventory and staged map exist (F10/F11); F12/E8
  delivered the harness runbook and local checks; F13 gate is green at `83fea04`; the current
  tree at that point still carried the soft couplings: `@opencode/browse` in npm/update code, installer
  hosted at `opencode.ai`, implicit OpenCode default, `contains("opencode")` surface heuristic,
  only `ai.opencode/sessionID` as session-owner key, extension display name "OpenCode Browse",
  and internal `opencode-browser-*` identifiers. `@opencode/ui` is already not a dependency of
  the current root package. These are staged P1 items with compatibility windows, not changes
  this lane made (`research/OPENCODE-DECOUPLING.md:294-375`; `docs/rowser/research/HARNESS-PLUG-AND-PLAY-FEFO.md:157-170`).
  **F16:** exact client map and generic `io.rowser/sessionID` (Rust `browse mcp`) are
  implemented locally (`a22369e`); npm/update/installer/display/internal-id couplings remain
  open operator-gated P1 items; TS MCP registry still legacy-only.
- **Economics:** product V1 low-cost target is the pluggable single-host P0 described in
  `research/LOW-COST-V1.md` and `research/RESEARCH-INFRA-HOSTING.md`§14 (≈ €6–20/month excl.
  VAT typical €8–15, excluding external agent/model spend); Railway is kept for now as the
  dev/operator environment only. No purchase/deploy/railway change is authorized here; financial
  and provider gates remain operator decisions.

## 4. FEFO low-cost routing, cost governance and websearch trust (design-only)

All of Tópico 8's FEFO/websearch machinery is **design-only** in
[`research/HARNESS-PLUG-AND-PLAY-FEFO.md`](research/HARNESS-PLUG-AND-PLAY-FEFO.md) §6–§9; no
Rowser code, crate, service or dependency implements it, and Rowser docs/code carry no provider
price tables or rankings. Keep it that way unless an operator gate/trigger/bench/ADR says
otherwise.

- **Boundary and placement.** FEFO routes *work units/routed steps* (never "Rowser tasks") to
  external agents/models. Rowser is the browser control plane with LLM cost `$0`; model/provider
  keys stay in the harness or external secret store, never in Rowser. The catalog, routing
  policy, cost ledger, governance policy and pricing/benchmark update engine belong to an
  external FEFO/operator job in V1, not a Rowser crate/service
  (`research/HARNESS-PLUG-AND-PLAY-FEFO.md:174-228,244,289-291`).
- **Granularization and selection.** Classify work units by output contract (`discovery`,
  `triage`, `extraction`, `summarization`, `formatting`, `planning`, `execution`, `synthesis`),
  split on disjoint write scope/independent checks/different risk/context pressure/parallel
  reads/tier need, merge when coupled/small/one check; deterministic quality floors and context
  budgets; selection = filter (availability, privacy/ZDR, capabilities, context, benchmark floor,
  budget) → order (tier priority, cost per success from pinned snapshot, comparable benchmark,
  headroom, stable tie-break) → diversify (wave caps) → `NoQualifiedRoute` escalation; bounded
  attempt loop with same session resume, provider-sibling/free/mid/frontier ladder, hard caps
  (attempts, tokens, wall clock, paid spend default disallowed/null = 0 unless operator
  authorizes), 2-limit-error wave switch, and **no retry on a blocked/human-gate page**
  (captcha/2FA/payment = `handoff`). Paid fallback must notify the operator.
- **Provenance/trust/cost gates.** Prices require source URL + source date + accessed date,
  decimal money with explicit unit/currency/conditions and sentinel states
  `{priced|free|dynamic|unknown}`; free tier requires dated ZDR/no-training evidence; benchmarks
  are per suite/version/split/date and never compared across suites; records pin immutable
  `snapshot_id` + `record_hash`; stale/unknown are explicit warnings/constraints, never guessed
  numbers; ingestion treats pages as data, never copies secrets; fetchers are allowlisted,
  conditional (ETag), rate-limited, budgeted and fail-closed; snapshots validate (V-01..V-12),
  quarantine/review queue copies closed audit fields, optional signature; consumers refuse
  unpublished snapshots; metadata-only cost ledger has no prompt/page text or secret values
  (`research/HARNESS-PLUG-AND-PLAY-FEFO.md:195-258`).
- **Websearch prompt-injection defense.** Threat model T1–T10; layered design: untrusted labels,
  extractor with zero tools/secrets, allowlist/hostname normalization/redirect pinning, no
  cookie/profile reuse, bounded fetch, verbatim quote extraction with provenance re-check, closed
  schema/type/unit/range validation, ≥2 independent sources or quarantine, deterministic diff
  outside the model, canonical serialization + hash/signature, atomic `0600` write, bounded
  quarantine/review with expiry=reject, typed budget refusals, redaction, never execute scraped
  instructions/JS. This complements Rowser's existing "page content is untrusted data" posture
  and closed-field audit template; both are design/contract, not a claim of a complete injection
  defense (`research/HARNESS-PLUG-AND-PLAY-FEFO.md:246-258`; `SECURITY.md:235-260`).
- **Gates/decisions:** source allowlist, currencies/regions, paid API tiers, budgets/TTLs, review
  thresholds, attribution/redistribution, snapshot location, benchmark universe/evaluation
  protocol, any model-assisted changelog triage, and where the budget/approval counter lives are
  all open operator decisions. No benchmark/market claims are made before a measured activity
  exists; the operator's stated positioning is a later benchmark activity with reproducible
  methodology and no fake metrics.

## 5. Lean observability: current state vs proposed next

| Area | Current state in tree | Gap / next (lean, trigger-gated) |
|---|---|---|
| Operational log | `relay_log` writes `<state>/logs/relay.log` lines with ISO timestamp, rotates at `1_000_000` B to `.log.1`, mode `0600`, per-line cap 64k chars; optional stderr mirror via `OPENCODE_BROWSER_DEBUG`; events are `event key=value` strings (`rust/crates/browse-relay/src/log.rs:1-50`). Vault audit uses closed-field record serialization (`log.rs:52-63`; `SECURITY.md:106-120`). | No `tracing` spans/correlation IDs in the relay; free-form fields can drift; only one backup generation; no ring buffer/post-mortem export. Next: keep 1 MB rotation as baseline; add closed-field event checks/tests if a new event is added; no new logging library without trigger+bench/ADR. |
| Pack telemetry | `rowser-pack` has metadata-only struct events (ids/outcome/duration, no page/input/error fields) behind `TelemetrySink`; `InMemorySink` exists; `tracing` is explicitly not in the workspace lockfile; the relay Hunt path constructs `Telemetry::in_memory()` and discards the sink (`rust/crates/rowser-pack/src/telemetry.rs:1-35,150-192`; `rust/crates/browse-relay/src/rowse.rs:3722`). | No persistent or inspectable production sink; no span export. Trigger: only if post-mortem/hunt history is justified; keep metadata-only and bounded; no OTel/Prometheus/Grafana/Loki/Tempo stack in P0 (`research/RESEARCH-INFRA-HOSTING.md:817-825`; `research/LOW-COST-V1.md:88-96`). |
| Audit/ring buffers | HumanControl audit is metadata-only closed fields capped at 10k in memory; pause journal metadata-only atomic 0600; Flare EventLog in-memory with no file/export sink; `StreamMetrics` exposes aggregate frame/drop/coalesce counters in status JSON (`SECURITY.md:333-344`; `FLARE-AUDIT-TUNNEL.md:73-88`). | Restart loses in-memory tracks; no unified incident ring buffer. Any bounded ring buffer/export is additive and metadata-only with tests; do not claim durability today. |
| `status --json` / `doctor --json` | `status --json` includes relay/extension/tabs/autoUpdate plus setup (installed/version/executable/mcp/agents/updates) (`rust/crates/browse/src/setup.rs:514-546`; relay status tool `rust/crates/browse-relay/src/tools.rs:697-727`). `doctor --json` is read-only schema 1 (version chip/pilot, profile, paths, chrome, relay probe, extension, updates, checks, gates), never starts/stops/writes; verified in the isolated run (`rust/crates/browse/src/doctor.rs:1-40,412-434`; `[V]` above). | Status exposes no `resources` block though `PackLimiters::snapshot`/`AdmissionController::snapshot` and tab/lease/stream counters exist internally (`research/EXTENSION-HANDOFF-RESOURCES.md:260-267`); doctor does not report adapter config/effective surface. Next: additive `resources` metadata block + doctor adapter/effective-surface checks (`capabilities --json` design), missing values `null`/`unknown`, no fake counters (C11/C12/C15 absent: 64 slots/65%/0m42s/0 Flares are illustrative copy, `CAPACITY-AND-TRUST.md:137-156`). |
| Retention/privacy | Metadata-only posture: no page text/typed text/cookies/tokens/pixels; session ids scrubbed from logs/errors; `VaultAuditRecord` closed fields (`SECURITY.md:106-120,331-344`; `CAPACITY-AND-TRUST.md:272-277`). | Retention/export is an operator decision; no Prometheus/Grafana/OTel/OpenBao/panel/Postgres in V1 cost; no fake metrics. Proposed incident export/post-mortem format is design-only until justified. |

## 6. Sandboxing, indirect prompt injection, egress and CEF — measured facts

- **Isolation and sandboxing.** Process-per-Raptor (dedicated temporary `0700` profile, loopback
  DevTools endpoint, ephemeral port, proxy per process, fail-closed launch/cleanup) is the
  isolation unit; it is **not an OS sandbox**
  (`SECURITY.md:88-104`; `CAPACITY-AND-TRUST.md:235,279-295`). `execute` is a QuickJS script
  surface with a qualified secret-registry guard (caller evaluation paths refused in a tab with
  a filled secret; fixed-script tools keep their own per-crate guards) and is **not a general
  sandbox** (`SECURITY.md:128-152,257-260`; `LIMITATIONS.md:93-94`). There is no
  bubblewrap/nsjail/seccomp wrapper in the tree; browser tests use `--no-sandbox` only as a test
  harness environment (`CAPACITY-AND-TRUST.md:8-12`; `deploy/systemd/rowser.service`). The
  systemd unit enables `NoNewPrivileges`, `PrivateTmp`, `ProtectSystem=strict`,
  `ProtectHome=read-only`, `ReadWritePaths` limited to the four XDG browse roots, empty
  `CapabilityBoundingSet`, address-family and kernel protections; stronger candidates
  (`PrivateDevices`, `SystemCallFilter`, `RestrictNamespaces`, `MemoryDenyWriteExecute`) are
  documented candidates only because the relay may spawn a browser and need real validation
  (`docs/rowser/RAILWAY-PREP.md`; `RESEARCH-MODERN-BROWSERS-AGENTIC.md:279-280,326-329`). A
  container/local-execution sandbox study is a proposal with threat model/reset path/measurement,
  not a current claim.
- **Indirect prompt injection.** Posture: page content is untrusted data, never instructions.
  `act` targets only AX `ref`/`backendNodeId` with anti-TOCTOU recheck, no `secret_ref`, no
  arbitrary JS/CSS from page names; `hunt` validates inputs and has no JS/eval/steps;
  `ax_snapshot` never emits field values; secret fill is blind `vault://` with origin/tab/frame
  binding and per-tab scrubbing; MCP client receives page content and is not a trusted display
  (`SECURITY.md:8-78,168-183,240-260`; `CAPACITY-AND-TRUST.md:227-295`). **Gap:** the
  prompt-injection fuzz suite LA-P1-06 is planned, not built (`research/RESEARCH-ACTIONS.md:238`);
  no automatic injection classifier/sanitizer exists. Next: add fixture tests for instructions
  embedded in AX/text against guarded `act`/`hunt`/`execute` (plus closed-field telemetry/canary
  checks) before promoting new schema/transport; keep HTML quote/verbatim and deterministic
  validation in any external websearch pipeline.
- **Egress and proxy.** Per-tab domain allowlists refuse off-allowlist navigations and redirect
  agent tabs back; private/loopback hosts require exact patterns; secret fill fails closed
  without an explicit exact https origin allowlist and resolver-bound origins
  (`rust/crates/browse-relay/src/domain.rs:1-3,223-234`; `SECURITY.md:13-18,41-78`). Raptor
  proxy supports `flank.proxy`/`proxyBypassList`; credentials go through `flank.proxyRef`
  (`vault://…`, resolver binding `https://proxy.invalid`, zeroized/redacted, never argv/URL/log);
  authenticated 407 is measured for HTTP and HTTPS CONNECT (tunnel bytes > 0, loopback fixtures;
  page TLS through the stub cert does not load without an insecure flag, production adds none).
  Measured limits: WebRTC/UDP does not follow the HTTP proxy (local STUN showed host candidate
  leak); public egress/public STUN/formal DNS-leak interception not measured; DNS of proxied hosts
  resolves at the proxy; SOCKS5/Digest/NTLM unmeasured; capability-mint fails closed on the
  `proxyRef` path; child-session auth best-effort
  (`docs/rowser/research/EGRESS-MEASUREMENTS.md:41-101,121-128`; `SECURITY.md:142,230-239`).
  Anti-bot context: the P6-01 corpus measured 40.1% blocked over 202 public sessions from a
  single egress, with tells present in 202/202 and attribution unproven; this is not a stealth or
  bypass result and must not be marketed as one
  (`docs/rowser/research/P6-01-CORPUS.md`; `CAPACITY-AND-TRUST.md:80-136`). No solver/bypass:
  captcha/2FA/passkey/consent/payment are human gates (`handoff`/HumanControl), never retried
  in a loop.
- **CEF / `//content`.** Still gated and open: CEF prebuilt `156.0.35+gee5e2fa` was evaluated in
  a standalone headless runtime spike (no verified signature, AX `Unsupported`, one fixture
  page, no soak/bench/security review); no production CEF engine, no `//content`, no browser
  parity of `ContentEngine`; §12-6 decision/amendment is an operator gate
  (`LIMITATIONS.md:11-21`; `SECURITY.md:152`; `research/CEF-RUNTIME-SPIKE.md`).

## 7. Onboarding, tunneling, license and open gates

- **Onboarding today [C].** First-run is the explicit CLI/extension flow: `rowser install`
  (place binary, write selected agent MCP configs, then connect the browser extension/an
  explicit remote/firefox path), `rowser pair` (one-time pairing code), `rowser extension`
  (store URL), `rowser status` / `rowser doctor --json` (diagnosis), `rowser uninstall`
  (`rust/crates/browse/src/main.rs:49-67,75-138`; `install.rs:329-592`; `setup.rs:325-492`).
  Extension welcome/onboarding/status pages exist as local extension pages, but there is no
  `rowser init` command, no unified setup wizard in the Rust CLI, and no APK/QR pairing flow
  (mobile prep is TWA/PWA conditional, no APK/toolchain; C13/TLS/hostname/auth/tenancy gates
  open; `/ui/` remains static/tokenless with no data-bearing UI)
  (`docs/rowser/MOBILE-PREP.md:20-45`; `docs/rowser/UI-WEB-READINESS.md`).
- **Tunneling/remote access [C/P].** Relay defaults to loopback `127.0.0.1:19988` with
  Host/Fetch-Site/local-peer checks; non-local peers get `{}` 404 except `/extension`
  (`OPENCODE-HARNESS-PREP.md:203-208`; `rust/crates/browse-relay/src/origins.rs:21-28,64-84`).
  `install --remote` / `set hostname 0.0.0.0` is an explicit operator path that exposes the
  relay on the network and prints an address/pairing code; remote pairing over plaintext
  `ws://` is an open decision (recommend wss/tailnet or an encrypted transport before remote
  pairing). V1 low-cost P0 guidance is loopback relay accessed via SSH tunnel/VPN/WireGuard,
  firewall minimal ports, non-root/systemd hardening, no public multi-tenant endpoint; C13
  hostname/auth/tenancy/TLS remains open. The Flare "tunnel" is a per-pause HITL session
  transport, not network ingress (`docs/rowser/research/EXTENSION-HANDOFF-RESOURCES.md:164-188`;
  `docs/rowser/FLARE-AUDIT-TUNNEL.md:48-66`).
- **License/visibility [C/P].** Tree carries MIT (inherited from upstream `anomalyco/browse`,
  copyright preserved in `LICENSE`/`NOTICE`); D3 open-core (Apache-2.0 engine/protocols) is an
  operator decision and was not applied; D2 repo visibility is open; fork is not affiliated with
  OpenCode/anomalyco; redistributed Chromium/CEF would require embedded notices/CREDITS
  (`SUPPORT-PRIVACY.md:37-56`; `V1-BACKLOG.md:108-109`).
- **Open operator gates (unchanged, never self-approved):** acceptance/§12-6/GA/M3; workflow
  scope/publishing; release signing/publishing; local token rotation (operator action; never
  print/cat secret configs or values); live relay/profile/tokens/restarts; pairing/2FA; backups
  deletion; Railway cost/hard limit/mutations (OP-11); low-cost V1 provider/purchase/DNS/deploy;
  UI/frontend gates UI/UX-03, C13, OP-3 budget, OP-4 assets, OP-10 copy/nav/i18n, Q2/OP-5, OP-6,
  OP-13; CEF amendment; mobile/device signing/toolchain; decoupling decisions of §3;
  FEFO/websearch source allowlist/budgets/TTL/review/snapshot home/benchmark universe.

## 8. Prioritized next actions (design/open; triggers, bench, ADR)

| Priority | Action | Trigger / verification | Gate |
|---|---|---|---|
| **P0 now** | Operator personal test of first testable V1 with **OpenCode as first harness via API key** using the pinned F16 integration `dc84157` (historical pin `83fea04`) and the loopback E2E path; preserve universal multi-connection behavior; verify two OpenCode sessions/second harness sharing tabs/leases. | Real client schema acceptance, clientInfo/era, `tools.browse.*`, provider API-key call; no live config/secret in agent lanes; follow [`OPENCODE-HARNESS-PREP.md`](OPENCODE-HARNESS-PREP.md) §3. | Operator personal run; live binary swap/install and provider key are operator gates. |
| **P0/P1** | ~~Fix adapter surface gap explicitly~~ **DELIVERED F16 locally (`dc84157`/`a22369e`, `[V]` check_adapters exit 0):** adapters write explicit `--tools plain` for opencode/codex/claude/gemini (user flags preserved, generic unchanged); doctor additive `adapters` block + `adapter-surface` check id; updated `check_adapters_local.py` + `tests/adapters.rs`; keep counts `35/36`, `46/47`, protocol v3 and plain/execute semantics. | Adapter tests + isolated check passed at F16 gate; real-client verification still required before claiming Codex/Claude/Gemini surface. | Historical operator default-surface decision recorded; docs/canonical updated at F16; live/real-client remains operator gate. |
| **P1** | ~~Explicit client-surface map + generic session key~~ **DELIVERED F16 locally (`a22369e`):** exact map `opencode`/`opencode-desktop` → plain, unknown → execute; generic `io.rowser/sessionID` accepted before legacy `ai.opencode/sessionID` (first valid wins; lease enforcement stays off); additive tests. TS `cli/src/mcp/registry.ts` legacy-only. | Contract/mcp_protocol tests passed at F16 gate; no protocol v3 break. | Operator namespace/lease-enforcement decision remains open. |
| **P1** | Real-client verification window for Codex/Claude Code/Gemini CLI/Antigravity/OpenCode: record `clientInfo.name`, negotiated era, schema acceptance, timeouts; measure Rowser `plain` count and tokenized schema size with the target tokenizer (LA-P1-03 trigger already fired; `chars/4` error 42.88% on AX). | Fixture + measured run; versioned results; no claim without data. | Operator target-model/tokenizer decision and window. |
| **P1** | Prompt-injection fuzz suite LA-P1-06 (fixture pages with injected instructions in AX/text against guarded `act`/`hunt`/`execute`, canaries for telemetry/audit). | Fixture tests; any execution from page text = no-go/fix; no new dependency. | Engineering; feeds new schema/transport promotion only with operator gate. |
| **P1** | Lean observability additive: `resources` metadata block in status/doctor using existing `PackLimiters`/`AdmissionController`/tab/lease/stream snapshots (null/unknown when absent), doctor adapter/effective-surface checks; keep 1 MB relay log rotation and closed-field audits; bounded in-memory ring buffer/post-mortem export only with trigger+ADR+bench. | Targeted tests + isolated `doctor --json` read-only check; no Prometheus/Grafana/OTel/Loki/Tempo; no fake counters. | Engineering; export/retention policy operator decision. **F16 partial:** doctor `adapters` block + `adapter-surface` check delivered (`a22369e`); `resources` block still open. |
| **P1/P2** | Execution-sandbox study (container/local sandbox for untrusted `execute`/page workloads): threat model, reset path, benchmark, ADR before any claim/dependency; keep systemd hardening and test candidates with real browser+systemd. | Spike/ADR + measurement; no current sandbox claim. | Operator trigger + ADR/budget. |
| **P1/P2** | FEFO routing/catalog/cost-ledger/governance + pricing/benchmark update engine + websearch trust state machine as **external FEFO/operator job** (not Rowser crate/service): source allowlist, fetch budgets, immutable signed snapshots with stale/quarantine handling, metadata-only ledger, paid default disallowed/fail-closed, closed audit. | Design/bench/ADR at the FEFO repo/job; operator approves budgets/sources/TTL/review; no Rowser provider prices or embedded LLM; no market/benchmark claims before measured activity. | Operator financial/source/budget gates. |
| **P2** | Staged decoupling P1 items: npm/update identity `@ephemeral/rowser` with legacy read window, Rowser-hosted installer/download redirect, extension display name in same store item, internal id rename in one release, `ROWSER_*` additive aliases, docs/canonical names; keep frozen P0 contract. | One coordinated release per item, tests updated together, rollback aliases preserved; re-run decoupling inventory after any rename. | Operator identity/hosting/store/env/license decisions (§7 gates). |
| **P2** | Onboarding/remote hardening: document loopback + SSH/VPN access as V1 path; require encrypted transport/wss/tailnet before remote pairing; no public multi-tenant ingress until C13; TWA/PWA mobile only after C13/TLS/asset gates and toolchain install; no `rowser init`/APK claimed. | Docs + smoke; no network exposure/APK without gate; encrypted remote pairing design/ADR if needed. | Operator C13/TLS/mobile/signing gates; license D3/D2. |

**Non-goals / anti-claims:** no GA/acceptance claim; no `//content`/CEF production engine; no
>100 Raptors or production latency/SLA promise; no stealth/anti-bot bypass or CAPTCHA solver; no
data-bearing UI before gates; no APK built; no embedded LLM/OpenCode runtime; no fake metrics
(64 slots/65%/0m42s/0 Flares remain illustrative only); no market or benchmark claims before the
measured benchmark activity exists. Operator gates are never auto-approved by any lane.

## 9. References

- Harness/adapters/runbook: [`OPENCODE-HARNESS-PREP.md`](OPENCODE-HARNESS-PREP.md),
  [`research/HARNESS-PLUG-AND-PLAY-FEFO.md`](research/HARNESS-PLUG-AND-PLAY-FEFO.md),
  [`research/OPENCODE-DECOUPLING.md`](research/OPENCODE-DECOUPLING.md),
  [`MCP.md`](MCP.md), [`INTEGRATION.md`](INTEGRATION.md), [`QUICKSTART.md`](QUICKSTART.md).
- Security/trust/egress: [`SECURITY.md`](SECURITY.md),
  [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md),
  [`LIMITATIONS.md`](LIMITATIONS.md),
  [`research/EGRESS-MEASUREMENTS.md`](research/EGRESS-MEASUREMENTS.md),
  [`research/P6-01-CORPUS.md`](research/P6-01-CORPUS.md),
  [`research/RESEARCH-MODERN-BROWSERS-AGENTIC.md`](research/RESEARCH-MODERN-BROWSERS-AGENTIC.md),
  [`research/RESEARCH-ACTIONS.md`](research/RESEARCH-ACTIONS.md),
  [`research/CEF-RUNTIME-SPIKE.md`](research/CEF-RUNTIME-SPIKE.md).
- Ops/observability/deploy: [`research/RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md),
  [`research/LOW-COST-V1.md`](research/LOW-COST-V1.md), [`RAILWAY-PREP.md`](RAILWAY-PREP.md),
  [`M3-BENCH.md`](M3-BENCH.md), [`STRESS-PLAN.md`](STRESS-PLAN.md),
  [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md),
  [`research/EXTENSION-HANDOFF-RESOURCES.md`](research/EXTENSION-HANDOFF-RESOURCES.md).
- Product/status/licensing: [`README.md`](README.md), [`CONSOLIDATION.md`](CONSOLIDATION.md),
  [`ROADMAP.md`](ROADMAP.md), [`V1-BACKLOG.md`](V1-BACKLOG.md),
  [`SUPPORT-PRIVACY.md`](SUPPORT-PRIVACY.md), [`MOBILE-PREP.md`](MOBILE-PREP.md),
  [`UI-WEB-READINESS.md`](UI-WEB-READINESS.md).
- Companion checks: [`scripts/harness/check_adapters_local.py`](../../scripts/harness/check_adapters_local.py);
  [`scripts/harness/check_local.py`](../../scripts/harness/check_local.py).
