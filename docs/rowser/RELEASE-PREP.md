# Rowser — release preparation (local, 2026-12-17)

> **Status:** local release-prep only. Pilot **0.0.1** (internal `0.4.0`), no GA, no release
> published, no signing key, no CI run, no workflow publication. Formal acceptance and release
> gates belong to the **operator**. This note records the measured state, the local changes in
> `rust/script/release.sh` / `.github/workflows/ci.yml`, the reproducibility and
> checksum/signing gaps, and the open operator gates. The release map itself is
> [`RELEASING.md`](../../RELEASING.md).

## 1. Measured current state

| Area | Measured |
| --- | --- |
| Version | Pilot **0.0.1** declared; internal `0.4.0` in `cli/package.json`, `package.json`, `public/manifest.json`, `rust/Cargo.toml:21` and `rust/Cargo.lock`; latest changelog is `changelog/0.4.0.md`; **Q1 version open** (see §5) |
| Release profile | Already tuned in `rust/Cargo.toml:44-49`: `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "abort"`; hot dependencies (`png`, `fdeflate`, `miniz_oxide`, `flate2`, `simd-adler32`, `crc32fast`, `serde_json`, `base64`, `rquickjs-sys`) at `opt-level = 3` (`rust/Cargo.toml:51-78`). **No profile change by this lane**; further tuning needs trigger + bench + gate (M3 open) |
| Toolchain / locks | `rust/rust-toolchain.toml` pins Rust 1.99.1; `rust/Cargo.lock` v4 built with `--locked`; `package.json` pins `bun@1.4.4` with `bun.lock`; CI pins zig 0.16.0 and cargo-zigbuild 0.24.1 with SHA-256 (`ci.yml:21-25`) |
| Release build script | `rust/script/release.sh`: 7 targets (linux-x64/arm64 GNU+musl, darwin-arm64/x64, windows-x64); Linux GNU pinned to glibc 2.17; Windows non-host via `cargo xwin build` + static CRT; prints `<target> <size> <sha256>` per binary; writes `rust/dist/SHA256SUMS` (relative paths; `rust/dist` is gitignored) |
| Existing dry-run checks | `bun run release:check`: version agreement across 5 files, TS↔Rust protocol parity, UI shell budget from `rust/crates/browse-relay/ui-dist`, extension zip + npm launcher checks (`scripts/check-artifacts.ts`), writes `release/SHA256SUMS` for those 2 files (`scripts/release-check.ts:136-139`; `release/` is gitignored and rebuilt each run) |
| Workflows (in tree, **unpublished**) | `ci.yml` check job builds UI shell before `bun test ./test` (`ci.yml:55,67`) and keeps `release:check` after build/tests (`ci.yml:76`); `release.yml` is `workflow_dispatch` dry-run only, `contents: read`, rejects `bump != check` / `version` (`release.yml:8,26,55-59`), `build:ui` before `release:check` (`release.yml:65,68`); `perf.yml` is report-only and runs `build:ui` before `cargo build` for base and head (`perf.yml:70-77`) |
| Binary size baseline | `scripts/binary-size-baseline.json` has `targets: {}`; no fake host baseline. A real `linux-x64` CI run seeds it with `--update`; `--strict` fails only >10% same-target growth (`RELEASING.md` §Binary size) |
| Local tooling present | `node` v22.24.0, `npm`, `git`, `gcc`, `make`, `python3`, `tar`, `zip`, `unzip`, `sha256sum`, `gpg`/`gpgv`; `cargo`/`rustc`/`rustup` 1.99.1; `bun` 1.4.4 (not on default PATH) |
| Local tooling absent | `zig`, `cargo-zigbuild`, `cargo-xwin`; `cosign`, `minisign`, `cargo-auditable`, `cargo-deny`, `cargo-audit`, `cargo-bloat`; `shellcheck`, `jq`, `Xvfb`, `k6`/`oha`/`wrk`, `docker`, `java`/`gradle`. Only the host target (`x86_64-unknown-linux-gnu`) is installed in rustup; cross-target builds and signing were **not** run |

## 2. Local changes in this preparation

- `rust/script/release.sh`:
  - exports `SOURCE_DATE_EPOCH`: git commit time (`git log -1 --format=%ct`) unless set by the caller,
    falling back to `0` when git metadata is unavailable;
  - defaults `BROWSE_VERSION` and `BROWSE_BUILD_ID` to the Rust workspace version read from
    `rust/Cargo.toml` (the crate derives `VERSION` from `BROWSE_VERSION` or `CARGO_PKG_VERSION`
    and `BUILD_ID` from `BROWSE_BUILD_ID` or `VERSION`, so both become deterministic and equal);
  - adds `--remap-path-prefix=<rust-dir>=/build/rowser` and `--remap-path-prefix=<cargo-home>=/cargo`
    to `RUSTFLAGS` (preserving any caller `RUSTFLAGS`); adds
    `-C link-arg=-Wl,--build-id=sha1` on Linux targets; folds the Windows `+crt-static` flag into
    `RUSTFLAGS` so it is not dropped by the global flags;
  - keeps `--locked`, the target list and the stdout format; writes sorted `rust/dist/SHA256SUMS`
    with relative `<target>/<exe>` paths (`cd rust/dist && sha256sum -c SHA256SUMS`). It does not
    touch repo `release/` state or backups (`rust/dist` is gitignored).
