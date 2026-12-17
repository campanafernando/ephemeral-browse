# Rowser documentation

Canonical index of `docs/rowser/`. English prose; identifiers, paths and code in English.
No secret or PII.

> **Pilot 0.0.1** (initial version, in evolution and to be tested; inherited internal
> numbering `0.4.0`). Pilot ≠ GA: formal acceptance is the operator's, and **§12-6 remains
> open** (M3 also open; no GA; Railway kept for now; no `//content`). Product status: see
> [`LIMITATIONS.md`](LIMITATIONS.md), [`ROADMAP.md`](ROADMAP.md) and
> [`CONSOLIDATION.md`](CONSOLIDATION.md).
> **Last measured full gate: F12 @ `a0ed51e` (2026-12-17)** — F 0 / G1 0 / G2 EXIT 0
> **1449 passed / 0 failed / 2 ignored** (137 result lines; +10 vs 1439; the only 2 ignored
> are pre-existing and unchanged) / DOC 0 (14 pre-existing real warnings, 0 new from
> `ui.rs`/`build.rs`) / fallback-only relay UI tests 10/10 / **35/36 OFF and 46/47 ON** intact /
> protocol **v3**. Integration tree includes post-gate docs commits (code gate `a0ed51e`);
> operator-authorized repo publish fast-forward 2026-12-17 (workflows unpublished). Evidence:
> [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md) §6.

> **Human surface today:** a **P0 static preview shell** is served by the relay at `/ui/`
> (Handoff/Hunts/Vault/Settings hash routes, disabled `Example only — static, not live`
> previews, no live data, no wired actions, no bearer/token in the page, 18,400 B raw).
> **Product/data UI is not implemented**; Q2/OP-5, C13, UI/UX-03 and OP-6 remain open
> operator gates. See [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md).

## Start here

| Doc | What it answers |
|---|---|
| [`CONSOLIDATION.md`](CONSOLIDATION.md) | Consolidated measured state of phases 0–12 (2026-12-17): gate @ `a0ed51e`, per-phase deliveries, P0 static preview shell at `/ui/`, open gates. |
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
