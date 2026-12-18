# Rowser — release and security status vs the F14 dossier (Topics 1 + 6)

> **Status (2026-12-17), F14 Lane A reconciliation, base `83fea04`.** Pilot **0.0.1** (internal
> `0.4.0`); formal acceptance = **operator**; **no GA**; **§12-6 open**; **M3 open**;
> **35/36 OFF / 46/47 ON**; protocol **v3**; no `//content`. The isolated code gate is
> **GREEN @ `83fea04`**: F 0 / G1 0 / DOC 0 / fallback 13/13 / docs-scan 0 / gscan 0, G2
> **1460 passed / 0 failed / 2 ignored** (the same two pre-existing ignored tests). TS checks
> (typecheck/build/build:ui/ui tests/release:check/release prep/mobile validate/folder shape)
> passed locally; the only TS failures remain the 8 pre-existing ones. Nothing was pushed,
> deployed, tagged, signed or published; live relay `:19988` pid `558` was untouched; no
> secret/PII is in this document. **No claim of GA, acceptance, public smoke or browser E2E
> pass is made.**
>
> **This document reconciles the stale F14 consolidated dossier (baseline 2026-12-16) against
> the current tree.** The dossier's numbers were written before code inspection and before the
> F13 Wave E/V lanes; where they differ, **current evidence wins** (marked `[C]`). F13 already
> delivered release prep (`RELEASE-PREP.md`), mobile prep (`MOBILE-PREP.md`), Railway/deploy prep
> (`RAILWAY-PREP.md`), bloat/perf plan (`PERF-BLOAT-PLAN.md`), UI/web hardening
> (`UI-WEB-READINESS.md`), relay/stream hardening (`RELAY-HARDENING.md`), stress harness
> (`STRESS-PLAN.md`), OpenCode-harness prep (`OPENCODE-HARNESS-PREP.md`), M3 protocol
> (`M3-BENCH.md`) and the r9 security audit; nothing closed there is redone here. Topic 6 detail
> lives in [`SECURITY-2FA-STEPUP.md`](SECURITY-2FA-STEPUP.md).

Markers: **`[C]`** current repo/measured evidence; **`[S]`** stale dossier or old-doc claim;
**`[G]`** external/research guidance not measured here; **`[P]`** proposal/trigger; **`[O]`**
operator gate (never auto-approved).

## 1. Current measured baseline (corrects stale numbers)

| Item | Stale dossier / old docs `[S]` | Current `@83fea04` `[C]` |
|---|---|---|
| Integration ref / gate | Dossier: `9f14af6`, 1449 pass, 1439/0/2 mentions; old canonical docs still cite F12 `@a0ed51e` 1449/0/2 | Integration branch `83fea04`; isolated final gate **1460/0/2**, F/G1/DOC/fallback/docs/gscan 0; counts 35/36 OFF + 46/47 ON; protocol v3 |
| `/ui/` budget | 18,400 B raw; index 8,163 B; 29 B headroom; JS 473 B; 36 shell tests | **18,348 B** total; index **8,051 B**; **141 B** headroom; CSS 7,474 B; JS 533 B; icons 2,290 B; minified (0 newlines/whitespace runs); `X-Frame-Options: DENY`; built-shell tests **44 pass / 3 files** |
| Pinned release build | None (dossier only mentions historical sizes) | Wave V pinned local binary **10,320,176 B**, SHA-256 `e5e88e243635a8389531a7baa7fcb11064c7ebe1d477b070d699cba970e6ce64`; fresh `ui-dist` index SHA-256 `d788bb987d8f2f4a225aa25a85c6b68719f16acfa2bd03fda5b18a17efb91047`, version `0.4.0` |
| Bloat delta | Dossier asks for profile/dep audit | e4: unused `anyhow` removed from `rowser-stream`, `chacha20poly1305` features tightened, `base64` aligned to 0.23; lock packages **253 → 252**; same-host fallback-ui host release **10,299,600 → 10,293,008 B (−6,592 B)** (`PERF-BLOAT-PLAN.md:37-67`). This is not the pinned linux-x64 build and not a CI baseline |
| Local staged `/ui/` smoke | None | 513/513 checks PASS against the F12 binary (e5 prep) and **344/344 PASS** built mode in Wave V stress (`RAILWAY-PREP.md:98-101`; Wave V report). Local isolated only |
| Stress / soak | Dossier says stress local approved; headed blocked | Wave V Phase B **PASS** on pinned binary: ramp 1/4/8/16 ×3 s 252,287 req 0 errors (p99 0.42–2.13 ms; RSS ≤11,256 KB), WS burst 100 ops 0 errors, 60 s soak 6,000/6,000 0 errors (p50 0.662 / p95 1.492 / p99 2.738 ms; RSS reclaim −1,490 KB; SIGTERM 201 ms); no browser launched; M3 remains **OPEN** |
| Browser E2E | Dossier: headed blocked by absent `wssh` | Wave V Phase A **BLOCKED**: remote Chromium host `chromium-10-157-42-49` cannot reach container loopback (`net::ERR_CONNECTION_REFUSED` to isolated port 38439); own tab closed, 7 existing tabs untouched, relay stopped; no public-bind/`:19988`/CDP workaround. Needs operator decision or local run |
| Harness check | Dossier: multi-harness design | Wave V Phase C **PASS**: all 46 tools, OpenCode plain 45, `claude-code --tools plain` 45, other default execute 6, 24 concurrent API requests / 2 identities 0 failures, 2 concurrent MCP stdio sessions 45 tools each; universal/multi-connection preserved; real OpenCode/provider-key E2E still operator gate |
| Docs drift | Old docs still show stale numbers | **Open docs gap:** [`README.md`](README.md):11-22, [`CONSOLIDATION.md`](CONSOLIDATION.md):15-20, [`LIMITATIONS.md`](LIMITATIONS.md):101-111, [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md):18-35, [`ROADMAP.md`](ROADMAP.md):28-36, [`V1-BACKLOG.md`](V1-BACKLOG.md):20-40, [`MOBILE-PREP.md`](MOBILE-PREP.md):13-22 still cite F12 `@a0ed51e` / 1449 / 18,400 B / 29 B. Not edited by this lane (outside owned files); refresh by docs owner |

