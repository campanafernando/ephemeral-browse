# Scope v1 — decisions D1–D6, checkpoints, verdict weights

> Fork addendum (ephemeral-browse): describes modifications to upstream `anomalyco/browse` @ `8901003`. Upstream code and documentation remain under the MIT License in `LICENSE` (© 2025 opencode). This addendum © 2026 ephemeral-browse contributors, MIT License.

- Upstream pin: `anomalyco/browse` dev @ `890100386ccc4fd6de7d57cdfeebb604e16d7015` (`8901003`)
- Fork head: `bdd22a5` (`ephemeral-v1`)
- Date: 2026-12-10
- Sources: lane `scope-v1/report.md` (decisions) + `addendum-protocol.md`;
inputs `code-research`, `web-research`, `limits-stress`, `rust-stack-research` reports. Status column updated to `bdd22a5` from orchestrator-verified lane reports
(handoff README lane table). **DECISÃO** marks binding choices, not options. Release-prep update (docs-only commit on top of `bdd22a5`; Rust code/binary unchanged): §2.1/§10 record the executed F5/CP5 verdict; §11 records the selector-validation residual.

> **Post-v1 addendum — federation `lease` (branch `federation-mcp`):** the v1
> tool counts quoted below (e.g. §4: Plain 31 / Execute 5 / all_mcp 32, linked
> 33) are historical and **superseded**: with the generic `lease` tool they are
> linked 34 / Plain 32 / Execute 6 / all_mcp 33 (`pdf` off). The 26 upstream
> tools remain intact; `lease` is the 6th fork addition. This note does not
> rewrite the v1 record above — see §12 and `docs/federation-v0.md`.

## 0. Decisions in six lines

| # | Decision | Reversibility |
|---|---|---|
| D1 | v1 = minimal fork of the **Rust engine/MCP only**; upstream extension + protocol v3 untouched | Upstream binary returns without touching profile/extension |
| D2 | v1 tools: `extract`, `network_har`, `download`, `job_status`, `job_cancel`; cut `paginate`/crawl, rate-limit tool, HAR replay, cookie export, ext-tasks | New tools = isolated module; removal = revert module+registration |
| D3 | Leases/jobs v1 **in relay memory** (1 tab/job for new tools only); Postgres queue = post-v1 R1 | No DB migration in v1 = nothing to revert |
| D4 | APPLY-1 = **QA of own site**, read-only; price/Meta/Cakto later, in order (§4) | Case fails ⇒ no value claim; repo unbroken |
| D5 | Post-v1 worker pool: **hybrid C** as default hypothesis; swap criterion measured in R1 lab (§6) | Pool is external service; swap = rewire, not re-fork |
| D6 | Platform (R1/R2/R5) does **not** start before the first real case passes | Order is the gate; no sunk cost in PG queue |

## 1. Verdict weights (binding) + guardrails

Scorecard (no re-scoring): architectural fit 9/10 · timing 6/10 (current Python meets volume) · risk medium · reversibility high if incremental · product value medium
short-term / high long-term. Smart move = incremental hybrid; dumb move = big-bang, extension fork, gRPC/NATS/axum before measuring, platform eating low-ticket work.

| Dimension | Weight | Effect on this scope |
|---|---|---|
| Low-ticket product/revenue | **High** | BUILD must not block Meta/Cakto/own-site work; APPLY-1 chosen by risk |
| First real case | **High** | Minimal v1 applied > perfect platform; R1 leaves the front |
| Performance/parallelism | Medium | Only with before/after metric (R0) → CP5 |
| OSS reuse (MIT) | Medium | Fork MIT without inflating scope |
| Architectural purity | **Low** | Smallest working path ⇒ cut paginate/rate-limit/PG from v1 |
| gRPC/NATS, axum | Low | Benchmark only → R5 |
| Extension fork | **Very low** | Avoid in v1 → D1 |

Guardrails (non-negotiable): 26 tools / extension / relay / handoff / allowlist preserved; FastAPI thin with no long jobs (post-v1); PG queue first, no new Redis
(post-v1); interactive × scraper separated; 1 prompt/ session; no deploy/spend/publish; no secrets/PII; CAPTCHA/2FA = handoff. Conflict rule: product/low-ticket + first
real case win over architecture.