- `.github/workflows/ci.yml`: check job now runs `bun run build:ui` **before** the parallel group
  that contains `bun test ./test`, so built-shell tests see the built UI on a clean checkout;
  `release:check` stays after the group. Action pins, permissions and secrets are unchanged.
- `.github/workflows/release.yml` and `perf.yml`: reviewed; `build:ui` ordering and dry-run-only
  invariants were already correct, so no edit.
- `scripts/check-release-prep.ts` (new): local static validator — `release.sh` executable/shebang/
  `bash -n`/required markers, workflow textual YAML sanity and 40-hex action pins, `ci.yml`
  `build:ui` ordering, `release.yml` dry-run-only invariants, `perf.yml` `build:ui` order, and a
  secret-pattern scan over `release.sh`, the three workflows and this document set. No network,
  no installs (it does not use a full YAML parser because there is no YAML dependency).
- `RELEASING.md`: documents `release.sh`, the manifest, `scripts/check-release-prep.ts`, Q1 and
  the operator gates, and links here.

## 3. Reproducibility gap checklist

- [x] `SOURCE_DATE_EPOCH` deterministic (git commit time, env override, fallback `0`) and exported
  by `rust/script/release.sh`.
- [x] `BROWSE_VERSION` / `BROWSE_BUILD_ID` deterministic (workspace version; crate defaults already
  align; no build timestamp is set by `release.sh`).