The green gate and pinned hashes are local evidence from the handoff's `FINAL-REPORT.md` and
`v-e2e-stress/report.md`; they are **not** operator acceptance and do not seed the CI
`linux-x64` size baseline.

## 2. Topic 1 — Rust release profile, audit, signing

### Done `[C]`

- **Release profile already tuned** in `rust/Cargo.toml:44-49` (`opt-level = "z"`, `lto = true`,
  `codegen-units = 1`, `strip = true`, `panic = "abort"`) with hot dependencies at `opt-level = 3`
  (`rust/Cargo.toml:51-78`); no profile change was made (`RELEASE-PREP.md:15`). Further tuning
  needs trigger + bench + M3/OP-12 (`PERF-BLOAT-PLAN.md:93-129`).
- **Deterministic release build script** `rust/script/release.sh`: `SOURCE_DATE_EPOCH` from git
  commit time (env override/0 fallback), `BROWSE_VERSION`/`BROWSE_BUILD_ID` from workspace version,
  `--remap-path-prefix` for workspace/cargo home, `-C link-arg=-Wl,--build-id=sha1` on Linux,
  `+crt-static` for Windows, `--locked`, 7 targets, per-binary size/SHA-256 stdout, sorted
  `rust/dist/SHA256SUMS` with relative paths (`rust/script/release.sh:11-76`; `RELEASE-PREP.md:24-38`).
- **Local release checks:** `bun run release:check` checks version agreement, UI shell budget,
  extension zip + npm launcher checks and writes `release/SHA256SUMS` for the 2 artifacts
  (`RELEASING.md:27-32`, `scripts/release-check.ts:111-137`); `scripts/check-release-prep.ts`
  validates `release.sh` (exec/syntax/markers), workflow YAML sanity + 40-hex action pins,
  `.github/workflows/ci.yml` `build:ui` ordering, dry-run-only `release.yml`, `perf.yml` order
  and secret patterns (`scripts/check-release-prep.ts:24-116`); `scripts/check-artifacts.ts` rejects symlinks,
  source maps, pairing files, unexpected files, dependencies/install scripts
  (`scripts/check-artifacts.ts:79-184`). Passed locally at the gate.
- **Workflows in tree, unpublished:** `.github/workflows/ci.yml` has `contents: read`, `build:ui`
  before tests and `release:check` (`.github/workflows/ci.yml:8-9`, `.github/workflows/ci.yml:54-77`);
  `.github/workflows/release.yml` is `workflow_dispatch` dry-run only, `contents: read`, no secrets,
  rejects a publishing dispatch (`.github/workflows/release.yml:8-26`,
  `.github/workflows/release.yml:55-68`); `.github/workflows/perf.yml` is report-only with
  `build:ui` order (`.github/workflows/perf.yml:14-15`, `.github/workflows/perf.yml:70-77`); no
  deploy job in any workflow (`RAILWAY-PREP.md:31-33`).
- **Release prep doc** [`RELEASE-PREP.md`](RELEASE-PREP.md) records reproducibility checklist,
  checksum/signing plan, gates and non-claims; [`RELEASING.md`](../../RELEASING.md) is the map of
  what exists, what is dry-run only and what remains upstream-derived.
- **Bloat/perf plan** [`PERF-BLOAT-PLAN.md`](PERF-BLOAT-PLAN.md): safe manifest/lock cleanups
  measured, remaining candidates with trigger/bench/ADR; `M3-BENCH.md` documents fail-closed
  idle-gate release-mode protocol (preflight correctly INVALID on the shared host); M3 open.

### Genuinely missing / possible locally now

- **Combined release manifest:** binaries (`rust/dist/SHA256SUMS`) and artifacts
  (`release/SHA256SUMS`, 2 entries) are separate; a combined manifest covering extension zip,
  launcher tarball, platform tarballs and binaries with relative paths does **not** exist yet
  (`RELEASE-PREP.md:83-90`). Locally scriptable without signing; signing/publish gated.