Always measure: p50/p95, RSS/CPU, tabs, errors/retries, **cost/1k jobs + cold start** (v1 spend-free: cost/1k measured at R1; cold start = `serve`→`/version` in lab).

## 2. Checkpoints CP0–CP6 (definitions from scope-v1; status @ `bdd22a5`)

| CP | Gate | Pass (measure) | Kill/stop if | Status @ `bdd22a5` |
|---|---|---|---|---|
| CP0-TOOLCHAIN | Dev host only, never runtime container | `cargo/rustc 1.99.1` + `bun 1.4.4` present (`--version` printed); `gh` via `~/.local/bin` PATH; first clean `cargo build` timed | 2 build-fix cycles without compiling, or toolchain needs runtime changes | **PASS** (build-f0: cargo 1.99.1 / bun 1.4.4, build 1m39.7s, public fork @8901003 + notice) |
| CP1-BASELINE | Before editing code | Upstream `tools/list` snapshot per surface recorded in repo (hash of names+schemas+descriptions of the 26) | Baseline not reproducible in lab → don't code on sand | **PASS** (build-f1: plain 26 / execute 3 / all_mcp 27 / linked 28; hashes recomputed) |
| CP2-FIXTURE | New tools × local fixture `127.0.0.1:4510` | extract exact, HAR secret-free, download sha256 matches, caps reject, cancel/busy actionable | Download spike fails with no workaround on untouched extension → `download` leaves v1 (rest continues) | **PASS** (build-f2: 1 MiB chunked sha MATCH) |
| CP3-LAB-SMOKE | Safe order (limits §5) | smoke + core-equivalents + 2 workers (`crossings==0`, orphans==0); §5.8 regression | Any regression in the 26, cross-tab leak, or touching prod → stop and report | **PASS as executed split F3+F4**: F3 implemented tools (CP3 in execution naming), F4 lab E2E 34/34 + 2-worker isolation + hashes — but upstream core harness **blocked** (`session_new` TS-only), hence CP4-execution recorded CONDITIONAL (see note below) |
| CP4-CASE1 | APPLY-1 (own-site QA, §4) | §4.2 metric met + zero publish/spend/regression | §4.2 thresholds missed → no value claim; v1 back to lab; R1 does not start | **Executed — CP5 = KILL timing** (agreement 100%, wall −2.9%; §2.1/§10) |
| CP5-R1-GAIN | Post-v1, ephemeral PG lab | Exactly-1 claim with 8 workers + reclaim after kill < lease+5 s; measured gain vs R0 baseline fixed *before* running | Rust/compile/duplication cost > gain, bottleneck = browser/legal, or PG incorrectness → keep current Python/PG-enqueue | **Pending/blocked** (criteria only, no R0 numbers; D6: execution-CP5 KILL ⇒ R1 does not start — do not read as APPLY numbers) |
| CP6-PRODUCT-FIRST | Continuous | First real case happens **before** any R1/R2/R5 code; any week BUILD blocks a product lane triggers upstream-binary fallback | Platform delaying low-ticket = immediate kill of Rust track, product continues | **Active gate** (no R1 code started) |

Continue only if: R0/R1 show clear gain **and** minimal v1 works in a real case without regression **and** product is not delayed. Feature-flag/ rollback = the upstream
binary itself in v1 (shadow before cutting).

### 2.1 F5 / CP5 (execution numbering) — KILL verdict (executed)

Historical gate definition: pass ≥30% faster at ≥90% item agreement (100% critical); iterate one cycle at 20–30%; kill <20% (or below agreement floor). Execution ran F5 as APPLY-1 under the operator decisions recorded in §10 (local lab, item-by-item frozen checklist, no operator present during, lightness measured on both binaries).

Measured (F5: frozen checklist 69 items / 19 critical, own site served locally in the lab):

| Metric | Upstream | Fork | Verdict |
|---|---|---|---|
| Item agreement | — | 69/69 = 100% (critical 19/19); screenshots byte-identical | PASS (correctness = upstream) |
| Total wall time | 13,145 ms | 13,526 ms | **−2.9% → below the 20% iterate floor = KILL** |
| Structured slice (struct/cta/audit/download) | — | ~22% faster | <1 s of the 13 s checklist — preliminary diagnostic, **not a claim** (T8 may revisit wording; gate unchanged without operator approval) |
| Lightness | binary baseline | +1.5% binary (T5/F5 +1.53%); cold/RSS noise-equal (T5+F5) | **Not demonstrated — no lightness claim** |

