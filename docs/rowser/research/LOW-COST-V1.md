# Rowser — Low-cost V1 decision brief (2026-12-16)

> **Pilot 0.0.1 · research/documentation only · not GA · formal acceptance = operator ·
> §12-6 open (no `//content`/CEF runtime) · no purchase/provisioning/DNS/provider account/deploy.**
>
> Dated companion to [`RESEARCH-INFRA-HOSTING.md`](RESEARCH-INFRA-HOSTING.md) §14 (operator
> directive 2026-12-16). Markers: `[E]` external source/measurement with date; `[C]` local
> repo/doc verified; `[P]` proposal/estimate/arithmetic.

## 1. Architecture assumption `[C]/[P]`

Rowser is a **pluggable control plane/engine** — Rust relay (`rowser serve`), CLI (`rowser`),
MCP surface (`rowser mcp serve`, protocol v3, 35/36 legacy and 46/47 Rowser tools), optional
daemon/doctor (`deploy/`), adapter/engine traits (CDP/BiDi/`Engine`, host JSONL) — consumed by
**external agents/models** (Codex, GPT, Claude, local/BYO-key providers) via **MCP/CLI/API/
adapters** ([`../MCP.md`](../MCP.md), [`../INTEGRATION.md`](../INTEGRATION.md),
[`../ARCHITECTURE.md`](../ARCHITECTURE.md), [`../QUICKSTART.md`](../QUICKSTART.md)).

- **No embedded OpenCode** server/daemon/DB/volume, no LLM gateway, no bundled model.
- **No always-on OpenCode/Railway/OpenBao/panel/Postgres/OTel** in V1 cost. Those are the
  existing operator development environment `[C]` ([`../LIMITATIONS.md`](../LIMITATIONS.md) §4,
  [`../V1-BACKLOG.md`](../V1-BACKLOG.md) §4); Railway is abandoned per
  [`../ARCHITECTURE.md`](../ARCHITECTURE.md) §3 decision 5.
- **BYO external agent/model:** Rowser LLM cost = **$0** `[P]`; model/API tokens are billed by
  the customer's/provider's account, out of band. Keys stay in the external agent or `vault://`
  refs, never docs/logs/prompts.
- **No public multi-user REST/Auth/Tenancy in V1:** relay is loopback HTTP/WS
  (`127.0.0.1:19988`); C13 hostname/auth/tenancy is open; public exposure is a later gate `[C]/[P]`.

## 2. Recomputed sizing from measured Rowser numbers `[C]/[P]`