- **Reproducibility gaps:** cross-target toolchains (`zig`, `cargo-zigbuild`, `cargo-xwin`) are
  absent locally, so cross-target builds/linker determinism are unverified; no double-build byte
  compare; macOS Mach-O UUID / Windows PE timestamp not wired; glibc 2.17 pinning is shell-only;
  package build stamps/mtimes remain (`scripts/package.ts:19-20`, `vite.config.ts:13`,
  `scripts/npm-package.ts:154`) (`RELEASE-PREP.md:52-79`; `LIMITATIONS.md:101-114`).
- **Supply chain/audit:** no `cosign`/`minisign`, no `cargo-auditable`, `cargo-deny`,
  `cargo-audit`, SBOM/SLSA, Dependabot/Renovate, `deny.toml`/`audit.toml`; gpg/gpgv present
  locally; prebuilt CEF has no verified signature (`RELEASE-PREP.md:92-108`;
  `LIMITATIONS.md:130-131`; `SECURITY.md:152`). Tool installs/policy need operator approval.
- **Dormant upstream-derived files (do not run/present):** root `install`/`install.ps1` and
  `src/status/install.ts` still target upstream `@opencode/browse`/upstream origin
  (`RELEASING.md:75-79`); `install` has predictable temp `browse_install_$$`, no 0700/mktemp,
  tar extraction without symlink filter, checksum from same TLS manifest
  (`install:434-470`; `install.ps1:173-232`); `.github/release/*` use upstream names/refs and
  expect a removed publish workflow (`RELEASING.md:71-75`), and
  `.github/release/publish-release-service.sh:84-85` fetches and executes a remote `client.sh`
  unverified — **HIGH but dormant** (release.yml is dry-run only); vendor+pin/verify before any
  publish wiring. `.github/CODEOWNERS:1-3` still points at upstream owners.
  `scripts/cws-auth.ts:127-128` prints the CWS refresh token to stdout once by design — operator
  only, pipe to secret store without log capture. `scripts/release-registry.json` is a template,
  not registered. `public/manifest.json` still carries the upstream display name.
- **Pre-existing CI/TS state:** workflows unpublished; no Actions run; `scripts/binary-size-baseline.json`
  has `targets: {}`; `bun test ./test` has 8 pre-existing failures (7 `publish-cws` need absent
  `jq`; 1 `file-size` ceiling reflecting existing Rust errors); `shellcheck` absent locally and CI
  shellchecks the stale `.github/release/*.sh` (`RELEASE-PREP.md:110-140`).
- **Exposed local OpenCode token incident:** rotation is an **operator action** (names only, never
  read/print `service.json`/`.env`/`opencode.json`; rotate via service/secret store; update
  callers; verify status codes only; do **not** delete `service.json`; backups/predeploy copies
  are operator-handled and never deleted) — checklist in `RELEASE-PREP.md:128-133` and F13 r9
  audit; no agent rotation.

### Operator-gated `[O]`

Workflow publication (`gh` token lacks `workflow` scope — documented `gist, read:org, repo`;
refresh with explicit authorization, then run Actions and seed the real `linux-x64` size baseline
with `--update`); release signing/publishing/tags/GitHub release/npm/CWS/release-service;
version **Q1** (`0.0.1` declared vs internal `0.4.0` in 5 files; tag/changelog decision); tool
installs/provenance policy; upstream installer/CODEOWNERS/scripts fixes or explicit decision;
token rotation; OP-12; acceptance/GA/§12-6/M3; CEF amendment; low-cost V1 provider/DNS/deploy;
backups deletion.

## 3. Topic 1 — Android APK/mobile: TWA/PWA vs Tauri/Capacitor

### Done `[C]`

- Decision recorded in [`MOBILE-PREP.md`](MOBILE-PREP.md): **Option A TWA/PWA via bubblewrap,
  conditional on operator gates; no APK built/signed/installed/shipped** (`MOBILE-PREP.md:25-36`).
  TWA/PWA reuses `/ui/` bytes with no second runtime; **Tauri v2 Mobile rejected for V1** (new
  heavy `tauri`/`wry` crates without trigger/bench/ADR, Android Rust targets/SDK/NDK/JDK absent,
  native capability unproven); **Capacitor/WebView rejected** (npm+Gradle project, WebView
  divergence, toolchain absent, same gates) (`MOBILE-PREP.md:32-36`).
- Placeholder-only scaffold in `mobile/**`: PWA manifest template (`/ui/` scope, 4 official
  raster icons), TWA manifest template (placeholder host/package, no keys/fingerprints), asset
  links template (placeholder package/fingerprint), pure Node stdlib validator
  `mobile/validate.mjs`, short README (`MOBILE-PREP.md:48-61`). Current validator run:
  **11 ok / 0 violations / 7 gated notes** (placeholder-only, no secret/PII/domains, `/ui/` scope,
  assetlinks not wired, no PWA manifest in `ui/`, official rasters present with matching
  dimensions, OP-3 icon-budget overage reported as gated).
