# Rowser — support, privacy, license and notices

> **Pilot 0.0.1**, initial/in evolution/to be tested; no GA, no declared SLA. Formal acceptance
> of any phase belongs to the operator. Detailed technical guarantees in
> [`SECURITY.md`](SECURITY.md) and [`VAULT-AUDIT.md`](VAULT-AUDIT.md).

## 1. Support

- **Channel:** issues/repos at `ephemeral-co/rowser` (private in the V1 consolidation, docs) and
  `ephemeral-co/rowser-mcp` (public fork, default `dev`; integration branch
  `rowser-integration`). There is no paid support channel/SLA at this stage.
- **When reporting:** declared version (pilot 0.0.1 / internal `--version`), exact command,
  gate used (F/G1/G2/pinned Chrome) and logs **without** secret/PII/token. Never paste a
  secret value, cookie, TOTP code or seed into an issue/chat/log — use `vault://` refs.
- **Round trip:** the updater does not query the upstream service by default; updates only with
  an explicit `OPENCODE_BROWSER_RELEASE_SERVICE` (see [`QUICKSTART.md`](QUICKSTART.md)).
  Surface rollback = `--profile legacy` or `ROWSER_PROFILE=legacy` (35/36); release rollback
  follows the repo runbook (no force-push).

## 2. Privacy

- **Secret only as a ref:** `vault://<media>/<field>` is a logical name; values are
  resolved in the vault and filled blindly (`[hidden: N characters]`). No value
  appears in log, audit, snapshot, UI, telemetry, commit or report.
- **Metadata only:** audit/telemetry use Swarm ids, origin `scheme://host`, state,
  TTL, `jti_hash` and counters — never page text, typed text, cookie or code.
- **B10:** a revealed password field blocks capture (snapshot/eval/stream/SoM/HAR)
  until it returns to `type=password`; pixels are not redacted.
- **The browser profile is a credential:** persistent sessions/cookies of the remote profile are
  treated as secret (never clear by automation, never export in an asset).
- **This documentation** contains no PII and no secret values; `vault://…` refs in
  examples are example logical names. The published history of `ephemeral-co/rowser` was
  sanitized on 2026-12-16 (single root commit, GitHub noreply identity, no personal data in
  tree or history); old objects may remain in private GitHub caches until a support purge.
  The repo stays private until the operator decides visibility (see [`V1-BACKLOG.md`](V1-BACKLOG.md)).

## 3. License

- The current tree carries **MIT** ([`LICENSE`](../../LICENSE), inherited from upstream
  `anomalyco/browse`, © 2025 opencode) with attribution in [`NOTICE`](../../NOTICE).
- **D3 remains open:** the open-core direction (Apache-2.0 for engine/protocols) is an operator
  decision and was **not** applied — no new license was invented in this
  consolidation. Until a contrary decision is recorded, the existing MIT applies in both repos.
- Fork not affiliated/sponsored by OpenCode/anomalyco; third-party brands are not
  used in assets/copy. Redistributed Chromium/CEF (when there is a runtime) require
  embedded `LICENSE`/notices/`CREDITS` before shipping.

## 4. Notices

- Upstream: `anomalyco/browse` (commit and obligations in the root `NOTICE`).
- This fork: Rust modifications (tools `extract`/`network_har`/`download`/`job_status`/
  `job_cancel` in the fork's v1 + Rowser layers documented in `docs/rowser/`), under the
  same MIT license of the tree, with the fork copyright preserved in `NOTICE`.
- Original brand assets in `brand/` (preserved, not redrawn); V1 derivatives in
  [`assets/v1/`](assets/v1) are crop+scale of the original raster (D-VD2-s), with no standalone vector
  until the brand owner provides one.
