# ephemeral-v1 — fork release (capacity, no speed/lightness claim)

> Status: release final (gap-sweep/docs commits on `ephemeral-v1`; Rust
> code identical to `bdd22a5`, frozen binary sha256 `4f0b9438…`). The CP5
> verdict below is measured (F5): KILL on timing — this is a capacity
> release. The isolated T8 diagnostic (below) is recorded; it does not
> change the CP5 verdict.

> **Post-v1 addendum — federation `lease`:** this note is the frozen
> `ephemeral-v1` record (Rust identical to `bdd22a5`, binary sha256 above).
> Branch `federation-mcp` adds the generic `lease` tool as a 6th fork
> addition on the same `browse mcp` binary — it is **not** in that frozen
> binary. With it, the counts below are superseded: fork linked 33 → 34,
> Plain 31 → 32, Execute 5 → 6, all_mcp 32 → 33 (`pdf` off; the 26 upstream
> tools remain intact). See `docs/federation-v0.md` and "Post-v1 addendum"
> below. No performance claim is made for either slice.

> Fork addendum (ephemeral-browse): describes modifications to upstream `anomalyco/browse` @ `8901003`. Upstream code and documentation remain under the MIT License in `LICENSE` (© 2025 opencode). This addendum © 2026 ephemeral-browse contributors, MIT License.

Unofficial fork release of the upstream `browse` MCP server/relay, based on
**`anomalyco/browse` 0.3.1 @ `890100386ccc4fd6de7d57cdfeebb604e16d7015`**
(`fix(extension): tab list lookups no longer restart the idle close clock (#542)`),
plus 5 scrape/job tools and 3 fix themes on branch `ephemeral-v1` @
`bdd22a5919c29d3a4e7b74f0a91919bef8a6f6ae`. Fork: `campanafernando/ephemeral-browse`.

## Disclaimer / attribution

- **Non-official fork.** This is not published by, endorsed by, or affiliated
  with Anomaly/opencode or the upstream `browse` project. Upstream names,
  branding, extension manifest/ID and `OPENCODE_BROWSER_*` env vars are kept
  unchanged in v1 (see Limitations).
- Based on `anomalyco/browse` @ `8901003`, package version **0.3.1**, MIT
  License, Copyright (c) 2025 opencode (upstream `LICENSE`, kept intact in
  this fork). Fork additions are MIT under the same license terms
  (see [NOTICE](../NOTICE)).
- The upstream Chrome extension (protocol v3) is **not** forked in v1: use the
  upstream extension artifact as-is. Only the Rust engine/MCP/relay binary
  differs.

## What is new (5 tools)

The 26 visible upstream tools are preserved byte-identical (names, schemas,
descriptions; baseline fixture `baseline/tools-list.json`), verified on 3 MCP
surfaces (Plain 26 / Execute 3 / all-MCP 27, `pdf` Labs off). New tools are
added on top; `job_status`/`job_cancel` are also visible on the Execute surface.

| Tool | What it does | Key limits (v1) |
|---|---|---|
| `extract` | Structured extraction from the current tab page: exactly one of CSS selector / XPath / `json_ld`, optional `fields[]` columns, optional JSON-Schema subset (`type/properties/items/required` only — any other keyword is an error), `required[]`, `dedupe_key`, no LLM in the engine | rows ≤ 1000 (default `limit` 100); cell ≤ 10 000 chars; output ≤ 1 MiB default, 5 MiB max (`MAX_OUTPUT_BYTES = 5 * MIB`, `scrape.rs:24`); timeout default 30 s, max 120 s; returns `{job_id,rows,row_count,truncated,dropped_schema,dropped_required,duplicates_removed}` |
| `network_har` | Exports the tab's **existing** capture (started via upstream `network` tool) as a redacted HAR 1.2 file in the file roots; credentials always redacted (headers, URL query, bodies), no opt-out in v1; does not start/stop capture | export ≤ 25 000 000 bytes (`scrape.rs:31`); waits ≤ 10 s for in-flight finalizers; returns `{job_id,path,entries,bytes,sha256,truncated,omissions,pending}` — `pending > 0` means a partial HAR |
| `download` | Downloads a file into the file roots via in-page fetch (no custom headers/cookies), atomic write via `.part` file + rename; existing destination needs `overwrite:true` | **same-origin only, ≤ 5 MiB** (`5 * MIB`, `scrape.rs:29`; "download is same-origin only in v1", `scrape.rs:1304`); exactly one of `url`/`selector` plus `path`; returns `{job_id,path,bytes,sha256,status,idempotent_hit}` |
| `job_status` | Status of a scrape job by `job_id`: `running\|completed\|failed\|cancelled\|input_required`, with result/path/sha256 when finished | in-memory registry, last **128** jobs (`MAX_REGISTRY`, `scrape.rs:28`); unknown/pruned id = actionable error |
| `job_cancel` | Cooperatively cancels a running scrape job; cancelling a completed/already-cancelled job succeeds idempotently and returns its status | cancel does not undo effects already committed (e.g. a finished download rename) |