- Official rasters total **335,533 B**; all four individually exceed the proposed 16,384 B icon
  cap and together exceed the 256 KiB total cap; no asset copied into `ui/`
  (`MOBILE-PREP.md:13-22`; validator output).

### Missing / possible locally now vs gated

- P0 `/ui/` is CSP/no-persistence/data-gated: **no service worker, manifest, Cache/localStorage/
  sessionStorage/IndexedDB, cookie or live data** may be added before gates; PWA offline cache
  conflicts with the P0 no-persistence contract (`UI-WEB-READINESS.md:108-118`;
  `MOBILE-PREP.md:25-36`).
- **Icons/headroom:** icon derivatives must be approved (OP-3/OP-4) and fit the icon cap; index
  currently has 141 B headroom (not 29 B), still tight; raster-only brand has no vector source
  (OP-4).
- **Toolchain:** no `java`/`javac`/`gradle`/`adb`/`sdkmanager`/`emulator`, no Android SDK/NDK,
  only host Rust target; Node v22.24.0 present; no installs in prep (`MOBILE-PREP.md:13-23`).
- **Gates `[O]`:** C13 hostname/auth/tenancy/TLS edge; UI/UX-03; OP-3 stack/budget; OP-4
  assets; OP-10 copy/nav/i18n; Q2/OP-5/OP-6/OP-13; release signing/publish; Android toolchain
  install; real `assetlinks.json` served at `/.well-known/assetlinks.json` only after C13;
  device/emulator smoke. No APK work is possible locally without these gates.
- **Possible locally (docs only):** refresh stale UI numbers in `MOBILE-PREP.md:13-22,34,41,72`
  (still 18,400/29 B/8,163/473) — out of this lane's owned files; no asset copy/build.

## 4. Topic 1 — Web `/ui/`, Railway operation and current loopback E2E priority

### Web `/ui/` done `[C]`

- Hardening delivered in [`UI-WEB-READINESS.md`](UI-WEB-READINESS.md): skip-link `#main` fix,
  post-order HTML minify, validator/embed parity (hidden path, pairing name, symlink fail-closed),
  `X-Frame-Options: DENY`, focused tests (13 built / 13 fallback relay UI tests; 36 TS tests in
  lane, 44 built-shell tests at gate), `release:check` 0 (`UI-WEB-READINESS.md:22-106`).
- Contract measured: `/ui` 308 → `/ui/`; `/ui/` + `/ui/index.html` `no-cache`, strong quoted
  SHA-256 ETag, exact CSP + `nosniff` + `no-referrer` + `X-Frame-Options: DENY`, no
  `Set-Cookie`/`Content-Encoding`; assets immutable + ETag/304; misses JSON 404 `no-store`, no
  SPA fallback; non-GET/HEAD falls to Bearer (`rust/crates/browse-relay/src/ui.rs:25-103`,
  `rust/crates/browse-relay/tests/ui.rs:18-64`; `UI-WEB-READINESS.md:22-46`).
- P0 shell remains static, tokenless, loopback-only; **data-bearing UI, live actions, bearer in
  page, cookies/storage/SW/PWA/remote/mobile are NOT implemented** (`LIMITATIONS.md:31-47`;
  `UI-WEB-READINESS.md:108-126`).
- Isolated `/ui/` smoke: `scripts/deploy/smoke_ui.py` (stdlib only) enforces isolated
  `OPENCODE_BROWSER_HOME`/fake HOME/XDG, refuses port 19988 and pid 558 ports, never reads
  `service.json`/secret configs/token value (token checked by mode/size only), verifies
  headers/ETag/304/308/404/401/403/Host/Fetch-Site/no-data-bearing shell, clean SIGTERM and
  pid 558/Chrome/zombie invariants; local mode **513/513 PASS** on F12 binary and **344/344
  PASS** built mode in Wave V; `--url` public/staging mode is read-only GET/HEAD, sends no
  token/cookie/auth, verifies TLS (no bypass), does not follow redirects, refuses userinfo/
  query/fragment/path/19988 (`scripts/deploy/smoke_ui.py:1-23`, `scripts/deploy/smoke_ui.py:56-57`,
  `scripts/deploy/smoke_ui.py:805-1121`, `scripts/deploy/smoke_ui.py:1159-1232`;
  `RAILWAY-PREP.md:48-101`).

### Railway / deploy prep done `[C]`

- Read-only snapshot (2026-12-17, no mutations; variable values never read): project `ephemeral`,
  **no Rowser service**; 10 services (`opencode`, `opencode-thin-api`, `browser-stream`,
  `browser`, `Postgres`, `backup-drive`, `opencode-backup`, `bot-gateway`, `openbao-adapter`,
  `openbao`); metrics 1 h: `opencode` memory current 5.44 GB / avg 1.78 / max 5.44, CPU current
  0.68 / avg 0.04; `browser-stream` 0.008 GB / 0.0 CPU; no config/domain/volume/healthcheck/
  service/deploy mutations (`RAILWAY-PREP.md:12-33`). The snapshot is time-varying; the dated
  ledger in `LIMITATIONS.md`/`V1-BACKLOG.md` remains canonical for cost/retention gates.
