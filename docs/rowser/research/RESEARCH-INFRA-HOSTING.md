# Rowser — Infrastructure, hosting and capacity: dated research

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> **Status (2026-12-16):** research note, documentation only. Prepared in lane
> `p9-infra-research` (branch `p9-infra-research` @ `f2f0887` + this note). No code,
> deploy, purchase, DNS or provider account was changed. Rowser remains **pilot
> 0.0.1**, in evolution and awaiting the operator's formal acceptance; this note
> does **not** declare GA and does **not** close §12-6 (`//content`/CEF runtime not
> built, no real CEF host measured). Updated 2026-12-16 in lane `f8-infra-lowcost`
> (branch `f8-infra-lowcost`, base `240fabf`) with the operator's pluggable
> low-cost V1 directive (§14 and `2026-12-16` executive summary below); docs only.
>
> **Markers:** `[E]` external source or measurement quoted with its date;
> `[C]` local repo/doc verified at the named ref; `[P]` proposal, estimate or
> judgement, not a fact.
>
> **Vendor prices** are list prices read on the access date, excluding VAT unless
> stated. They are vendor-published `[E]`, not negotiated quotes, and they change
> without notice (the previous internal research noted a Hetzner price change on
> 2026-06-15 `[C]`). EUR→USD conversions in §§1–13 use the Frankfurter rate for
> 2026-12-15, **1 EUR = 1.0733 USD** `[E]`; the §14 low-cost update uses the
> Frankfurter rate for 2026-12-16, **1 EUR = 1.0704 USD** `[E]`. Conversions are
> `[P]` because card/FX fees and regional VAT are not included.

> ## 2026-12-16 operator directive — pluggable low-cost V1 (current for V1 cost)
>
> **Architecture assumption (operator directive 2026-12-16):** Rowser is a **pluggable
> control plane/engine** (Rust relay + CLI + MCP surface, optional daemon/doctor) consumed by
> **any external agent/model** (Codex, GPT, Claude, local or BYO-key providers, etc.) via
> **MCP/CLI/API/adapters**. Rowser does **not** embed OpenCode natively, and V1 does **not**
> provision an OpenCode server, daemon, DB, volume, LLM gateway or hosted panel/OpenBao/
> Postgres/OTel stack. External agents/models do the reasoning; model keys or provider
> accounts are the customer's/operator's and billed out of band, so the Rowser V1 hosting line
> carries **$0 LLM inference cost** `[P]`. Existing OpenCode/Railway/OpenBao/panel services are
> **development/operator environment only**, not product V1 cost.
>
> **Explicit low-cost V1 decision `[P]`:** **P0** = one scoped **x86_64** host (4–8 vCPU,
> 8–16 GB RAM, ≥75–160 GB NVMe) with the relay/control plane **co-located** with the Raptor
> engine, systemd service, **admission 4–8** with a bounded queue, BYO external agent/model
> over MCP/CLI, and small encrypted backups on a free/€3.20-tier store. Monthly hosting
> **≈ €6–20 excl. VAT (≈ $6–21)** depending on provider/contract/backup; typical preferred
> picks ≈ **€8–15/month** (OVHcloud VPS-2 $8.50 ≈ €7.94; Netcup VPS 1000 €14.50;
> Hetzner CX33 €8.99 / CX43 €16.49 if stock returns). **Old baseline** Hetzner CPX42 + CAX11
> was **€65.98–76.48/mo** (≈ $70.62–81.86 at 1.0704); the low-cost path saves **≈ €46–71/mo
> (−70% to −93%)** and removes the second always-on control node. **P1** adds a second worker,
> queue/drain, tested off-site restore, ARM A/B and metrics only when traffic/reliability
> demands; **P2** is bare metal/HA/multi-tenant/CEF-host territory. Full tables, dated
> sources, trade-offs, risks and operator gates: **§14**; short decision brief:
> [`LOW-COST-V1.md`](LOW-COST-V1.md). Operator gates unchanged: **no purchase, provisioning,
> DNS/provider account, relay switch or deploy** without the operator; formal acceptance =
> operator; Rowser remains **pilot 0.0.1**, §12-6 open, no `//content`/GA/fake numbers.

## 1. Scope and method

- **Question:** where and how should Rowser's Raptor fleet, control plane, build/CI
  and observability run, with dated prices and a defensible sizing model?
- **Method:** vendor pricing pages and primary docs fetched on 2026-12-16 (URLs in
  §13); Rowser's own measured numbers taken only from the local docs listed in
  §2; arithmetic shown where a number is derived.
- **Not done:** no provider account, quote, benchmark or load test on the hosts
  below; no ARM Raptor run; no CEF/Chromium build. A vendor's "unlimited traffic"
  or "up to N Gbit/s" is quoted as vendor policy, not as measured throughput.
- **Audience:** Rowser architecture/product owners. Recommendations are `[P]` and
  do not override operator gates or the decisions in [`ARCHITECTURE.md`](../ARCHITECTURE.md)
  §3 / [`V1-BACKLOG.md`](../V1-BACKLOG.md).

## 2. Measured inputs from this repository

These are the only Rowser numbers the sizing model uses. They were measured on one
x86_64 Chrome 159 host; do not transplant them to ARM as if measured.

| Input | Value | Source |
|---|---|---|
| Raptor PSS p50 | ~231–236 MB | `[C]` [`P6-01-CORPUS.md`](P6-01-CORPUS.md) §5; [`V1-CONSOLIDATION.md`](../history/V1-CONSOLIDATION.md) §4.1 (~245 MB in the stress lane) |
| Raptor PSS p95 | ~372–381 MB | `[C]` same |
| Raptor startup p50/p95 | 158 ms / 181 ms | `[C]` [`P6-01-CORPUS.md`](P6-01-CORPUS.md) §5 |
| Tasks (threads+processes) per Raptor | ~153 | `[C]` same |
| Safe concurrent Raptors measured | 4 (wave of 8 burst the shared `pids.max=1000` cgroup) | `[C]` same |
| Capacity by memory, 8 GB budget / 25% of free | 22 / 81 Raptors | `[C]` same |
| Corpus block rate | 40.1% public (121 ok × 81 blocked), attribution to tells **not proven** | `[C]` same; not a hosting input |
| Rowser tools with the flag ON/OFF | 46/47 ON, 35/36 OFF; protocol v3 intact | `[C]` [`V1-CONSOLIDATION.md`](../history/V1-CONSOLIDATION.md) §5 |
| Rust toolchain pin | 1.99.1 (`rust-toolchain.toml`) | `[C]` `rust/rust-toolchain.toml` |
| Release build shape | `opt-level = "z"`, LTO, 1 codegen unit, `panic = "abort"`, stripped | `[C]` `rust/Cargo.toml` `[profile.release]` |

**Planning budget used below `[P]`:** 400 MB per Raptor (p95 372–381 MB rounded up),
2 GB reserved for OS + relay + page cache pressure per worker node, and
0.3 vCPU per *actively browsing* Raptor. The 0.3 vCPU figure is an assumption, not
a measurement: the corpus measured memory and startup, not CPU per session. For
live-view streaming, the previous internal research estimated 0.5–1.5 vCPU per
streamed Raptor `[C]`; treat that as a separate, heavier profile.

## 3. Hosting options with dated prices

### 3.1 VPS / cloud instances

All prices below are per month, excl. VAT, read on 2026-12-16. Hetzner shows a
location-dependent "from" price (Helsinki `HEL1` is cheapest, Nuremberg `NBG1`
higher); the lower number is used in the tables and the higher is noted.

| Provider | Plan | vCPU / RAM / disk | Price | Notes `[E]` unless marked |
|---|---|---|---:|---|
| Hetzner | CAX11 (ARM) | 2 / 4 GB / 40 GB | €6.49 | 20 TB traffic included |
| Hetzner | CAX21 (ARM) | 4 / 8 GB / 80 GB | €10.99 | |
| Hetzner | CAX31 (ARM) | 8 / 16 GB / 160 GB | €21.49 | |
| Hetzner | CAX41 (ARM) | 16 / 32 GB / 320 GB | €41.49 | |
| Hetzner | CX33 (x86) | 4 / 8 GB / 80 GB | €8.99 | shared Intel/AMD |
| Hetzner | CX43 (x86) | 8 / 16 GB / 160 GB | €16.49 | |
| Hetzner | CX53 (x86) | 16 / 32 GB / 320 GB | €29.99 | |
| Hetzner | CPX22 (x86) | 2 / 4 GB / 80 GB | €16.99 (NBG1 €19.99) | |
| Hetzner | CPX32 (x86) | 4 / 8 GB / 160 GB | €30.49 (NBG1 €35.99) | |
| Hetzner | CPX42 (x86) | 8 / 16 GB / 320 GB | €59.49 (NBG1 €69.99) | the plan named in [`ARCHITECTURE.md`](../ARCHITECTURE.md) §3 |
| Hetzner | CPX52 (x86) | 12 / 24 GB / 480 GB | €85.49 (NBG1 €100.99) | |
| Hetzner | CPX62 (x86) | 16 / 32 GB / 640 GB | €110.99 (NBG1 €130.49) | |
| Netcup | VPS 500 G12.5 | 2 / 4 GB / 64 GB | €8.26 | 12-month contract, traffic flat |
| Netcup | VPS 1000 G12.5 | 4 / 8 GB / 128 GB | €14.50 | 12-month |
| Netcup | VPS 2000 G12.5 | 8 / 16 GB / 256 GB | €26.92 | 12-month |
| Netcup | VPS 4000 G12.5 | 12 / 32 GB / 512 GB | €45.36 | 12-month |
| Netcup | VPS 8000 G12.5 | 16 / 64 GB / 1 TB | €67.11 | 12-month |
| OVHcloud | VPS-1 | 2 / 4 GB / 40 GB | $4.54 | weekly backup included, unlimited traffic, 99.9% SLA |
| OVHcloud | VPS-2 | 4 / 8 GB / 75 GB | $8.50 | |
| OVHcloud | VPS-3 | 6 / 12 GB / 100 GB | $12.32 | |
| OVHcloud | VPS-4 | 8 / 24 GB / 200 GB | $23.37 | |
| Contabo | Cloud VPS 4 | 4 / 8 GB / 100 GB SSD | €5.76 | 24-month effective price, 200 Mbit/s |
| Contabo | Cloud VPS 6 | 6 / 12 GB / 200 GB | €7.06 | 24-month, 300 Mbit/s |
| Contabo | Cloud VPS 8 | 8 / 24 GB / 300 GB | €12.70 | 24-month, 600 Mbit/s |
| Contabo | Cloud VPS 12 | 12 / 48 GB / 400 GB | €21.60 | 24-month, 800 Mbit/s |
| Contabo | Cloud VPS 16 | 16 / 64 GB / 500 GB | €32.00 | 24-month, 1 Gbit/s |
| Contabo | Cloud VPS 18 | 18 / 96 GB / 600 GB | €39.00 | 24-month, 1 Gbit/s |
| Scaleway | DEV1-S | 2 / 2 GB / net 200 Mbit/s | €0.00898/h (~€6.55) | hourly; monthly figure from the page |
| Scaleway | DEV1-M | 3 / 4 GB / net 300 Mbit/s | €0.0202/h (~€14.74) | |
| Scaleway | DEV1-L | 4 / 8 GB / net 400 Mbit/s | €0.04284/h (~€31.27) | |
| Scaleway | DEV1-XL | 4 / 12 GB / net 500 Mbit/s | €0.06508/h (~€47.50) | |

