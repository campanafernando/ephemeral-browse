# Rowser — launch checklist (pilot 0.0.1)

> **Pilot 0.0.1**, initial/in evolution/to be tested. This checklist does **not** declare GA or
> formal acceptance (acceptance = operator). Check an item only with measured evidence; unchecked
> items are gates, not forgotten pendings. Detailed backlog:
> [`V1-BACKLOG.md`](V1-BACKLOG.md). Canonical index: [`README.md`](README.md).

## 1. Declaration and version

- [x] Pilot 0.0.1 declaration in root README, [`history/V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md) and active handoff.
- [ ] **Operator:** formal acceptance of phases 0–7 (with caveats) — never declare by agent.
- [ ] **Operator:** Q1 — keep declared `0.0.1` with inherited internal `0.4.0`, or renumber artifacts?

## 2. Technical gate

- [x] Phase 7 final gate @ `7e2767c` (historical): F 0; G1 0; G2 1347 passed / 0 failed /
      2 ignored; DOC 0 (13 real warnings). Superseded by the gates below.
- [x] **F16 full isolated gate @ `dc84157`** (2026-12-18, latest full gate): F 0; G1 0;
      DOC 0; G2 fallback 0; `verify_docs` 0; gscan 0; debug build 0; isolated
      `check_adapters_local.py` 0; G2 **1483 passed / 0 failed / 2 ignored** (139 result
      lines; ignored unchanged: `screencast::tests::measure_base64_decode`,
      `tests::memory_after_big_results`); fallback relay UI tests 13/13; `verify_docs`
      top_md 45 / all_md 86 (0 broken links/var_tmp/PII/bad assets); gscan 3262 added
      lines / 0 findings; TS typecheck/build/build:ui/release:check/release:prep/
      mobile-validate/folder-shape/node/bash-n/python-syntax/smoke self-test (35/35)/
      security-docs 0; manifest tests 13/13; full `bun test ./test` **262 pass / 8 fail**
      pre-existing (7 `publish-cws` need `jq`; 1 `file-size` ceiling test for 10 existing
      Rust errors); `file-size.sh` 10 pre-existing errors / 22 warnings; `bun install` not
      rerun (lock/deps unchanged); integration tree `rowser-integration` @ `dc84157`
      clean (5 local commits `a22369e` Rust/harness, `bb95108` release manifest,
      `08f3813` Railway smoke, `002ed1a` UI QA, `dc84157` docs F15); no push/deploy;
      Railway still serves old F13 shell; all operator gates open; APK deferred. F16
      delivered locally: explicit adapter `--tools plain` + doctor `adapters`/
      `adapter-surface` check, exact client-surface map, generic `io.rowser/sessionID`,
      R6-09 dead unbounded constructor removal, R6-11 worker clamp 32, local headless
      visual QA script/evidence, combined unsigned release manifest, explicit Railway
      smoke flags/addendum. Evidence: [`CONSOLIDATION.md`](CONSOLIDATION.md) §2.3,
      [`ACTIVE-BACKLOG.md`](ACTIVE-BACKLOG.md),
      [`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md).
- [x] **F13 prep code gate @ `83fea04`** (2026-12-17, isolated; historical full gate
      baseline; superseded as full gate by F16 @ `dc84157`): F 0; G1 0; DOC 0; G2
      fallback 0; `verify_docs` 0; gscan 0; G2 clean rerun **1460 passed / 0 failed /
      2 ignored** (138 result lines; original run hit a `hunt_kill_supervisor` flake and the
      rerun was green; ignored unchanged: `screencast::tests::measure_base64_decode`,
      `tests::memory_after_big_results`); TS typecheck/build/build:ui/UI tests **44 pass**/
      release:check (F13 UI shell **18,348 B**, index **8,051 B**) / folder-shape 0; full
      `bun test ./test` **241 pass / 8 fail** pre-existing (7 `publish-cws` need missing
      `jq`; 1 `file-size` ceiling test for 10 existing Rust errors); MCP tools **35/36 OFF
      and 46/47 ON**; protocol **v3** intact; no `//content`. Integration tree at that point
      `rowser-integration` @ `074edf0` clean (F14 dossier/docs/test commits local only).
      Evidence: [`CONSOLIDATION.md`](CONSOLIDATION.md) §1/§2.1,
      [`RELEASE-SECURITY-STATUS.md`](RELEASE-SECURITY-STATUS.md).