Consequences (binding): no speed/lightness claim for v1; R1/R2 do not start (D6); the release is a **capacity** release (5 tools E2E-proven, 26 intact), not a performance claim. Capacity ≠ performance. The common cost dominates both runs (screenshots ~6 s + fills ~5.8 s). Execution naming note (unchanged): F3 = "CP3" (tools implemented), F4 = "CP4" (lab E2E), APPLY-1 gate = execution-CP5; scope-table CP5-R1-GAIN above is the separate later post-v1 gate, still pending/blocked.

## 3. D1 — Fork engine only, extension untouched

**DECISÃO: fork only the Rust workspace (`rust/`), pin `8901003`; extension kept byte-for-byte in v1.** Overrides the code-research listing that treated full rename as
mandatory; that inventory remains valid as the cost of a complete rename (`docs/research-code.md` §8).

| In v1 | Post-v1 (why deferred) |
|---|---|
| GitHub fork (history preserved), public MIT `ephemeral-browse` with attribution notice; README: "unofficial fork of anomalyco/browse @8901003" | Manifest rename, icons, `key`/extension-ID: new ID ⇒ relay allowlist + re-pair + 2-extensions/1-debugger risk. High cost, zero value for case 1 |
| Diff confined to ≤6 files: new `scrape.rs`, `tools()` append in capture `lib.rs`, surface filter, network snapshot seam, tests, README/notice (actual F3 diff: 5 files, 0 new deps) | npm publish / renamed bins: registry scope undecided; v1 = build from source, renamed artifact in release only |
| Registration where it already exists: module in `browse-capture` exposed via `tools()`; `local_tools()` already concatenates capture ⇒ zero edits in `browse/src/relay.rs`, no trait/protocol change | New crate `browse-scrape`: abstraction with no second consumer |
| **Env not renamed in v1**: `OPENCODE_BROWSER_*` (40+ vars), headers, port 19988 intact | Piecemeal dual-read `EPHEMERAL_BROWSE_*`: compat matrix × 40 vars for cosmetic value; live scripts use current env |

Deliberately avoided couplings: (a) protocol v3 ext↔relay, (b) traits `Browser`/`TabDriver`/`Tool` (new tool = impl + register), (c) the 26 names/schemas (prompt
contract; no rename without A/B). Rollback = stop using the fork binary; extension/profile/pairing never changed.

## 4. D2 — Final v1 tools (5 new; base 28 linked / 26 visible)

Surfaces: new tools in Plain; supervision also in Execute; no new Labs gate (`pdf` stays the only one). MCP annotations are hints with pessimistic defaults — values below
are declared contract, not client guarantee.

| Tool | Minimum schema | Surfaces | readOnly/idempotent | v1 limits |
|---|---|---|---|---|
| `extract` | `{tab, exactly one css\|xpath\|json_ld, fields?, schema?, required?, dedupe_key?, limit=100, max_bytes, world, timeout_ms, async?, idempotency_key?}` — **no `url`** (navigate is the existing tool) | Plain | true/true | rows ≤1000 (default limit 100); cell ≤10k chars; output ≤1 MiB default / 5 MiB max, `truncated` flagged; timeout ≤120 s. `schema` = JSON-Schema subset (`type/properties/items/required`); unknown keyword = actionable error. Form copied from Stagehand `extract(prompt,schema)`, **no LLM in engine** |
| `network_har` | `{tab, action:"export", path?, async?, idempotency_key?}` over the **existing** capture buffer; **no redaction-off parameter** | Plain | false/true | Reuses caps: 1000 entries, body ≤1 MB / 25 MB total; export ≤25 MiB; HAR 1.2 typed (mapping/redaction ours; implemented manually via serde_json in F3 — `har` crate absent from lock). Output `{path,entries,bytes,sha256,truncated}` (+ `omissions`, `pending` after fixes). Never stops a running capture |
| `download` | `{tab, url?\|selector?, path(req), overwrite?=false, max_bytes=5MiB, timeout_ms, async?, idempotency_key?}` — no custom headers/cookies/credentials | Plain | false/true via key or dest+sha | **≤5 MiB v1**; timeout ≤120 s; path relative inside file-roots, no `..`/absolute; write `.part-<job_id>` + atomic rename, cancel/error deletes `.part` (old dest untouched); cross-origin only if host on tab allowlist (same-origin in v1 implementation). Output `{path,bytes,sha256,status,idempotent_hit}` |
| `job_status` | `{job_id}` → `{job_id,kind,tab,status,started_at,finished_at?,error_kind?,path?,sha256?,result?}`; statuses `running\|completed\|failed\|cancelled\|input_required` | Plain+Execute | true/true | In-memory registry, last 128 jobs FIFO; unknown job = actionable error, never panic |
| `job_cancel` | `{job_id}` → `{job_id,status}`; cancelling a completed job = idempotent success returning `completed` | Plain+Execute | false/true | Cooperative token; **abort does not undo external effects** — download persists only at final rename |