Notes from the same pages `[E]`:

- **Hetzner traffic:** 20 TB/month included in the EU; the page displays a charge of
  €1.00 for each additional TB (the rendered text says "per hour"; treat the unit as
  displayed and confirm at order time). Backups start at €1.0980/month per server,
  snapshots €0.0143/GB/month, floating IPv6 €1.00/month. Several plans showed
  "currently unavailable" on the access date: price ≠ stock.
- **Netcup:** traffic flat; local block storage from €0.012/GB/month; 12-month
  contract shown; prices excl. the German 19% VAT.
- **OVHcloud:** unlimited traffic, but Asia-Pacific VPS have a monthly quota and are
  throttled to 10 Mbps beyond it; weekly backup included; premium backup from
  $1.40/month, snapshots from $0.40/month.
- **Contabo:** "unlimited traffic" under a fair-use policy, port speed depends on
  the plan (200 Mbit/s to 1 Gbit/s); the displayed price is the effective monthly
  price of a 24-month subscription; a setup fee applies to some monthly orders.
- **Scaleway:** hourly billing; the monthly values are the page's own figures; the
  page is large and only the DEV1 rows were extracted.

### 3.2 Bare metal

Hetzner's dedicated line-up (generated list, 2026-12-16 11:55 UTC, excl. VAT) `[E]`:

| Server | CPU | RAM | Disk | €/month | Setup |
|---|---|---|---:|---:|---:|
| AX42 | Ryzen 7 PRO 8700GE (8c/16t) | 64 GB DDR5 | 2×512 GB NVMe | 99 | €49 |
| EX63 | Core Ultra 7 265 (20c) | 64 GB DDR5 | 2×1 TB NVMe | 149 | €74 |
| AX102 | Ryzen 9 7950X3D (16c/32t) | 128 GB DDR5 | 2×1.92 TB NVMe | 259 | €129 |
| AX162 | EPYC 9454P (48c/96t) | 128 GB DDR5 ECC | 2×3.84 TB NVMe | 614 | €304 |
| SX65 | Ryzen 7 3700X (8c/16t) | 64 GB DDR4 ECC | NVMe + 4×22 TB HDD | 274 | €134 |

The site also advertises a server auction from €65.70/month `[E]` (the overview
banner; individual auction stock varies). Bare metal removes the noisy-neighbour
and vCPU oversubscription risk and gives a dedicated CPU cache and memory
bandwidth; it costs a fixed monthly commitment and a setup fee.

### 3.3 PaaS / serverless / VM platforms

| Provider | Offering | Price | Notes `[E]` except marked |
|---|---|---|---|
| Railway | Hobby / Pro | $5 / $20 plan fee, includes equal usage credit | Memory $10/GB-month; CPU $20/vCPU-month; volume $0.15/GB-month; egress $0.05/GB |
| Railway | VM sandboxes | Memory $20/GB-month, CPU $40/vCPU-month | egress $0.05/GB; sleeping VMs cost nothing |
| Fly.io | `shared-cpu-1x` | 256 MB $2.19; 512 MB $3.69; 1 GB $6.70 | additional RAM $6/GB-month |
| Fly.io | `shared-cpu-2x` 2 GB | $13.39 | |
| Fly.io | `performance-1x` 2 GB / `performance-2x` 4 GB | $33.00 / $66.00 | |
| Fly.io | volumes / snapshots | $0.15/GB-month / $0.08/GB-month | egress $0.02/GB (NA/EU), $0.04 (APAC/Oceania/SAM), $0.12 (Africa/India); static egress IP ~$3.60/month |
| exe.dev | Personal | $15 (2 vCPU/4 GiB), $35 (4/8), $75 (8/16), $155 (16/32), $315 (32/64) | 50 VMs, 100 GiB filesystem, 200 GiB network bandwidth |
| exe.dev | Work | $75/month ($37.50 intro for 3 months), +$0.105/hour per extra 2 vCPU/4 GiB pool | 1,000 VMs/pool, unlimited pools |
| Google Cloud Run | CPU/RAM | $0.000018/vCPU-s, $0.000002/GiB-s; free 240k vCPU-s + 450k GiB-s/month | `[C]` from the previous internal research; vendor page not re-read today — verify before use |

## 4. Normalised comparison

Derived from the tables above `[P]` (price divided by RAM or vCPU). Useful only to
compare list prices; it ignores CPU generation, oversubscription, storage, traffic
and contract length.

| Plan | € or $/GB-month | € or $/vCPU-month |
|---|---:|---:|
| Contabo Cloud VPS 16 (€32/64 GB) | €0.50 | €2.00 |
| Contabo Cloud VPS 8 (€12.70/24 GB) | €0.53 | €1.59 |
| OVHcloud VPS-4 ($23.37/24 GB) | $0.97 | $2.92 |
| Netcup VPS 8000 (€67.11/64 GB) | €1.05 | €4.19 |
| Hetzner CX53 x86 (€29.99/32 GB) | €0.94 | €1.87 |
| Hetzner CX43 x86 (€16.49/16 GB) | €1.03 | €2.06 |
| Hetzner CAX41 ARM (€41.49/32 GB) | €1.30 | €2.59 |
| Hetzner CAX31 ARM (€21.49/16 GB) | €1.34 | €2.69 |
| Hetzner AX42 bare metal (€99/64 GB) | €1.55 | €6.19 (8 cores/16 threads) |
| Netcup VPS 2000 (€26.92/16 GB) | €1.68 | €3.37 |
| Hetzner CPX42 x86 (€59.49/16 GB) | €3.72 | €7.44 |
| Scaleway DEV1-XL (€47.50/12 GB) | €3.96 | €11.88 |
| exe.dev 8/16 ($75/16 GB) | $4.69 | $9.38 |
| Fly.io 1 GB ($6.70) | $6.70 | n/a (shared CPU) |
| Railway memory ($10/GB) | $10.00 | $20.00 |

Readings `[P]`:

- **Hetzner's shared lines are the cheapest credible general-purpose
  capacity**: CX53 at €0.94/GB and CX43 at €1.03/GB (x86, shared), Netcup VPS
  8000 at €1.05/GB, then ARM CAX31 at €1.34/GB; OVHcloud VPS-4 is $0.97/GB.
  Contabo is cheaper per GB but is the most oversubscribed profile and has the
  lowest port speeds. Cost-optimized plans are also the ones most often marked
  unavailable `[E]`.
- **CPX42 is ~2.8× the €/GB of CAX31** for the same 16 GB. The premium buys x86_64,
  which is still the best-tested path for Rowser's measured Chrome baseline.
- **PaaS memory is the most expensive**: Railway at $10/GB-month means a 16 GB
  always-on worker costs $160/month before CPU, i.e. ~2.5× the whole CPX42 and
  ~7× the whole CAX31. PaaS remains attractive for the control plane and for
  bursty jobs that sleep.

## 5. Capacity model and cost per Raptor / per Hunt

### 5.1 Raptors per node

Memory-bound count = `floor((RAM_GB − 2) / 0.4)` `[P]`. CPU-bound count for active
browsing = `floor(vCPU × 0.8 / 0.3)` `[P]`. Streamed Raptors use
`floor(vCPU × 0.8 / 1.0)` as a conservative live-view count `[P]`.

| Node | RAM/vCPU | Raptors by memory | Active headless (0.3 vCPU) | Active streamed (1 vCPU) |
|---|---|---:|---:|---:|
| CAX11 / CPX22 / VPS-1 | 4 GB / 2 | 5 | 5 | 1 |
| CAX21 / CX33 / VPS-2 | 8 GB / 4 | 15 | 10 | 3 |
| CAX31 / CX43 / VPS 2000 / CPX42 | 16 GB / 8 | 35 | 21 | 6 |
| OVH VPS-4 / Contabo VPS 8 | 24 GB / 8 | 55 | 21 | 6 |
| CAX41 / CX53 / CPX62 | 32 GB / 16 | 75 | 42 | 12 |
| AX42 bare metal | 64 GB / 8c16t | 155 | 42 | 12 |
| AX102 bare metal | 128 GB / 16c32t | 315 | 85 | 25 |

Caveats `[P]`: the 400 MB budget is a p95-based guard for agent browsing, not a
hard limit; a heavy page can exceed it. The CPU column is an assumption; the
streamed column inherits the 0.5–1.5 vCPU estimate. Bare-metal thread counts
(AX42 16, AX102 32) are counted as vCPU for the CPU column. ARM Chrome is not
measured by Rowser, and ARM cores may deliver less single-thread performance at
the same vCPU count. Treat the table as a starting plan, then measure.

### 5.2 Cost per Raptor-month

`cost/Raptor-month = node price ÷ Raptors (memory column)`. Vendor price `[E]`,
division `[P]`.