All three work tools register a job before executing, are synchronous by
default (`async:true` returns `running` immediately), and accept an
`idempotency_key`. One scrape job per tab (busy error names the running job).

## Fixes on top of the 5 tools (3 themes, 4 commits)

1. **HAR omissions + actionable `json_ld` errors** — `c3183f1`:
   `network_har` now reports `omissions` (bodies dropped during redaction)
   instead of silently discarding them (`scrape.rs:954` in the pre-fix code);
   invalid `json_ld` is an actionable parse error (partial results report
   `parse_errors`), not a silent `rows=[]`.
2. **Drain-before-export for HAR** — `f899fa8`: `network_har` waits (bounded
   10 s) for pending capture finalizers before snapshot/export, so a HAR
   exported under load no longer silently returns `entries=0` (measured race:
   22/140 exports under load before the fix; 40/40 `entries=1,pending=0`
   after, in the T5 gate). The `pending` count is reported, never hidden.
3. **Actionable invalid field selectors** — `319ba68` + `bdd22a5`: invalid
   `extract` field selectors surface as `field_errors`/`field_error_first`
   (or a parse bail naming the field) instead of silent `null` columns; a
   structural Rust-side check (unbalanced quotes/brackets/parens, trailing
   combinator) catches the exact Chrome error-recovery case
   (`CSS.supports(...)` returns `true` for an unbalanced selector) **before**
   page eval. Grammar-valid-but-balanced selectors still rely on in-page error
   reporting (declared residual, see Limitations).

## Evidence

- Unit/contract: workspace `cargo test` 583P/0F/1I at `71d2a55`
  (lane `build-t1`), capture lib 63 passed at `bdd22a5` (lane `build-fix3b`).
- E2E (lab, relay+extension): new-tools matrix 34/34, 2 workers
  `crossings=0`/orphans=0 (F4/CP4 conditional, then fixes above); security
  pass T4b 8/8 lines; soak T7 15 137 iterations, 0 violations.
- Regression: 26 tools byte-identical ×3 surfaces (F1/F3/T1/T4b hashes).
- Honest non-claim: "lighter than upstream" was **not** demonstrated
  (fork binary +1.5% vs upstream @pin build; idle RSS equal within noise, T5).

## CP5 verdict (F5 APPLY-1, measured) — KILL timing; capacity release

F5 ran the frozen own-site checklist (69 items, 19 critical) item-by-item in
a local lab, unattended. Operator decisions at the gate: local lab only
(own site served in the lab, production browser untouched); item-by-item on
a pre-frozen checklist; no operator during (CAPTCHA/login would be a blocked
item, never bypassed); lightness measured upstream × fork and reported
honestly, including when ≤ upstream was not met.

- **Agreement 100%** (69/69 items; critical 19/19; screenshots
  byte-identical) — fork output = upstream output on this checklist.
- **Wall time: upstream 13,145 ms vs fork 13,526 ms (−2.9%)** — below the
  20% iterate floor of the pre-registered gate (pass ≥30% faster, 100%
  critical agreement). **Verdict: KILL** for any speed/value claim. The
  common cost dominates both runs (screenshots ~6 s + fills ~5.8 s).
- **No lightness claim**: fork binary +1.5% vs the upstream @pin build
  (+1.53% in F5); cold-start and idle-RSS differences are noise-equal
  (T5+F5).
- The structured slice (struct/cta/audit/download) measured ~22% faster,
  but it is <1 s of a 13 s checklist — **preliminary diagnostic, not a
  claim**.
- Consequence: v1 ships as a **capacity** release (5 tools proven E2E,
  26 tools intact). R1/R2/R5 do not start on this evidence.

