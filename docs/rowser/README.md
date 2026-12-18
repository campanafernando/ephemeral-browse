# Rowser documentation

Canonical index of `docs/rowser/`. English prose; identifiers, paths and code in English.
No secret or PII.

> **Pilot 0.0.1** (initial version, in evolution and to be tested; inherited internal
> numbering `0.4.0`). Pilot ≠ GA: formal acceptance is the operator's, and **§12-6 remains
> open** (M3 also open; no GA; Railway kept for now; no `//content`). Product status: see
> [`LIMITATIONS.md`](LIMITATIONS.md), [`ROADMAP.md`](ROADMAP.md) and
> [`CONSOLIDATION.md`](CONSOLIDATION.md).
> **F17 functional UI + live deploy (2026-12-18, not a new full Rust gate):** `/ui/` is now
> the functional two-screen app (Chat Pesquisa `#/` first, Handoff `#/handoff` second; profile/
> key/vault dialogs) built in `web/` and backed by `/api/rowser/*` with server-side write-only
> OpenCode credential-store key management, real parallel Hunts/handoffs and the new
> `stress/general/` battery. Deployed on existing `opencode-thin-api` (deployment `883e467b…`
> SUCCESS). Bridge pytest 418 pass/1 skip; web tests 41 pass; headless QA PASS; functional live
> smoke 49/49; live-ui soak 599 req 0 errors. **Open blocker:** remote Chromium CDP attach/
> navigation fault blocked completed live Hunt navigation; see
> [`F17-UI-HUNT-DEPLOY.md`](F17-UI-HUNT-DEPLOY.md) for evidence and the rowser-mcp error backlog.
> **Last measured full gate: F16 @ `dc84157` (2026-12-18)** — F 0 / G1 0 / DOC 0 / G2
> fallback 0 / `verify_docs` 0 / gscan 0; isolated `check_adapters_local.py` 0 and debug build 0;
> G2 **1483 passed / 0 failed / 2 ignored** (139 result lines; the only 2 ignored are pre-existing
> and unchanged; fallback relay UI tests 13/13). F16 TS checks: typecheck/build/build:ui/
> release:check/release:prep/mobile-validate/folder-shape/bash-n/python-syntax/node-check/smoke
> self-test (35/35)/security-docs 0; manifest tests 13/13; full `bun test ./test` **262 pass /
> 8 fail** pre-existing (7 `publish-cws` need `jq`; 1 `file-size` ceiling test for 10 existing
> Rust errors; `file-size.sh` 10 pre-existing errors / 22 warnings; `bun install` not rerun,
> lock/deps unchanged). **35/36 OFF and 46/47 ON** intact; protocol **v3**. Integration tree
> `rowser-integration` @ **`dc84157`** clean (5 local commits `a22369e` Rust/harness, `bb95108`
> release manifest, `08f3813` Railway smoke, `002ed1a` UI QA, `dc84157` docs F15); no push/deploy.
> F16 delivered locally: explicit adapter `--tools plain` + doctor additive `adapters`/
> `adapter-surface` check, exact client-surface map and generic `io.rowser/sessionID`; R6-09 dead
> unbounded constructor removed + R6-11 worker env clamp 32; local headless visual QA script/
> evidence; combined local unsigned release manifest; explicit Railway smoke flags/addendum.
> **Historical:** F13 @ `83fea04` (2026-12-17; 1460/0/2, 138 result lines) was the previous full
> gate; F12 @ `a0ed51e` (1449/0/2); F15 local verification @ `0ed147d` (2026-12-18, not a full
> F/G1/DOC gate): G2 1460/0/2, TS 44/44, local stress PASS, local E2E 24 PASS / 3 FAIL (only
> pre-existing external zombie assertions; functional Part 1 14/14 + Part 2 10/10 PASS). Local
> F15 release binary 10,324,272 B sha256
> `9bb92dc988d7bd370a3f8aae8a3ddc7fa9ed5af85a6ae4e1053bc3a37d893a8b`. Evidence:
> [`CONSOLIDATION.md`](CONSOLIDATION.md) §2.2–§2.3,
> [`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md),
> [`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md),
> [`ACTIVE-BACKLOG.md`](ACTIVE-BACKLOG.md),
> [`RELEASE-SECURITY-STATUS.md`](RELEASE-SECURITY-STATUS.md),
> [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md) §11.

> **Human surface today:** the **F17 functional app** is served live at `/ui/` on the existing
> bridge (`opencode-thin-api`): Chat Pesquisa (`#/`, default) and Handoff (`#/handoff`) with
> profile/API-key/Vault dialogs, pt-BR, strict CSP, write-only key management in the OpenCode
> credential store and real Hunt/handoff APIs. F15/F16 static-shell artifacts and byte numbers
> below are historical (the static shell was retired from live `/ui/`). PWA manifest/SW not
> enabled; APK deferred to isolated research. Remote Chromium CDP attach/navigation fault is an
> open operational blocker for completed live Hunts (see [`F17-UI-HUNT-DEPLOY.md`](F17-UI-HUNT-DEPLOY.md));
> operator gates for any wider product/data surfaces remain open.

## Start here