| Node | Price | Raptors | €/Raptor-month | $/Raptor-month |
|---|---:|---:|---:|---:|
| Hetzner CX43 (16 GB x86) | €16.49 | 35 | €0.47 | $0.51 |
| Hetzner CAX31 (16 GB ARM) | €21.49 | 35 | €0.61 | $0.66 |
| Netcup VPS 2000 (16 GB) | €26.92 | 35 | €0.77 | $0.83 |
| Hetzner CPX42 (16 GB x86) | €59.49 | 35 | €1.70 | $1.82 |
| OVHcloud VPS-4 (24 GB) | $23.37 | 55 | — | $0.42 |
| Contabo Cloud VPS 8 (24 GB) | €12.70 | 55 | €0.23 | $0.25 |
| Scaleway DEV1-XL (12 GB) | €47.50 | 25 | €1.90 | $2.04 |
| Hetzner AX42 (64 GB bare metal) | €99.00 | 155 | €0.64 | $0.69 |
| exe.dev 8/16 | $75.00 | 35 | — | $2.14 |
| Fly.io performance-2x (4 GB) | $66.00 | 5 | — | $13.20 |
| Railway 16 GB memory + 8 vCPU | $160 + $160 | 35 | — | $9.14 |

The Railway row shows why metered PaaS is not a Raptor fleet: memory and CPU alone
are ~5× a CPX42 and ~14× a CAX31 for the same nominal 16 GB/8 vCPU.

### 5.3 Cost per Hunt

A Hunt is a wave of `N` Raptors for `T` hours. `Hunt cost = N × (node €/month ÷
Raptors_per_node) × (T ÷ 730)` `[P]`, excluding egress and storage.

| Hunt example | Node | Compute cost |
|---|---|---:|
| 8 Raptors × 15 min | CPX42 | 8/35 × €59.49 × (0.25/730) = **€0.0047** |
| 8 Raptors × 15 min | CAX31 | 8/35 × €21.49 × (0.25/730) = **€0.0017** |
| 32 Raptors × 1 h | CAX41 32 GB | 32/75 × €41.49 × (1/730) = **€0.0243** |
| 32 Raptors × 1 h | CPX62 32 GB | 32/75 × €110.99 × (1/730) = **€0.0649** |
| 1,000 Hunts × 8 Raptors × 15 min | CPX42 | **€4.65/month** |

**Conclusion `[P]`:** Hunt compute is rounding error next to the always-on node
(one CPX42 = €59.49/month). Capacity should be planned as a fixed floor plus a
queue, not as per-Hunt cost. Egress can invert this on metered-egress platforms
(§5.4).

### 5.4 Egress, bandwidth and storage

Assumptions `[P]`: 30 pages per Raptor-Hunt of 15 min at 2–10 MB/page → 0.5–2.4 GB
per 8-Raptor Hunt. A full month of 1,000 such Hunts ≈ 0.5–2.4 TB.

| Platform | Egress price | 1 TB/month | 10 TB/month |
|---|---|---:|---:|
| Hetzner | 20 TB included, then ~€1/TB (as displayed) | €0 | €0 |
| Netcup / OVH / Contabo | "traffic flat"/unlimited (fair use) | €0 (policy limits) | €0 (policy limits) |
| exe.dev Personal | 200 GiB included, then not listed | over allowance | over allowance |
| Fly.io | $0.02/GB (NA/EU) | $20.48 | $204.80 |
| Railway | $0.05/GB | $51.20 | $512.00 |

The same 10 TB of browser/video traffic is included at Hetzner and costs
~$512/month at Railway `[P]` (arithmetic on `[E]` prices). This is the strongest
dated argument for leaving metered PaaS for the Raptor fleet.

Storage `[P]`: a Chrome build is hundreds of MB per node; per-Raptor profile
directories are 100–300 MB in use (not measured by Rowser), so 35 Raptors need
~3.5–10 GB of ephemeral local disk plus `/dev/shm` for Chrome shared memory.
Imprint snapshots (cookies + local/sessionStorage, encrypted) are small `[C]`.
Backups: OpenBao volume ~108 MB `[C]`, relay DB and configs. Budget 50–100 GB of
NVMe per worker and a few hundred GB of backup object storage.

> **2026-12-16 correction (dev-env vs product V1):** the "OpenBao volume ~108 MB"
> is the **operator development environment** on Railway, not product V1 data `[C]`
> ([`../LIMITATIONS.md`](../LIMITATIONS.md) §4, [`../V1-BACKLOG.md`](../V1-BACKLOG.md) §4).
> V1 low-cost is pluggable/no-OpenCode and does not provision OpenBao, OpenCode DB or a
> panel; its backup set is small (relay config/state, encrypted imprints and keys kept
> out of the backup) — see §14.5–§14.6 `[P]`.

## 6. Architecture: ARM64 vs x86_64, CEF and Chromium build needs

### 6.1 ARM64 is now supported, but not yet measured for Rowser

| Fact | State |
|---|---|
| Chrome for Testing publishes **linux-arm64** `chrome` and `chrome-headless-shell` (Stable 159.0.8154.107, Beta 160, Dev/Canary 161) | `[E]` CfT JSON, timestamp 2026-12-15T22:13Z |
| CEF's Spotify automated builder has **linuxarm64** artifacts | `[E]` `cef-builds.spotifycdn.com/index.json` contains `linuxarm64`, read 2026-12-16 |
| Rowser's Rust release matrix includes `aarch64-unknown-linux-gnu` (glibc 2.17) and `aarch64-unknown-linux-musl` | `[C]` `rust/RELEASE.md` |
| GitHub-hosted arm64 Linux runners exist (4 vCPU/16 GB on public repos, 2/8 on private) | `[E]` GitHub runner docs |
| Rowser's measured Raptor corpus and capacity numbers are **x86_64 only** | `[C]` [`P6-01-CORPUS.md`](P6-01-CORPUS.md) §6 |

**Trade-off `[P]`:** ARM is viable on paper and 2–3× cheaper per GB at Hetzner,
but every Rowser capacity number was measured on x86_64. Moving the fleet to ARM
without re-running the corpus and capacity tests would silently invalidate the
sizing table. Keep x86_64 for the P0 worker; run an ARM A/B (same corpus, same
Chrome major, PSS/startup/block rate) before trusting ARM in production.

### 6.2 CEF/Chromium build needs

- CEF build requirements `[E]` (CEF docs, 2026-12-16): Ubuntu 20.04+ / Debian 10+,
  Ninja, and **at least 8 GB of system memory** for the build. CEF recommends
  prebuilt binary distributions over building Chromium from source.
- A full Chromium build is a different class of machine: expect 16–32 GB RAM and
  a large NVMe working set `[P]`; Rowser's Phase 6 measured a Chromium
  checkout/build as infeasible on the shared lane host `[C]` ([`ARCHITECTURE.md`](../ARCHITECTURE.md) §4).
- Practical split `[P]`: consume prebuilt CEF (pin the version + verify signature,
  already a supply-chain caveat in [`LIMITATIONS.md`](../LIMITATIONS.md)), and
  keep only the small `engine/**` C++ bridge in repo. If a build host is ever
  needed, use x86_64 bare metal (AX42 class) with sccache, not a 4 GB VPS.
- `cxx` bridge: standalone hello-world 5/5 on x86_64 `[C]`; no ARM measurement.

## 7. Rust build, CI, release and artifacts

### 7.1 Local facts

| Item | State |
|---|---|
| Toolchain | pinned `1.99.1` with `rustfmt` + `clippy`, `profile = minimal` `[C]` `rust/rust-toolchain.toml` |
| Cross build | `cargo zigbuild` with Zig `0.16.0` and `cargo-zigbuild 0.24.1`, both SHA-256 pinned in CI `[C]` `.github/workflows/ci.yml` |
| Release target | `x86_64-unknown-linux-gnu.2.17` (glibc 2.17) for `linux-x64`; arm64 gnu/musl and macOS/Windows also listed `[C]` `rust/RELEASE.md` |
| Release profile | `opt-level="z"`, LTO, 1 codegen unit, `panic="abort"`, stripped `[C]` `rust/Cargo.toml` |
| CI caching | **none** today (no sccache/rust-cache in the workflows) `[C]` `.github/workflows/*.yml` |
| CI runner | `ubuntu-latest` `[C]`; GitHub gives 4 vCPU/16 GB on public repos and 2 vCPU/8 GB on private repos `[E]` |
| Known CI/release gap | A2: workflows still reference `-p browse` and a nonexistent `release.yml` in this tree `[C]` [`V1-BACKLOG.md`](../V1-BACKLOG.md) §1 |

### 7.2 Recommendations

- **Toolchain:** keep the `rust-toolchain.toml` pin; a floating stable breaks
  reproducible `-D warnings` gates. Pin Zig and cargo-zigbuild by version + SHA-256
  as CI already does. `[P]`
- **Build cache:** use `sccache` with an S3/R2 backend, or `Swatinem/rust-cache`
  for the dependency graph. sccache caches Rust compilations via `RUSTC_WRAPPER`
  but **not** `bin`/`dylib`/`cdylib`/proc-macro crates, and skips incremental
  builds by default `[E]` sccache README. rust-cache caches `~/.cargo` and
  dependency artifacts, keyed by toolchain + `Cargo.lock`, under GitHub's 10 GB
  cache limit `[E]` rust-cache README. Given LTO + one codegen unit, expect the
  final link to dominate even with a warm cache `[P]`.
- **CI runners:** private repo defaults to 2 vCPU/8 GB `[E]`. The workspace test
  suite includes real-Chrome tests and 1301 tests at the last declared gate `[C]`
  [`V1-CONSOLIDATION.md`](../history/V1-CONSOLIDATION.md) §1; a 4 vCPU/16 GB runner or a
  self-hosted AX42/CAX31 is the realistic minimum. Use native arm64 runners only
  for ARM runtime tests, not for the existing zigbuild cross-release `[P]`.
- **Artifacts:** push container images to GHCR (K3s needs a registry), release
  tarballs to GitHub Releases (the existing release service protocol `[C]`
  `RELEASE.md`), and keep immutable SHA-256 manifests. Release binaries are
  ~10 MB `[C]` [`V1-BACKLOG.md`](../V1-BACKLOG.md) §1 B5, so artifact storage cost is
  negligible; cache and browser runtimes dominate.
- **Backups:** Git is the source of truth for code; back up OpenBao snapshots,
  relay state/DB, `opencode.json` and any imprint keys separately, encrypted, with
  a restore drill. Use restic to an S3-compatible store (Hetzner Storage Box, R2,
  B2) plus the existing Drive receiver `[C]`; never back up plaintext secrets `[P]`.
  **Dev-env note (2026-12-16):** OpenBao snapshots/`opencode.json`/Drive receiver are
  properties of the existing operator development environment, not a V1 product
  requirement; V1 low-cost backs up relay config/state and encrypted imprints only
  (§14.5) `[C]/[P]`.

