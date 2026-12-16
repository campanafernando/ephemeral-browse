# Rowser V1 — consolidation (single measured state, phases 0–7)

> **Historical snapshot (2026-12-16).** Kept for traceability; later fixes and the profile/doctor
> lanes supersede parts of it. Canonical current documentation:
> [`../README.md`](../README.md) · [`../LIMITATIONS.md`](../LIMITATIONS.md).

> **Mandatory declaration — pilot 0.0.1:** Rowser remains an **initial pilot version
> 0.0.1**, in evolution and to be duly tested. **V1 consolidation ≠ GA and ≠ formal acceptance**;
> formal acceptance always belongs to the **operator**. The binary inherits the upstream internal
> numbering (`rowser --version` = `0.4.0`); renumbering artifacts is a pending decision (Q1 of the installer
> plan), not done here.
>
> **§12-6 remains NOT closed** (see §3.1 and [`P6-ENGINE.md`](../research/P6-ENGINE.md)); this consolidation
> does **not** close P6-03, does **not** declare the 3 triggers satisfied, does **not** promise `//content`,
> CEF at runtime, nor unmeasured numbers/triggers (C9).
>
> Base of this consolidation: `rowser-integration` @ **`468f0a0`** (Phase 7 Wave 1 integrated:
> merges of `p7-github-repo`, `p7-visual-discovery`, `p7-visual-swarm`,
> `p7-auth-captcha-handoff`, `p7-engine-stress`). The Phase 7 final gate (`p7-final-gate`,
> orchestrator) is a later lane and is **not** declared green in this document.
> Session active handoff: `README.md` + `PHASE-7-HANDOFF.md` (session history; not a public URL).

## 1. Single measured state per phase (0–7)

Current summary; dated historical portraits in [`ROADMAP.md`](../ROADMAP.md) are preserved
without rewriting and this table supersedes them only where cited.

| Phase | Measured state | Honest caveats |
|---|---|---|
| **0** — CLI/package | Done on a local branch; **not declared closed** | P0-R3/P0-R4 (core) done; P0-R1 (PR/merge) and P0-R2 (org/license) are **operator gates** (parked). Default surface 35 MCP tools (Labs off) / 36 registered. |
| **1** — Isolated Raptor + Flank | §12 criteria **measured technically met** @ `9bef366` | Chromium process per Raptor; egress/bypass/WebRTC via tool + 407 HTTP+CONNECT closed; 1 h soak measured. Caveats: public egress/public STUN/formal DNS not measured; TLS page via authenticated CONNECT does not load without an insecure flag (stub cert); SOCKS/Digest/NTLM not measured. Formal acceptance = operator. |
| **2** — Encrypted Imprint | §12-2 criteria **measured technically met** @ `3e09994` | IDB only via explicit `PartialCapture` clause (real IDB not captured); profile-copy crate-only, not wired into the relay; key only via env. See finding A1/B1 in [`V1-BACKLOG.md`](../V1-BACKLOG.md). Formal acceptance = operator. |
| **3** — AX perception | §12-3 criteria **measured technically met** @ `803902f` | 12-page corpus, median 92.30% (`o200k` provisional → LA-P1-03 open); OOPIF measured limitation; p95 5k under contention see finding M3. Formal acceptance = operator. |
| **4** — HITL Flare | §12-4 criteria **measured technically with caveats** @ `bfc1628`; **not declared closed** | Real `execute` not linked in relay tests (seam proved); `foreground` outside the gate; key/replay in memory; single-host journal; WebRTC/QUIC only ADR-2. Formal acceptance = operator. |
| **5** — Vault + TOTP/OTP | §12-5 **measured technically with caveats** @ `071aa87`; **not declared closed** | Crate-level OTP (real mailbox = `handoff` parked); P5-08 `proxyRef` fail-closed parked; opt-in OpenBao resolver proved in fake loopback, no real OpenBao/TLS. Formal acceptance = operator. |
| **6** — Engine | **§12-6 NOT closed** | Recorded P6-03 = operator directive to execute the phase, **not** proof of the triggers. CEF **recommended ≠ passed over**, no runtime executed. Standalone `cxx` hello-world bridge 5/5, no Chromium checkout/build. `ContentEngine` with **contract** parity over an in-memory host double (no real CEF/Chromium host); rollback proved only in that scope. Item-by-item detail in §3.1 and [`P6-ENGINE.md`](../research/P6-ENGINE.md). |
| **7** — see §2 | Wave 1 integrated @ `468f0a0`; **docs consolidation (this note) + final gate pending** | Reconciliation with the original §14 (HumanControl/Flare product) in §2.1: they coexist, neither closes the other. Formal acceptance = operator. |