- **Mode A** (default): no Rowser frontend/WS/HTTP on Railway, relay loopback untouched; no
  `railway.json`/`railway.toml`/Dockerfile, no deploy job in workflows (`RAILWAY-PREP.md:31-33`,
  `RAILWAY-PREP.md:198-214`). Mode B dev-only pilot is gated by OP-11 + C13 + explicit directive,
  zero new services/volumes; Mode C is the low-cost product V1 single x86 host co-located with
  the relay (recommended 4 vCPU/8 GB, ≈€6–20/month excl. VAT, no purchase/provisioning;
  `research/LOW-COST-V1.md:52-114`).
- Deployment artifacts in tree: hardened optional systemd unit (`deploy/systemd/rowser.service:17-35`
  — UMask=0077, NoNewPrivileges, PrivateTmp, ProtectSystem=strict, ProtectHome=read-only, 4 XDG
  write paths, ProtectKernel*, CapabilityBoundingSet=; stronger sandbox options documented but
  not enabled pending real browser validation); `deploy/rowser.env.example` keys only, no
  values (`deploy/rowser.env.example:1-42`); optional compose not run/tested (mutable
  `debian:bookworm-slim` tag, host network, root, no read-only/cap_drop; `deploy/docker/compose.yaml:1-24`);
  `scripts/rowse-doctor-smoke.sh` unchanged (`RAILWAY-PREP.md:35-46`).
- Public/staging checklist and header/cache matrix documented in `RAILWAY-PREP.md:103-224`;
  `/health`, `/ready`, `/healthz`, `/readyz` do **not** exist; internal readiness is loopback
  `/version` + read-only `rowser doctor --json` (`RAILWAY-PREP.md:175-182`); reconnect is not
  implemented: `/ui/` is a static shell with no polling/timers/WS/network JS; reload revalidates
  index ETag, assets are immutable cache; any future authenticated WS bridge (2 s → ×2 → 8 s
  backoff, stop hidden/offline, no immediate retry on 401/403/expired/revoked, latest-only/ack
  bounds) is unimplemented and gated (`RAILWAY-PREP.md:167-174`;
  `research/FRONTEND-MINIMAL-TOUCH.md:108-114`).
- Operation/disk/cost facts (dated, may change): `opencode-data` Railway API **93.8%**
  (4689.3/5000 MB) vs local root filesystem **56%** (~2.0–2.1 GB free after preserved relief; platform
  metric lagging/high-water); cost **$16.38 current / $40.43 estimated > hard 30** (soft 15
  exceeded); historical `opencode` 1 h memory max 8.00/8 GB; OpenCode DB ~**165–167 MB**
  recoverable by `VACUUM` in an operator window with backup+restore first; backups preserved;
  Railway kept for now; no deletes (`LIMITATIONS.md:99-131`, `LAUNCH-CHECKLIST.md:112-120`,
  `V1-BACKLOG.md:90-103`).

### Current loopback E2E + stress + harness evidence `[C]`

- Wave V Phase B stress/soak **PASS** (pinned binary, fresh `ui-dist`, isolated port 35139, no
  Chrome): smoke 344/344; ramp 1/4/8/16 252,287 req / 0 errors, p99 0.42–2.13 ms, RSS/PSS
  ≤11,256/9,430 KB, fds/threads/PIDs flat, zombies 0; WS burst 100 ops 0 errors; 60 s soak
  6,000/6,000 0 errors, p50 0.662 / p95 1.492 / p99 2.738 ms, RSS slope −1,490 KB reclaim,
  CPU 0.85 s; clean SIGTERM 201 ms; pid 558 alive, Chrome 0, zombies 0 after.
- Wave V Phase C harness check **PASS** (`scripts/harness/check_local.py`): `/version` protocol
  v3, `/tools` 401 unauthenticated/wrong token, counts all 46 / OpenCode plain 45 / claude-code
  plain 45 / other default execute 6, 24 concurrent authenticated requests 2 identities 0
  failures, 2 concurrent MCP stdio sessions 45 tools each, token never printed
  (`token_logged: false`), temp root removed, relay SIGTERM exit 0, pid 558 alive, Chrome 0,
  zombies 0 (`OPENCODE-HARNESS-PREP.md:217-262`; Wave V report).
- Wave V Phase A browser E2E **BLOCKED**: remote Chromium cannot reach the isolated container
  loopback relay (`net::ERR_CONNECTION_REFUSED` at port 38439); own tab opened+closed, 7 existing
  tabs untouched, isolated relay stopped, no public bind/`:19988`/CDP fallback. Browser-side checks
  1–6 recorded BLOCKED (never PASS); HTTP-level 28/28 loopback capture is not browser E2E. Needs
  operator decision/browser host that reaches loopback or an operator local run.

### Genuinely missing / gated `[O]`