## 8. Reliability and operations

### 8.1 Orchestration

| Option | Fit | Notes |
|---|---|---|
| systemd units + `systemd-run --scope` per Raptor | **P0** | Zero control-plane overhead; `Type=notify`, `WatchdogSec=` and `Restart=` give supervision natively `[E]`; cgroup v2 gives `MemoryMax`, `TasksMax` and `CPUWeight` per Raptor `[P]` |
| Nomad | P1 alternative | Single binary, simpler than Kubernetes; not researched in depth here `[P]` |
| K3s | P1 when ≥2 workers | Server minimum 2 cores/2 GB, agent 1 core/512 MB `[E]`; server sizing 2 CPU/4 GB supports 0–350 agents `[E]` |

**`[P]` decision:** do not run Kubernetes for a single worker. The relay is one
stateful process; a systemd unit plus a per-Raptor scope is more reliable and
debuggable. Move to K3s/Nomad when there are ≥2 worker nodes and a real scheduler
need (bin-packing, drain, rolling upgrades).

### 8.2 Health, watchdog, drain and admission

- **Healthchecks:** relay `/health` (liveness) and `/ready` (can accept a Hunt);
  per-Raptor liveness via CDP ping + event-loop watchdog; Chrome process exit is a
  failure, not a tab error `[P]`.
- **Watchdog:** systemd `WatchdogSec=30` with `WATCHDOG=1` pings from the relay;
  the Raptor actor already models `Failed` → replacement via `attach` `[C]`
  [`ARCHITECTURE.md`](../ARCHITECTURE.md) §1. On watchdog timeout, systemd sends
  `SIGABRT` and restarts with `Restart=on-failure` `[E]`.
- **Admission control:** a bounded queue plus `PackLimits` semaphores `[C]` and a
  cgroup budget (memory, pids). Reject a Hunt before spawning when the node would
  exceed ~80% memory or the pids budget; never rely on the OOM killer `[P]`.
- **Graceful drain:** on `SIGTERM`, stop admitting, finish or checkpoint in-flight
  Hunts, save imprints if requested, close WS with 1001, kill Chrome children
  after a timeout, then exit. Use `KillMode=mixed` and `TimeoutStopSec` sized to
  the longest tab operation `[P]`.
- **Failover:** the relay is stateful (in-memory leases, tokens, audit). A
  hot standby needs shared durable state or sticky routing; a cold standby with a
  fast restart is more honest for P0 `[P]`. Multi-region only if live-view latency
  requires it; Hetzner has EU, US and Singapore locations `[E]`.

### 8.3 Observability

- **Stack `[P]`:** OpenTelemetry Collector on each node → Prometheus (metrics),
  Loki (logs), Tempo (traces), Grafana; blackbox exporter for `/health`; Uptime
  Kuma or an external prober for the public endpoint. **V1 low-cost correction
  (2026-12-16):** this stack is **not** in the P0 V1 budget; P0 uses systemd
  journal (size-capped, metadata-only), `rowser doctor --json` and provider budget
  alerts. Add a minimal metrics stack only at P1 when a real trigger exists (§14.5).
- **What to instrument `[C]/[P]`:** `StreamMetrics`/`StreamStats` (frames sent,
  dropped, coalesced, ack lag), Raptor start/destroy/failure, Hunt queue depth and
  duration, AX latency p50/p95, memory and pids per Raptor cgroup, Chrome crashes,
  proxy/auth failures, egress bytes. Logs remain metadata-only (ids, outcome) as
  the relay already does `[C]` [`ARCHITECTURE.md`](../ARCHITECTURE.md) §6.
- **Alerts:** queue depth > N for 5 min; Raptor spawn failure > 5%; OOM kills;
  pids pressure; p95 AX > budget; proxy 407 spike; backup age > 24 h; disk > 85%.

### 8.4 Secrets and backup

- **OpenBao** remains the secret source `[C]`.
  **Dev-env/product boundary (2026-12-16):** OpenBao is the existing operator
  development stack; the Rowser resolver is **opt-in** and real OpenBao/TLS was not
  measured ([`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) §5.6). V1
  low-cost does not provision OpenBao and must not add its cost to the product V1
  budget; secrets stay in env/remote resolver supplied by the operator `[C]/[P]`.
  On nodes use AppRole with short-TTL, response-wrapped tokens and a scoped policy;
  never the root token. Bootstrap only via age/sops or manually at unseal time;
  systemd `LoadCredential=` can pass a file without putting it in the environment `[E]`.
- **Backup:** OpenBao snapshots (hourly + daily, encrypted), relay DB/config,
  Grafana dashboards, Terraform state. 3-2-1, one copy off-provider. Restore drill
  at least quarterly; a backup that was never restored is a hypothesis `[P]`.

## 9. Performance tuning

| Area | Action | Basis |
|---|---|---|
| `/dev/shm` | Give Chrome a real shared-memory mount (containers default to 64 MB) or use `--disable-dev-shm-usage`; size 1–2 GB per busy node | `[P]`; Docker default documented by Docker, Puppeteer warns about writable dirs in read-only containers `[E]` |
| Writable paths | `XDG_CONFIG_HOME`/`XDG_CACHE_HOME` and `--user-data-dir` must be writable; read-only containers otherwise fail before CDP connects | `[E]` Puppeteer troubleshooting |
| Sandbox | Prefer user namespaces; `--no-sandbox` only when the kernel/AppArmor forbids them, and treat it as a security regression | `[E]` Puppeteer (sandbox recommended), `[P]` policy |
| GPU | Headless shell disables GPU compositing; `--enable-gpu` only if a real GPU is present | `[E]` Puppeteer |
| CPU | cgroup `cpuset` per Raptor: relay on 2 cores, Raptors on the rest; `cpu.weight` to keep the relay responsive; avoid oversubscribing 2× vCPU | `[P]` |
| Memory | `memory.high` per Raptor (e.g. 512 MB) to throttle before `memory.max` OOM; `pids.max` per Raptor (e.g. 400) and a host budget | `[P]`, based on ~153 tasks/Raptor `[C]` |
| Kernel | `vm.swappiness=10`, `vm.overcommit_memory=1` (Chrome reserves large virtual mappings), high `nofile`, `net.core.somaxconn`, `net.ipv4.ip_local_port_range`, conntrack table sized for the proxy fan-out | `[P]` |
| Profile storage | Ephemeral per-Raptor dirs on local NVMe with quota and guaranteed cleanup; tmpfs only for small, bounded caches because tmpfs counts against RAM | `[P]` |
| Network | Per-Flank proxy; be aware WebRTC does not follow the HTTP proxy (measured in [`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md)) `[C]` |
| Profiling | `perf`, Chrome tracing, tokio-console, heaptrack; `dhat` is blocked in the offline cache `[C]` | `[P]` |

## 10. Security and egress

- **Proxy per Raptor is the isolation unit** `[C]`: Flank applies `--proxy-server`
  to the whole Raptor process, authenticated 407 works for HTTP and CONNECT via
  `proxyRef`, and WebRTC bypasses the HTTP proxy (measured).
- **Proxy IP cost `[E]` (vendor list prices, 2026-12-16):**

| Product | Price | Unit |
|---|---|---|
| Webshare datacenter | $2.99/100 proxies ($0.0299 each; $0.0179 at 60k) | per proxy |
| Webshare static residential (ISP) | $6/20 proxies ($0.30 each; $0.225 at 10k) | per proxy |
| Webshare rotating residential | $3.50/GB (1 GB) → $1.40/GB (3,000 GB) | per GB |
| IPRoyal residential | $7.35/GB (1 GB PAYG) → $5.51/GB (10 GB); $7.00/GB → $5.25/GB subscription; $1.75/GB at 10 TB | per GB |

  Example `[P]`: 35 Raptors with one static ISP IP each ≈ $10.50/month at the
  20-proxy rate (plus pooled bandwidth); 35 Raptors consuming 10 GB each of
  residential traffic = 350 GB ≈ $1,225/month at $3.50/GB. Residential is an
  on-demand, per-site cost, not the default.
- **No bypass claims** `[C]/[P]`: a proxy changes the egress IP; it does not make
  a browser undetectable and Rowser does not solve CAPTCHAs. The P6-01 corpus
  blocked 40.1% from a single egress with the same tells in blocked and ok
  sessions; attribution to tells is unproven and IP reputation is a confounder.
  CAPTCHA/2FA/passkey remain human handoff (Flare/HumanControl).
- **Tenant isolation:** one Chrome process per Raptor, separate `--user-data-dir`,
  cgroup and proxy; never share a profile between tenants. Imprint is encrypted
  and keyed outside the snapshot `[C]`.
- **Supply chain:** prebuilt CEF without a verified signature is already listed as
  a limitation `[C]`; pin and verify artifacts (CI already hashes Zig and
  cargo-zigbuild). Do not run the relay as root.

## 11. Risks and open limits

| Risk | Impact | Mitigation `[P]` |
|---|---|---|
| ARM unmeasured for Rowser | Sizing from x86 could be wrong; Chrome ARM builds are recent | Keep x86 P0; A/B the corpus on ARM before migration |
| Vendor price/stock changes | Budget drift; several Hetzner plans were "unavailable" on the access date | Re-check at order; keep a fallback provider; avoid long contracts for the pilot |
| Oversubscription on cheap VPS | Raptor latency spikes, noisy neighbours | Prefer dedicated/bare metal for the fleet once >10 concurrent |
| pids and `/dev/shm` limits | Chrome crashes that look like tab errors | cgroup budgets, shm sizing, watchdog, admission control |
| IP reputation and anti-bot | Blocked sessions, no attribution | Proxy pools per Flank, human handoff, never promise bypass |
| Metered egress | Cost explosion with video/live-view | Hetzner/Netcup included traffic for the fleet; PaaS only for the control plane |
| Single-host SPOF | Whole Hunt capacity lost | Queue + second worker; cold standby relay; backups |
| Stateful relay | Failover loses leases/tokens | Durable state or accept cold restart; document the RPO/RTO |
| Chrome/CEF updates | Behavior and flags change | Pin versions; regression corpus; verify CEF artifacts |
| Security of browser content | Untrusted pages hit the host | Sandbox, no root, cgroups, ephemeral profiles, encrypted imprints |