- [x] **F15 local verification @ `0ed147d`** (2026-12-18, local only; not a full isolated
      F/G1/DOC gate and not operator acceptance): Rust G2 full **1460 passed / 0 failed /
      2 ignored** (138 result lines); TS `typecheck`/`build:ui`/`release:check`/
      `folder-shape` exit 0 and UI tests **44/44**; local stress **PASS** (smoke 344/344;
      ramp 303,380 req 0 errors; ws-burst 100/100; soak 3,000/3,000, 0 errors, p99 2.044 ms,
      RSS flat, zombies_after 0); local E2E **24 PASS / 3 FAIL** with the 3 failures solely
      pre-existing external zombie assertions (functional Part 1 14/14 + Part 2 10/10 PASS;
      Chrome/relay/fixture/MCP cleanup ok); integration tree `rowser-integration` @
      `0ed147d` clean; local UI **23,138 B** (index **8,126 B**, 66 B headroom); local
      release binary 10,324,272 B sha256
      `9bb92dc988d7bd370a3f8aae8a3ddc7fa9ed5af85a6ae4e1053bc3a37d893a8b`; F15 UI not
      deployed; no push. Evidence: [`CONSOLIDATION.md`](CONSOLIDATION.md) §2.2,
      [`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md).
- [x] **F12 code gate @ `a0ed51e`** (2026-12-17, historical; superseded by F13 above):
      F 0; G1 0; G2 EXIT 0 **1449 passed / 0 failed / 2 ignored** (137 result lines; +10 vs
      `9f14af6` 1439); DOC 0; fallback-only relay UI tests **10/10**; TS UI+status tests
      **36 pass**/release:check (UI shell 18,400 B)/folder-shape PASS; full `bun test ./test`
      233 pass / 8 fail pre-existing; MCP tools **35/36 OFF and 46/47 ON**; protocol **v3**
      intact; no `//content`. Evidence:
      [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md) §6.
- [x] **Earlier final gate @ `9f14af6`** (2026-12-16, historical; superseded by F12/F13 above,
      isolated, no other Chrome lane, `chrome_processes=0`, `status_porcelain_lines=0`):
      F 0; G1 0; G2 EXIT 0 **1439 passed / 0 failed / 2 ignored** (136 result lines incl.
      15 doc-tests; `--test-threads=1`, pinned Chrome, no new skips; the only 2 ignored are
      pre-existing; +26 passed/+3 result lines vs `240fabf` 1413/0/2); DOC 0 (14 real
      warnings, 0 fatal); MCP tools measured **35/36 OFF and 46/47 ON**; protocol v3 intact.
      M3 and the other open gates are recorded in [`V1-BACKLOG.md`](V1-BACKLOG.md) §1.

## 3. Security / release

- [x] **A2 fixed and locally validated** (2026-12-16; workflows updated 2026-12-17 with F12
      `build:ui` in order) — `-p rowser` workflows, `release.yml` dispatch dry run,
      `@ephemeral/rowser`, per-target binary-size script. No GitHub Actions run executed yet:
      the workflows are **not published** because the current `gh` token lacks the `workflow`
      scope (operator gate). `release:check` asserts the UI budget (F15 local build 23,138 B
      raw, index 8,126 B with 66 B headroom; F13 gate baseline 18,348 B / index 8,051 B /
      141 B headroom historical; vs proposed ≤256 KiB, OP-3 unsigned), version, no source
      maps/pairing and referenced assets. F16 added the combined local unsigned release
      manifest (`scripts/release/manifest.ts`, 13/13 tests, `RELEASING.md`); signing and
      publishing remain operator gates.
- [x] A1 (imprint cap) fixed and tested (`p8-imprint-fixes`).
- [x] M1/M2/B1/B2/B3/B4 fixed with their lane tests; B5 tooling fixed (baseline empty,
      seeded from a real CI run once workflows can be published).
- [ ] M3 (AX p95): a dedicated isolated run on `9f14af6` measured debug p95 **741 / 674 /
      868 ms** (3 sequential runs; shared host loadavg 21–32, cgroup 8 CPU/8 GB). All pass the
      debug budget (<1000 ms) but **none is below the 500 ms §12 budget** (defined for O2) —
      no 500 ms pass is claimed. Still open pending an O2/release measurement on an idle host;
      historical attempts kept (518.75 ms FAIL / 481 ms PASS under shared load).
- [x] Auth P1 automatic path exercised end-to-end with the Rowser profile ON (2026-12-16,
      `factor_p1_e2e.rs`); residues recorded as known limitations (real OTP mailbox, OTP relay
      wiring, durable replay not wired by default, client UI) — never promised in current copy.
- [x] No captcha bypass/solver; no secret/PII in docs/logs/commits; B10 respected.

## 4. Launch docs

- [x] Root README + quickstart ([`QUICKSTART.md`](QUICKSTART.md)) + architecture
      ([`ARCHITECTURE.md`](ARCHITECTURE.md)) + security ([`SECURITY.md`](SECURITY.md)) +
      privacy/license/notices/support ([`SUPPORT-PRIVACY.md`](SUPPORT-PRIVACY.md)) + limits
      ([`LIMITATIONS.md`](LIMITATIONS.md)) + roadmap/backlog + this checklist.
- [x] Canonical docs index ([`README.md`](README.md)): current truth at the root, research in
      `research/`, dated snapshots in `history/`; consolidated phase 0–12 measured state in
      [`CONSOLIDATION.md`](CONSOLIDATION.md).
- [ ] Post-V1 priorities confirmed by the operator from [`V1-BACKLOG.md`](V1-BACKLOG.md)
      (UI, §12-6 gaps, installer, remaining findings).

## 5. Visual / brand

- [x] Discovery + UI/UX spec + versioned kit ([`V1-VISUAL-DISCOVERY.md`](V1-VISUAL-DISCOVERY.md),
      [`V1-UI-UX.md`](V1-UI-UX.md), [`V1-LAUNCH-VISUAL.md`](V1-LAUNCH-VISUAL.md), [`assets/v1/`](assets/v1)).
- [x] Preferred brand = **multiple raptors (swarm)**, single raptor secondary (D-VD2-s);
      crop+scale derivatives, original `brand/BRAND.md` untouched.
- [ ] **Operator/brand:** vector or high-resolution standalone of the swarm symbol (print/large) (OP-4).
- [ ] **Operator:** final desktop nav (Vault/Metrics?), C3, UX-03, C11/C12/C15, hostname/auth/tenancy (C13), OP-3 stack/budget sign-off, OP-10 copy/nav/i18n/screenshot policy, Q2/OP-5/OP-6/OP-13.
- [x] **P0 static preview shell exists at `/ui/`** (F12; F13 gate baseline 18,348 B / index
      8,051 B / 141 B headroom historical; **F15 local build 23,138 B, index 8,126 B with
      66 B headroom** with product-style static overhaul — desktop tabs, mobile bottom nav,
      static intent tile, `<details>` disclosures — **not deployed**): static-only (no live
      data, no wired actions, no bearer/token, no cookies/storage/service worker), P0 relay
      contract tests pass (10 raw-TCP + fallback-only 10/10 at F12; 13 built + 13 fallback
      at F13 hardening); measured vs proposed ≤256 KiB ceiling (OP-3 unsigned). **Not a
      product/data UI.**
- [x] **Railway Mode B static web link** (2026-12-17, operator-authorized for `/ui/` only):
      existing service `opencode-thin-api`, deployment
      `54bac4f9-e7b1-484d-9669-3636c76dd783` SUCCESS, **0 new services/volumes**, link
      https://opencode-thin-api-production.up.railway.app/ui/ (temporary copy deploy; original
      `ephemeral-opencode` repo untouched). Edge needs `Cache-Control: no-transform` (Hikari
      gzip/weak ETag/Vary otherwise) — documented deviation from local exact header strings;
      public `smoke_ui.py --url` reports 438/469 (suffix + existing `/` panel route). Public
      stress ≤16 workers: 7,548 req, 0 errors, RPS 142.8/467/652/625, p99 25.92/28.62/58.30/
      94.63 ms, CPU ≤0.006, mem ~0.065 GB, `/health` 200, service SUCCESS. **Railway still
      serves the old F13-baseline P0 shell (index 8,051 B); the F15 local UI overhaul is
      not deployed and no new deploy/push occurred.** Local real E2E `v-e2e-real` PASS 27/27
      (UI 15 + real automations 12; historical 2026-12-17); F15 local headless E2E 24 PASS /
      3 FAIL with only pre-existing external zombie assertions failing (functional 14/14 +
      10/10 PASS; cleanup ok); remote browser loopback BLOCKED. PWA manifest/SW not
      enabled; APK deferred to isolated research session.