- Public/staging smoke not executed; no public URL/DNS/TLS/hostname/auth/tenancy (C13), no
  HSTS/edge headers, no reverse-proxy Host rewrite/route allowlist decision, no rollback staging
  test; OP-11 Railway cost/hard-limit/mutation decision; route allowlist must expose only `/ui/`
  + hashed assets, block `/tools*`, `/shutdown`, `/`, `/version*` from public listener; never
  proxy `:19988` or WebSocket in P0 (`RAILWAY-PREP.md:103-224`).
- Systemd unit not started live; compose not run (docker absent), mutable tag, host networking
  and root user with missing hardening; stronger systemd options require real browser validation; Docker image
  digest pin is operator-approved change only (`RAILWAY-PREP.md:35-46`,
  `deploy/docker/compose.yaml:1-24`).
- Live relay `:19988` switch/profile/pairing/2FA/captcha/payment custody; token rotation;
  backups deletion; DB `VACUUM`; Railway/OpenCode duplicate idle processes/disk cleanup; panel/
  OpenBao changes; low-cost provider/purchase/DNS/deploy.
- UI gates unchanged: UI/UX-03, C13 (hostname/auth/tenancy/TLS/remote/mobile/PWA), OP-3 budget
  sign-off, OP-4 assets, OP-10 copy/nav/i18n, Q2/OP-5 data access without Bearer in page, OP-6
  OOB token delivery, OP-13 protocol/reconnect; data-bearing UI not implemented; no PWA/service
  worker; `/ui/` stays static/tokenless/loopback-only.
- Residual web hardening: `connect-src 'self' ws://127.0.0.1:*` allows any loopback WS port until
  a data UI/WS gate tightens it; no COOP/CORP/Permissions-Policy; no HSTS on loopback; pre-UI
  JSON 403/503 lack UI security headers; 308 cache policy unchanged; x-frame fixes already in
  place (`UI-WEB-READINESS.md:122-126`, `research/FRONTEND-MINIMAL-TOUCH.md:108-114`).

## 5. Topic 6 — security consolidation status (pointer, no duplicate)

Full current boundaries and gap map are in [`SECURITY-2FA-STEPUP.md`](SECURITY-2FA-STEPUP.md).
Short reconciliation for this status:

- **Implemented `[C]`:** blind `vault://` fill + `cap1` capability/lease design (prod default
  off) + zeroizing `ScopedSecretRegistry` + B10 + anti-egress/`execute` eval guard; TOTP RFC
  6238 + opt-in durable replay + `vault_totp`; OTP library with IMAPS TLS 993 (wiring/mailbox
  still open); Auth P1 closed taxonomy + `FactorBackend` + `apply` + multi-step flows + ≥2
  evidence signals + `factor_p1_e2e`; HumanControl `rstr1` single-use tokens/revocation/rate
  limit/OOB only + pause gate + closed audit/journal + 1 MiB stream inbound cap + bounded audit
  deque; loopback/Host/Fetch-Site/header-only Bearer/CSP/XFO; `WebAuthn.*` CDP always blocked;
  opt-in OpenBao resolver with closed labels; Imprint AEAD/AAD/caps/0600; metadata-only
  telemetry; harness API-key vs relay-token boundary and universal multi-connection preserved.
- **Not implemented/gated `[O]`/`[P]`:** WebAuthn/passkeys (taxonomy labels only, human
  handoff; guardrails block CDP); site-specific step-up/sudo-mode detection/automatic mid-flow
  reauth; OOB/mobile approval product/signed HTTPS webhook; OTP relay wiring/real mailbox/webhook
  provider signature; durable replay default/cross-process lock; production capability/lease
  enforcement; real OpenBao/TLS; OS sandbox/bubblewrap/nsjail/seccomp (Chrome `--no-sandbox` as
  root/env; `execute` not sandboxed); prompt-injection classifier/per-origin egress allowlist
  (WebRTC bypasses proxy; public egress unmeasured); remote/mobile UI/C13; token rotation
  incident; release signing/provenance.
- **F13 security audit (r9) findings status:** exposed local OpenCode token incident (HIGH
  operational, operator rotation checklist in `RELEASE-PREP.md:128-133`); dormant unverified
  remote `client.sh` in upstream publish script (`.github/release/publish-release-service.sh:84-85`, must be
  pinned/vendored before any wiring); upstream identity in release/installer scripts
  (`RELEASING.md:71-79`); installer integrity and temporary-file weaknesses (`install:434-470`); `cws-auth.ts`
  refresh-token stdout print (`scripts/cws-auth.ts:127-128`); UI header gaps — `X-Frame-Options`
  fixed in e2, CSP/ETag/no-cookie verified; no COOP/CORP/Permissions-Policy/HSTS yet; deploy
  hardening baseline in systemd unit, compose still untested/mutable; upstream CODEOWNERS
  (`.github/CODEOWNERS:1-3`). No duplicate work performed here; full audit findings stay in the
  F13 r9 handoff report.
- **Dossier claims still true:** counts 35/36 OFF and 46/47 ON, protocol v3, no `//content`,
  no CAPTCHA solver/bypass, data-bearing UI not implemented, capability default off, profile-copy
  crate-only, durable replay opt-in, CEF prebuilt unsigned, Railway kept for now, M3/§12-6 open.