## 12. Recommendation (baseline 2026-12-16, pre pluggable low-cost directive)

> **Superseded for V1 cost by §14 (2026-12-16 operator directive).** Kept as the dated
> pre-directive baseline. The old §12 P0 total includes a separate CAX11/CPX22 control
> node running relay + OpenBao + panel + Postgres + OTel — that is **development/operator
> environment infrastructure, not V1 product cost**. Under the pluggable model the
> control plane is co-located on one x86 host, no OpenCode/OpenBao/panel/Postgres/OTel
> is provisioned in V1, and the low-cost range is ≈ €6–20/month (see §14.6) `[C]/[P]`.

### P0 — pilot now (single worker, operator-controlled)

- **Worker:** 1× Hetzner **CPX42** (8 vCPU/16 GB x86_64, €59.49/month in HEL1,
  €69.99 in NBG1) to stay on the measured x86_64 Chrome baseline. Admit 4–8
  concurrent Raptors (the measured safe ceiling was 4 on a shared cgroup; 8 needs
  a real pids budget and measurement), with a bounded queue.
- **Control plane (legacy baseline / dev-environment only; NOT V1 low-cost):**
  1× Hetzner **CAX11** (2/4 GB, €6.49) or CPX22 (€16.99) for relay, OpenBao, panel,
  Postgres and OTel. If the relay and the fleet share a node, use CAX31 (€21.49)
  instead. For pluggable low-cost V1, do **not** provision a separate control node
  or OpenBao/panel/Postgres/OTel (§14) `[P]`.
- **Total:** ≈ €66 (CPX42 HEL1 + CAX11) to €76 (CPX42 NBG1 + CAX11) per month
  excl. VAT (≈ $71–82) before proxies, backups and
  object storage. This is the same order as [`ARCHITECTURE.md`](../ARCHITECTURE.md) §3
  decision 5 (CAX11 + CPX42), with the CPX42 price varying by location.
- **Ops:** systemd units (`Type=notify`, `WatchdogSec`, `Restart=on-failure`),
  per-Raptor scopes with `MemoryMax`/`TasksMax`, restic backups, OTel + Grafana +
  Prometheus, blackbox health probes.
- **Proxy:** static ISP or datacenter pool per Flank for tests; residential only
  on demand. No bypass claim.

### P1 — when concurrency or tenants grow

- Add a second worker (CPX42 or CAX41) and move the relay to a dedicated control
  node; introduce a queue with admission control and node drain.
- Validate **ARM** by re-running the P6-01 corpus and capacity waves on a CAX31;
  if PSS/startup/block rate are within an agreed tolerance, ARM cuts the fleet
  cost per GB by ~60% versus CPX42.
- Consider K3s/Nomad only with ≥2 workers; add a dedicated proxy pool and a
  self-hosted CI runner (AX42 or CAX31) if builds queue.
- Enable sccache/rust-cache and fix the stale CI/release workflows (A2) before
  announcing a release.

### P2 — scale

- Move dense fleets to bare metal (AX42 64 GB for €99, or AX102 128 GB for €259)
  when memory density beats cloud VMs; add HA control plane, multi-region only
  for latency, and a CEF engine host if §12-6 ever opens.
- Formal SLO: Raptor start success, p95 AX latency, Hunt queue time, block rate
  with controlled egress.

**Trade-off summary `[P]`:**

| Choice | Cheap side | Robust side |
|---|---|---|
| Provider | Contabo/Netcup/OVH per GB | Hetzner dedicated/bare metal |
| Architecture | ARM CAX31 | x86_64 CPX42 (measured baseline) |
| Orchestration | systemd | K3s/Nomad multi-node |
| Egress | included traffic (Hetzner/Netcup) | PaaS convenience (Railway/Fly) at $0.02–0.05/GB |
| Proxy | datacenter $0.02–0.03/IP | residential $1.40–7/GB |

## 13. Source ledger (accessed 2026-12-16 unless noted)

| Source | URL |
|---|---|
| Hetzner Cloud regular plans | https://www.hetzner.com/cloud/regular-performance/ |
| Hetzner Cloud cost-optimized plans | https://www.hetzner.com/cloud/cost-optimized/ |
| Hetzner dedicated line-up (generated 2026-12-16 11:55 UTC) | https://www.hetzner.com/_resources/app/data/app/live_data_finder.md |
| Netcup VPS | https://www.netcup.com/en/server/vps |
| OVHcloud VPS | https://www.ovhcloud.com/en/vps/ |
| Contabo VPS | https://contabo.com/en-us/vps/ |
| Scaleway instances | https://www.scaleway.com/en/pricing/virtual-instances/ |
| Fly.io pricing | https://fly.io/docs/about/pricing/ |
| exe.dev pricing | https://exe.dev/pricing |
| Railway pricing | https://railway.com/pricing |
| Webshare pricing | https://www.webshare.io/pricing |
| IPRoyal residential pricing | https://iproyal.com/pricing/residential-proxies/ |
| Chrome for Testing download manifest (timestamp 2026-12-15T22:13Z) | https://googlechromelabs.github.io/chrome-for-testing/last-known-good-versions-with-downloads.json |
| CEF builds index / branches and building | https://cef-builds.spotifycdn.com/index.json · https://chromiumembedded.github.io/cef/branches_and_building |
| GitHub-hosted runners | https://docs.github.com/en/actions/reference/runners/github-hosted-runners |
| K3s requirements | https://docs.k3s.io/installation/requirements |
| systemd.service (WatchdogSec, Restart) | https://www.freedesktop.org/software/systemd/man/latest/systemd.service.html |
| sccache | https://github.com/mozilla/sccache |
| rust-cache | https://github.com/Swatinem/rust-cache |
| Puppeteer troubleshooting | https://pptr.dev/troubleshooting |
| EUR/USD rate 2026-12-15 | https://api.frankfurter.app/latest?from=EUR&to=USD |
| EUR/USD rate 2026-12-16 (1 EUR = 1.0704 USD) | https://api.frankfurter.app/latest?from=EUR&to=USD |
| Hetzner Storage Box | https://www.hetzner.com/storage/storage-box/ |
| Hetzner Object Storage | https://www.hetzner.com/storage/object-storage/ |
| Cloudflare R2 pricing | https://developers.cloudflare.com/r2/pricing/ |
| Backblaze B2 pricing | https://www.backblaze.com/cloud-storage/pricing |
| Local Rowser docs | [`ARCHITECTURE.md`](../ARCHITECTURE.md), [`MCP.md`](../MCP.md), [`INTEGRATION.md`](../INTEGRATION.md), [`QUICKSTART.md`](../QUICKSTART.md), [`CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md), [`P6-01-CORPUS.md`](P6-01-CORPUS.md), [`V1-CONSOLIDATION.md`](../history/V1-CONSOLIDATION.md), [`V1-BACKLOG.md`](../V1-BACKLOG.md), [`LIMITATIONS.md`](../LIMITATIONS.md), [`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md), [`../../../deploy/README.md`](../../../deploy/README.md); `rust/rust-toolchain.toml`, `rust/Cargo.toml`, `rust/RELEASE.md`, `.github/workflows/ci.yml` |

Nothing in this note changes the pilot status, the tool counts (35/36 OFF,
46/47 ON), protocol v3, or the §12-6 gate.

## 14. 2026-12-16 operator directive — pluggable low-cost V1

> **Basis:** operator directive of 2026-12-16 (forwarded via the Phase 8 session): Rowser will
> **not** embed OpenCode natively; it is **pluggable to external agents/models** (Codex, GPT,
> Claude, local/BYO-key providers, etc.) via **MCP/CLI/API/adapters**. The directive expands
> this research to model Rowser as that pluggable control plane/engine, re-evaluate V1 sizing
> and cost **without** any OpenCode daemon/DB/volume, compare the lowest-total-cost V1
> alternatives with dated sources, and state an explicit low-cost P0/P1/P2 recommendation
> while keeping every operator gate. Everything below is research/documentation only —
> **no code, purchase, provisioning, DNS, provider account or deploy was performed**.

### 14.1 Architecture assumption: pluggable control plane/engine, no embedded OpenCode

**Assumption `[C]/[P]`:** Rowser is the Rust **control plane/engine** — relay (`rowser serve`),
CLI (`rowser`), MCP surface (`rowser mcp serve`) and optional long-lived daemon/doctor
(`deploy/`) — consumed by **any external agent/model** over MCP/CLI/API/adapters. Rowser does
not run, bundle or bill an LLM. Reasoning, model choice and model keys belong to the external
agent/provider account (Codex, GPT, Claude, local model, BYO-key API, etc.).

| Boundary | Verified today `[C]` | V1 cost/architecture implication `[P]` |
|---|---|---|
| **MCP** | stdio server `rowser mcp serve`; protocol v3; 35/36 tools on legacy profile and 46/47 on Rowser profile; Rowser tools `spawn_raptor`, `hunt`, `ax_snapshot`, `act`, `vault_fill`, `human_control`, etc. ([`MCP.md`](../MCP.md), [`INTEGRATION.md`](../INTEGRATION.md)) | Any MCP-capable external agent can drive Rowser directly; no agent runtime, LLM gateway or OpenCode dependency is hosted by Rowser. |
| **CLI** | `rowser serve`, `mcp serve`, `status`, `doctor [--json]`, profile overrides, `deploy/systemd/rowser.service`, `rowser.env.example`, optional compose ([`QUICKSTART.md`](../QUICKSTART.md), [`../../../deploy/README.md`](../../../deploy/README.md)) | One binary + Chromium for Testing runtime on one host; no separate control-plane service to pay for at P0. |
| **HTTP/WS** | Relay HTTP/WS on loopback `127.0.0.1:19988` (configurable; alternate port in smoke/compose), extension protocol v3 ([`ARCHITECTURE.md`](../ARCHITECTURE.md) §1) | Local IPC between `rowser mcp`/CLI and relay; **no published public multi-user REST API** in V1. Public exposure needs TLS/auth/reverse proxy and is an operator decision (C13 open). |
| **Adapters/engine** | Traits `BrowserDriver`/`TabDriver`/`CaptureDriver` (CDP + BiDi); `trait Engine` with `CdpEngine` and `ContentEngine` over a separate host process JSONL v1 (host double only; no CEF runtime) ([`ARCHITECTURE.md`](../ARCHITECTURE.md) §1) | Engine stays swappable behind the Rust boundary; adapters to external tools today are MCP/CLI. CEF/`//content` is **not** in V1 hosting cost or scope (§12-6 open). |
| **External agents/models** | No LLM provider or gateway component is listed in the architecture ([`ARCHITECTURE.md`](../ARCHITECTURE.md) §1); the agent supplies calls and receives page content via MCP | **Rowser LLM cost = $0** `[P]`; provider/API usage is billed by the external provider on the customer's/operator's account, outside the Rowser hosting line. Keys must stay in the external agent/provider env or `vault://` refs — never docs/logs/prompts. |

