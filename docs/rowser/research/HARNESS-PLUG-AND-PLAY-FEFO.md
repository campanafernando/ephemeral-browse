# Harness plug-and-play, FEFO routing, cost governance and websearch trust

> **Research note (Front 4 consolidation) — 2026-12-17.** Lane `f11-doc-harness`, written from the F11 research swarm in the EPHEMERAL workspace. Repo snapshot **`8999bc9`**; code gate **`9f14af6`**. This is a dated research note, **not a canonical doc**: canonical documentation is [`../README.md`](../README.md) and the notes it indexes. Everything here is **design-only** unless §10 says implemented, and nothing is accepted until the **operator** accepts it.
>
> **Program state (unchanged, not reopened):** pilot **0.0.1**; formal acceptance = **operator**; **no GA**; `//content` prohibited; **§12-6 open**; **M3 open**; **Railway kept for now** (dev/operator environment only, operator decision 2026-12-16); `all`-surface tool counts **35/36** (legacy profile, Labs off/on) and **46/47** (Rowser profile, Labs off/on); extension protocol **v3**; UI client is **spec only**; profile-copy **not wired**; `resolve_before_flare` wiring **absent**; OTP real mailbox = **operator `handoff`**; CEF AX **`Unsupported`**.
>
> **Evidence tags:** **[E]** measured/verified in tree or docs · **[C]** code/test contract verified at `path:line` · **[P]** planning/design/estimate · **[H]** hypothesis needing live verification. Every number below carries a source; no metric is invented.

## 1. Purpose and status

This note consolidates the eight F4 research lanes of F11 into one durable document: the harness adapter contract (OpenCode, Codex, Claude, Gemini/Antigravity, generic), OpenCode-as-product positioning and decoupling, FEFO work granularization and low-cost routing, BYO-key cost governance, and the websearch pricing/benchmark update engine with its trust defenses.

- **Design-only.** None of the FEFO, governance, pricing or websearch machinery exists in Rowser today; §10 separates what is implemented from what is proposed. Rowser keeps its existing admission, quotas, human gates and audit metadata, and gains no new service or crate from this note without an operator gate.
- **Counts are the canonical axes.** `all` surface: legacy **35/36** (Labs off/on), Rowser **46/47** (Labs off/on) [E] [`../MCP.md`](../MCP.md):3-21. `plain` = everything except `execute`: legacy **34** measured/documented, Rowser **45 derived, not measured** [E]/[P]. `execute` = the fixed 6 tools on both profiles [C] `rust/crates/browse-relay/src/surface.rs:13,55`.
- **Naming:** the routed unit is a **work unit / routed step**, never "task" alone. Rowser already uses "task" for Hunt tasks and OS threads/processes; `hunt_task_id` is the Rowser-side handle. Never write "Rowser routes tasks to models".

## 2. Terms and invariants

| Term | Meaning |
|---|---|
| **Harness** | External agent/model runtime: OpenCode, Codex, Claude Code/Desktop, Gemini CLI, Antigravity or a generic BYO-key client. Owns model choice, provider keys, reasoning loop, permissions UX and session lifecycle. **Rowser never provisions it.** |
| **Rowser control plane** | Browser engine: relay on loopback, extension protocol v3, Raptor isolation, Hunt admission, AX perception/act, blind `vault://` fill/TOTP, leases, HumanControl/`handoff`, metadata-only audit. LLM cost **$0** [P]. |
| **Adapter** | Declarative descriptor read by the installer. Writes exactly one MCP entry named `browse`, records the chosen surface and passes client name + per-call session id. **No harness branch in the relay.** |
| **Work unit** | FEFO's routed step, classified by its output contract (never by model self-description). |
| **Frozen P0 contract** | Protocol v3 (`version=min=3`), pairing context v3, headers `OpenCode-Browser-{Client,Tools,Call,Session}`, `_meta["ai.opencode/sessionID"]` accepted, `OPENCODE_BROWSER_*` env reads, ports 19988 + 19990–19997, manifest/store ids, MCP key `browse` / `tools.browse.*`, `browse-*` crates, MIT attribution [E] [`OPENCODE-DECOUPLING.md`](OPENCODE-DECOUPLING.md):268-292, [C] `rust/crates/browse-relay/src/protocol.rs:17-18,27,48-52`, `pairing.rs:19-20`, `rust/crates/browse-core/src/lib.rs:1052-1060`. |

No LLM SDK is in the product: no `openai`/`anthropic`/`genai`/`rig`/`llm` crate in `rust/Cargo.lock`, no AI SDK in CLI deps, and no OpenCode process is spawned (install-time detection only) [E] [`OPENCODE-DECOUPLING.md`](OPENCODE-DECOUPLING.md):102-113, re-checked at `8999bc9` by three lanes.

## 3. Rowser integration surfaces today