- **Dossier claims superseded:** see §1 (gate counts/hash/UI budget) and §3 (OTP TLS 993 now
  delivered; `OTP.md` updated; TLS research note is dated and says `OTP.md` was stale at that
  time); `agent`/`lane` baseline `9f14af6`/`1449` vs `83fea04`/`1460`; UI 18,400/29 B vs
  18,348/141 B; F12 smoke 513/513 vs Wave V built smoke 344/344; Phase A browser blocked is a
  **newer** measured state than the dossier's `wssh` note.

## 6. Genuinely missing — local-now vs operator-gated

**Possible locally now (low-risk, non-secret, no live state; not done here unless noted):**

- Refresh stale numbers/gate/drift in canonical docs (`README.md`, `CONSOLIDATION.md`,
  `LIMITATIONS.md`, `LAUNCH-CHECKLIST.md`, `ROADMAP.md`, `MOBILE-PREP.md`, `V1-BACKLOG.md`)
  and add links to this status doc + `SECURITY-2FA-STEPUP.md` in the docs index; docs-owner
  change, out of this lane's owned files.
- Generate a combined local `SHA256SUMS` over the existing release artifacts (no signing) and
  document the manifest order; no publish.
- Add double-build byte-compare tooling/run only on a host with the release cross toolchains
  (not present here); keep CI baseline seeding gated.
- Repeat local isolated `scripts/deploy/smoke_ui.py`, `scripts/harness/check_local.py` or
  stress drills against a pinned binary (no browser/`:19988`) when the orchestrator schedules
  them; this lane only wrote docs + the doc check script.
- `scripts/security/check-security-docs.py` (added by this lane): stdlib-only read-only check
  of the two new docs for scratch paths, secret/PII patterns, relative links and `path:line`
  citations; run result recorded in the lane report.

**Operator-gated `[O]` (never auto-approved):**

- Workflow scope/publication/Actions/size baseline seeding; release signing/provenance/SBOM/
  audit tools; signing key custody; publish/tag/GitHub release/npm/CWS/release-service;
  version Q1; upstream installer/CODEOWNERS/scripts decision; token rotation; OP-12;
  acceptance/§12-6/GA/M3; CEF amendment; low-cost V1 provider/purchase/DNS/deploy.
- Token-rotation incident and residual copies in backups; never delete/print secrets.
- APK/mobile: C13/TLS/hostname/auth/tenancy; UI/UX-03; OP-3/OP-4/OP-10; OP-6/OP-13/Q2/OP-5;
  Android toolchain/JDK/SDK/Gradle/Bubblewrap install; icon derivatives; release signing/
  assetlinks fingerprint; device/emulator test.
- Railway/deploy: OP-11 cost/hard-limit/mutations; C13 public ingress/TLS/HSTS/auth/tenancy;
  edge route allowlist/reverse-proxy Host rewrite; public smoke window + rollback; healthcheck
  decision (`/version` internal only, no `/health` route); container hardening/digest pin;
  systemd unit install/live relay switch/profile/port/pairing/2FA/captcha/payment; backups
  deletion; DB `VACUUM`/volume containment; duplicate idle process cleanup; Railway kept for now.
- Browser E2E: browser host that can reach container loopback or operator local run of the
  pinned binary; real OpenCode client/provider-key personal test (provider key never in
  Rowser/chat/log; universal multi-connection preserved); operator handoff for login/2FA/
  captcha/payment; no public bind/`:19988`/CDP workaround.
- Security product decisions: WebAuthn/passkeys, step-up/sudo automation, OOB/mobile approval,
  OTP relay wiring/real mailbox/webhook signature, durable replay default, capability/lease
  production enforcement, OpenBao real TLS/wiring, OS sandbox/prompt-injection/egress policy,
  remote/mobile UI C13, data-bearing UI gates.

## 7. Relevance to the active priority (container-loopback E2E + OpenCode-like harness)

The active priority is the container-loopback E2E with direct `/ui/` use and a real
OpenCode-like harness connected via API key + real browser + multiple simultaneous automations
and low-resource metrics; Phase A browser E2E is blocked only by the remote browser reaching
container loopback, while Phase B stress and Phase C harness boundary already PASS. Guardrails
without code changes (detail in [`SECURITY-2FA-STEPUP.md`](SECURITY-2FA-STEPUP.md) §5):

- **API-key boundary:** provider key stays in the external harness's own store; never in
  Rowser config/repo/relay/tool output/chat/log, never in the MCP entry `environment` block; the
  detached relay gets an allowlisted env only (`OPENCODE-HARNESS-PREP.md:16-30`,
  `rust/crates/browse/src/relay.rs:225-275`). Rowser's own credential is the install-wide
  43-char relay token (`0600`, header-only, never in URL/page/log); no per-harness key exists.
- **Universal/multi-connection logic stays intact:** one relay token serves multiple harness
  identities, pooled MCP stdio sessions, per-request session claim only, leases coordinate
  writers; no hardcoding/limiting to OpenCode (`OPENCODE-HARNESS-PREP.md:66-104`).
