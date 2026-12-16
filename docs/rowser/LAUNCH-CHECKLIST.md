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

- [x] Phase 7 final gate @ `7e2767c`: F 0; G1 0; G2 **1347 passed / 0 failed / 2 ignored**
      (`--test-threads=1`, pinned Chrome, no new skips); DOC 0 (13 real warnings); secret/PII
      scan clean; MCP tools measured **35/36 OFF and 46/47 ON**; protocol v3 intact.
- [ ] **New final gate** for the Phase 8/9 tree (this continuation) — F/G1/G2/DOC/scan/counts,
      isolated from other Chrome lanes. M3 (AX p95 under contention) must be recorded with
      its attempts, not hidden.

## 3. Security / release

- [x] **A2 fixed and locally validated** (2026-12-16) — `-p rowser` workflows, `release.yml`
      dispatch dry run, `@ephemeral/rowser`, per-target binary-size script. No GitHub Actions
      run executed yet.
- [x] A1 (imprint cap) fixed and tested (`p8-imprint-fixes`).
- [x] M1/M2/B1/B2/B3/B4 fixed with their lane tests; B5 tooling fixed (baseline empty).
- [ ] M3 (AX p95) re-measured at the isolated final gate.
- [ ] Auth P1 residues recorded as known limitations (automatic path e2e with flag ON, real
      `OtpResolver`, client UI) — never promised in current copy.
- [x] No captcha bypass/solver; no secret/PII in docs/logs/commits; B10 respected.

## 4. Launch docs

- [x] Root README + quickstart ([`QUICKSTART.md`](QUICKSTART.md)) + architecture
      ([`ARCHITECTURE.md`](ARCHITECTURE.md)) + security ([`SECURITY.md`](SECURITY.md)) +
      privacy/license/notices/support ([`SUPPORT-PRIVACY.md`](SUPPORT-PRIVACY.md)) + limits
      ([`LIMITATIONS.md`](LIMITATIONS.md)) + roadmap/backlog + this checklist.
- [x] Canonical docs index ([`README.md`](README.md)): current truth at the root, research in
      `research/`, dated snapshots in `history/`.
- [ ] Post-V1 priorities confirmed by the operator from [`V1-BACKLOG.md`](V1-BACKLOG.md)
      (UI, §12-6 gaps, installer, remaining findings).

## 5. Visual / brand

- [x] Discovery + UI/UX spec + versioned kit ([`V1-VISUAL-DISCOVERY.md`](V1-VISUAL-DISCOVERY.md),
      [`V1-UI-UX.md`](V1-UI-UX.md), [`V1-LAUNCH-VISUAL.md`](V1-LAUNCH-VISUAL.md), [`assets/v1/`](assets/v1)).
- [x] Preferred brand = **multiple raptors (swarm)**, single raptor secondary (D-VD2-s);
      crop+scale derivatives, original `brand/BRAND.md` untouched.
- [ ] **Operator/brand:** vector or high-resolution standalone of the swarm symbol (print/large).
- [ ] **Operator:** final desktop nav (Vault/Metrics?), C3, UX-03, C11/C12/C15, hostname/auth/tenancy (C13).
- [ ] Contrast/axe on the pinned Chrome over the rendered prototype; real screenshots only when the UI exists.

## 6. GitHub / repositories

- [x] Private `ephemeral-co/rowser` (docs/brand tree, MIT detected) with **sanitized
      history** (2026-12-16, `p9-rowser-sanitize`): single root commit, GitHub noreply
      author/committer, no personal data in tree or history; backup bundle preserved outside
      the repo. Public `ephemeral-co/rowser-mcp` fork `dev`, `rowser-integration` @ `a765724`,
      `ephemeral-v1` resolved; private tombstones applied; redacted G-scan executed.
      Publishing the full code+docs tree to `ephemeral-co/rowser` is the post-gate push step.
- [ ] **Operator:** D2/D3/D5/D6/D7/D8 (visibility, open-core license, archive, destination
      of the private repos, branches/human review of fixtures, default branch) — documented assumptions today.
- [ ] Before changing `rowser` visibility: final G-scan and a fresh remote check
      (published history is sanitized; old objects may remain in private GitHub caches
      until a support purge).

## 7. Operation (Railway/OpenCode — does not block the code, blocks calm operation)

- [ ] `opencode-data` volume 93%: alert ≥85% + guarded prune with snapshot (operator gate).
- [ ] Railway cost: estimate USD 37.54 > hard 30 — operator financial decision.
- [ ] OpenCode DB `VACUUM` in a window (~165 MB recoverable); receiver retention 2500→48 after verifying Drive.
- [ ] Inert automations removed/evaluated via official UI; 1m watchdog evaluated.

## 8. Daemon / installer

- [x] Read-only `rowser doctor [--json]` implemented (version/profile/paths/relay/extension/updates,
      zero writes, no relay start/stop) + `deploy/` systemd/env/compose artifacts and
      `scripts/rowse-doctor-smoke.sh` (second instance on an alternate port).
- [ ] **Operator:** install the unit / switch the live relay `:19988` to Rowser, decide port and
      profile, pair the extension and approve 2FA/captcha custody.
- [ ] Pinned managed Chrome runtime, artifact signing and release channel (installer plan Q3/Q4/Q5).
- [ ] Per-target size baseline seeded from a real CI run (the script exists; the baseline is empty).

Links: [`README.md`](README.md) · [`V1-BACKLOG.md`](V1-BACKLOG.md) · [`LIMITATIONS.md`](LIMITATIONS.md) ·
[`V1-LAUNCH-VISUAL.md`](V1-LAUNCH-VISUAL.md) §7 · [`history/V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md)