Most recent declared reference gate: Phase 6 @ `11028a5` — F 0 / G1 0 / DOC 0
(13 real warnings) / G2 EXIT 0, **1301 passed / 0 failed / 2 ignored**, MCP counts
**35/36 OFF and 46/47 ON** measured via real `tools/list`, diff secret/PII scan 0 hits.
The Phase 7 final gate (new target, no other Chrome lane) runs **after** this
consolidation; until then, no Phase 7 gate number is declared.

## 2. Phase 7 — scope reconciliation (dated note 2026-12-16)

`ROADMAP.md` §14 defined Phase 7 as **HumanControl / Flare Handoff (product)**
(backlog H7-01..H7-15). The operator directive of 2026-12-16 defined the executed Phase 7
as **final V1 consolidation + engine stress + UI/UX/visual**
(`PHASE-7-HANDOFF.md`, `phase7/README.md` of the session handoff).

**Reconciliation (without rewriting history):** the two definitions **coexist by layer**:

- The original §14 remains the backlog of the **product layer** HumanControl/Flare
  (UI/SDK/mobile/a11y, H7-*); unclosed H7 items are **not** declared closed by the
  V1 consolidation (see H7-06/H7-15 and auth P1 residuals in [`V1-BACKLOG.md`](../V1-BACKLOG.md)).
- The Phase 7 executed on 2026-12-16 is the **consolidation/stress/visual** over phases
  0–6 (this document). It delivered evidence and spec, **not** the product UI: the UI/UX in
  [`V1-UI-UX.md`](../V1-UI-UX.md) is **spec/wireframe, not yet implemented** in the product.

## 3. §12-6 and Phase 6 — honestly (not closed)

Per `PHASE-6-CONTINUE.md` (current record, not superseded by this consolidation):

| §12-6 criterion | Measured | State |
|---|---|---|
| 3 §4 triggers satisfied and signed | P6-03 = operator go recorded to execute the phase. (1) impossible requirement via CDP: **not proven**; (2) 40.1% blocked in 216 sessions, but attribution to tells **not proven** and >100 Raptors/host not demonstrated (pids ~6, safe ceiling 4; memory 22–81); (3) senior/build-QA staffing: **no evidence** | **NO** |
| CEF evaluated and passed over with numbers | Pinned prebuilt CEF measured (wrapper 179/179 in 19.0 s) and **recommended**; no CEF binary executed; no verified signature | **Not by the letter** — operator interpretation/amendment missing |
| Minimal bridge compiles | Standalone `cxx::bridge` hello-world 5/5; **no** checkout/`gn gen`/Chromium build; no real C++ host | **Partial** |
| `ContentEngine` with parity | **Contract** parity against an in-memory host double; `capture()=None`; no real render/JS/AX/RSS | **Partial** |
| Rollback to `CdpEngine` | Proved in the measured scope (tripwire + real Chrome); exercised host is a double, not real CEF/Chromium | **Proved in scope** |

Nothing here promises `//content`: Phases 0–5 (and consolidated V1) run headless Chromium
process-per-Raptor via CDP/extension (protocol v3). See corrections C9–C15 in
[`PRODUCT-VISUAL.md`](../PRODUCT-VISUAL.md) §8.4 and limits in [`LIMITATIONS.md`](../LIMITATIONS.md).

## 4. Wave 1 evidence (2026-12-16)

### 4.1 Engine stress (`p7-engine-stress`, commit `fc49e7b`, merge `468f0a0`)

9 new **test** files (empty production diff), 24 tests: Raptor/Pack swarm,
vault/TOTP/OTP, imprint, engine-host security, loopback stream/handoff, CPU perf
and real Chrome. Lane gates: F 0, G1 0, new tests 24/24, counts 35/36 OFF and
46/47 ON re-measured, standalone `cxx` bridge 5/5 (no `cxx` in `Cargo.lock`).

Classified findings (detail, severity, owner and plan in [`V1-BACKLOG.md`](../V1-BACKLOG.md)):
**0 criticals**; Highs **A1** (inconsistent imprint cap at the boundary) and **A2** (stale CI/release
after the `-p browse` rename); Mediums **M1** (host does not close on malformed frame),
**M2** (unbounded channels outside the CDP path), **M3** (AX e2e p95 at the edge under a shared
host — attempt 1 FAIL 518.75 ms, attempt 2 PASS 481 ms, recorded without
hiding); Lows **B1–B5**.