Job semantics (uniform): register before executing; synchronous by default (result + `job_id`), `async:true` spawns and returns `running`. In-flight sync cancel still
uses existing `POST /tools/cancel`.

Cuts (each re-enters only via a real case): `paginate`/crawl (agent loops `navigate`+`scroll`+`extract`; real paginate needs robots/rate/depth subsystem);
rate-limit/retry tool (no durable job to hang a budget on — single retry budget is R1 design: `attempts` incremented at claim); HAR replay/import (new attack surface, no
case); cookie/storage export (guardrail design; never from human profile); MCP ext-tasks (client support unverified — own tools carry same statuses); dedicated
CSV/Parquet/JSONL outputs (tool returns JSON; caller persists); `reqwest+scraper` no-browser path, `chromiumoxide`, `spider` (parallel engines; `chromiumoxide` only if
`browse-cdp` proves a gap in lab).

Zero-regression proof (executed F3/F4): baseline `tools/list` canonicalized + hashed **including descriptions** (text is prompt); post-change diff = only the 5 adds
(Plain 31, Execute 5, all_mcp 32); byte-identical 26 on all surfaces; smoke + core-equivalents + scenarios pass-rate gates in `docs/limits-stress.md`.

## 5. D3 — Leases/jobs: memory in v1, Postgres post-v1

**DECISÃO: v1 = job registry + lease in relay-process memory, scoped explicitly to the new scrape tools.** Basis: PG is post-v1 unless measured gain (verdict) + current
volume fits Python + no v1 case needs cross-restart durability.

- Store singleton in the scrape toolset: `jobs: HashMap<job_id,Job>` +
`tab_lease: HashMap<tab_id,job_id>`, 128-job FIFO prune (implemented F3).
- **1 tab/job**: scrape job on a leased tab → actionable "tab busy" error
naming the owning job; no queue. Released on complete/fail/cancel/timeout.
- **Declared limit**: legacy page tools on the same numeric tab may still
interleave (only `execute` and chosen-id serialize; numeric interleave is an unexecuted `[H]`). Operational rule stays 1 tab per job by agent discipline; a global relay
lease is R3. **All jobs lost on relay restart** — declared; that hole is exactly what R1 exists to close.
- This store is the R1 seam: same `job_id`/status enum; memory→PG swap does
not change tool schemas.