**Dev-environment-only vs product V1 cost `[C]/[P]`:**

| Component | State measured 2026-12-16 | In V1 low-cost budget? |
|---|---|---|
| Embedded OpenCode server / daemon / DB / volume | Existing operator development deployment on Railway (`opencode-data` volume 93% used, ~108 MB `openbao-volume`, OpenCode DB ~431 MB with free pages) `[C]` [`../LIMITATIONS.md`](../LIMITATIONS.md) §4, [`../V1-BACKLOG.md`](../V1-BACKLOG.md) §4, [`../ARCHITECTURE.md`](../ARCHITECTURE.md) §3 decision 5 | **No.** Not embedded, not provisioned, not paid in V1. **Operator decision 2026-12-16:** Railway is **kept for now** as the development/operator environment (OpenCode/browser/panel/Postgres/OpenBao/backups) — no migration/cancel required now; it remains outside product V1 cost and no new Rowser product workload or mutation is placed on Railway `[C]`. |
| OpenBao, panel, Postgres, OTel/Grafana/Prometheus/Loki/Tempo | Existing development/operator stack; OpenBao resolver is opt-in and real OpenBao/TLS was not measured `[C]` [`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) §5.6 | **No.** Not in P0 V1 cost. Optional external/operator-managed at P1/P2 if a real need appears. |
| Separate control-plane VPS (old CAX11/CPX22) | Old §12 baseline reserved a second node for relay/OpenBao/panel/Postgres/OTel `[C]` | **No at P0.** Relay/control plane co-locates with the engine on the single host; add a second node only at P1. |
| CI runner, CEF build host, dedicated proxy pool, paid LLM gateway | Dev/build/on-demand or future gated work `[C]` | **No.** Excluded from the V1 monthly floor; proxies/CI/CEF host only on a real trigger. |
| Rowser binary + pinned Chrome for Testing runtime + local profiles + encrypted imprints | Product runtime `[C]` [`P6-01-CORPUS.md`](P6-01-CORPUS.md), [`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) §1 | **Yes.** Cost = one small x86 host + small encrypted backup storage; model inference paid out of band by the external agent. |

### 14.2 Sizing re-evaluated from measured Rowser numbers

Measured inputs unchanged `[C]` ([`P6-01-CORPUS.md`](P6-01-CORPUS.md) §5,
[`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) §1): PSS p50 **~231–245 MB** and p95
**~372–381 MB** per Raptor; ~153 tasks (threads+processes) per Raptor; **4 concurrent Raptors**
safely measured on the shared host (8 burst the shared `pids.max=1000` cgroup); memory
capacity estimates **~22 Raptors under an 8 GB budget** and **~81 at 25% of 121 GB available**;
**>100 Raptors/host never demonstrated**; x86_64 only, no ARM measurement. Planning assumptions
`[P]` (§2 above): **400 MB/Raptor**
(p95 rounded up), **2 GB reserved** for OS + relay + page cache, **0.3 vCPU per actively
browsing Raptor** (assumption, not measured), **0.5–1.5 vCPU per streamed Raptor** from earlier
internal estimate (use 1.0 conservative, 0.5 upper).

Recomputed candidate host profiles `[P]` — planning memory `floor((RAM_GB − 2) / 0.4)`;
active headless `floor(vCPU × 0.8 / 0.3)`; streamed conservative `floor(vCPU × 0.8 / 1.0)`:

| Host shape | Memory planning (400 MB + 2 GB) | Measured 8 GB-budget memory estimate | Active headless (0.3 vCPU) | Streamed (1.0 vCPU; 0.5 in parentheses) | Fits V1? `[P]` |
|---|---:|---:|---:|---:|---|
| 4 vCPU / 8 GB | **15** | ~22 (8 GB budget) | 10 | 3 (6) | **Yes — default P0**; admission 4–8 leaves memory/CPU headroom; 8 active ≈ 2.4 vCPU at the 0.3 assumption. |
| 6 vCPU / 12 GB | **25** | n/a | 16 | 4 (9) | Optional middle step (OVH VPS-3, Contabo VPS 6). |
| 8 vCPU / 16 GB | **35** | n/a | 21 | 6 (12) | Good upgrade step (CX43/Netcup 2000); still start admission 4–8 until measured. |
| 8 vCPU / 24 GB | **55** | n/a | 21 | 6 (12) | Memory-rich/CPU-similar; OVH VPS-4/Contabo VPS 8. |
| 16 vCPU / 32 GB | **75** | ~81 at 25% of 121 GB | 42 | 12 (25) | Not P0; P2 scale class. |

**Reconciliation and rules `[P]`:** the measured corpus estimate "~22 under an 8 GB budget" is a
memory-only figure; the conservative p95 guard of 400 MB plus 2 GB system reserve yields **15**
for 8 GB, so use **15** as the planning capacity and **22** as an optimistic upper note only.
The practical limiter on the shared host was the pid cgroup (`pids.max=1000` ÷ ~153 ≈ 6);
8 Raptors need ~1,224 tasks, so a dedicated host/scope **must** raise the pid budget and be
measured before admitting 8. **V1 admission = 4 measured-safe baseline, up to 8 only after a
dedicated-host capacity wave measures PSS/pids/failures** ([`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md)
§6 P0-2). A heavy page can exceed 400 MB; streamed live view changes the CPU profile; ARM is
cheaper per GB but **not measured for Rowser** — keep x86_64 for P0 and run an ARM A/B before
any P1 migration (§6.1). No numeric claim above 4 concurrent is demonstrated today.

Cost per Raptor-month at the planning memory column `[P]` (`host price ÷ planning Raptors`):
OVH VPS-2 €7.94 ÷ 15 = **€0.53**; Hetzner CX33 €8.99 ÷ 15 = **€0.60**; Contabo VPS 4
€5.76 ÷ 15 = **€0.38**; Netcup VPS 1000 €14.50 ÷ 15 = **€0.97**; Hetzner CX43 €16.49 ÷ 35 =
**€0.47**; old CPX42 €59.49 ÷ 35 = **€1.70**. A Hunt of 8 Raptors × 15 min on OVH VPS-2 =
`8/15 × €7.94 × (0.25/730) ≈ €0.0015` (old CPX42 ≈ €0.0047); the fixed monthly host remains the
cost driver, so plan a fixed floor + bounded queue, not per-Hunt pricing.

### 14.3 Candidate low-cost V1 paths with dated prices (accessed 2026-12-16)

All prices are list prices read on 2026-12-16, excl. VAT unless noted, not quotes; vendor pages
change and **price ≠ stock**. EUR→USD uses **1 EUR = 1.0704 USD** (Frankfurter 2026-12-16) `[E]`.
On the access date the rendered Hetzner cost-optimized, regular-performance and general-purpose
pages showed "This product is currently unavailable." for the listed plans — verify stock/price
at order `[E]`.

| Option | vCPU / RAM / disk | Price/month | Dated notes / caveats `[E]` unless marked |
|---|---|---:|---|
| **OVHcloud VPS-2** | 4 / 8 GB / 75 GB NVMe | **$8.50** (≈ **€7.94**) | Weekly backup included, unlimited traffic up to 1 Gbps, 99.9% SLA; page lists vCores and does not state CPU architecture on the extracted section — **confirm x86_64 at order** `[P]`. |
| **Hetzner CX33** | 4 / 8 GB / 80 GB NVMe | **€8.99** | Explicit x86 (Intel/AMD), 20 TB traffic included; hourly billing with monthly cap; rendered page showed **"currently unavailable"** on 2026-12-16. |
| **Hetzner CX43** | 8 / 16 GB / 160 GB NVMe | **€16.49** | Explicit x86, 20 TB included; rendered page showed **"currently unavailable"** on 2026-12-16; good upgrade if 4/8 is tight. |
| **Netcup VPS 1000 G12.5** | 4 / 8 GB / 128 GB SSD | **€14.50** (€16.68 incl. 19% VAT) | Explicit x86; 12-month contract period; traffic included; German VAT shown for DE. |
| **Contabo Cloud VPS 4** | 4 / 8 GB / 100 GB SSD | **€5.76** | Effective price "for the first 24 months"; 200 Mbit/s port; unlimited traffic under fair-use; setup fee applies to new Cloud VPS 4 monthly contracts; oversubscribed profile `[P]`. |
| **Contabo Cloud VPS 6** | 6 / 12 GB / 200 GB SSD (100 GB NVMe option) | **€7.06** | Effective 24-month price; 300 Mbit/s; fair-use unlimited traffic. |
| **OVHcloud VPS-3** | 6 / 12 GB / 100 GB NVMe | **$12.32** (≈ **€11.51**) | Weekly backup included, unlimited traffic 2 Gbps, 99.9% SLA; confirm x86_64 `[P]`. |
| **OVHcloud VPS-4** | 8 / 24 GB / 200 GB NVMe | **$23.37** (≈ **€21.83**) | Weekly backup included, unlimited traffic 3 Gbps, 99.9% SLA; confirm x86_64 `[P]`. |
| **Netcup VPS 2000 G12.5** | 8 / 16 GB / 256 GB SSD | **€26.92** (€30.96 incl. 19% VAT) | Explicit x86; 12-month contract; traffic included. |
| **Hetzner CPX32** | 4 / 8 GB / 160 GB NVMe | **€30.49** HEL1 / €35.99 NBG1 | Regular Performance, newer AMD hardware; rendered page showed currently unavailable 2026-12-16. |
| **Hetzner CPX42** | 8 / 16 GB / 320 GB NVMe | **€59.49** HEL1 / €69.99 NBG1 | Old §12 baseline plan; rendered page showed currently unavailable 2026-12-16. |
| **Hetzner CAX11 / CAX31** (ARM) | 2/4 GB €6.49 · 8/16 GB €21.49 | ARM | **Excluded from P0**: cheaper per GB but Chrome/Rowser on ARM is not measured; only after ARM A/B (§6.1). |
| **Operator laptop / dev box** | dev hardware | **€0 incremental** | Pilot/dev-only option; risks sleep, dynamic IP, no provider SLA, no DDoS/backup guarantee, accidental data loss — not the hosted P0 node `[P]`. |

