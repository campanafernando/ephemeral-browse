# Releasing Rowser

Rowser is the pilot 0.0.1 (internal version `0.4.0`). One version ships the extension zip, the npm launcher
`@ephemeral/rowser` and the `rowser` binaries. Nothing in this tree publishes a release yet: the upstream publish
pipeline was removed so it could never run with upstream secrets, and publishing is an operator gate. This document is
the map of what exists, what is a dry run, and what is still upstream-derived.

## Names

| What | Name | Defined in |
| --- | --- | --- |
| Rust binary | `rowser` (legacy alias `ephemeral-browse`) | `rust/crates/browse/Cargo.toml` (package `rowser`) |
| npm launcher | `@ephemeral/rowser` | `cli/package.json`, `rust/npm/package.json` |
| npm platform packages | `@ephemeral/rowser-<target>` (11 targets) | `scripts/npm-package.ts` |
| Extension zip | `browse-extension-<version>.zip` (legacy file name) | `scripts/package.ts` |
| Product repository | `ephemeral-co/rowser` (private, D2 assumption); public fork `ephemeral-co/rowser-mcp` | `docs/rowser/V1-BACKLOG.md` §5 |

The npm name is `cli/package.json`'s, `@ephemeral/rowser`, not upstream's `@opencode/browse`. The `opencode-browser*`
bin names and the `OPENCODE_BROWSER_*` environment variables stay: they are compatibility aliases that agents and the
Rust runtime already use. The Cargo package is `rowser` even though its directory is `rust/crates/browse`, and the
internal crates keep their `browse-*` names to preserve merges with the MIT upstream `anomalyco/browse`.

## What runs today

- `bun run release:check` — the local dry run. It checks that the version agrees across `cli/package.json`,
  `package.json`, `public/manifest.json` and the Rust workspace (`rust/Cargo.toml`, `rust/Cargo.lock`); checks the
  embedded UI shell (`bun run build:ui` must have written `rust/crates/browse-relay/ui-dist`, its `ui-build.json`
  version and budget); builds the
  extension zip (`scripts/package.ts`) and the npm launcher tarball (`scripts/npm-package.ts`); runs
  `scripts/check-artifacts.ts` on both; and writes `release/SHA256SUMS`. `--versions-only` stops after the version
  check, `--platform-tarball <file>` also installs the launcher next to a platform package and starts its relay and MCP
  server.
- `bun run release --draft [notes.md]` — drafts `release-notes.md` from the commits since the last `v*` tag.
- `bun run release check` — dispatches the Release workflow's check run with `gh`.
- `.github/workflows/ci.yml` — extension and script checks (`release:check` included), Rust clippy/tests, and the
  linux-x64 package built with `cargo zigbuild` (glibc 2.17), packed, installed and exercised through the npm launcher.
- `.github/workflows/perf.yml` — report-only browser performance on a real Chrome; it never fails a PR for a result.
- `.github/workflows/release.yml` — **dry run only**: `workflow_dispatch` with `contents: read`, no environment and no
  secrets. It runs `release:check` and rejects a dispatch with a bump or version, since there is nothing to publish
  into.

## Scripts

| Script | Does |
| --- | --- |
| `scripts/version.ts` | `set <version>`: writes the version into `cli/package.json`, `package.json`, `public/manifest.json`, `rust/Cargo.toml` and `rust/Cargo.lock` |
| `scripts/package.ts` | builds and zips the extension |
| `scripts/npm-package.ts` | `main`: the `@ephemeral/rowser` launcher; `platforms`: one `@ephemeral/rowser-<target>` package per build |
| `scripts/check-artifacts.ts` | checks the extension zip and the npm tarballs (contents, permissions, package metadata, a real install) |
| `scripts/release-check.ts` | the whole `release:check` dry run |
| `scripts/binary-size.ts` | measures a binary and compares it with its own target's baseline (below) |
| `scripts/release.ts` | drafts notes and dispatches the Release workflow |
| `scripts/changelog.ts` | lints a `changelog/<version>.md` entry and prints its GitHub release body |
| `scripts/release-registry.json` | template for the release-service registry entry; it is not registered |

## Binary size (B5)

`scripts/binary-size.ts` measures a release binary per target and compares it **only** with that target's entry in
`scripts/binary-size-baseline.json`:

```sh
bun scripts/binary-size.ts --target linux-x64 --binary rust/target/.../rowser --strict
bun scripts/binary-size.ts --target linux-x64 --binary rust/target/.../rowser --update
```

CI measures the `linux-x64` zigbuild binary after building it. A target without a baseline entry is recorded, never
compared with another target: the host build measured 10,120,656 B while the historical glibc/zigbuild number was
about 9.15 MB, and those are different targets, not a regression. A baseline is seeded from a real CI run with
`--update`. `--strict` fails only when the same target grows more than 10% over its baseline.

## Not wired in this tree (operator gates)

- Publishing to npm, the Chrome Web Store or the Anomaly release service; macOS/Windows signing; tags and GitHub
  releases; the dev channel. `.github/workflows/release.yml` is a check run and does none of it.
- `.github/release/*.sh` are upstream-derived release scripts. They still use the upstream `@opencode/browse`,
  `opencode-browse-*` tarballs and `anomalyco/browse` references, and they expect a publish workflow that no longer
  exists. Do not run them until a lane that owns them updates them.
- `install`, `install.ps1` and `src/status/install.ts` still point at `@opencode/browse`; `public/manifest.json` still
  carries the upstream "OpenCode Browse" name. Those are outside this document's tree scope and are tracked by the V1
  backlog and the docs lanes.
- `scripts/release-registry.json` keeps the upstream-shaped entry with the identity changed to `ephemeral-co/rowser`
  (`refs/heads/main`, the D2 product repo). Its publisher ids and environment were removed rather than invented;
  complete them from the GitHub API before opening a registry PR on the release service.

No release secret lives in this repository. Never put a token, key or password in a workflow, a script or a package
metadata file.