Post-v1 R1–R3 design (from rust-stack-research, unchanged): additive PG `job` table (`id,kind,scope_key,priority,payload JSONB,idempotency_key UNIQUE,status
queued|running|succeeded|failed|dead|cancelled,attempts, max_attempts=5,run_at,lease_owner/until,fencing,heartbeat_at, last_error_kind,result,…`) + partial claim index;
claim = 1 statement `FOR UPDATE SKIP LOCKED`; reaper requeues expired or marks `dead`; `attempts` incremented **at claim** (poison jobs can't spin); idempotency = `job` +
existing `idempotency_key` table in **same tx** (fingerprint = canonical JSON; sha conflict → 409); existing `outbox` gains a consumer worker (today: no consumer);
`session_lock` PK `(kind,scope_key)` for R2 (lock-wait must not count as an attempt; fencing discards stale results); `browser_lease` PK `(browser_id, target_key)`, modes
`interact|scrape`, for R3; wake via `LISTEN/NOTIFY` **with mandatory poll fallback** (notify fires only on commit and vanishes with no listener); retryable → requeue +
backoff/jitter honoring `Retry-After`, terminal → `dead` + deduped outbox event; enqueue backpressure 429. Crates: `tokio-postgres`+`deadpool-postgres` first (no
DB-at-compile friction); `sqlx`/`pgmq`/`apalis` only post-benchmark. Migration = additive `CREATE TABLE/INDEX` only; rollback = stop worker. No verified Rust case
declares PG lease+fencing cross-process — that part is our own design, marked as such. Backup-drive Redis gate is separate and untouched: new PG queue ≠ Redis removal.

Protocol addendum (orchestrator, binding over scope): v1 browser = existing MCP JSON-RPC + CDP WS, `job_status` by poll, no new SSE/WS in fork. SSE is the R2 default
unidirectional channel (FastAPI today has none). Rust WS/hub (axum) only in v2 for live groups, with handshake auth, hub channels, replay cursor+dedupe,
heartbeat/backpressure, sticky/metrics, REST commands always, and reconnect/fan-out tests. Group keys: group/chat/ thread/bot/session ids; channels
`group:/session:/user:`; socket is a view, reattach by `session_id`+cursor. PG `LISTEN/NOTIFY` fan-out (R1) → NATS/Redis/gRPC only with benchmark. D1–D6 unchanged.

## 6. D5 — Worker pool home (post-v1): hybrid C + measured swap criterion

Options: **A** pool inside `ephemeral-browse` · **B** pool only in `ephemeral-opencode` over legacy MCP · **C** hybrid: tools in fork, pool+PG in `ephemeral-opencode` via
MCP.

**DECISÃO: C by default.** B-pure rejected (recreates extract/download ad-hoc via `eval` per job, loses tool schema/guards). A-pure rejected as default (couples
PG/Telegram/ops to the public MIT repo; couples private infra release cadence to OSS release). In C: fork exposes tools + local memory lease; private service claims PG
jobs, acquires `browser_lease`, calls tools via MCP; relay busy acts as local guard.

Swap criterion (R1 lab, before any cutover): 8 workers, `download`+ `network_har` under mid-run kill/takeover. C passes iff exactly-1 persisted effect (sha/dest checked),
stale-fencing results discarded (0 duplicate writes), reclaim < lease+5 s. C fails if relay completes an effect after takeover because it doesn't know PG fencing (lease
token would have to cross tool schema); after 2 failed token-param attempts, move the browser worker to A (lease inside fork), keep Telegram/notify in B/C. No swap by
taste — benchmark is the gate.

## 7. D4 — APPLY-1 = own-site QA (first real case)

Candidates: Meta read-only · UTMify/Cakto · own-site QA · competitor price sweep. **DECISÃO: APPLY-1 = own-site QA, read-only.**

| Case | Why not first | When |
|---|---|---|
| Meta read-only | Logged-in session/handoff likely + UI adjacent to publish (wrong click = accidental publish, forbidden) | APPLY-3, interact mode, pre-approved action list, no post/like/comment |
| UTMify/Cakto QA | Checkout/payment-adjacent; no confirmed no-spend sandbox (open lacuna) | APPLY-4; earlier only with operator-documented sandbox |
| Competitor price sweep | Third-party ToS/robots, anti-bot confounder, natural case wants cut `paginate` | APPLY-2 after APPLY-1 + robots/ToS check + conservative rate |
| **Own-site QA** | Only case with no third party: no external ToS/robots, no account, no spend, no publish; exercises the 5 new + the 26 | **APPLY-1** |

Metric (§4.2 of scope lane; URL/checklist/baseline are named by operator at the F5 gate — **not invented here**): freeze exact URL/host (allowlist), site version,
versioned checklist with known expected results. Before = same checklist on upstream/manual, timed (total time, pass/fail per item, defects, handoffs). After = same
checklist on fork. Primary: total time with ≥90% item agreement and 100% critical-item agreement. **Pass ≥30% faster at held agreement; iterate one cycle at 20–30%; kill
<20% faster, or below agreement floor, or a new tool failing ≥2 critical items that upstream `eval` solved** → no value claim, back to lab, R1 doesn't start. Hard stops
(any occurrence): publish, spend/purchase, handoff/26 regression, secret leak in HAR/log, touching operator tabs. CAPTCHA = pause + handoff (counts in time, never
bypass). Executed in F5 under the operator decisions of §10: agreement held at 100%, timing missed the iterate floor — **KILL** (§2.1).

## 8. Build order executed (BUILD-V1 sequence → fork head)