**Storage/backup and egress options (`[E]` prices 2026-12-16; arithmetic `[P]`):**

| Option | Dated price | V1 fit / caveat `[P]` |
|---|---|---|
| OVHcloud weekly backup | **$0** included with VPS | Weekly automatic backup; page says backups exported and replicated 3× in the same data centre; still perform a restore drill — not an off-provider copy. |
| Hetzner Storage Box BX11 | **€3.20/month** (1 TB, unlimited traffic; restic/Borg/rsync/SSH listed; no minimum contract) | Cheap EU restic target for config + encrypted imprints; BX21 5 TB €10.90 if needed. |
| Cloudflare R2 | Free tier **10 GB-month**, 1M Class A + 10M Class B ops/month, free egress; new PAYG **$0.0185/GB-month** from 2027-01-01 (existing $0.015 until 2027-03-15); Infrequent Access $0.01/GB-month | P0 backups of config/encrypted imprints (well under 10 GB) cost **$0** on the free tier; watch the 2027 price change. |
| Backblaze B2 | **$6.95/TB/month**; first 10 GB storage always free; free egress up to 3× stored; no min file size/duration | P0 backup set ≤10 GB ≈ **$0**; overage $0.01/GB beyond 3× egress; off-provider copy option. |
| Hetzner Object Storage | **€6.49/month** base incl. 1 TB storage + 1 TB egress; page displays extra storage €0.0087/TB-hour and egress €1.0000/TB-hour (confirm unit at order); 64 KB minimum billable object | Overkill for P0 tiny backups; P1/P2 if S3 object features/versioning/object-lock are needed. |
| Host traffic/egress | Hetzner 20 TB included then displayed **€1/TB**; OVH unlimited up to 1–3 Gbps; Netcup traffic included; Contabo unlimited fair-use 200 Mbit/s–1 Gbit/s | 1,000 Hunts × 8 Raptors × 15 min ≈ 0.5–2.4 TB/month (§5.4) fits the included allowances; multi-TB video/live-view or residential proxies would need re-checking. Public egress/proxy IPs still matter for anti-bot (40.1% blocked, attribution unproven) — no bypass claim. |
| Proxies (optional) | Existing §10 dated list: Webshare datacenter $2.99/100 ($0.03/IP), static ISP $6/20 ($0.30/IP), residential $3.50/GB → $1.40/GB; IPRoyal $7.35/GB → $1.75/GB | Not in base P0 cost; add only per-Flank tests/need; residential per-site on demand. |

**External agents/models and other cost lines:** Rowser hosts **no model/LLM gateway**; the
external agent (Codex/GPT/Claude/local/BYO-key provider) runs wherever the customer chooses and
is billed by its provider — **$0 in the Rowser V1 hosting line** `[P]`. Domain/DNS/TLS renewal
(if a new domain is needed) is an operator gate and **not priced here**; existing domain/DNS/TLS
costs stay outside this table. No always-on Railway/OpenCode/OpenBao/panel/Postgres/OTel line
exists in V1.

### 14.4 Delta vs old baseline and trade-offs

Old §12 baseline `[E]/[P]`: Hetzner CPX42 (8/16 x86) **€59.49** HEL1 / **€69.99** NBG1 +
CAX11 (2/4 ARM control plane) **€6.49** = **€65.98–76.48/month** excl. VAT (≈ **$70.62–81.86**
at 1.0704; prior text quoted ≈ $71–82 at 1.0733) before proxies/backups/object storage.

| Low-cost V1 option | €/mo | Delta vs €65.98 HEL baseline | Delta vs €76.48 NBG baseline | $/mo at 1.0704 | Saving vs old baseline `[P]` |
|---|---:|---:|---:|---:|---|
| Contabo VPS 4 (24-mo effective) | €5.76 | −€60.22 (−91.3%) | −€70.72 (−92.5%) | $6.17 | Largest list-price cut; 24-month commitment/fair-use/200 Mbit/s/oversubscription risk. |
| **OVH VPS-2** (weekly backup incl.) | **€7.94** | **−€58.04 (−88.0%)** | **−€68.54 (−89.6%)** | **$8.50** | **Recommended P0 total-cost pick** if x86_64 confirmed; backup included. |
| Hetzner CX33 (if in stock) | €8.99 | −€56.99 (−86.4%) | −€67.49 (−88.2%) | $9.62 | Explicit x86; hourly/no long contract; currently unavailable on access date. |
| Netcup VPS 1000 (12-mo) | €14.50 | −€51.48 (−78.0%) | −€61.98 (−81.0%) | $15.52 | Explicit x86 EU fallback; 12-month contract; VAT 19% shown for DE. |
| Hetzner CX43 + BX11 backup | €19.69 | −€46.29 (−70.2%) | −€56.79 (−74.3%) | $21.08 | 8/16 headroom + off-host backup; stock caveat. |
| OVH VPS-4 (8/24) | €21.83 | −€44.15 (−66.9%) | −€54.65 (−71.5%) | $23.37 | More RAM/disk; more than P0 needs today. |
| Netcup VPS 2000 (8/16) | €26.92 | −€39.06 (−59.2%) | −€49.56 (−64.8%) | $28.82 | More CPU/RAM/disk; P1 upgrade. |
| Hetzner CPX32 (4/8 regular) | €30.49 | −€35.49 (−53.8%) | −€45.99 (−60.1%) | $32.64 | Newer hardware but 3.4× CX33 for same RAM; not lowest-cost. |

Every candidate above is cheaper than the old CPX42+CAX11 baseline; removing the separate
control-plane node, OpenCode/Railway/OpenBao/panel/Postgres/OTel and paid LLM gateway accounts
for most of the reduction `[P]`.

**Trade-offs to decide consciously `[P]`:**

| Dimension | Low-cost P0 reality | Mitigation / when it flips |
|---|---|---|
| Reliability / SPOF | One host = one power/network/provider event takes the whole pilot down; stateful relay leases/audit/secret registry are largely in memory or single-host `[C]` [`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) §5.6 | Backups + quick rebuild/restart; accept cold restart and document RPO/RTO for pilot; P1 adds second worker/cold standby. |
| CPU / noisy neighbour | Cheap VPS are shared/oversubscribed (Contabo lowest port 200 Mbit/s; Hetzner cost-optimized older hardware) | Start with 4/8 x86; measure on the chosen host; upgrade to CX43/8-16 or dedicated/bare metal if p95 latency or queue suffers. |
| Memory | 8 GB planning 15 Raptors (p95 guard) vs ~22 memory-only estimate; OOM kills Chrome if admission is loose | Admission 4–8 + cgroup `MemoryMax`/`memory.high`, `TasksMax`; 400 MB guard; never rely on OOM killer. |
| pids cap | Shared container `pids.max=1000` caps ~6 Raptors and 8 bursts; dedicated host must set scope/host pid budget; ~153 tasks/Raptor means 8 ≈ 1,224 tasks | Raise/size pid limits and measure capacity wave before admitting >4; per-Raptor `TasksMax` ~400. |
| Disk / `/dev/shm` | Profiles 100–300 MB each (not measured by Rowser) + Chrome runtime hundreds of MB + logs; 40–75 GB minimum is tight if profiles leak | 75–160 GB NVMe preferred; ephemeral profile quota + guaranteed cleanup; `/dev/shm` 1–2 GB; disk >85% alert. |
| ARM | CAX11 €6.49/CAX31 €21.49 are cheaper per GB but **Rowser has not measured ARM** | Keep P0 x86; P1 ARM A/B with the same 216-session corpus + capacity waves before trusting it. |
| Upgrade path | No resizable RAM/CPU on most VPS; moving requires rebuild/data transfer (stop relay, copy config/imprints, restore drill) | Keep config/state/imprints small and restorable; choose 8/16 if 8 GB proves tight; P1 second worker avoids downtime. |
| Contract / price | Contabo price is 24-month effective; Netcup 12-month; OVH/Hetzner monthly/hourly with caps; VAT/region/currency differ; stock changes | Prefer monthly/hourly no-contract for pilot; re-check price/stock/VAT at order; avoid long commitment until usage is measured. |
| Security / isolation | Single-tenant; process-per-Raptor/profile/cgroup/proxy; `execute` not OS sandbox; relay/token/2FA are operator gates; no multi-tenant auth/tenancy (C13 open) `[C]` | Bind relay loopback; access via SSH tunnel/WireGuard/VPN; firewall minimal ports; non-root + systemd sandbox; no public multi-tenant endpoint in P0; secrets via env/vault refs only. |
| Egress / anti-bot | 40.1% blocked from one egress with unproven attribution; WebRTC bypasses HTTP proxy [C] | On-demand proxies per Flank; human handoff for CAPTCHA/2FA; never promise bypass/stealth; don't buy residential pool for P0 default. |
| Provider backup | OVH weekly backup included but same-data-centre replicated; not off-provider/immutable | Add R2/B2 (free ≤10 GB) or BX11 €3.20 for an off-provider encrypted restic copy and test restore. |

### 14.5 Cost control, reliability and minimal operations for low-cost V1

- **Budget caps/alerts `[P]`:** fixed-price VPS is the default; record provider, plan, price
  excl. VAT, VAT/region, contract term and renewal date at order. Enable the provider's
  billing alerts and, where available, a hard spend cap; avoid metered PaaS for the fleet
  (Railway memory $10/GB-month and egress $0.05/GB are 1–2 orders above this V1 floor, §3.3/
  §5.4). Watch included traffic (Hetzner 20 TB then displayed €1/TB; OVH/Netcup flat; Contabo
  fair use) and backup free tiers (R2 10 GB-month; B2 first 10 GB; overage rates in §14.3).
  Set a single monthly hard ceiling including proxy/backup, and treat external model/API spend
  as the customer's/provider's separate account — never a Rowser charge.
- **Admission 4–8 + bounded queue `[C]/[P]`:** the `hunt` tool validates before spawning and
  `PackLimits` semaphores bound concurrency ([`../MCP.md`](../MCP.md) §5,
  [`../ARCHITECTURE.md`](../ARCHITECTURE.md) §1); enforce a bounded queue and reject a Hunt
  before spawn when memory (~80% guard) or the pid budget would be exceeded — never rely on
  the OOM killer. Start at **4** (measured safe); raise to **8** only after a dedicated-host
  capacity wave measures PSS/p95/pids/failures without the shared cgroup (`CAPACITY-AND-TRUST`
  §6 P0-2). One Raptor = one Chrome process tree ~153 tasks, so host/scope pid budgets must be
  sized for the target admission (8 ≈ 1,224 tasks, above the old 1,000 cap).
- **systemd / restart / healthchecks `[C]/[P]`:** use the existing user unit
  [`../../../deploy/README.md`](../../../deploy/README.md) (`Restart=on-failure`,
  `RestartSec=2`, `TimeoutStopSec=15`, `UMask=0077`, `NoNewPrivileges`, `ProtectSystem=strict`,
  `PrivateTmp`, `ProtectHome=read-only`, explicit `ReadWritePaths`); add per-Raptor
  scopes/cgroup limits (`MemoryMax`/`memory.high`, `TasksMax`, `CPUWeight`) as proposed in §8.2/
  §9. `Type=notify`/`WatchdogSec` are **not** in the shipped unit and should only be added if
  the relay actually implements `sd_notify`; do not claim them today. `rowser doctor [--json]`
  is read-only and probes the relay loopback `/version` (`[C]` [`../QUICKSTART.md`](../QUICKSTART.md)
  §3); `/health`/`/ready` endpoints remain proposals — verify before depending on them. On
  stop/restart, drain: stop admitting, finish/checkpoint in-flight Hunts, save requested
  imprints, terminate Chrome children after timeout; document that a cold restart loses
  in-memory leases/tokens/audit caps and plan re-pair/restore accordingly.
- **Structured metadata-only logs `[C]/[P]`:** relay telemetry/audit already carry only ids,
  closed enums/outcomes/durations, never page text/tokens/secrets
  ([`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) §5.5). Keep journald size-capped/
  rotated, avoid debug/HAR dumps in default operation, and never log secrets or vault values.