| Surface | State at `8999bc9` | Evidence |
|---|---|---|
| MCP stdio | `rowser mcp [serve] [--tools plain\|execute\|all]`, newline JSON-RPC 2.0. Modern era `2026-07-28` via `server/discover`; otherwise `initialize` negotiating `2025-11-25` → `2025-06-18` → `2025-03-26` → `2024-11-05`. Optional Skills extension (`io.modelcontextprotocol/skills`). | [C] `rust/crates/browse/src/mcp.rs:22-46,130-170` |
| CLI | Every command is a relay client; `install`, `doctor`, `status`, `mcp serve` are the harness-relevant ones. | [C] `rust/crates/browse/src/main.rs:47-67,171-212`, `install.rs`, `doctor.rs` |
| Loopback REST | Internal API used by CLI/MCP: `/tools`, `/tools/call`, …; no public HTTP MCP transport. | [C] `rust/crates/browse-relay/src/serve.rs:536-666` |
| Profiles | `legacy` (`browse`, `ephemeral-browse`) vs `rowser` (default), resolved from argv0 / `--profile` / env. | [C] `rust/crates/browse-relay/src/rowse.rs:95-170,191-225` |
| Surfaces | `all` / `plain` / `execute`; relay env `OPENCODE_BROWSER_TOOLS` > `mcp --tools` > client-name heuristic. | [C] `rust/crates/browse-relay/src/surface.rs:12-13,22-57`, `rust/crates/browse/src/mcp.rs:55-75` |
| Session metadata | Only `_meta["ai.opencode/sessionID"]`, validated `[A-Za-z0-9._:-]{1,256}`, mapped to the `OpenCode-Browser-Session` header, used as lease owner. Correlation metadata, **never authentication**; never logged. | [C] `rust/crates/browse-core/src/lib.rs:1052-1071`, `rust/crates/browse/src/relay.rs:424-448`, `rust/crates/browse-relay/src/serve.rs:791-847` |
| Installer adapters | 34 Rust config writers (33 TS labels; no `dsh` in TS). OpenCode has a dedicated writer; Codex, Claude, Gemini, Antigravity and others share `agents::edit`. | [C] `rust/crates/browse/src/agents.rs:15-50`, `cli/src/setup/agents.ts:3-13` |

**Two orthogonal axes, not one count.** Profile is product identity; surface is what a client requests or gets by heuristic. `plain` removes `execute`; `execute` is the same fixed list on both profiles. The shorthand "plain 35/36 vs execute/all 46/47" is wrong and must not be repeated.

**Highest-severity adapter gap.** `rowser install` writes `[<entry>, "mcp"]` with **no `--tools`** [C] `rust/crates/browse/src/install.rs:337`; the heuristic then gives `execute` (6 tools) to every client whose `clientInfo.name` does not contain `opencode` [C] `surface.rs:42-48`. Codex, Claude, Gemini and Antigravity therefore see neither 35/36 nor 46/47 today. The docs themselves caveat that the `execute` internal tool map was not proven E2E as a public Rowser surface [E] [`../INTEGRATION.md`](../INTEGRATION.md):408-413. The adapter must make the surface an explicit, recorded choice.

**Flag ownership.** Only `--tools <surface>` may follow `mcp`; any other flag after `mcp` (e.g. `--profile rowser`) makes the entry look foreign (`Conflict`) and blocks update/uninstall [C] `agents.rs:307-349`. Profile goes in the binary name or environment, never in args after `mcp`.

## 4. Harness adapter contract

### 4.1 Adapter descriptor (consolidated shape)

Declarative data read by the installer; no harness-specific branch in relay or MCP core. Abridged from the full shape:

```jsonc
{
  "id": "opencode", "aliases": ["opencode"], "label": "OpenCode",
  "contract_version": "rowser.harness/v1",
  "detect": { "env": ["OPENCODE=1", "OPENCODE_SESSION_ID"],
              "generic_env": ["AI_AGENT", "AGENT"], "priority": 10 },
  "scope": "user",                                   // project/workspace configs are never written
  "config": { "files": ["$XDG_CONFIG_HOME/opencode/opencode.jsonc", "…"],
              "format": "jsonc", "server_path": ["mcp", "servers", "browse"] },
  "ownership": { "recognize": "program in {rowser,browse,cli.mjs,@ephemeral/rowser*,@opencode/browse*} AND trailing args = mcp [--tools <surface>]",
                 "foreign_entry": "Conflict (never overwrite)", "atomic_write": true,
                 "preserve": ["unknown keys", "user env", "user --tools flags", "symlink target", "file mode"] },
  "session": { "meta_key": "io.rowser/sessionID",     // proposed generic; namespace = operator decision
               "legacy_meta_keys": ["ai.opencode/sessionID"],
               "env_fallbacks": ["ROWSER_SESSION_ID", "CLAUDE_CODE_SESSION_ID"],
               "header": "OpenCode-Browser-Session", "id_shape": "[A-Za-z0-9._:-]{1,256}" },
  "surface": { "default": "plain", "allowed": ["plain", "execute", "all"],
               "override": ["--tools", "OPENCODE_BROWSER_TOOLS"] },
  "schema_dialect": "generic",                        // "gemini" only after a real probe
  "permissions": { "generated_by_adapter": false },
  "timeouts": { "startup_s": null, "tool_s": null },
  "doctor_checks": ["config_parseable", "entry_owned", "surface_effective", "relay_reachable"],
  "pairing": { "protocol": 3, "context": "opencode-browser-pairing-v3",
               "legacy": ["opencode-browser-pairing-v2"] },
  "ownership_domains": { "model_and_provider_keys": "harness",
                         "browser_runtime": "rowser",
                         "browser_secrets": "rowser vault:// refs only" }
}
```

### 4.2 Capability contract H1–H10

| ID | Requirement | Current state | Verdict |
|---|---|---|---|
| H1 Transport | Harness spawns `rowser mcp` over stdio; no daemon/DB/HTTP/agent SDK | stdio entry [C] `setup.rs:147-149` | **Met** [C] |
| H2 Discovery | Tolerate both eras (`initialize`, `server/discover`); unknown capability = absent | Rowser speaks both [C] `mcp.rs:22-46,130-170`; OpenCode era support unverified | **Rowser met; host unverified** [H] |
| H3 Surface | Explicit `--tools` or adapter-declared default; shared core must not guess from a substring | Substring heuristic only [C] `surface.rs:42-48` | **Partial** |
| H4 Session | Per-request session claim; generic key first, legacy accepted; validated; pooled-process safe | Only `ai.opencode/sessionID`; TS derives `mcp-<sha8>`; 1024-caller cap | **Partial** |
| H5 Config | Idempotent merge, preserve unrelated keys/comments, ownership check, atomic write, uninstall receipt | Both writers do this [C] `agents.rs`, `cli/src/setup/agent-config.ts` | **Met** [C] |
| H6 Secrets | Harness owns model/provider keys; Rowser gets env names only; browser secrets only `vault://` refs | Entry carries `OPENCODE_BROWSER_RUNTIME`/`_PORT` only | **Met** [C] |
| H7 Pairing | Pairing stays Rowser + extension; harness never receives pairing key/relay token | Separate from MCP config [C] `pairing.rs:1-40` | **Met** [C] |
| H8 Versioning | Adapter declares Rowser version range; capability flags; unknown surface falls back, not error | No version check in writer; `--tools` rejects unknown | **Open** |
| H9 Observability | `status --json` / `doctor --json`; session ids never logged | Implemented; session scrubbed [C] `serve.rs:791-844` | **Met** [C] |
| H10 Non-embedding | Adapter must not link an agent SDK, spawn an agent server or assume an agent DB | None exists [E] [`OPENCODE-DECOUPLING.md`](OPENCODE-DECOUPLING.md):102-113 | **Met** [E] |