- [x] Compiler path remapping via `--remap-path-prefix` for the workspace and cargo home; no
  `.cargo/config.toml` added (outside this lane's owned files).
- [ ] Deterministic linker flags are only partially covered: Linux adds `--build-id=sha1`, but
  `zig`/`cargo-zigbuild`/`cargo-xwin` are absent locally, so this is **unverified**; macOS Mach-O
  UUID and Windows PE timestamp behavior were not explicitly wired or verified. Verify in CI or an
  operator build before claiming byte-identical binaries.
- [ ] Double-build byte compare is absent: no script/test builds the same target twice and compares
  `sha256`/`cmp`. Plan: build the same commit with identical toolchain/env in two isolated target
  dirs (or CI jobs), compare binary + manifest hashes; do it only where the cross toolchain is
  available on the operator/CI host.
- [ ] Build timestamps outside `release.sh`: the extension bundle embeds
  `OPENCODE_BROWSER_BUILD`/`new Date().toISOString()` (`vite.config.ts:12-15`; `scripts/package.ts:19`
  sets `OPENCODE_BROWSER_BUILD=now`), `ui-build.json` has a build stamp, zip entries keep staged
  mtimes (`scripts/package.ts:34`), and the launcher tarball stages fresh mtimes (platform binary
  packaging pins a fixed epoch in `scripts/npm-package.ts`). Those files are outside this lane and
  remain gaps.
- [ ] glibc 2.17 pinning exists only in the `release.sh`/CI shell command, not enforced by
  `release-check`.
- [ ] Embedded dependency manifest (`cargo-auditable`), SBOM and license/advisory gate
  (`cargo-deny`/`cargo-audit`) are absent; tooling installs need operator approval.
- [ ] Release profile tuning is unchanged here (already measured in `rust/Cargo.toml:44-78`); any
  further profile change needs trigger + bench and M3/OP-12 still open.

## 4. Checksum, signing and provenance plan

Current state:

- Extension zip + launcher tarball: `release/SHA256SUMS` (2 entries) written by
  `scripts/release-check.ts:136-139`; unsigned, rebuilt from scratch by each `release:check`.
- Binaries: `rust/dist/SHA256SUMS` written by `rust/script/release.sh` (relative paths); verify with
  `cd rust/dist && sha256sum -c SHA256SUMS`.
- Platform npm tarballs (11 targets in `scripts/npm-package.ts`): validated by
  `scripts/check-artifacts.ts`, but there is no combined `SHA256SUMS` covering them yet.

Plan (all signing/publish steps are operator-gated):

1. Emit one combined manifest covering the extension zip, launcher tarball, platform tarballs and
   release binaries with deterministic relative paths; keep it out of tracked repo state and
   never overwrite backups.
2. Sign a detached signature over the combined `SHA256SUMS` with an operator-held key: `gpg`/`gpgv`
   is present locally while `cosign`/`minisign` are absent. Decide between GPG/minisign detached
   signatures or keyless sigstore/cosign + GitHub attestations; keys/tokens never enter the repo,
   workflows, packages or logs. macOS Developer ID/notarization and Windows Authenticode remain
   absent.
3. Add provenance/audit only after operator approval for tool installs/policy: `cargo-auditable`
   embedded dependency data, `cargo-deny`/`cargo-audit` policy, SBOM, attestation. Do not add a new
   library without trigger + bench + ADR.
4. Before any publish workflow is wired: pin/vendor the release-service `client.sh` (the dormant
   upstream script executes a fetched script unverified), align registry/refs and verify
   out-of-band signatures/pinned checksums in installers rather than trusting a manifest from the
   same TLS origin.

## 5. Operator gates and open decisions (not self-approved)

- **Workflow publication:** the workflows are fixed in tree but **not published**; the `gh` token
  lacks the `workflow` scope (documented `gist, read:org, repo`). Operator: refresh with
  `gh auth refresh -h github.com -s workflow`, authorize publication explicitly, then run Actions
  and seed `scripts/binary-size-baseline.json` from a real `linux-x64` CI run with `--update`.
  `release.yml` stays dry-run only and rejects a bump/version dispatch.
- **Signing/publishing:** no release signing, tag, GitHub release, npm/CWS publish or release-service
  registry registration was done; `scripts/release-registry.json` is still a template. These are
  operator gates.
- **Version Q1:** declared pilot `0.0.1` vs internal `0.4.0` (5 files). `release:check` expects tag
  `v<version>` and `changelog/<version>.md`; the only changelog today is `0.4.0.md` and tags include
  `v0.4.0`. Decide the release version before tagging; do not bump or invent one here.
- **Stale upstream quarantine:** root `install` and `install.ps1` still point at
  `@opencode/browse`/upstream origin, `.github/release/*.sh` still use upstream names/branches and
  expect a removed publish workflow; **do not run or present them for Rowser**. `public/manifest.json`
  still carries the upstream display name; legacy `cli/` is ignored by CI though `scripts/version.ts`
  still reads `cli/package.json`. Fixes are outside owned files and deferred/operator-gated.
- **Token-rotation operator checklist (names only, never values):** the exposed local OpenCode
  service token incident requires an operator window: rotate through service restart/regenerate or
  the secret store, update callers (bridge/watchdog re-read state), verify only status codes
  (old → 401, new → 200), do not delete `service.json` (first-boot code deletes it), treat residual
  copies in predeploy backup/link bundles as operator-handled (backups are never deleted), and
  record completion without the value. Never `cat` secret configs or print tokens.
- **CI pre-existing state:** `bun test ./test` locally has 8 pre-existing failures (7
  `publish-cws` tests need missing `jq`, 1 `file-size` ceiling reflects existing Rust errors);
  `shellcheck` is absent locally and the CI check job shellchecks the stale `.github/release/*.sh`.
  No Actions run exists because workflows are unpublished.
- **Other open gates unchanged:** formal acceptance / §12-6 / GA / M3, OP-12 release gate,
  UI/data-UI gates, Railway cost/hard limit/mutations (OP-11), CEF amendment, low-cost V1
  provider/purchase/DNS/deploy.

## 6. Not done / operator-gated

- No publish, signing, tags, GitHub release, npm/CWS/release-service registration, workflow
  publication, Actions dispatch, release signing key or token rotation.
- No cross-target build verification (`zig`/`cargo-zigbuild`/`cargo-xwin` absent), no double-build
  byte compare, no binary-size baseline update and no fabricated host baseline.
- No `rust/Cargo.toml`/`Cargo.lock` profile or dependency changes; no new tools installed.
- No edits to canonical docs (`CONSOLIDATION.md`, `LAUNCH-CHECKLIST.md`, `LIMITATIONS.md`,
  `ROADMAP.md`, `README.md`), installer scripts, `scripts/package.ts`/`npm-package.ts`,
  `scripts/release-check.ts` or `.github/release/*`.
- No claim of publish, signing, CI run/pass, formal acceptance or GA.

## 7. Local validation

- `bash -n rust/script/release.sh`
- `node --experimental-strip-types scripts/check-release-prep.ts` (plain TS/JS-compatible; also
  runnable with `bun`)
- `git diff --stat` / `git diff` review of owned files only

The validator checks `release.sh` executable bit/shebang/syntax/markers, workflow textual YAML
sanity (no tabs, even indentation, required top-level keys, 40-hex action pins), `ci.yml` ordering
(`build:ui` before tests and `release:check`), `release.yml` dry-run-only invariants and
`perf.yml` `build:ui` order, plus secret-pattern scans of the release script, workflows and docs.
It does not invoke network, installs, builds or a full YAML parser.