7.1 human gate (lab + public repo authorized; prod intocables confirmed) → 7.2 toolchain on dev host (CP0) → 7.3 fork + CP1 baseline before edits → 7.4 download spike
CP2a (chunked in-page transfer vs 100k `eval` cap; 1 MiB sha; fail ⇒ `download` cut) → 7.5 implement ≤6-file diff → 7.6 free CI only (`cargo test` + canned-fixture unit
tests; no soak/chaos in CI — needs display/sudo) → 7.7 lab fixture/smoke (CP2/CP3) → 7.8 dev MCP config → APPLY-1 (CP4-case / execution CP5) → 7.9 release tag on fork.
Inviolable order: lab smoke before real case; real case before R1.

Post-v1 order: **R1** PG queue skeleton → **R2** Telegram/OpenCode Rust (poller 1 task/token enqueues only; `session_lock` serializes per session; SSE) → **R3** browser
worker with PG `browser_lease` (separate headless Chromium; pool C-or-A per §6) → **R4** full limits matrix incl. chaos/fuzz → **R5** thin edge (`prompt/wait` → job 202 +
GET/SSE; OpenAPI snapshot frozen; axum/gRPC/NATS only on measured saturation). Thin-edge fact base: FastAPI `notify`/sales-webhook are already enqueue-like; `prompt`
(sync, ≤300 s wait) and mobile `wake` (≤90 s) are the long calls that become jobs; `prompt/wait` external callers unverified (R5 risk, not v1).

## 9. v1 × post-v1 summary + top risks

| | v1 mínima (done @ `bdd22a5`; APPLY-1 executed — CP5 KILL, §10) | Post-v1 |
|---|---|---|
| Repo | MIT engine fork @8901003, ≤6-file diff (actual 5 + fix commits), env/extension/protocol untouched | Full rename (manifest/ID/env dual-read/bins) as one tested block |
| Tools | 26 intact + `extract`/`network_har`/`download`/`job_status`/`job_cancel` | `paginate`+robots RFC 9309, per-domain rate-limit, HAR replay, ext-tasks when client supports |
| Jobs/leases | Relay memory, 1 tab/job on new tools, lost on restart (declared) | R1 PG `job`+claim+outbox consumer · R2 poller+`session_lock`+SSE · R3 browser worker `browser_lease` |
| Proof | CP0–CP3/execution-CP4 lab done (hashes, 34/34 E2E, T3/T5/T7 — see limits §6); **APPLY-1 executed: correctness 100%, timing KILL (−2.9%)** | R4 full matrix · R5 thin edge on benchmark |

Top risks: (1) upstream `dev` drift / protocol bump breaks old extension — diff stays tiny, pin + baseline hashes; (2) 1-debugger-per-target conflict — 1 browser lane, 1
tab/job, never extension+CDP on one tab; (3) download is a workaround, not Chrome support — caps + `.part` rename + CP2 kill-switch already exercised; (4) HAR secret leak
— redaction always on (no opt-out), fake-bearer assert in lab; (5) legacy numeric-tab interleave `[H]` — agent discipline in APPLY-1, global lease = R3; (6) platform
eating product — CP6 gate; (7) trademark/ID kept in v1 — legal sign-off unverified, README states unofficial-fork status.

Open lacunas (not hidden): Cakto sandbox existence (§7); APPLY-1 URL/checklist/baseline resolved at the F5 gate (§10); OpenCode ext-tasks support; legal opinion on keeping upstream
`key`/ID + npm scope; real PG topology (pgmq availability, PgBouncer vs `LISTEN`) and prod R0 numbers; external `prompt/wait` callers.

## 10. F5 / CP5 — KILL timing (executed); operator decisions

Status: **executed — CP5 = KILL on timing** (full numbers in §2.1). Agreement 100% (69/69 items, 19/19 critical, screenshots byte-identical); wall −2.9% (13,145 ms upstream vs 13,526 ms fork) misses the 20% iterate floor; structured slice ~22% faster on <1 s is preliminary/not-a-claim; lightness not demonstrated (binary +1.5%, cold/RSS noise-equal). Release posture: capacity release, **no speed/lightness claim**; R1/R2 blocked (D6).

