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
- [x] **F12 code gate @ `a0ed51e`** (2026-12-17, isolated, no other Chrome lane,
      `chrome_processes=0`): F 0; G1 0 (`-D warnings`, 0 warnings); G2 EXIT 0 **1449 passed /
      0 failed / 2 ignored** (137 result lines; +10 vs `9f14af6` 1439; ignored unchanged:
      `screencast::tests::measure_base64_decode`, `tests::memory_after_big_results`); DOC 0
      (14 pre-existing real warnings, 0 new from `ui.rs`/`build.rs`); fallback-only relay UI
      tests (`browse-relay --test ui` with `ui-dist` absent) **10/10**; TS install/typecheck/
      build/build:ui/UI+status tests **36 pass**/release:check (UI shell 18,400 B)/folder-shape
      PASS; full `bun test ./test` 233 pass / 8 fail pre-existing (7 `publish-cws` need missing
      `jq`; 1 `file-size` ceiling test for 10 existing Rust errors); MCP tools measured
      **35/36 OFF and 46/47 ON**; protocol **v3** intact; no `//content`. Evidence:
      [`CONSOLIDATION.md`](CONSOLIDATION.md) and
      [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md) §6.
- [x] **Previous final gate @ `9f14af6`** (2026-12-16, historical; superseded by F12 above,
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
      scope (operator gate). F12 `release:check` asserts the UI budget (18,400 B raw vs
      proposed ≤256 KiB, OP-3 unsigned), version, no source maps/pairing and referenced
      assets.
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
- [x] **P0 static preview shell exists at `/ui/`** (F12, 2026-12-17): static-only (no live
      data, no wired actions, no bearer/token, no cookies/storage/service worker), 18,400 B
      raw measured vs proposed ≤256 KiB ceiling (OP-3 unsigned), 10 raw-TCP relay tests +
      fallback-only 10/10. **Not a product/data UI.**
- [ ] **Product/data UI not implemented:** data-bearing queue/Flare viewer, wired actions,
      remote/mobile/PWA remain spec/gated (Q2/OP-5, C13, UI/UX-03, OP-6, OP-13; see
      [`V1-UI-UX.md`](V1-UI-UX.md) and [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md)).
- [ ] Automated axe/contrast over the rendered P0 static preview shell: **axe unavailable
      offline; manual static a11y smoke checklist passed** (F12 report); operator Chrome
      smoke optional. Real screenshots only when data-bearing/product UI exists.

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
      (workflow scope operator gate); no live service/Railway deploy.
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