| Doc | What it answers |
|---|---|
| [`F17-UI-HUNT-DEPLOY.md`](F17-UI-HUNT-DEPLOY.md) | F17 functional Chat Pesquisa/Handoff UI, `/api/rowser/*` bridge API, write-only OpenCode key flow, live deploy `883e467b…`, tests/smoke/soak evidence, remote Chromium blocker, stress battery and SLM/browser limits. |
| [`CONSOLIDATION.md`](CONSOLIDATION.md) | Consolidated measured state of phases 0–12 plus F13/F14, F15 and F16 addenda: latest full gate @ `dc84157` (F16, 1483/0/2; §2.3), F13 @ `83fea04` (1460/0/2) and F15 verification @ `0ed147d` (§2.2) historical, per-phase deliveries, P0 static preview shell (local F15 23,138 B / index 8,126 B; Railway still serves old 8,051 B shell), open gates. |
| [`ACTIVE-BACKLOG.md`](ACTIVE-BACKLOG.md) | Active workstreams from the research corpus + F14 dossiers (UI/product, harness/adapters, perf/stress/engine, release/security, Railway/ops, mobile/APK, puzzle/human): source `file:line`, local-now vs operator-gated/blocked, proposed owner/acceptance/check, honest status incl. F16 delivered items. |
| [`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md) | F15 local static UI overhaul implementation note (product-style static shell, bytes/checks, kept P0 contract, non-claims; F16 integrated/gate status; not deployed). |
| [`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md) | Local headless Chrome visual/contract QA evidence for the F15 static shell (reusable `scripts/ui-visual-qa.mjs`; sampled contrast, focus/overflow/JS-off/CSP/network/storage/forms; axe absent/no WCAG claim; F16 integrated). |
| [`SECURITY-2FA-STEPUP.md`](SECURITY-2FA-STEPUP.md) | F14 security/2FA/step-up boundaries and gap map (no new security capability; operator gates open). |
| [`VISION.md`](VISION.md) | What Rowser is for: agent-native browser, parallel swarms, three layers (delivered / gated R&D / revolution). |
| [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md) | Measured capacity, detection numbers, trust model, sizing and honest limits. |
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | How the Rust control plane (relay/CLI/MCP), Raptors, engines and crates fit together. |
| [`SECURITY.md`](SECURITY.md) | Secret handling, `vault://`, anti-egress, B10, capabilities/leases, HumanControl, known gaps. |
| [`LIMITATIONS.md`](LIMITATIONS.md) | What does not work or is not proven; read before trusting a capability. |
| [`ROADMAP.md`](ROADMAP.md) | Phase status, task plans, execution waves, gates and the honest §12 assessment. |
| [`TOOLS.md`](TOOLS.md) | Contract of the target tools (Rowser and existing browse tools). |
| [`MCP.md`](MCP.md) | MCP surface, tool counts per profile and the Swarm taxonomy mapping. |
| [`INTEGRATION.md`](INTEGRATION.md) | How the Rowser tools are wired into the relay, contracts and pending items. |
| [`QUICKSTART.md`](QUICKSTART.md) | Build, test, run, profile selection and rollback. |
| [`SUPPORT-PRIVACY.md`](SUPPORT-PRIVACY.md) | Support, privacy, license and notices. |
| [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md) | Pilot checklist: what is measured, what is an operator gate. |

## Reference

| Doc | Subject |
|---|---|
| [`V1-BACKLOG.md`](V1-BACKLOG.md) | Findings and open decisions with severity, owner and plan (A1/A2/M1–M3/B1–B5, P1/P2, installer, operation, D2–D8). |
| [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) | Native human-control product/UX contract (takeover, states, token, input, security). |
| [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) | Flare tunnel, audit, concurrency/TTL and the relay/driver pause gates. |
| [`VAULT-AUDIT.md`](VAULT-AUDIT.md) | Scoped secret registry, zeroize, audit record and the G1/G2 residuals. |
| [`OTP.md`](OTP.md) | OTP (IMAP/webhook) crate-level support and its mailbox limits. |
| [`IMPRINT.md`](IMPRINT.md) | Encrypted Imprint: envelope, capture, clone, caps and profile-copy limits. |
| [`PERCEPTION.md`](PERCEPTION.md) | AX perception, `ax_snapshot`, `act` and SoM contract and measurements. |
| [`SOM.md`](SOM.md) | On-demand Set-of-Mark in `screenshot{som:true}`. |
| [`BRAND.md`](BRAND.md) | Brand, palette, tone and glossary. Preferred brand: multi-raptor swarm. |
| [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) | Visual concept and product intent (north star; product/data UI not implemented; P0 static preview shell at `/ui/` exists as static-only). |
| [`V1-UI-UX.md`](V1-UI-UX.md) | UI/UX specification for the human surface (product/data UI not implemented; P0 static preview shell exists at `/ui/`, no live data/actions/token). |
| [`V1-LAUNCH-VISUAL.md`](V1-LAUNCH-VISUAL.md) · [`V1-VISUAL-DISCOVERY.md`](V1-VISUAL-DISCOVERY.md) | Launch kit and visual discovery notes. |
| [`assets/`](assets) | Wireframes, V1 kit and brand derivatives (SVG/PNG/CSS/HTML/JSON). |

## Research and evidence

[`research/README.md`](research/README.md) indexes the dated research and evidence notes
(engine, stream, perception, egress, capacity, Rust/LLM, modern browsers, hosting). They are
kept as written; the canonical current truth lives in the docs above. One-page hosting/cost
brief: [`research/LOW-COST-V1.md`](research/LOW-COST-V1.md) (pluggable low-cost V1; purchase
and provider choice are operator gates).

## History

[`history/README.md`](history/README.md) explains what is archived there: dated
consolidation snapshots, the roadmap log and the legacy seed docs. Never read history as
current status.