- [ ] **Product/data UI not implemented:** data-bearing queue/Flare viewer, wired actions,
      remote/mobile/PWA remain spec/gated (Q2/OP-5, C13, UI/UX-03, OP-6, OP-13; see
      [`V1-UI-UX.md`](V1-UI-UX.md), [`RAILWAY-PREP.md`](RAILWAY-PREP.md) and
      [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md)).
- [ ] Automated axe/contrast crawl over the rendered P0 static preview shell: **axe/pa11y
      absent offline (no WCAG claim)**; manual static a11y smoke checklist passed (F12
      report); F15 local headless E2E checked static shell/product assertions (desktop
      tabs, mobile nav, intent tile, closed `<details>`, no forms/inputs/inline/data URLs);
      F16 local headless visual QA (`scripts/ui-visual-qa.mjs`,
      [`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md)) PASS 0 failures with sampled contrast
      min 6.62 light / 6.64 dark, layout/focus/reduced-motion/JS-off/console-CSP/network/
      storage/forms checks; 320 px layout, full Tab walk, real-device safe-area,
      closed-details contrast, zoom/forced-colors and non-Chrome engines remain unproven;
      operator Chrome smoke and public staging smoke optional/gated. Real screenshots only
      when data-bearing/product UI exists.

## 6. GitHub / repositories

- [x] Private `ephemeral-co/rowser` (docs/brand tree, MIT detected) with **sanitized
      history** (2026-12-16, `p9-rowser-sanitize`): single root commit, GitHub noreply
      author/committer, no personal data in tree or history; backup bundle preserved outside
      the repo. Public `ephemeral-co/rowser-mcp` fork `dev`, `rowser-integration` @ `a765724`,
      `ephemeral-v1` resolved; private tombstones applied; redacted G-scan executed. The
      code+docs tree is published to the private `ephemeral-co/rowser`; the three
      `.github/workflows/*.yml` files remain unpublished until the `gh` token has the
      `workflow` scope (operator gate).
- [x] **F12 commits published 2026-12-17 by operator-authorized deploy:** fast-forward to
      `ephemeral-co/rowser` private `main` (mirror `personal/rowser`) and
      `ephemeral-co/rowser-mcp` public fork `dev`, with backup bundles + G-scan; code gate
      `a0ed51e` unchanged. `.github/workflows/{ci,release,perf}.yml` remain **unpublished**
      (workflow scope operator gate); that publish did not itself deploy to Railway (the
      separate Mode B static `/ui/` web link was authorized on 2026-12-17, see §5).
- [ ] **Operator:** D2/D3/D5/D6/D7/D8 (visibility, open-core license, archive, destination
      of the private repos, branches/human review of fixtures, default branch) — documented assumptions today.
- [ ] Before changing `rowser` visibility: final G-scan and a fresh remote check
      (published history is sanitized; old objects may remain in private GitHub caches
      until a support purge).

## 7. Operation (Railway/OpenCode — does not block the code, blocks calm operation)

- [x] `/root` relieved from 95% (271 MB free) to 55% (2.1 GB free) by preserved moves (sha256
      manifests + symlinks; nothing deleted; 2026-12-16).
- [ ] `opencode-data` volume: Railway API **93.8%** (4689.3/5000 MB) vs local `df /root` **56% / 2.1G free** after relief (platform metric lagging/high-water; local df is current truth). Railway is **kept for now** as dev/operator env; prune/alert only as operator gate.
- [ ] Railway cost: **$16.38 current / $40.43 estimated > hard 30** (soft 15 exceeded; opencode 1h memory max 8.00/8 GB) — operator financial decision; Railway kept for now.
- [ ] OpenCode DB `VACUUM` in a window (~167 MB recoverable; latest hourly backup restore-tested); receiver retention 2500→48 after verifying Drive.
- [ ] Inert automations removed/evaluated via official UI; 1m watchdog evaluated.
- [ ] Deploy the local hardening (`69dcb84`: mirror-forwarder bounded CDP queue + session semaphore, panel cache purge) and follow the R5 healthcheck order in an operator window.

## 8. Daemon / installer

- [x] Read-only `rowser doctor [--json]` implemented (version/profile/paths/relay/extension/updates,
      zero writes, no relay start/stop) + `deploy/` systemd/env/compose artifacts and
      `scripts/rowse-doctor-smoke.sh` (second instance on an alternate port).
- [ ] **Operator:** install the unit / switch the live relay `:19988` to Rowser, decide port and
      profile, pair the extension and approve 2FA/captcha custody.
- [ ] Pinned managed Chrome runtime, artifact signing and release channel (installer plan Q3/Q4/Q5).
- [ ] Per-target size baseline seeded from a real CI run (the script exists; the baseline is
      empty until the workflows can be published with the `workflow` scope).

Links: [`README.md`](README.md) · [`V1-BACKLOG.md`](V1-BACKLOG.md) · [`LIMITATIONS.md`](LIMITATIONS.md) ·
[`V1-LAUNCH-VISUAL.md`](V1-LAUNCH-VISUAL.md) §7 · [`history/V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md)