Perf numbers are from **this shared host** (cgroup 8 CPU, loadavg ~30), not
generalizable: AX prune 5k p95 5.20 ms (no regression vs PF-P0 baseline); token
reduction median 92.30% identical to baseline; input→paint p95 66.9 ms (gate ≤250 ms);
full stream 59.9 fps and crop 400×200 ~9.3 fps (poll 100 ms, not continuous video); real-Chrome Raptor
PSS p50 ~245 MB, safe ceiling of 4 per wave respected. The 1 h soak was **not**
re-run in this lane (the measured 1 h soak is the Phase 1 harness).

### 4.2 Auth/2FA handoff + smooth captcha crop (`p7-auth-captcha-handoff`, commit `312636a`, merge `ff3c9a1`)

P0 implemented (no bypass/solver, no new tool; counts intact):

- Closed `ChallengeKind` + lease-closed metadata `AuthFlow`/`Step`, tolerant journal v2
  (v1 readable), internal `FactorProvider` (TOTP/recovery/secret-fill via vault,
  passkey/SMS/push/puzzles always `NeedsHuman`, OTP only with a configured resolver),
  static automatic×handoff policy, closed multi-signal evidence (≥2 distinct),
  in-memory single-use replay, B10 with sensitive window ≤30 s after automatic TOTP fill.
- Smooth crop: 8–24 px padding, follow/freeze, DPR/zoom, optional `coalesced`, optimistic
  cursor visual-only, frames in memory only, synthetic loopback fixture (`e2e_crop_smooth`,
  real Chrome). No real captcha solved or persisted.
- **Rollback:** Rowser flag OFF returns to 35/36 and hides `human_control`/`vault_totp`;
  new fields optional; v1 journal readable. Nothing disables account 2FA.

Honest P1/P2 caveats (backlog in [`V1-BACKLOG.md`](../V1-BACKLOG.md)): real execution of
`FactorBackend` inside the automatic flow, durable replay across restarts, real `OtpResolver`
(IMAP TLS/signed webhook; today no TLS in the workspace), client UI for
`getCoalescedEvents`/cursor, journal v2→v1 downgrade with an active flow.

### 4.3 GitHub — final measured state (`p7-github-repo`, merge `7027af4`)

| Repository | Final state |
|---|---|
| `ephemeral-co/rowser` | **Private**, default `main` @ `74b6d38`, docs-only (59 blobs), existing MIT LICENSE/NOTICE detected by the API |
| `ephemeral-co/rowser-mcp` | **Public**, fork of `anomalyco/browse`, default `dev`; `rowser-integration` branch published @ `a765724`; `ephemeral-v1` resolved (merge `a765724`); redirect `campanafernando/ephemeral-browse` → 301 preserved |
| `campanafernando/ephemeral-opencode`, `campanafernando/EPHEMERAL` | **Private**, `archived=false`, README tombstone applied |

Redacted G-scan executed before the pushes (0 token/key/CPF pattern in the new public
content; pre-existing synthetic fixtures classified). No force-push; verified `--all` backups
and an extra pre-push snapshot preserved.

**Decisions D2–D8 applied as documented assumptions/defaults** (operator absent from the
lane; none is formal acceptance): D2 `rowser` private kept / `rowser-mcp` public
kept; D3 **existing MIT kept, Apache-2.0 not invented** (open-core remains an open decision);
D4 docs-only boundary (seed from `personal/rowser`; crates remain in the fork);
D5 private README tombstone, no archive; D6 private repos kept at `campanafernando/`;
D7 selective push (`rowser-integration` resolved; other local heads bundle-only);
D8 defaults `main` (`rowser`) / `dev` (`rowser-mcp`). Operator pendings:
[`V1-BACKLOG.md`](../V1-BACKLOG.md) §Operator.

### 4.4 Visual discovery + UI/UX + launch kit (`p7-visual-discovery` `7a70051`; `p7-visual-swarm` `52fdd4d`)

Sources crossed in this order of evidence: operator Gemini/discovery sessions via browser
(own tab, closed at the end; images seen in-session only, nothing exported), Drive refs
`drive:rowser/` read-only, and local baseline — full synthesis with [E]/[C]/[P] markers
in [`V1-VISUAL-DISCOVERY.md`](../V1-VISUAL-DISCOVERY.md). Deliverables: [`V1-UI-UX.md`](../V1-UI-UX.md)
(spec/wireframe — **UI not implemented**) and [`V1-LAUNCH-VISUAL.md`](../V1-LAUNCH-VISUAL.md)
(kit + checklists), versioned assets in [`assets/v1/`](../assets/v1).