> **T8 diagnostic (isolated lane, class S; diagnostic only — the CP5 KILL
> above stands unchanged, and no speed/lightness claim is made):** on a
> clean-load host the tool-slice measured tie/loss overall — extract-1000
> tied (14 vs 14 ms median), fields5 measured +7% slower on the fork
> (45 vs 42 ms), and loop20 was within noise (−5.5% median, ranges
> overlapped); the HAR export op was faster (−42% median) but delivers a
> different artifact (redacted HAR file, capture alive) than the upstream
> equivalent (inline exchanges, capture ended), so that result is
> **preliminary/not-a-claim** (HAR-only). Fork concurrency rose
> monotonically 38.0→60.6→90.4 ops/s at N=1/2/4, but **N=8 concurrency was
> INCONCLUSIVE in the T8 lab** (Chrome crash, 2 attempts, section stopped —
> no N=8 number claimed; T5 had measured N=8 before, at 93.2 ops/s on the
> older binary). Post-workload relay VmRSS (fork 107–133 MB vs upstream
> 39–40 MB after the A blocks; idle RSS ~equal) is a high-water retention
> observation **flagged as follow-up**, not an idle-lightness verdict.

## Install from source (v1 has no npm package, no auto-update)

Prerequisites: Rust **1.99.1** (upstream CI pin), `git`, a Chromium-family
browser with the **upstream** browse extension loaded (unchanged in v1).

```sh
git clone https://github.com/campanafernando/ephemeral-browse.git
cd ephemeral-browse
git checkout ephemeral-v1        # branch tip; once released: git checkout tags/ephemeral-v1
cd rust
cargo build --release            # produces rust/target/release/browse
```

Then point your MCP client at that binary (`browse mcp` is the stdio MCP
entrypoint) or run it as the relay (`browse serve`, port from
`OPENCODE_BROWSER_PORT`, default upstream behaviour unchanged). The internal
binary name is still `browse` in v1; the release package renames the copied
file to `ephemeral-browse` (below) — invoke it by whatever path you copied it to.

## Release artifact naming (package rename only — no upstream version bump)

The v1 release package renames the binary file to `ephemeral-browse` **in the
package only**. The repo keeps the upstream binary name (`[[bin]] name =
"browse"`, `rust/crates/browse/Cargo.toml:7-9`) and upstream version `0.3.1`
everywhere, so `--version` still prints the upstream version — by design there
is no fork version string in v1.

Release asset (host arch `x86_64`):

- `ephemeral-browse-ephemeral-v1-x86_64-linux.tar.gz` — contains `ephemeral-browse`
  (renamed copy of `target/release/browse`), upstream `LICENSE`, `NOTICE`,
  and these release notes as `RELEASE-NOTES.md`.
- `ephemeral-browse-ephemeral-v1-x86_64-linux.tar.gz.sha256` — verify with
  `sha256sum -c` before use.

**Upstream release tooling skipped/deferred for this fork release** (upstream
flow: `RELEASING.md:48-70`; the inherited `.github/workflows/release.yml` is
**deleted in this fork** — its push-to-`dev` trigger would run the
npm/Chrome-Web-Store/release-service publish chain with upstream AWS OIDC
secrets on the fork. `ci.yml` (test-only, `contents: read`) and `perf.yml`
(report-only, `contents: read`, no publish/secrets) are kept; fork releases
are manual `gh` only):

- `plan` version-bump logic and the `tag` job that commits versions into the
  5 upstream version files — `cli/package.json`, `package.json`,
  `public/manifest.json`, `rust/Cargo.toml`, `rust/Cargo.lock` — plus
  `changelog/<version>.md`, and pushes `v<version>` via the release deploy key.
  Replaced here by: annotated tag `ephemeral-v1` on the release-prep commit
  (Rust code identical to `bdd22a5`), no version commit.
- `build` job's extension zip + npm launcher tarball + `release:check`
  artifact attestation checks (extension is unchanged upstream; no zip shipped).
- `build-binary` multi-target matrix (11 targets, `BROWSE_VERSION`/
  `BROWSE_BUILD_ID` baked per new upstream version) — deferred; the v1 asset
  is the single-platform from-source build named above.
- `build-binaries` npm platform tarballs (`opencode-browse-<target>-<version>.tgz`)
  and their install/relay/npm smoke matrix.