Operator decisions at the F5 gate (2026-12-10):
1. **Local lab** — own site served in the lab; production browser untouched.
2. **Item-by-item** — frozen checklist (69 items / 19 critical) derived from the own-site package, frozen before measuring.
3. **No operator during** — run unattended; operator checks browse/artifacts afterwards. CAPTCHA/login, if any, = blocked item (handoff), never bypass.
4. **Lightness demo** — upstream × fork measured and reported honestly (size/cold/RSS), including when ≤ upstream was not met.

## 11. Known limitations — selector validation residual (binary-frozen @ `bdd22a5`)

`extract` CSS selectors get Rust-side **structural** validation before any page eval (`validate_css_selector`, `scrape.rs:513-573`): empty selector, unclosed/unmatched quote/`[]`/`()`, unquoted `{`/`}`, trailing combinator or selector-list comma. Applied to the main `css` selector (`scrape.rs:621-623`) and to `fields[].selector` for `css`+`xpath` sources (`scrape.rs:626-632`); `json_ld` field selectors are dotted paths, not CSS, and are not validated (`scrape.rs:624-625`). This is **not** full CSS grammar. Residuals, by path (no code fix in the release-prep commit — the binary stays code-identical to `bdd22a5`; fixing changes the binary, so this is documented, deferred post-v1):

| Path | Balanced-but-grammar-invalid (e.g. `..foo`) | Silent? |
|---|---|---|
| `extract` **css-source fields** | Passes Rust; caught in page by the `CSS.supports('selector(…)')` pre-check + `querySelector` try-catch in `get()` → `field_errors`/`field_error_first`; no rows + errors = actionable bail (`css_rows`, `scrape.rs:855-868`). Unit-tested; E2E-proven only for the traction case (Chrome error-recovery on unbalanced quote — that class is now Rust-caught for `extract`) | No for throw/`CSS.supports`-false; **yes if Chrome error-recovers without throwing** (no-throw recovery → `null` column, no error entry) |
| `extract` **main css** | Passes Rust; `document.querySelectorAll(sel)` throws in page → actionable page error | No (throw path) |
| `extract` **xpath-source css fields** | Rust structural check applies; in page `get()` rethrows (no `ferrs` in the xpath expr, `scrape.rs:914`) → actionable page error on throw; no `field_errors` output for xpath (`scrape.rs:953,982-990`) | **Yes in the no-throw case**: error-recovery without throwing → silent `null` |
| `download` **`selector` arg** | **Not Rust-validated** (`parse_download`, `scrape.rs:1251`); resolved at the selection layer in page (`document.querySelector`, `scrape.rs:1342-1352`) → SyntaxError page error, or bail `selector … matched no element with an href` (`scrape.rs:1349`; recheck case 7: error + no destination file) | No silent success observed (recheck 7/7); error may read as no-match rather than invalid-selector |

## 12. Post-v1 addendum — federation `lease` (one MCP, branch `federation-mcp`)

Decision (2026-12-13): **one MCP only** — this fork's `browse mcp`. Federation
is an adaptation of the same binary/config (no wrapper, service or Docker
change; rebuild/replace the binary to ship), not a second MCP server. This
addendum sits on top of the v1 record above; it does not rewrite it, and it
makes no performance claim.

The generic `lease` tool (`acquire`/`renew`/`release`/`status`/`list`) is the
v0 primitive for one writer per tab among N workers — distinct from the
internal scrape-job tab lease of D3 (§5), which still covers only the five
scrape/job tools. TTL is 1–3600 s (default 60); `fencing` is monotonic per
tab, incrementing only on a new grant. The lease is **advisory only** (no
other tool checks it in v0), in relay memory (lost on relay restart, fencing
resets), and `owner` is an explicit label with **no session identity** in v0.

Superseded counts (`pdf` off): fork linked 33 → 34, Plain 31 → 32, Execute
5 → 6, all_mcp 32 → 33. The 26 upstream tools remain intact; `lease` is the
6th fork addition. Stress: the `lease-race` scenario runs only against the
built Rust binary (`BROWSE_STRESS_BINARY=<built rust browse> node
stress/run-scenarios.ts --only lease-race`); the default TS CLI has no
`lease`. Local gate = cargo unit + MCP tests. Detail: `docs/federation-v0.md`.
(Further superseded by §13 below.)

## 13. Post-v1 addendum — session + `vault://`/`fill_secret` + HITL rect (2026-12-13)

One MCP only (same `browse mcp` binary/config). This addendum sits on the v1
record and §12 without rewriting either; it makes no performance claim.