Measured `[C]` ([`P6-01-CORPUS.md`](P6-01-CORPUS.md) §5, [`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) §1):
PSS p50 **~231–245 MB**, p95 **~372–381 MB** per Raptor; **~153 tasks/Raptor**; **4 concurrent
Raptors safely measured** on the shared host (8 burst the shared `pids.max=1000` cgroup); memory
estimates **~22 under an 8 GB budget** and **~81 at 25% of 121 GB**; **>100 never demonstrated**;
x86_64 only (no ARM measurement). Planning `[P]`: **400 MB/Raptor**, **2 GB reserve**, **0.3 vCPU
active** (assumption), **0.5–1.5 vCPU streamed** estimate (1.0 conservative).

| Host | Memory planning `floor((RAM−2)/0.4)` | Measured 8 GB-budget note | Active headless `0.3 vCPU` | Streamed `1.0 vCPU` |
|---|---:|---:|---:|---:|
| **4 vCPU / 8 GB** | **15** | ~22 memory-only (8 GB budget) | 10 | 3 (6 at 0.5) |
| 6 vCPU / 12 GB | 25 | — | 16 | 4 |
| 8 vCPU / 16 GB | 35 | — | 21 | 6 |
| 8 vCPU / 24 GB | 55 | — | 21 | 6 |

**Admission rule `[P]`:** start at **4 concurrent Raptors** (measured safe); allow up to **8**
only after a dedicated-host capacity wave measures PSS/pids/failures with a raised pid budget
(8 Raptors ≈ 1,224 tasks > old `pids.max=1000`). Use a **bounded queue** and reject a Hunt
before spawn at the memory/pids guard — never rely on the OOM killer. A heavy page can exceed
400 MB; ARM is not measured and is **not** in P0.

## 3. Explicit low-cost V1 decision `[P]` (prices `[E]` accessed 2026-12-16)

**P0 — pilot now, operator approval required:** one scoped **x86_64** host, 4 vCPU/8 GB (≥75 GB
NVMe) with **relay/control plane co-located** with the Raptor engine, systemd deploy unit,
admission 4–8 + bounded queue, metadata-only logs + `rowser doctor --json`, small encrypted
backup, external agent via MCP/CLI with its own model key.

| Option (x86 unless noted) | Price/month `[E]` | P0 note `[P]` |
|---|---:|---|
| **OVHcloud VPS-2** 4/8/75 NVMe | **$8.50 ≈ €7.94** (1 EUR = 1.0704 USD) | **Recommended total-cost pick** if x86_64 confirmed; weekly backup included, unlimited traffic 1 Gbps, 99.9% SLA. |
| **Hetzner CX33** 4/8/80 NVMe | **€8.99** | Explicit x86; 20 TB included; rendered page showed **currently unavailable** on 2026-12-16. |
| **Netcup VPS 1000 G12.5** 4/8/128 | **€14.50** (€16.68 incl. 19% VAT) | Explicit x86; 12-month contract; traffic included; EU fallback. |
| **Contabo Cloud VPS 4** 4/8/100 | **€5.76** | Lowest list price but 24-month effective price, 200 Mbit/s, fair-use, setup fee on monthly Cloud VPS 4, oversubscribed profile. |
| **Hetzner CX43** 8/16/160 | **€16.49** | Explicit x86 upgrade if 4/8 is tight; currently unavailable on access date. |
| Hetzner CAX11/CAX31 (ARM) | €6.49 / €21.49 | **Excluded P0**: ARM unmeasured for Rowser; A/B before use. |
| Old baseline CPX42 + CAX11 | **€65.98–76.48** (≈ $70.62–81.86) | Superseded for V1 cost; included second control node and dev stack. |

**Backup/storage `[E]`:** OVH weekly backup **$0** included; Cloudflare R2 free tier **10 GB-month**
($0; new PAYG $0.0185/GB-month from 2027-01-01, existing $0.015 until 2027-03-15); Backblaze B2
**$6.95/TB/mo**, first **10 GB** free; Hetzner Storage Box BX11 1 TB **€3.20/mo** (restic) if an
EU restic target is preferred; Hetzner Object Storage base €6.49/mo (1 TB + 1 TB egress) is
overkill for P0 tiny backups. Host traffic: Hetzner 20 TB included (then displayed €1/TB), OVH
unlimited, Netcup included, Contabo unlimited fair-use; 1,000 Hunts ≈ 0.5–2.4 TB/mo fits `[P]`.
Proxies optional/on-demand only (existing §10 prices); residential not default.

**Cost summary `[P]`:** P0 hosting **≈ €6–20/month excl. VAT (≈ $6–21)**, typical **€8–15**
(~$8.50–15.52), excluding external model/API spend (provider-billed), proxies, new domain/DNS.
Delta vs old €65.98–76.48 baseline: **−€46 to −€71/month (−70% to −93%)**. No OpenCode/Railway/
OpenBao/panel/Postgres/OTel cost in V1.

## 4. Cost control and reliability `[P]`

- Provider billing alerts/cap; fixed-price VPS; watch included traffic and backup free tiers;
  one monthly hard ceiling; external model/API spend stays on the provider account.
- Admission 4–8 + bounded queue + cgroup/pid budgets (`MemoryMax`/`memory.high`, `TasksMax`);
  reject before spawn; no OOM reliance.
- systemd unit [`../../../deploy/README.md`](../../../deploy/README.md) (`Restart=on-failure`,
  `RestartSec=2`, `TimeoutStopSec=15`, hardening); `Type=notify`/`WatchdogSec` not in the unit
  today — add only when app supports it. `rowser doctor --json` read-only probe exists `[C]`;
  verify any `/health`/`/ready` endpoint before depending on it.
- Metadata-only logs (journald rotated/size-capped; no page text/secrets/tokens); backup
  relay config/state + encrypted imprints (key outside backup) with a **restore drill**;
  one off-provider copy when feasible; no Prometheus/Grafana/OTel stack in P0; no fake metrics
  (C11/C12/C15 absent `[C]`).
- Single-tenant, loopback relay via SSH tunnel/VPN, firewall minimal ports, non-root sandbox,
  no public multi-tenant endpoint; anti-bot remains honest (40.1% blocked, attribution unproven;
  human handoff; no bypass/stealth claim).

## 5. P1/P2 triggers and operator gates

- **P1 `[P]`:** when queue/SLO at 4–8 suffer, >8 concurrent or streaming demand appears,
  single-host outage becomes unacceptable, public multi-user access (C13) is needed, backup
  retention needs grow, or real metrics are justified → second x86 worker + queue/drain,
  separate control node/cold standby, tested off-site restore, ARM A/B on CAX31, minimal
  metrics/alerting, authenticated TLS endpoint if public, proxy pool if needed, CI runner/sccache
  if builds queue. Rough total ~€15–35/mo, still below old baseline.
- **P2 `[P]`:** bare metal AX42/AX102 for dense measured fleets (>100 only if measured), HA/
  multi-region, K3s/Nomad ≥2 workers, managed multi-tenant private cloud with trust re-audit;
  CEF/`//content` host only if §12-6 is evidenced/signed. No promises.
- **Operator gates (unchanged):** **no** purchase, provisioning, provider account, DNS changes,
  credential creation, proxy purchase, live relay `:19988` switch/restart, or deploy without
  operator approval; formal acceptance = **operator**; Rowser remains **pilot 0.0.1**; **§12-6
  is open**; no `//content`, no GA, no fake numbers.

Full evidence, arithmetic, trade-offs and dated source ledger:
[`RESEARCH-INFRA-HOSTING.md`](RESEARCH-INFRA-HOSTING.md) §13–§14.