- `sign-macos` / `sign-windows` (optional upstream, off by default) — deferred.
- `attest` Sigstore build provenance — deferred.
- `publish-release-service` to Anomaly's release service (`anoma.ly`) — deferred.
- `publish-npm` (`@opencode/browse` + `@opencode/browse-<target>`) —
  **explicitly not done in v1** (no npm publish).
- `publish-cws` Chrome Web Store upload/review — deferred (extension unchanged).
- Upstream `publish-github-release` script — replaced by the manual
  `gh release create` sequence in `checklist.md`.
- `push-release-to-dev` (release commit back to upstream-style `dev`) — not done;
  `ephemeral-v1` is never merged into `dev` for this release.

Post-v1 (only when a real case justifies it, in one tested block): upstream-fit
version bump across the 5 files, extension manifest/ID rename, `OPENCODE_BROWSER_*`
dual-read, npm/bins rename — per scope-v1 D1/§7.9.

## Rollback (user side)

Go back to the upstream 0.3.1 binary — nothing needs migration:

1. Point your MCP config back at the upstream `browse` binary
   (`@opencode/browse@0.3.1` via npm/npx, or the upstream install script).
2. The extension, browser profile and pairing never changed in v1, so they
   keep working with the upstream binary untouched.
3. Scrape jobs are in-memory in the fork relay: they are already gone on
   restart (see Limitations) — no cleanup needed. Files written by
   `download`/`network_har` stay in your file roots; delete any you don't want.
   Downloads are atomic (`.part` + rename), so a destination is either the old
   file or the complete new file.

(Fork-side rollback of a bad GitHub tag/release: `checklist.md` §Rollback.)

## Post-v1 addendum — federation `lease` (branch `federation-mcp`, not in the frozen v1 binary)

One MCP only: the same `browse mcp` binary/config exposes `lease`; no wrapper,
service or Docker change (rebuild/replace the binary to ship).

| Tool | What it does | Key limits (v0) |
|---|---|---|
| `lease` | `acquire`/`renew`/`release`/`status`/`list` one writer per tab for N workers; `fencing` increments on every new grant and is monotonic per tab | `ttlSeconds` 1–3600, default 60; advisory only — no other tool checks it in v0; in-memory, lost on relay restart (fencing resets); `owner` is an explicit label, no session identity |

Counts with `lease` (`pdf` off): linked 34, Plain 32, Execute 6, all_mcp 33
(superseding the 33/31/5/32 quoted in the v1 sections above). Stress:
`lease-race` needs the built Rust binary —
`BROWSE_STRESS_BINARY=<built rust browse> node stress/run-scenarios.ts --only lease-race`
(the default TS CLI has no `lease`); local gate = cargo unit + MCP tests.

## Known limitations (v1, declared)

- **Jobs are in-memory and lost on relay restart** (`scrape.rs:1-4`: "Jobs live
  in memory … Everything is lost on relay restart"). Registry keeps the last
  128 jobs; after a restart or prune, `job_status`/`job_cancel` return an
  actionable "unknown job_id … lost on relay restart" error. Durable PG jobs
  are post-v1 (R1).
- **Lease scope = the 5 new tools only.** One scrape job per tab is enforced
  among `extract`/`network_har`/`download`; legacy page tools on the same tab
  may still interleave (unchanged upstream behaviour, `scrape.rs:2-4`).
  Operating rule in v1: 1 tab per scrape job, by agent discipline too. (The
  post-v1 generic `lease` above is separate and advisory: it enforces nothing
  in v0.)
- **`download` is same-origin only, ≤ 5 MiB**, in-page fetch with no custom
  headers/cookies (`scrape.rs:1299-1304,1591`). Cross-origin targets need
  `navigate` to that origin first, and only within upstream allowlist rules.
  `download`'s `selector` argument is not Rust-validated (selection-layer
  error in page; recheck case 7: actionable error, no file written).
- `extract`: ≤ 1000 rows, ≤ 10 000 chars/cell, ≤ 5 MiB output (1 MiB default);
  schema subset only; selectors that are balanced but grammar-invalid depend
  on the in-page error layer (`field_errors` for css fields, page throws for
  the main selector; unit-tested, E2E-proven only for the traction case);
  `xpath`-source css fields whose selector Chrome error-recovers without
  throwing degrade to silent `null` (declared residual, T7/fix lanes; full
  table in `docs/scope-v1.md` §11).