- **Backup and restore `[P]`:** back up only what V1 needs — relay config/state (non-secret),
  encrypted imprints if used (the imprint key lives outside the backup in env/operator
  custody), and the deployment unit/env template without plaintext secrets. Target OVH weekly
  backup ($0 incl.), Hetzner Storage Box BX11 (€3.20) with restic, or Cloudflare R2/B2 free
  tier (≤10 GB, $0). Keep one off-provider copy if possible, verify encryption, **run a
  restore drill before trusting it**, and alert on backup age >24 h.
- **Minimal observability `[P]`:** `systemd status/journalctl`, `rowser doctor --json`, provider
  status/uptime/DDoS notifications, disk/memory/pids checks, and a simple external probe of the
  operator-approved endpoint if public. **No** Prometheus/Grafana/OTel/Loki/Tempo/OpenBao/panel/
  Postgres in P0 cost. **No fake metrics:** C11/C12/C15 (slots/progress/elapsed/Flares) have no
  endpoint today `[C]` [`../CAPACITY-AND-TRUST.md`](../CAPACITY-AND-TRUST.md) §3; show unknown
  or nothing until a metadata-only endpoint exists.
- **Intentionally omitted in V1 `[P]`:** multi-tenant/panel/UI (UI is spec only), HA/
  multi-region, Kubernetes/Nomad, managed control plane, separate DB/OpenBao/Postgres, embedded
  OpenCode/LLM gateway, CI/CEF build host, dedicated proxy pool, public unauthenticated API.
  P1/P2 triggers below decide when each earns its cost.

### 14.6 Explicit low-cost P0/P1/P2 recommendation

#### P0 — low-cost V1 pilot now (operator approval required; no purchase/deploy by agent)

| Item | Recommendation `[P]` | Monthly cost `[E]/[P]` |
|---|---|---:|
| **Host (single, x86_64)** | 4 vCPU / 8 GB RAM / ≥75 GB NVMe x86_64, **control plane + engine co-located**; preference order: **OVHcloud VPS-2 $8.50/≈€7.94** (if x86_64 confirmed; weekly backup included, unlimited traffic, 99.9% SLA) → **Hetzner CX33 €8.99** (explicit x86; if stock returns) → **Netcup VPS 1000 €14.50** (explicit x86, 12-month) → **Contabo VPS 4 €5.76** only if operator accepts 24-month/fair-use risk. Upgrade to **Hetzner CX43 €16.49** / 8–16 GB if memory/CPU measurement demands. | **€5.76–16.49** (~$6.17–17.65) |
| **Control plane** | Co-located `rowser serve` relay + CLI/MCP on the same host; no second VPS, no OpenCode/Railway/OpenBao/panel/Postgres/OTel. | **€0 incremental** |
| **Backup/storage** | OVH weekly backup $0 included, or R2/B2 free tier ≤10 GB $0, or Hetzner BX11 1 TB €3.20; no Hetzner Object Storage base fee unless an S3 feature is needed. | **€0–3.20** |
| **External agent/model** | BYO Codex/GPT/Claude/local/BYO-key provider; agent connects via MCP (`rowser mcp serve`) or CLI; Rowser hosts no model. Model/token spend is on the customer's/provider's account. | **$0 Rowser line** (provider billed separately) |
| **Admission/ops** | Systemd unit from `deploy/`, admission **4** initially (up to 8 only after dedicated-host capacity measurement), bounded queue, metadata-only journal, `rowser doctor --json`, restore drill. | **€0** (operator time) |
| **Proxy** | None by default; add static/datacenter test pool only if needed (existing §10 prices). | **€0** default |
| **Total P0 hosting (excl. VAT, proxies, external model/API, new domain)** | Typical preferred: **OVH VPS-2 €7.94** or **Netcup €14.50**; cheapest list price Contabo €5.76; range with 16 GB/backup up to €19.69. | **≈ €6–20/mo** (≈ **$6–21**); typical **€8–15** (~$8.50–15.52) |

**Savings vs old baseline:** old CPX42+CAX11 €65.98–76.48/mo → new P0 ≈ €6–20/mo = **−€46 to
−€71/month (−70% to −93%)**, with the big win coming from dropping the second control node,
OpenCode/Railway/OpenBao/panel/Postgres/OTel and any LLM gateway. **Prerequisites:** operator
approval of provider/plan/price/VAT/contract and monthly ceiling; verify x86_64 and stock at
order; existing domain/DNS/TLS/relay-switch decisions remain operator gates; pinned Chrome for
Testing + verified `rowser` binary; systemd deploy + firewall/loopback relay via SSH tunnel/VPN;
external agent configured with its own provider key; backup target + restore-drill before
relying on it. **Risks:** single-host SPOF; cheap-VPS oversubscription/port speed; pids/memory
limits; unmeasured ARM (not used); provider price/stock/contract/VAT changes; egress/proxy
anti-bot (40.1% blocked, attribution unproven); in-memory state loss on restart; external model
spend and key custody outside Rowser; no public multi-tenant auth/tenancy.

**Operator gates (unchanged, non-negotiable):** no purchase, provisioning, provider account,
DNS/DNS changes, credential creation, proxy purchase, relay switch/restart of live `:19988`,
or deploy without the operator's explicit decision; no secrets/PII in chat/log/docs; formal
acceptance belongs to the **operator**; Rowser stays **pilot 0.0.1**; **§12-6 remains open**;
no `//content`, no GA, no fake numbers. This section is research only.

#### P1 — when traffic/reliability/security demands (triggers, not promises) `[P]`

- **Triggers:** sustained queue waits or SLO misses at 4–8 concurrent; >8 concurrent or
  streamed live-view demand; single-host downtime becomes unacceptable; multi-user/public
  access required (C13 auth/tenancy); backup retention/off-site or restore-drill needs beyond
  weekly/free tier; measured need for metrics/alerts.
- **Add:** second x86 worker + queue/drain and separate control node/cold standby + documented
  RPO/RTO; tested off-provider restic backup; minimal metrics/alerting (only real metadata
  endpoints); authenticated TLS endpoint/reverse proxy if public; **ARM A/B** on CAX31 with the
  same corpus/capacity tests before migrating; dedicated proxy pool per Flank if egress demands;
  self-hosted CI runner/sccache if builds queue. Expected incremental cost: second worker/
  control node +€6–17/mo → roughly **€15–35/mo** total, still below the old baseline. Avoid
  K8s/Nomad until ≥2 workers and a real scheduling need.

#### P2 — scale and long horizon `[P]`

- Dense fleets on bare metal (AX42 64 GB €99/mo or AX102 128 GB €259/mo, §3.2) when memory
  density beats VMs and capacity has been measured; >100 Raptors only after measurement; HA
  control plane/multi-region only for latency/availability needs; K3s/Nomad with ≥2 workers;
  managed multi-tenant private cloud with trust boundaries re-audited per tenant. CEF/`//content`
  engine host only if the §12-6 triggers are evidenced and signed by the operator; no promise.

**Decision summary `[P]`:** adopt the **pluggable low-cost V1** architecture and approve P0
**single x86 host, co-located relay/engine, no OpenCode/OpenBao/panel/Postgres/OTel cost, BYO
external agent/model via MCP/CLI, admission 4–8, small encrypted backup** at **≈ €6–20/month**
(typical **€8–15**), pending the operator's choice of provider/plan and all gates above.
Nothing here changes pilot 0.0.1 status, formal acceptance (operator), §12-6 openness, the
35/36 OFF and 46/47 ON tool counts, or protocol v3.


## 15. Addendum 2026-12-16 — Railway kept for now (operator decision)

The operator decided on 2026-12-16 to **keep Railway for now** as the development/operator
environment (OpenCode, browser, panel, Postgres, OpenBao, backup services). This does not
change the product V1 low-cost recommendation in §14: Railway is still outside V1 product
cost, no new Rowser product workload is provisioned there, and the P0 pluggable single x86
host remains the V1 target. Operational pending items (cost limit, volume, VACUUM, retention,
automations, healthchecks, hardening deploy, OpenBao audit, `totp_secret`) remain operator
gates; see `f10-railway-ledger-report.md` for the measured read-only ledger. No mutation or
deploy was performed.