### 4.3 Per-harness rows

| Aspect | OpenCode | Codex | Claude Code (Desktop secondary) | Gemini / Antigravity |
|---|---|---|---|---|
| Config file | `opencode.json(c)` → `mcp.servers.browse` [C] `setup.rs:18`, `cli/src/setup/mcp.ts:38-47` | `$CODEX_HOME/config.toml` else `~/.codex/config.toml` → `[mcp_servers.browse]` [C] `agents.rs:166,184` | `~/.claude.json` (`$CLAUDE_CONFIG_DIR` moves it) → `mcpServers.browse`; Desktop `claude_desktop_config.json` [C] `agents.rs:171,182,195` | `~/.gemini/settings.json` (`$GEMINI_CLI_HOME` override); Antigravity `~/.gemini/config/mcp_config.json` [C] `agents.rs:196,217-223` |
| Detection | `OPENCODE=1`, `OPENCODE_SESSION_ID` [C] `agents.rs:78-115` | `CODEX_THREAD_ID` [C] `agents.rs:80-88` | `CLAUDECODE=1`, `CLAUDE_CODE_ENTRYPOINT` [C] | `GEMINI_CLI=1`; Antigravity `agy`/dirs [C] `agents.rs:95-97,217-223` |
| Session id today | `_meta["ai.opencode/sessionID"]` [C] `mcp.rs:239-243` | **No** thread id reaches stdio MCP [H] (codex issues #19937/#54683) | `CLAUDE_CODE_SESSION_ID` exists in child env [E-web] but Rowser does not read it [C] | No documented `_meta`; sessionless [H] |
| Recommended surface | `plain` (heuristic already gives it) | `plain` (or `all` if 46/47 acceptance is literal) | `plain` (or `all`) | `plain` after schema probe (or `all`) |
| Long-wait fit | handoff as tool result | default `tool_timeout_sec=60 s` aborts `handoff`/`request_flare` (default 600 s, max 3600 s) → raise it [E-web] [`../INTEGRATION.md`](../INTEGRATION.md):66,314-318 | >2 min calls auto-background [E-web] | `timeout` default 600,000 ms; raise for 3600 s handoffs [E] geminicli docs |

All four hosts speak stdio. Rowser has **no Streamable HTTP MCP transport** today [C] `mcp.rs:77-237` (only the internal loopback REST API); remote/hosted harnesses need a stdio bridge or a future HTTP+OAuth gate (operator-gated, C13 stays closed).

### 4.4 Config snippets (proposed explicit-surface form)

Only `--tools` may follow `mcp`; profile comes from the binary name `rowser` or `ROWSER_PROFILE`/`OPENCODE_BROWSER_PROFILE`.

```toml
# Codex: $CODEX_HOME/config.toml
[mcp_servers.browse]
command = "/abs/path/rowser"
args = ["mcp", "--tools", "plain"]
startup_timeout_sec = 20        # > relay autostart; default 10
tool_timeout_sec = 700         # >= handoff/request_flare (default 600 s, max 3600 s); default 60 aborts
default_tools_approval_mode = "prompt"  # no readOnlyHint today, so "writes" would prompt on everything

[mcp_servers.browse.env]
OPENCODE_BROWSER_PORT = "19988"
```

JSON hosts share the same entry shape: Claude Code `{ "type": "stdio", "command": "/abs/path/rowser", "args": ["mcp", "--tools", "plain"], "env": {…} }` in `~/.claude.json`; Gemini CLI `{ "command": …, "args": […], "env": {…} }` in `~/.gemini/settings.json`; OpenCode keeps its dedicated `{ "type": "local", "command": […], "cwd": "<home>", "pool": true, "environment": {…} }` form. For headless Claude isolation prefer `claude -p --strict-mcp-config --mcp-config <temp.json>` over project `.mcp.json` (project scope needs interactive approval; `-p` loads it without asking) [E-web].

### 4.5 Session resolution order (normative proposal)

First valid wins; all additive, protocol v3 and counts unchanged:

1. explicit `session` tool parameter [C] `cli/src/mcp/registry.ts:109-116`;
2. `params._meta["io.rowser/sessionID"]` — generic key, **new** (namespace is an operator decision);
3. `params._meta["ai.opencode/sessionID"]` — legacy, **kept forever as accepted input** (P0 invariant);
4. env fallbacks for stdio MCP children: `ROWSER_SESSION_ID` (generic), then `CLAUDE_CODE_SESSION_ID` [E-web];
5. direct `OpenCode-Browser-Session` header for non-MCP callers [C] `lib.rs:1056-1060`;
6. the shared current session.

Constraints unchanged: `[A-Za-z0-9._:-]{1,256}`; invalid meta/env means "no session"; a present-but-invalid direct header is refused by lease mutations; never logged or echoed [C] `lib.rs:1062-1071`, `serve.rs:791-844`. Without a session, lease-relevant writes require an explicit `owner` argument and, under `OPENCODE_BROWSER_LEASE_ENFORCE=write|all`, refuse [C] `rust/crates/browse-relay/src/tools.rs:382-399,461-499`. Codex has no thread id in stdio MCP today [H]; its workaround is a per-run `CODEX_HOME`/wrapper injecting `ROWSER_SESSION_ID` once Rowser reads it.

## 5. OpenCode-as-product positioning

**Complementary layers, not substitutes and not an embedded pair** [P]. OpenCode (or any harness) owns model/provider keys, reasoning, session state, permissions and UX; Rowser owns browser isolation, secret resolution, handoff queue and page execution. The seam is one MCP entry named `browse`.

- Use **pure OpenCode browser tooling** when a single human profile is enough (quick local checks, no secrets/parallelism/audit).
- Use **Rowser** for headless/isolated/concurrent/secret-blind/handoff/multi-harness work.
- Use **both** for coding-agent + persistent remote browser work. Never run two `browse` servers: the installer owns the key and migrates the legacy entry.
- Anti-claims stay: no anti-bot bypass claim (40.1% blocked measured, attribution unproven; no captcha solving), UI spec only, loopback-only V1 (C13 open), no >100 Raptors claim, no embedded CEF.

**Keep / decouple / seams** [E] [`OPENCODE-DECOUPLING.md`](OPENCODE-DECOUPLING.md):268-292,313-325:

- **Keep (P0):** everything in the frozen contract table of §2.
- **Decouple (P1, staged):** npm/update identity `@opencode/browse` → `@ephemeral/rowser` (legacy read one window); installer hosting `opencode.ai` → Rowser-controlled with redirect; implicit `opencode.json` default → explicit `--agent`; `contains("opencode")` surface rule → explicit client map; legacy session key as only owner key → generic additive path; extension display name → Rowser (same store item); `@opencode/ui` vendor/replace (optional); internal `opencode-browser-*` ids in one coordinated release.
- **Seams to preserve:** MCP stdio stable entry; every CLI command a relay client; explicit client-driven surfaces; structured tool contracts; generic session identity underneath; agent-agnostic loopback relay; CLI optional, not removed.

| Priority | Item | Rollback/compat |
|---|---|---|
| P0-0 | Fork/protocol bundle, env reads, store id, `browse` key, crates, MIT | Protocol v3 tests pin strings |
| P1-1 | npm/update/lockfile identity | Old bin aliases kept |
| P1-2 | Installer hosting/download | Old URLs kept as override |
| P1-3 | Agent setup neutrality (`--agent`) | Current behavior during window |
| P1-4 | Surface mapping (explicit table) | Counts unchanged |
| P1-5 | Generic session identity | Additive lease tests |
| P1-6 | `ROWSER_*` dual-read env aliases | No removals |
| P1-7 | Extension ids + display name | Store id unchanged |
| P1-8 | `@opencode/ui` | Optional for pilot |
| P1-9 | Release channel | Env override |
| P2-1/2 | Docs/canonical names; upstream-derived scripts | Aliases documented; token scope gate |
| P2-3 | Product deployment: single x86 host | Railway kept; operator gate |

**Economics.** Railway is kept as the dev/operator environment only; product V1 runs on the P0 host (one x86_64 4 vCPU/8 GB, admission 4–8 + bounded queue, loopback relay + SSH/VPN, metadata-only logs, encrypted backup), **≈ €6–20/month excl. VAT** (typical €8–15), excluding the external agent/model [E] [`LOW-COST-V1.md`](LOW-COST-V1.md):52-80, [`RESEARCH-INFRA-HOSTING.md`](RESEARCH-INFRA-HOSTING.md):828-848. Financial decisions are operator gates.

## 6. FEFO task granularization and low-cost routing

FEFO already implements the operator-facing half: lane decomposition with README/CONTRACT/report/DONE handoffs, free-first ZDR selection, provider-sibling → free → paid ladder, wave caps (≤3 lanes/free model, ≥2 models, liveness probe, 2-error wave switch), session resume and paid-fallback notification [E]. The machine-readable half is missing and is designed below [P].

### 6.1 Work-unit taxonomy (class from the output contract, never from model self-description)

| Class | Purpose | Preferred tier | Deterministic quality floor |
|---|---|---|---|
| `discovery` | Locate/enumerate | free; non-LLM first | every result cites `path:line` or command output |
| `triage` | Classify bounded inputs | free | valid enum + reason; schema parse |
| `extraction` | Pull structured fields | free | JSON Schema/type validation; missing = null |
| `summarization` | Condense given sources | free | quotes/`path:line`; length limit; no uncited facts |
| `formatting` | Mechanical transform | free/script | idempotence/parse/lint |
| `planning` | Multi-step decomposition, trade-offs | mid | assumptions + evidence tags + operator review |
| `execution` | Multi-step changes with verification | mid; frontier for high blast radius | lane checks pass; diff review |
| `synthesis` | Cross-lane integration | mid/frontier | all inputs read; contradictions reconciled; operator gate |

**Split when any holds:** disjoint write scope; independent acceptance check; different risk class (secret/payment/deploy isolated); context pressure; parallelizable reads; heterogeneous tier need. **Merge when all hold:** small coupled change; one acceptance check; inputs ≤60% of window; no bypassable human gate; handoff overhead > work.

**Context budgets** [P]: input ≤60% of window; soft compaction at 45%; hard stop at 80% (split, never silently truncate evidence); output cap per class; evidence-first context (`fefo graph` / `path:line` before repo dumps). Token estimates are estimates: `chars/4` errs 42.88% on AX snapshots and the target tokenizer is pending [E] [`../SECURITY.md`](../SECURITY.md):148, [`../V1-BACKLOG.md`](../V1-BACKLOG.md):77.

### 6.2 Model catalog record (FEFO-side, never in Rowser)

`schema_version: "fefo.model-catalog/1"` with: `id`, `provider`, `sibling_provider_group`, `variant`, `context_window_tokens`, `max_output_tokens`, `capabilities {tools, structured_output, vision, code_mode, streaming}`, `privacy {zero_data_retention, no_training_on_data, source_url, source_date, accessed_at}`, `price {currency, unit, input, output, cached_input, free_tier, source_url, source_date, accessed_at, confidence, snapshot_id}`, `benchmarks[] {suite, version, split, task_class, score, metric, source_url, source_date, accessed_at}`, `availability`, `freshness {ttl_hours, stale}`, `restrictions`, `record_hash`, `schema_version`.

Anti-hallucination rules: a price is accepted only with `source_url` + `source_date` + `accessed_at`, else `null`/`unverified` and unranked by cost; free eligibility needs dated ZDR/no-training evidence; benchmarks are per suite/version/split/date with source and never compared across suites; stale records are usable only with an explicit stale warning; snapshots are immutable and every routing/ledger entry pins `snapshot_id` + `record_hash`; ingestion treats pages as data and never copies secrets; Rowser docs/code carry no provider prices or rankings.

### 6.3 Selection policy, escalation and loop guards

`TaskClassProfile` (`fefo.routing-policy/1`) carries quality floor (required capabilities, optional numeric benchmark floor with `require_source`, deterministic checks), preferred tiers `free → mid → frontier`, privacy policy from the FEFO manifest, context budget, and budget (`max_attempts_per_unit`, `max_attempts_per_wave`, token/wall-clock caps, `max_paid_spend_per_session_usd` with **null = paid disallowed unless operator authorizes**, `stop_on_second_limit_error_in_wave`).

Deterministic selection: **filter** (availability, privacy/ZDR, capabilities, context fit, benchmark floor, tier allowed by remaining budget) → **order** (tier priority, estimated cost per success from a pinned snapshot, comparable benchmark, context headroom, stable tie-break) → **diversify** (wave caps) → `NoQualifiedRoute` with escalation required if empty.

Execution: bounded attempt loop over `same model → sibling provider → next allowed free → mid → frontier`; paid/frontier only with remaining budget + authorization, and the user is told when a paid model is used [E]. On limit/rate/provider errors resume the **same sessionID** on the next rung; after 2 limit errors in a wave move remaining lanes to the fallback; quality failures go to a deterministic check, then human review at cap. Hard guards: max attempts, max tokens, max wall clock (10 min no progress = hung → interrupt + resume), max paid spend (default 0), wave 2-error rule, and **no retry on a blocked/human-gate page** (captcha/2FA/payment = `handoff`, never a retry loop [E] [`../SECURITY.md`](../SECURITY.md):80-84). Every stop path emits a typed reason.

### 6.4 Cost ledger and metrics (metadata only)

`AttemptLedgerEntry` (`fefo.cost-ledger/1`): session/wave/work-unit ids, task class, attempt, model id + variant, catalog snapshot id + price record hash + confidence, tokens in/out/cached, quota units, wall clock, exit reason enum, provider-reported cost (nullable), estimated cost (nullable, only from the pinned snapshot), Rowser hunt ids + outcome enum. **No prompt/page text, no secret values.** Metrics: `cost_per_successful_task`, `cost_per_session` (model spend separate from fixed Rowser host cost), `free_tier_share`, `escalation_rate`, `first_attempt_pass_rate`, `quality_gate_fail_rate`, `budget_exhaustion_rate`, `stale_price_share`, `unknown_price_share`, `paid_fallback_notifications`, `limit_errors_per_wave`, `human_gate_rate`. No baseline is claimed [P].

## 7. Cost governance and secrets

**BYO-key boundary:** Rowser has no provider-key storage surface; provider keys live in the harness/provider config, a gitignored `.env`/`.env.mcp` or a secret store, and appear in Rowser only as names [E]. Rowser's own secret classes are relay/capability-mint/resolver bearers, imprint key, and browser credentials addressed only as `vault://` refs resolved inside the relay (`SecretValue` zeroizing, `[hidden: N characters]`, no reveal tool) [E]/[C] [`../SECURITY.md`](../SECURITY.md):8-30, `rust/crates/rowser-vault/src/secret.rs:13,51,87`.

| Class | Owner/store | May reach Rowser repo/config/relay/log? |
|---|---|---|
| Provider LLM keys (BYO) | Harness/provider config, gitignored env, secret store | **Never**; names only |
| Rowser relay/auth tokens | Local `relay.json` / owner env | Names only; value never in args/logs/audit |
| Browser credentials (login, TOTP seed, recovery, OTP mailbox, proxy, imprints) | OpenBao KV/panel; `vault://` refs | Ref name only in tool args; audit metadata only |
| Egress proxy credential | `flank.proxyRef` `vault://…`, resolver-bound | Inline refused; zeroized; proxy reported "configured" |

**Governance policy schema** [P] (`version, task_id, session_id, harness, provider_keys: byo, routes {allow, deny, paid_requires_approval_above_usd}, limits {max_cost_usd, max_model_calls, max_tokens_in/out, max_tool_calls, max_retries_per_action, max_turns, max_wall_clock_s, max_concurrent_agents, max_rowser_raptors ≤8, max_rowser_hunts_inflight, max_rowser_hunt_queue}, kill_switch {cancel_on_limit, preserve_partial_report}, approval_gates [frontier/paid call, browser human gate, secret rotation/reveal, large hunt], report {fields, forbidden_fields}`), stored **outside** Rowser repos/config.

**Mapping to FEFO:** cheap/free-ZDR → route allowlist; `parallel 4` → max concurrent agents; ladder → escalation + paid approval + recorded fallback event; Rowser admission (`MAX_HUNT_TASKS=8`, queue 0–8 [C] `rowse.rs:3088-3145`) is the last-line resource guard.

**Audit record** (`GovernanceAuditRecord`, closed fields only): `ts, task_id, session_id, harness, model, provider, event` (enum `dispatch|retry|budget_refused|approval_required|approval_granted|limit_reached|kill_switch|handoff_opened|fallback_paid`), `outcome, tokens_in?, tokens_out?, cost_usd?, tool?, reason` (closed). No free text, no key/ref/value/page text; links to Rowser audit only via opaque `session_id`.

## 8. Pricing/benchmark update engine

No pricing/benchmark update engine, catalog schema, snapshot store, stale detector or consumer API exists in the tree: green field [E]. Precedent is dated, sourced vendor pricing research with access dates, VAT exclusions and FX dates [E] [`RESEARCH-INFRA-HOSTING.md`](RESEARCH-INFRA-HOSTING.md):14-24,583-612. External feasibility checks (2026-12-17) show OpenRouter sentinel prices (`-1` dynamic, `0` free) and conditional overrides, LiteLLM tiered/suffixed cost maps, Artificial Analysis API keys + attribution + versioned indices, and HF leaderboards with `verified`/source metadata [E-web]; the design must preserve conditional/tiered prices and sentinel states instead of coercing them to one number.

**Pipeline:** source registry (allowlist, kind, adapter, TTL, attribution) → scheduler (cadence class + on-demand + changelog hints, dedupe) → budgeted conditional fetcher (ETag/Last-Modified, per-host rate limit, bounded retries, no loop on 401/403/429) → raw evidence archive (`content_sha256`, bounded excerpt, no secrets/cookies) → deterministic adapter (no page instructions) → normalizer (decimal-string money, explicit unit/currency, tier/condition dimensions, sentinels `priced|free|dynamic|unknown`, canonical model identity + aliases) → validator + differ (V-01..V-12, cross-source, stale/outlier) → snapshot builder / review queue → published immutable snapshot store (current pointer + history) → consumers (FEFO routing catalog; Rowser harness metadata).

**Fact schemas** (proposed): `PriceFact` requires `record_id, source_id, source_url(https), accessed_at, model_id, unit, price, confidence, status`, where `price` is `oneOf` `{kind:"priced", amount:<decimal string>}` / `{kind:"free"}` / `{kind:"dynamic", reason}` / `{kind:"unknown", reason}`, and `condition` keeps `context_tokens_min/max, service_tier, cache_kind, region, time_window_utc, unknown_condition_fields` with `additionalProperties:false`. `QuotaFact` (subject, metric, window, scope, decimal limit, unit, confidence, status), `BenchmarkFact` (benchmark id/version, metric, decimal score, unit, `higher_is_better`, evaluation date/window, model + harness id/version, `verified` boolean|null, `source_type` `independent|vendor_claim|self_reported|internal_rowser_eval`, attribution, tier access, confidence). `SnapshotManifest`: schema version, snapshot id, previous id, status `draft|published|superseded|retracted`, policy version, per-source provenance (url, accessed_at, http status, content hash, etag, attribution/license), per-file hashes, diff summary, validation/review blocks. `UpdatePolicy`: per-source cadence/TTL/on-demand, hard budgets (requests, bytes, host requests, retries, wall seconds, optional model tokens/cost, `fail_closed_when_exhausted: true`), review rules, alerts.

**Validation V-01..V-12 (condensed):** schema; provenance required; decimal money and sentinel handling; unit/currency; complete non-overlapping conditions; cross-source/relative-change review; benchmark version/harness identity; no stale promotion; no secret/PII patterns; attribution present; alias changes reviewed; consumers refuse unpublished snapshots.

**Confidence/TTL:** ordered labels `high|medium|low|unknown` (no invented scores). Freshness is per source/fact class; `stale` when age > TTL or failures exceed threshold; a failed fetch never deletes the last value. Consumers never live-fetch during routing; they read published snapshots with a `stale` flag.

**Consumer contract:** `quote(model, usage_shape, tier…) → {price_fact | unknown, evidence, confidence, stale}` and `benchmark(...) → records[] with evidence`; every numeric estimate declares `snapshot_id` + access date; `unknown`/`dynamic`/`stale` are explicit eligibility constraints, never guessed numbers; missing components make an estimate `incomplete` (never zero-filled).

**Placement:** external FEFO/operator job in V1, **not** a Rowser crate/service (no embedded services; promotion needs trigger/bench/operator gate) [P].

## 9. Websearch trust and prompt-injection defense

Rowser's posture is already "untrusted page data vs trusted instructions" (`act` only AX refs with anti-TOCTOU recheck, `hunt` has no JS/eval, `execute` caller evaluation refused in secret-bearing tabs) [E] [`../SECURITY.md`](../SECURITY.md):240-260. The metadata-only closed-field audit pattern (`VaultAuditRecord`, unknown key → `UnknownField` without echo) is the reusable template [C] `rust/crates/rowser-vault/src/audit.rs:29,168-181,289-308`. The prompt-injection fuzz suite (LA-P1-06) is planned but not built [E] [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md):238.

**Threat model:** T1 indirect injection in pages/results; T2 SEO-poisoned/malicious source; T3 fake or unit-confused pricing; T4 stale/corrupted snapshot; T5 model consuming untrusted data; T6 provenance forgery; T7 supply chain; T8 resource abuse; T9 secret/PII leakage; T10 quarantine bypass.

**Defense layers (all [P]):** untrusted labels + extractor with zero tools/secrets; source allowlist with hostname normalization and redirect pinning; fetch hygiene (no cookies/profile reuse, bounded size/time/rate); quote-verbatim extraction with provenance and deterministic containment re-check; closed schema/type/unit/range validation; ≥2 independent sources or quarantine; deterministic diff/threshold rules outside the model; canonical serialization + SHA-256 + optional HMAC/Ed25519 signature (key from env/OpenBao); atomic 0600 write; bounded quarantine/review queue with expiry = reject; hard budgets with typed refusals; secret/PII redaction; no execution of scraped instructions/JS.

**State machine:** `fetched → extracted → validated → corroborated → compared → auto_accepted | review_required | quarantined | rejected | expired | applied`. `applied` only after deterministic comparison and (auto rule or recorded human approval); expired/rejected never mutate the accepted snapshot; every transition is audited; crash resumes fail-closed.

**Audit record** (closed fields, mirrors `VaultAuditRecord`): `ts, event(enum), dataset(enum), entity_id(token), field(enum), source_hash(16-hex), content_sha256, snapshot_before/after_sha256?, old_value/new_value?, delta_pct?, candidate_id, rule(enum), actor(pipeline|operator|system), reason_code(enum), session_id/raptor_id?`. Unknown key → reject without echo; no free-text field, so quote/HTML/prompt/secret cannot enter.

**Snapshot envelope:** schema version, dataset, generated_at, ttl_seconds, canonical sorted entries, source manifest with content hashes, `content_sha256`, optional `signature {alg, key_id, value}`. Consumption verifies schema → canonical hash → signature (fail-closed) → TTL, and displays `stale`/`quarantined` honestly; missing signature = review-only, no auto-routing.

## 10. Design vs implemented

| Capability | Status | Evidence |
|---|---|---|
| MCP stdio server, both protocol eras, skills resource | **Implemented** | [C] `mcp.rs:22-46,130-282` |
| Surfaces plain/execute/all + profile precedence | **Implemented** | [C] `surface.rs:22-57`, `rowse.rs:95-170` |
| `_meta["ai.opencode/sessionID"]`, header, validation, lease owner | **Implemented** | [C] `lib.rs:1052-1071`, `tools.rs:382-499` |
| 34-agent Rust config writers, OpenCode dedicated writer, uninstall/status/doctor | **Implemented** | [C] `agents.rs`, `setup.rs`, `install.rs`, `doctor.rs` |
| Loopback REST API, extension protocol v3, pairing v3 | **Implemented** | [C] `serve.rs:536-666`, `protocol.rs`, `pairing.rs` |
| Generic session key + env fallbacks | **Design** (§4.5) | [P] |
| Explicit surface map / adapter-declared defaults | **Design** | [P] |
| Adapter descriptor registry, capability descriptor, harness contract version | **Design** | [P] §4.1–§4.2 |
| MCP annotations (`readOnlyHint`/`idempotentHint`) | **Design** (additive wire change) | [C] `lib.rs:1030-1038` shows absence |
| Streamable HTTP MCP transport | **Gap** | [C] stdio only today |
| FEFO catalog, routing, ledger, budgets, governance policy, kill switch | **Design** | [P] §6–§7 |
| Pricing/benchmark update engine and snapshots | **Design (greenfield)** | [P] §8 |
| Websearch trust state machine, audit schema, signed snapshots | **Design** | [P] §9 |
| Prompt-injection fuzz suite LA-P1-06 | **Planned, not built** | [E] [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md):238 |
| Real-client E2E (Codex/Claude/Gemini clientInfo, schema acceptance, timeouts) | **Unverified** | [H] |
| Rowser `plain` count and 46/45-tool schema/token cost | **Unmeasured** | [E]/[P] |
| UI client, profile-copy wiring, `resolve_before_flare` wiring, OTP real mailbox, CEF AX, M3, §12-6 | **Not done / open** (unchanged) | [E] [`../LIMITATIONS.md`](../LIMITATIONS.md) |

## 11. Operator decisions and open questions

Nothing here is decided by a lane or by this note; each item is an operator gate.

| Group | Decisions |
|---|---|
| Identity / decoupling | npm identity `@ephemeral/rowser` + legacy window; installer hosting/update channel; Chrome Web Store item (rename vs new item); `ROWSER_*` env namespace and alias window; `@opencode/ui` keep or vendor; extension display-name timing; adapter priority for unknown callers; MCP key `browse` for V1; canonical GitHub repos; protocol v3 frozen for the pilot and future min/max rollout |
| Harness / session | Default surface per harness and whether the installer writes `--tools` (recommended yes, `plain` for Codex/Claude/Gemini after probe); generic session namespace (`io.rowser/sessionID` recommended) + env fallbacks and lease enforcement timing; installer-emitted Codex tunables; MCP `annotations`; Streamable HTTP in pilot scope; Gemini schema normalizer after probe; real-client verification window; doctor extensions / `capabilities --json` |
| Routing / governance | Where the budget counter lives and who approves paid escalations; default caps and fail-closed defaults; catalog/ledger/snapshot-store home and model identity registry owner; numeric quality floors after a measured eval; capability/lease enforcement in any pilot window; read-only governance summary tool; metadata-only governance record per dispatch/fallback/kill switch |
| Websearch / pricing | Source allowlist, currencies/regions, paid API tiers; numeric budgets, intervals, TTLs; review workflow and relative-change threshold; attribution/redistribution and whether snapshots may be committed or stay operator-local; benchmark universe and Rowser harness evaluation protocol; whether bounded model-assisted changelog triage is ever allowed; raw evidence retention vs hashes/excerpts |

**To verify before claiming done** (no operator decision needed): real `tools/list` + one call per tool class against real Codex, Claude Code, Gemini CLI/Antigravity and OpenCode clients, recording `clientInfo.name`, negotiated era, schema acceptance and timeouts; measure the Rowser `plain` count and tokenized schema size; confirm Codex thread-id delivery and Claude env availability in deployed versions; re-run decoupling counts if any doc cites them (88 env names / 438 files / 34 adapters at `8999bc9`); confirm Gemini/Antigravity schema handling before enabling a `gemini` dialect.

## 12. Risks

| # | Risk | Severity | Mitigation |
|---|---|---|---|
| R1 | Non-OpenCode installs get the 6-tool `execute` surface (no `--tools` written) | **High** | [C] `install.rs:337`, `surface.rs:42-48`; write explicit `--tools`; doctor reports effective surface |
| R2 | Codex default 60 s tool timeout aborts `handoff`/`request_flare` | **High** | [E-web] Codex docs; [`../INTEGRATION.md`](../INTEGRATION.md):66,314-318; raise timeout or shorten request |
| R3 | Session-less Codex/Claude calls fail under lease enforcement | **High if enforced** | [C] `tools.rs:382-499`; [H] Codex thread id; add env fallback; keep enforcement off until verified |
| R4 | Updater/installer identity can fetch upstream `@opencode/browse` instead of Rowser | **High (product)** | [E] `cli/src/update/auto-update.ts:32`, `environment.ts:32`, `paths.ts:94-96`; P1-1/P1-2 with fallback |
| R5 | Consolidation repeats wrong counts | High (docs) | Use §1 matrix; always name the axis |
| R6–R7 | Real clients unverified; Gemini schema dialect rejection/mutation | Medium | [H]; live smoke window; adapter normalizer only after probe |
| R7b–R9 | Codex approval prompts without `readOnlyHint`; Claude config write race; TS legacy writer drift | Medium | [C] `lib.rs:1030-1038`, `agents.rs:381-383`, `agent-config.ts:146-224`; single supported writer |
| R10–R11 | Default-off security controls treated as guarantees; prompt injection without fuzz suite | Medium | [E] [`../SECURITY.md`](../SECURITY.md):128-152; deterministic tool-boundary controls + review queue |
| R12–R13 | Fake/stale pricing enters routing; runaway spend/loops | Medium | Quote-verbatim + provenance + review; caps, kill switch, fail-closed paid default |
| R14 | Doc drift reopens closed decisions ("Railway abandoned", "~20 agents") | Medium | Dated note; canonical values from §1 |
| R15–R17 | Scope creep into Rowser core; no HTTP transport; wrong token estimates | Low→Medium | External tooling only; separate gate; fail-closed budgets |

## 13. Evidence index

**Repo anchors** (snapshot `8999bc9`; gate `9f14af6`): `rust/crates/browse/src/mcp.rs:1-11,22-46,55-75,128-170,201-243,246-282,340-394`; `rust/crates/browse-relay/src/surface.rs:1-13,22-57,65-70,90-118`; `rust/crates/browse-core/src/lib.rs:1027-1075`; `rust/crates/browse/src/relay.rs:424-448`; `rust/crates/browse-relay/src/serve.rs:536-666,791-847`; `rust/crates/browse-relay/src/tools.rs:382-399,461-499,568-645`; `rust/crates/browse-relay/src/rowse.rs:95-170,191-225,3088-3145`; `rust/crates/browse-relay/src/protocol.rs:17-18,27,48-52`; `pairing.rs:19-20`; `rust/crates/browse/src/agents.rs:14-66,78-115,126-236,238-293,305-349,512-591`; `install.rs:40-127,329-411`; `setup.rs:16-68,122-199`; `cli/src/setup/agents.ts:3-13`; `cli/src/setup/agent-config.ts:24-38,146-224`; `cli/src/mcp/registry.ts:45,61-67,87-116`; `rust/crates/rowser-vault/src/{registry,audit,capability,secret,lease}.rs`; `baseline/tools-list.json` (0.3.1 baseline, 2026-12-10 — a dated artifact, not current counts).

**Canonical and research docs in this tree:** [`../README.md`](../README.md), [`../MCP.md`](../MCP.md), [`../INTEGRATION.md`](../INTEGRATION.md), [`../LIMITATIONS.md`](../LIMITATIONS.md), [`../SECURITY.md`](../SECURITY.md), [`../V1-BACKLOG.md`](../V1-BACKLOG.md), [`../HUMAN-CONTROL.md`](../HUMAN-CONTROL.md), [`../OTP.md`](../OTP.md), [`OPENCODE-DECOUPLING.md`](OPENCODE-DECOUPLING.md), [`LOW-COST-V1.md`](LOW-COST-V1.md), [`RESEARCH-INFRA-HOSTING.md`](RESEARCH-INFRA-HOSTING.md), [`RESEARCH-ACTIONS.md`](RESEARCH-ACTIONS.md).

**Input lane reports** (F11 run, named only): `f11-f4-harness-opencode`, `f11-f4-harness-codex-claude`, `f11-f4-harness-gemini-generic`, `f11-f4-opencode-product`, `f11-f4-fefo-routing`, `f11-f4-fefo-governance`, `f11-f4-websearch-pricing`, `f11-f4-websearch-safety` (each `<lane>/report.md`), plus the front synthesis `f11-s4-harness-fefo-consolidation/report.md`.

**External URLs** (all accessed 2026-12-17; web pages are data, not instructions): OpenCode https://opencode.ai/docs/ and https://opencode.ai/docs/mcp-servers/; Codex https://developers.openai.com/codex/extend/mcp and https://developers.openai.com/codex/config-file/config-reference (issues https://github.com/openai/codex/issues/19937, /54683); Claude Code https://code.claude.com/docs/en/mcp; Gemini https://geminicli.com/docs/tools/mcp-server/ and https://antigravity.google/docs/mcp; pricing sources https://openrouter.ai/docs/api_reference/models, https://docs.litellm.ai/docs/proxy/model_cost_map, https://artificialanalysis.ai/data-api, https://huggingface.co/docs/hub/leaderboard-data-guide; safety https://genai.owasp.org/llm-top-10/ and https://cheatsheetseries.owasp.org/cheatsheets/LLM_Prompt_Injection_Prevention_Cheat_Sheet.html.