- `network_har`: ≤ 25 MB export; if the 10 s finalizer wait times out the HAR
  may be partial (`pending > 0` is reported, not hidden); redaction is always
  on (no opt-out) and unavoidable body drops are counted in `omissions`.
- **Upstream core harness does not run against the Rust relay (410).**
  `run-scenarios --tag core` uses the TS-only `session_new` → `/cli/` routes →
  HTTP 410 `LEGACY_CLIENT`. This is upstream-by-design at `8901003`, identical
  for the upstream binary — **not** a fork regression (lane `build-t6`:
  plain-surface 17/17 ops identical upstream vs fork, fork = upstream + 5 tools).
- **Handoff click NÃO-TESTADO** (not tested): neither the real-human nor
  the synthetic click-through was exercised E2E (blocked by the same
  upstream design; the tool returns an actionable timeout without dropping
  the relay — lane `build-t6`). Real human handoff flow is unchanged
  upstream behaviour.
- No npm package, no install script, no auto-update for the fork in v1:
  install/update = rebuild from source (above) or replace the binary file.
- Fork binary measured +1.5% larger than the upstream @pin build; no
  "lighter" claim is made for v1.
- Extension branding/ID, env vars (`OPENCODE_BROWSER_*`), relay port and
  protocol v3 remain upstream in v1 (rename = post-v1, scope §7.9).

## Post-v1 addendum — session-bound `lease` + `fill_secret` + HITL rect (not in this release)

This note remains the frozen ephemeral-v1 record (Rust identical to
`bdd22a5`). A later branch build (not this binary) adds, on the same single
`browse mcp`: MCP session→lease-owner binding (`_meta["ai.opencode/sessionID"]`
→ `OpenCode-Browser-Session` header; correlation, **not authentication**;
`lease` remains advisory/in-memory), generic `vault://` + `fill_secret`
(no provider client in the public fork; fails closed with no private
resolver; frame-URL + origin↔ref pair binding; per-tab redaction; the site
still receives the value), and the S4a challenge rect
(`selector`/`frame`/`rect_css`, origin-only outcome `url`; rect only).

Counts (`pdf` off, verified from `surface.rs`/`tools()`): linked 35 /
Plain 33 / Execute 6 / all_mcp 34 — superseding the `lease`-only 34/32/6/33
and the v1 counts quoted above. `lease` is Plain+Execute; `fill_secret` is
Plain (+All) only. **The frozen ephemeral-v1 binary includes none of
`lease`, session binding, `fill_secret` or the challenge rect.** Detail:
`docs/federation-v1.md`, `docs/federation-v0.md`, `docs/openbao-lab.md`.
No performance claim is made for this slice.

## Post-v1 addendum — federation close-out (S4b–S4d, lease enforcement, HTTP resolver)

Not in the frozen ephemeral-v1 binary. On the same single `browse mcp`:

- `hitl` (8th fork addition): per-tab challenge session,
  `start`/`frame`/`click`/`status`/`resume`; cropped stills from a clip-less
  viewport capture, fraction click through the normal click path,
  `fallback:"handoff"`. In-memory, default 600 s deadline, phone UI private.
- Opt-in lease enforcement: `OPENCODE_BROWSER_LEASE_ENFORCE=write|all`
  (default off) refuses gated write tools unless the caller holds the tab
  lease. The lease is still advisory by default, and session identity is
  correlation, not authentication.
- Generic `HttpSecretResolver` client, configured by
  `OPENCODE_BROWSER_SECRET_RESOLVER_URL`/`_TOKEN`; no provider-specific
  client ships, and the private sidecar is a deployment concern.
  Unset = fail closed as before.
- Local production-like OpenBao drill with real 5/3 Shamir, snapshot/restore
  and rotation: 110/110 checks. Local evidence only, not a production
  deployment claim.

Counts (`pdf` off, verified from `surface.rs`/`tools()`): linked 36 /
Plain 34 / Execute 6 / all_mcp 35, superseding 35/33/6/34. `lease` is
Plain+Execute; `fill_secret` and `hitl` are Plain/All only. Detail:
`docs/federation-v1.md`, `docs/federation-close.md`, `docs/openbao-lab.md`.
No performance claim is made for this slice.