**Preferred brand (operator directive 2026-12-16, D-VD2-s):** Rowser's preferred symbol is the
**multi-raptor icon (pack/swarm)** derived from
`brand/brand-identity-swarm.jpg`; the single raptor is secondary/alternative. Derivatives are
crop+scale of the original raster (no redraw/recolor); recorded raster limitation
(no standalone vector — must come from the brand owner for print/large-format).
The original `brand/BRAND.md` remains **untouched**; the update lives in
[`BRAND.md`](../BRAND.md) (this folder) and in the V1 docs. Official palette kept
(`#0F172A`/`#D9531E`/`#475569`/`#94A3B8`); EPHEMERAL cyan exploration **not** adopted (D-VD1).

### 4.5 Installer/packaging (plan only — nothing implemented)

Research plan `P7-INSTALLER-PACKAGING-PLAN` (session handoff, `phase7-installer-research/`):
pilot 0.0.1 declaration, P0 = read-only `rowser doctor` + runtime spec + per-target size
baseline in CI; P1 = pinned runtime/signing/release channel (gates);
P2 = CEF/Native Messaging spike (triggers). **No item was implemented**; decisions
Q1–Q8 open ([`V1-BACKLOG.md`](../V1-BACKLOG.md)). Finding A2 (stale CI) is a precondition
for any announced release.

### 4.6 Railway operation + OpenCode cleanup (read-only monitoring, 2026-12-16)

Full evidence in the `p7-railway-monitor` lane report (session handoff). Summary for
limitations/risks/checklist (detail in [`LIMITATIONS.md`](../LIMITATIONS.md) and
[`V1-LAUNCH-CHECKLIST.md`](../LAUNCH-CHECKLIST.md)):

- `opencode-data` volume (`/root` of this host) at **93%** (4649/5000 MB, +~35 MB/h in the
  window); `opencode` service memory pinned at the ceiling (95.8% in the 1h snapshot); estimated
  period cost **USD 37.54 > hard limit 30** (soft 15 almost reached, day 7/31;
  driver = always-on memory). No mutating action was executed by the monitoring
  lane.
- OpenCode DB with 36.5% free pages (~165 MB recoverable via `VACUUM` in a
  window — **not executed**); backup receiver retention not converged
  (deployed 2500 vs target 48 — only after a verified file on Drive).
- Minimum cleanup executed with a prior consistent backup (report addendum §13):
  4 temporary lane sessions + 8 sessions (7 zero-token probe children + 1 top-level unrelated
  to Rowser) deleted via the official CLI; tool-output/shell spill >24h **moved**
  (never deleted) to a preserved directory; Rowser/workspace sessions preserved.
  Pending via UI/operator: remove 4 inert automations (paused/done), evaluate
  `parallel-work-watchdog-1m` (1717 runs) and the vacuum/volume/cost above.

## 5. Taxonomy and surface (unchanged by this consolidation)

Pack (control plane) · Raptor (isolated session) · Hunt (parallel wave) · Flank
(network/identity isolation) · Imprint (encrypted snapshot) · Flare (ephemeral HITL tunnel).
MCP surface preserved behind the flag: **35/36 OFF** (Labs off/on) and **46/47 ON**;
protocol v3 intact. No new tool in this lane (docs-only).

## 6. Links

- State per phase and dated history: [`ROADMAP.md`](../ROADMAP.md) · Phase 6: [`P6-ENGINE.md`](../research/P6-ENGINE.md)
- Consolidated backlog (findings + operator): [`V1-BACKLOG.md`](../V1-BACKLOG.md)
- Launch: [`V1-LAUNCH-CHECKLIST.md`](../LAUNCH-CHECKLIST.md) · [`V1-QUICKSTART.md`](../QUICKSTART.md) ·
  [`LIMITATIONS.md`](../LIMITATIONS.md) · [`SUPPORT-PRIVACY.md`](../SUPPORT-PRIVACY.md)
- Visual: [`V1-VISUAL-DISCOVERY.md`](../V1-VISUAL-DISCOVERY.md) · [`V1-UI-UX.md`](../V1-UI-UX.md) ·
  [`V1-LAUNCH-VISUAL.md`](../V1-LAUNCH-VISUAL.md) · [`assets/v1/`](../assets/v1) ·
  [`BRAND.md`](../BRAND.md) · [`PRODUCT-VISUAL.md`](../PRODUCT-VISUAL.md)
- Core: [`ARCHITECTURE.md`](../ARCHITECTURE.md) · [`SECURITY.md`](../SECURITY.md) ·
  [`INTEGRATION.md`](../INTEGRATION.md) · [`HUMAN-CONTROL.md`](../HUMAN-CONTROL.md) ·
  [`TOOLS.md`](../TOOLS.md) · [`MCP.md`](../MCP.md)