- **Session-bound lease owner:** MCP `params._meta["ai.opencode/sessionID"]`
  per `tools/call` → validated → `OpenCode-Browser-Session` header (tool
  calls only) → lease effective owner. Valid session = owner (explicit
  mismatched `owner` refused generically); direct present-but-invalid header
  refused on `acquire`/`renew`/`release`; absent = legacy explicit-owner
  path (allowlisted ≤128). Session is **correlation, not authentication**,
  never logged, and the lease **remains advisory** (no other tool checks it;
  in-memory, fencing resets on relay restart). §12's "no session identity"
  is superseded for this branch build only.
- **`fill_secret` (7th fork addition):** generic `SecretResolver` +
  `vault://` refs, **no provider/OpenBao client in the public fork**;
  unset resolver = fail closed. Element-frame https explicit allowlist +
  resolver origin↔ref pair binding, resolve-once, per-tab redaction
  (snapshot/eval/HAR/extract, tab lifetime). The site still receives the
  value; screenshots/recordings and cross-tab echoes are declared residuals.
- **HITL rect (S4a):** challenge `Detection`/`Outcome` carry first-visible
  `selector`/`frame`/`rect_css` (page CSS px, frame-owner chain; absent when
  unknown) and origin-only `url`. Rect only — no clip/stream/click/resume.

Superseded counts (`pdf` off, verified from `surface.rs`/`tools()`):
linked 34 → 35, Plain 32 → 33, Execute 6 (unchanged; `fill_secret` is
Plain/All only, `lease` is Plain+Execute), all_mcp 33 → 34. **The frozen
ephemeral-v1 binary (`bdd22a5`) includes none of §12/§13.** Local gates and
honest gaps (fake-driver `fill_secret`, Chromium-skipped HITL e2e, no
session/`fill_secret` stress scenario yet): `docs/federation-v1.md`;
OpenBao 2.7.3 lab evidence/corrections: `docs/openbao-lab.md`.

## 14. Post-v1 addendum — federation close-out (S4b–S4d, enforcement, HTTP resolver)

One MCP only (same `browse mcp` binary/config); this addendum sits on §13
without rewriting it, and makes no performance claim.

- **HITL S4b–S4d (`hitl`, 8th fork addition):** per-tab challenge session
  with `start`/`frame`/`click`/`status`/`resume`. `frame` crops the challenge
  element from a clip-less viewport capture (never a CDP clip on a visible
  tab); `click` takes `fx`/`fy` fractions, re-resolves the rect and uses the
  normal click path; a step that cannot complete returns
  `fallback:"handoff"`. The session is in memory, expires (default 600 s),
  has no cancel action, and the phone/PWA UI is **out of scope here** (private
  by design). browse never solves a challenge; captcha/2FA/SMS/selfie/payment
  remain operator gates via `handoff`.
- **Opt-in lease enforcement:** `OPENCODE_BROWSER_LEASE_ENFORCE` (`write`/
  `all`, default off) makes gated write tools refuse unless the caller holds
  the tab's live lease; §13's "remains advisory" is the default, not the only
  mode. It is a policy on a forgeable session header (correlation, not
  authentication), has no mid-call re-check, and does not gate `hitl`.
- **Generic HTTP resolver client:** the public fork now ships
  `HttpSecretResolver` (`OPENCODE_BROWSER_SECRET_RESOLVER_URL`/`_TOKEN`),
  still with **no provider-specific client**; the adapter/sidecar is a
  private deployment. Unset = fail closed.
- **Local OpenBao 5/3 drill:** config-mode Raft, real 5 shares/threshold 3,
  seal/unseal, declarative audit, AppRole, snapshot/RPO, restart-sealed,
  rotation, fresh restore, canary-clean audit (110/110). This closes local
  Shamir evidence, not production deployment; the production host, TLS,
  rekey and seal monitor stay out of scope.

Superseded counts (`pdf` off, verified from `surface.rs`/`tools()`):
linked 35 → 36, Plain 33 → 34, Execute 6 (unchanged; `hitl` and `fill_secret`
are Plain/All only, `lease` is Plain+Execute), all_mcp 34 → 35. **The frozen
ephemeral-v1 binary (`bdd22a5`) includes none of §12–§14.** Detail and
residuals: `docs/federation-v1.md`, `docs/federation-close.md`,
`docs/openbao-lab.md`.