- **Isolation:** throwaway `OPENCODE_BROWSER_HOME`/fake HOME/XDG, ephemeral loopback port
  never `:19988`/pid `558`, build/run from isolated tree, never live `opencode.json`/profile/
  OpenBao/panel/backups; own dedicated browser tab via `tools.browse.*` only, closed at end;
  handoff for human gates; own SIGTERM cleanup; verify pid 558 alive, port closed, Chrome/
  zombie counts unchanged, temp root expected files only, token mode `0600` never printed.
- **No data-bearing UI:** `/ui/` stays static/tokenless; no token/cookie/storage/SW/live data;
  CSP/Host/Fetch-Site/peer/Bearer gates unchanged; no browser bypass/CAPTCHA; secret zeroize/
  blind `vault://`/B10 unchanged; no secrets in reports/artifacts.
- **Non-claims:** Phase C proves the harness boundary only, not a real OpenCode/provider-key
  E2E; Phase A browser E2E is BLOCKED, not PASS; no M3/GA/acceptance/public deploy claim.
  Benchmarks remain later activity per operator directive; no fake metrics.

## 8. Open operator gates checklist

- [ ] Formal acceptance of phases 0–7; §12-6 amendment/decision; GA; M3 (idle-host O2/release
      protocol in `M3-BENCH.md`); OP-12 release gate; CEF amendment.
- [ ] GitHub `workflow` scope refreshed/authorized; workflows published; Actions green; real
      `linux-x64` binary-size baseline seeded; release dry-run remains non-publishing.
- [ ] Release signing/provenance/SBOM/audit tool policy + key custody; publish/tag/version Q1;
      combined manifest; upstream installer/scripts/CODEOWNERS/`cws-auth` decision; token
      rotation incident completed (names/status only, never value).
- [ ] C13 hostname/auth/tenancy/TLS/HSTS/edge allowlist/reconnect plan; UI/UX-03; OP-3 budget;
      OP-4 assets; OP-10 copy/nav/i18n; Q2/OP-5; OP-6; OP-13; OP-11 Railway cost/mutations;
      low-cost V1 provider/purchase/DNS/deploy.
- [ ] Android toolchain/JDK/SDK/Gradle/Bubblewrap install, icon derivatives, assetlinks/
      fingerprint, signing, device test — only after C13/OP-3/OP-4/UI gates.
- [ ] Live relay `:19988` switch/profile/port/pairing/2FA/captcha/payment custody; panel/OpenBao
      changes; backups deletion; DB `VACUUM`/volume/disk cleanup; duplicate idle process cleanup.
- [ ] Browser E2E host reaching loopback or operator local run of the pinned binary; real
      OpenCode client/provider-key personal test with universal multi-connection path; handoff
      gates; no data-bearing UI before gates.
- [ ] Security product decisions: WebAuthn/passkeys, step-up/sudo automation, OOB/mobile
      approval, OTP wiring/mailbox/signature, durable replay default, capability/lease
      enforcement, real OpenBao/TLS, OS sandbox/prompt-injection/egress policy.

## 9. Sources and non-claims

- Repo evidence: [`RELEASE-PREP.md`](RELEASE-PREP.md), [`MOBILE-PREP.md`](MOBILE-PREP.md),
  [`RAILWAY-PREP.md`](RAILWAY-PREP.md), [`UI-WEB-READINESS.md`](UI-WEB-READINESS.md),
  [`PERF-BLOAT-PLAN.md`](PERF-BLOAT-PLAN.md), [`RELAY-HARDENING.md`](RELAY-HARDENING.md),
  [`OPENCODE-HARNESS-PREP.md`](OPENCODE-HARNESS-PREP.md), [`SECURITY.md`](SECURITY.md),
  [`VAULT-AUDIT.md`](VAULT-AUDIT.md), [`OTP.md`](OTP.md),
  [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md), [`LIMITATIONS.md`](LIMITATIONS.md),
  [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md), [`V1-BACKLOG.md`](V1-BACKLOG.md),
  [`SECURITY-2FA-STEPUP.md`](SECURITY-2FA-STEPUP.md), [`../../RELEASING.md`](../../RELEASING.md),
  `rust/script/release.sh`, `.github/workflows/{ci,release,perf}.yml`,
  `scripts/{check-release-prep.ts,release-check.ts,check-artifacts.ts,binary-size.ts}`,
  `mobile/**`, `deploy/**`, `scripts/deploy/smoke_ui.py`, `scripts/harness/check_local.py`.
  The F14 consolidated dossier (2026-12-16) and F13 r9 audit are handoff artifacts used as
  guidance/context; current repo evidence wins.
- **Non-claims:** no new implementation beyond this consolidation doc + doc-check script; no
  APK/mobile artifact; no public/staging or Railway deployment; no browser E2E PASS; no GA/
  formal acceptance/§12-6/M3 closure; no signing/publish/tag/token rotation; no secret/PII read/
  printed; no live relay/profile/`:19988`/OpenBao/Railway/backups mutation; no fake metrics or
  benchmark/market claims before measurement.
