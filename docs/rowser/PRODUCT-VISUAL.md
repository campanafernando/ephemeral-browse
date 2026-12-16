# Rowser — visual concept and product intent (2026-12-15)

> **Status:** visual concept provided by the operator on 2026-12-15 (3 mobile screens:
> *1. Intent Launch*, *2. Parallel Swarm*, *3. Automated Packs*) adopted as the **visual and
> product-intent north star** for building Rowser's human surface. It is not implemented UI, does not
> change architecture/phase decisions (phases 0–5 CDP/extension; Phase 6 only with P6-03; legacy 35-tool surface
> intact) and does not redraw the original brand (`brand/` + [`BRAND.md`](BRAND.md)).
> Derived vector wireframe: [`assets/product-visual-wireframe.svg`](assets/product-visual-wireframe.svg).
> Reference image: attached by the operator in the 2026-12-15 session (3 mobile mockups on a light
> background; the original file was not written to disk by the harness; the wireframe and this contract
> preserve content/layout/intent).
>
> **Dated note 2026-12-16 (V1 consolidation) — brand and UI:** by operator directive
> (D-VD2-s), the **preferred** brand is now the **multi-raptor icon (swarm)**;
> the mention in §2 of the single raptor as symbol is superseded on that point (see
> [`BRAND.md`](BRAND.md) dated note and derivatives in [`assets/v1/`](assets/v1)). The modern
> product spec over this concept is [`V1-UI-UX.md`](V1-UI-UX.md) (with
> [`V1-VISUAL-DISCOVERY.md`](V1-VISUAL-DISCOVERY.md) and [`V1-LAUNCH-VISUAL.md`](V1-LAUNCH-VISUAL.md));
> **the UI remains not implemented** — nothing here becomes a product screenshot/promise.
> Corrections C9–C15 below continue to prevail (no `//content`, no numbers without telemetry).

## 1. Product intent (what the concept states)

**Rowser is not a browser window with automation buttons.** It is an **agent swarm operations
console** in which the person declares the **intent/outcome** in natural language, Rowser
assembles a **Hunt** of N isolated parallel **Raptors** (each with its own **Flank**), shows
the **swarm in real time** per Raptor (role, phase, state, capacity) and turns what worked
into **reusable Packs/automations** (scheduled or by trigger), with **Vault** (`vault://` refs,
never secrets) and **Metrics** (metadata-only telemetry) always one tap away.

Guiding phrases of the concept:

- *"What are we running after today?"* — the input is **intent**, not a tool command, CSS selector,
  raw URL or JavaScript.
- *"4 instances running in parallel"* — the visible value is **transparent, observable
  parallelism**, not Chrome.
- *"Automations"* — the product accumulates **operational reuse** (scheduled/triggered Pack), not only
  ephemeral sessions.
- *"Pack ready · 64 slots"*, *"Flank: BR-SP"*, *"vault://airline/auth"* — the UI exposes the real
  taxonomy of the engine (**Pack, Raptor, Hunt, Flank, Imprint, Flare, Vault, Metrics**) in
  operations language, without protocol jargon.

The concept is **mobile-first, calm and operational**: light surface (white/mist gray), deep-slate
typography, a single burnt-rust accent for primary action/progress/active tab; flat cards with
subtle borders; no decorative gradients, no extra mascots; small `rowser` icon/wordmark at the
top (`ephemeral.co` as signature). Dense, but legible in one hand.

## 2. Visual system (tokens)

| Token | Value | Use in the concept |
|---|---|---|
| `bg.canvas` | `#F5F6F8` (mist light; UI extension of the brand's primary light background) | screen background |
| `bg.surface` | `#FFFFFF` | cards, input, lists, bottom nav |
| `text.primary` | `#0F172A` (Core Brand) | titles, values, active icons |
| `text.secondary` | `#475569` (Tactical Slate) | subtitles, status, metadata |
| `text.muted` | `#94A3B8` (Cool Steel) | placeholders, labels, completed items |
| `accent` | `#D9531E` (Burnt Rust) | `→ Hunt` button, `+` FAB, progress, active tab, highlight |
| `border.subtle` | `#E2E8F0` (UI extension) | card/chip borders/dividers |
| `status.ok` | `#475569`/discreet green if needed | `● Pack ready`, `active` |
| radius | 12–16 px cards; 10–12 px buttons/chips; 999 px status/pills | — |
| spacing | 4/8 px grid; screen padding 16–20 px; gap between cards 10–12 px | — |
| typography | geometric sans; screen title 22–26 bold; card title 15–16 semibold; body 13–14; meta 11–12; small uppercase in section labels | — |
| motion | minimal; state/progress transitions; no decorative animation | a11y/reduced-motion |

The palette is the official one in [`BRAND.md`](BRAND.md) (`#0F172A`, `#D9531E`, `#475569`, `#94A3B8`); the two
light canvas/border tones are a UI extension, not a brand change. Symbol = original `logo-raptor`
in the original concept; do not recreate/change the symbol; at most the existing small lockup.
Preferred brand since 2026-12-16 = multi-raptor swarm (D-VD2-s, see the dated note above).

## 3. Concept screens

### 3.1 Screen 1 — *Intent Launch*

```
[ logo rowser / ephemeral.co ]            ● Pack ready · 64 slots
What are we running
after today?
┌────────────────────────────────────────────────┐
│ Buy cheapest SP-RJ ticket for Friday after 18h │
│                                          [→ Hunt]│
└────────────────────────────────────────────────┘
Suggestions:  (Flight aggregation) (Lead extraction)
              (ERP invoice fetch)  (Site price monitor)
Recent:
  HUNT-740 · Completed
  HUNT-739 · Completed
[ Hunt ]  Packs   Vault   Metrics
```

- Top: brand + `ephemeral.co` signature; on the right a **readiness/capacity** pill
  (`● Pack ready · 64 slots`).
- Hero: two-line intent question; multi-line field with a natural-language example and
  orange primary button `→ Hunt`.
- **Suggestions**: clickable chips that fill in the intent (real use cases: flight aggregation,
  lead extraction, ERP/invoices, price monitor).
- **Recent**: latest Hunts with id + state (Completed/etc.) — continuity and trust.
- Bottom nav: `Hunt` (active), `Packs`, `Vault`, `Metrics`.
- Intent: minimal **time-to-intent**; no mention of browser/tab/CDP/MCP on the human surface;
  the agent/MCP remains the programmatic surface, this is the person's surface.

### 3.2 Screen 2 — *Parallel Swarm*

```
HUNT #741 · ACTIVE                          ⏱ 0:42s
4 Raptors
SP-RJ flight search & reservation                     65%
━━━━━━━━━━━━━━━━━━━━━━──────────
┌ Raptor 01 · Authentic Navigation      [thumb]┐
│ vault://airline/auth · active                │
│ Flank: BR-SP                                  │
└───────────────────────────────────────────────┘
┌ Raptor 02 · Search & AXTree Extraction [thumb]┐
│ Parsing 42 items · DOM stable                 │
│ Flank: BR-RJ                                  │
└───────────────────────────────────────────────┘
┌ Raptor 03 · Schedule Filter                   ┐
│ Scanning flights >18:00 · page 2              │
│ Flank: BR-MG                                  │
└───────────────────────────────────────────────┘
┌ Raptor 04 · Option Evaluation                 ┐
│ Compiling results · storing data              │
│ Flank: BR-SP                                  │
└───────────────────────────────────────────────┘
        4 instances running in parallel
[ Hunt ]  Packs   Vault   Metrics
```

- Header: Hunt id + `ACTIVE` state, Raptor count, elapsed clock; current goal/step
  + `65%` and progress bar.
- Raptor cards (one per parallel instance): number + **step role** (authentic navigation,
  AXTree search/extraction, schedule filter, option evaluation), **status/phase** (`active`,
  `Parsing 42 items · DOM stable`, `Scanning flights >18:00 · page 2`, `Compiling results ·
  storing data`), **Flank** (`BR-SP`/`BR-RJ`/`BR-MG`) and optional thumbnail (never a frame of a
  revealed password field; B10).
- List footer: `4 instances running in parallel`.
- Intent: **swarm transparency** — the operator sees who is doing what, where (Flank), with
  which logical credential (`vault://…` ref only), without opening logs. Where there is a Flare/captcha, the
  Raptor card is the natural handoff point (pauses only that Raptor; siblings continue).
- `vault://airline/auth` is a **ref**, never a value; `active` is metadata-only observable state.

### 3.3 Screen 3 — *Automated Packs*

```
Automations
🔎 Search workflows...
All (12)   Scheduled (4)   Completed (7)
┌ SP-RJ Friday Flight Scan                  ┐
│ Daily · 18:00 · 4 Raptors        [On] [Run]│
└────────────────────────────────────────────┘
┌ LinkedIn Lead Extraction                 ┐
│ Weekly · Monday · 8 Raptors           [Run]│
└────────────────────────────────────────────┘
┌ ERP Invoice Auto-Download                 ┐
│ Monthly · 2 Raptors · vault://erp    [View]│
└────────────────────────────────────────────┘
┌ Cloud Server Price Monitor                 ┐
│ Trigger: < $120 · 3 Raptors          [View]│
└────────────────────────────────────────────┘
                                           (+)
[ Hunt ]  Packs   Vault   Metrics
```

- Title `Automations`; search; filter tabs `All (12)`, `Scheduled (4)`, `Completed (7)`.
- Pack cards: workflow name, cadence/condition (`Daily · 18:00`, `Weekly · Monday`,
  `Monthly`, `Trigger: < $120`), number of Raptors, optional vault ref (`vault://erp`), On/Off toggle
  for scheduled ones and contextual action `Run`/`View`.
- Orange `+` FAB to create a Pack; bottom nav `Packs` active.
- Intent: **operational reuse** — what was done once becomes a scheduled/triggered Pack; the Pack
  encapsulates goal, Raptors/flanks, logical credentials (`vault://`) and execution policy;
  cost/frequency control surface.

## 4. Intent → real Rowser primitives (honest map)

| Concept in the UI | Primitive existing today | State / gap |
|---|---|---|
| Natural intent → `→ Hunt` | MCP `hunt` (`rowse.rs`), `HuntRequest`/`browser-pack` scheduler (`P1-07`/`P1-09`), `RaptorFactory` | Hunt receives structured tasks (id/url/flank; no JS/eval/script); an **intent parser/planner** does not exist — future, with allowlist/origin/scope and without bypassing guardrails |
| `● Pack ready · 64 slots` | `PackLimits`/RAII semaphores (`rowser-pack`), `Raptor`/`Hunt` states | Real capacity exists in the scheduler; **telemetry/free-slots endpoint** for a UI does not exist |
| `HUNT #741 · ACTIVE`, timer, `65%` | `hunt_id`, `Hunt` modes (`CollectAll`/`FailFast`), metadata-only telemetry (`P1-13`), `Raptor` states `Ready/Busy/Paused/Failed/Closed` | **Progress aggregation** per Hunt/step does not exist; ids/states exist in the engine; a UI can derive it from metadata-only events/audit |
| `Raptor 01…` cards role/status | `spawn_raptor`/`destroy_raptor`, `raptor_id`, `RaptorSession` actor (`rowser-raptor`), `rowse_e2e`/`hunt` | Roles/steps (`Search & AXTree Extraction`, `Schedule Filter`…) are **product copy** over real capabilities: AX/SoM perception (`ax_snapshot`/`act`, Phase 3), Imprint (Phase 2), Flare/HumanControl (Phase 4/7) |
| `Flank: BR-SP` | Per-Raptor `FlankConfig` (TZ/locale/UA/viewport/geo/proxy/proxyRef), `launch_raptor`/`spawn_raptor` | Region is a product label; real isolation is process-per-Raptor + Flank; proxy/egress measured locally (Phase 1 caveats) |
| `vault://airline/auth` | Blind `vault_fill`/`fill_secret`, OpenBao `vault://` refs, capability/lease (`rowser-vault`), TOTP | Displayable ref; **value never rendered**; management/grants/Vault-tab UI does not exist (private product/cloud layer) |
| `Automations` / `Scheduled` / `Trigger` / `Pack` | **Pack** taxonomy = control plane/queues/scheduler; `hunt` is on demand | **Automatic Packs** (schedule/trigger, history, toggle, billing/limits) do not exist — private product/cloud backlog (`cloud.ephemeral.co`), does not change phases 0–6 |
| `Metrics` tab | Metadata-only telemetry `P1-13`, audit `P4-06`/`P5-10`, `StreamMetrics`, soak/baselines | **UI/aggregation/exports** do not exist; rule: metadata only, never content/secret/text |
| `Flare` handoff (implicit in the Raptor card) | `request_flare`/`human_control`/`rowser-stream` (Phase 4/7), out-of-band `take_pending_token` | Mobile takeover/a11y surface is Phase 7 (H7-06); token never in the UI; B10 before any frame/capture |

## 5. What exists today vs what the concept asks for

**Exists (code/measurement 2026-12-16):** Rust/MCP engine with profile selection (legacy 35/36; Rowser 46/47 ON),
isolated Raptors, Flank, Imprint, AX/SoM/`act` perception, Vault/TOTP, Flare/HumanControl with loopback stream,
metadata-only audit, CLI/MCP stdio; no mobile/web/console product.

**Does not exist yet (do not promise in the concept):** mobile/web app, multi-tenant/auth/RBAC API/DB,
natural-intent→Hunt planner, progress aggregation per Hunt/Raptor, scheduled/triggered Packs with
history, Vault/grants UI, Metrics UI, billing/costs, push/notifications,
visual Pack editing. The construction path is the private product/cloud layer
(`cloud.ephemeral.co`) over the engine, with the Phase 7 backlog (`ROADMAP.md` §14) and operator
gates (org/auth/deploy); that does **not** authorize bypassing P6-03 nor changing the legacy 35-tool default.

## 6. Product/security guardrails for the UI

1. **Intent does not become arbitrary JS/CSS:** user text is planned into a structured `HuntRequest`
   (url id/flank) with allowlist/origin; no `eval`/page code as a command.
2. **Secret never on screen:** `vault://…` appears as a ref/logical path; values only via
   blind `fill_secret` (`[hidden: N characters]`); B10 — a revealed password field is never captured
   in a frame/thumbnail/snapshot; “revealed password = do not capture until masked”.
3. **Flare/HITL:** pauses only the Raptor/tab; siblings continue; single-use out-of-band token, never in
   the UI body/log/audit; the UI shows metadata-only state/audit.
4. **Metadata-only Audit/Metrics:** ids (`raptor_id`/`hunt_id`/`session_id`/`imprint_id`), origin,
   state, TTL, counters; never typed text, cookie, page content or secret.
5. **Visible capacity/cost:** `slots`, number of Raptors, Pack frequency and explicit limits
   before `Run`; scheduled automation requires cost/consent policy.
6. **A11y:** contrast (official palette on light), visible focus, touch targets ≥44 px,
   `aria-live` for Hunt states, keyboard, `reduced-motion`, labels not relying on color alone.
7. **Language:** the concept shows EN copy in the UI chrome and a PT-BR example in the input (original concept image);
   the i18n/locale decision belongs to the product (do not fix EN only).
8. **No PII/secret in mockups/reports/Drive:** a single public example `vault://` ref, no
   real names/e-mails/phones.

## 7. Next step (construction)

- **Short term (doc/design):** use this contract + wireframe as the UX ruler for any
  human surface; the docs lane/ROADMAP §15 points here; do not implement a UI before the product/deploy
  gates (org/auth/private cloud).
- **When the product layer opens:** read-only Hunt-state API spec (`hunt_id`,
  Raptors, state, progress, Flank, vault refs) + metadata-only SSE/WS events; then scheduled/triggered Packs
  with limits/costs; Vault/Metrics tabs; mobile a11y (H7-06) and Flare handoff.
- **Operator decisions:** UI platform (mobile/web), auth/tenancy, i18n, whether `Automations`
  becomes a paid plan/limits, and priority versus Phase 6 (P6-03 remains untouched).

## 8. Desktop/web concept — console at `my.ephemeral.co/rowser` (2026-12-15)

> **Status:** second concept image from the operator (2026-12-15): desktop browser window at
> `my.ephemeral.co/rowser` with a tab bar `Hunt (New Command)` / `Swarm Execution
> (#HUNT-741)` / `Automated Packs (Workflows)`, showing the 3 emphasized views side by side on the
> concept sheet. **It is not implemented UI nor a product screenshot**; it is the same intent north star as
> §1–§7 in a desktop shell. Derived vector wireframe (not the original image):
> [`assets/product-visual-desktop-wireframe.svg`](assets/product-visual-desktop-wireframe.svg).
> The honest corrections **C9–C15** (§8.4) prevail over any text in the image.

### 8.1 Relation to the mobile concept (§3)

Same intent chain, different shell:

| Mobile (§3) | Desktop/web (§8) | Preserved intent |
|---|---|---|
| `1. Intent Launch` | Tab 1 `Hunt (New Command)` — card `1. HUNT (NEW COMMAND)` | declare intent → assemble Hunt |
| `2. Parallel Swarm` | Tab 2 `Swarm Execution (#HUNT-741)` | observable swarm per Raptor |
| `3. Automated Packs` | Tab 3 `Automated Packs (Workflows)` — card `3. AUTOMATED PACKS` | reuse via scheduled/triggered Packs |
| bottom nav `Hunt / Packs / Vault / Metrics` | **browser tabs** `Hunt / Swarm Execution / Automated Packs` | primary navigation becomes a browser tab |
| `● Pack ready · 64 slots` | footer `● Pack ready · 64 isolated Raptors idle` | readiness/capacity (see C12) |
| Orange `+` FAB, `Run`/`View` actions, `All (12) / Scheduled (4) / Completed (7)` filters | `+ New Pack` button, `Run` action, `Search automations...` search (no filters in the image) | create/run Pack |

- **Vault/Metrics absent in this desktop concept = gap/decision** (not a silent omission):
  mobile had `Vault` and `Metrics` tabs; desktop shows only Hunt/Swarm Execution/Automated
  Packs. Operator decision (§8.6): add secondary tabs/nav, or leave Vault/Metrics out of
  desktop v1. Until decided, do not draw Vault/Metrics as if they existed in the image.
- The concept sheet emphasizes the 3 views **side by side** under a single browser chrome
  (address/tab bar). In a real desktop product, a browser tab = one active view at a time;
  the derived wireframe keeps the 3 columns side by side only for fidelity to the concept sheet.
- Copy differences vs mobile (fidelity, not a transcription error): desktop chips are
  `Flight aggregation`, `Linkedin lead extraction`, `ERP invoice download`,
  `Competitor price monitoring` (mobile: `Lead extraction`, `ERP invoice fetch`,
  `Site price monitor`); desktop roles are `Auth & Navigation`, `AXTree Extraction`,
  `Price Aggregation`, `Option Compiling` (mobile: `Authentic Navigation`,
  `Search & AXTree Extraction`, `Schedule Filter`, `Option Evaluation`); desktop primary button
  is `Run Hunt` (mobile: `→ Hunt`).

### 8.2 Desktop shell (image chrome)

- Conventional browser window, light background/cards, official palette §2
  (`#0F172A`/`#D9531E`/`#475569`/`#94A3B8` on light).
- Tab bar: `Hunt (New Command)`, `Swarm Execution (#HUNT-741)`,
  `Automated Packs (Workflows)`.
- Address bar: `my.ephemeral.co/rowser` — **concept hostname (C13)**.
- No bottom nav, no `ephemeral.co` as a visible signature at the top (the address-bar domain
  takes that place in the image).

### 8.3 The 3 views (image texts/elements)

#### Tab 1 — Hunt (New Command)

```
1. HUNT (NEW COMMAND)
What are we running after today?
Describe your goal. Rowser will orchestrate isolated parallel Raptors.
┌ Buy cheapest SP-RJ ticket for Friday after 18h   [Run Hunt]┐
(Flight aggregation) (Linkedin lead extraction)
(ERP invoice download) (Competitor price monitoring)
● Pack ready · 64 isolated Raptors idle
```

- The intent example is the same mobile case (PT-BR in the original concept image);
  EN copy in the chrome (i18n remains an open decision, §6.7). Orange `Run Hunt` button.
- Readiness footer identical in intent to mobile `64 slots` — see C12.

#### Tab 2 — Swarm Execution (#HUNT-741)

```
PACK #HUNT-741 · ACTIVE (4 Raptors Running) · 0m42s
Progress bar 65% complete
┌ Raptor 01 · Auth & Navigation ─────────────────────────────┐
│ vault://airline/auth · active        Flank: BR-SP-01       │
┌ Raptor 02 · AXTree Extraction ─────────────────────────────┐
│ Parsing 42 items · DOM stable        Flank: BR-RJ-02       │
┌ Raptor 03 · Price Aggregation ─────────────────────────────┐
│ Scanning flights >18:00              Flank: BR-MG-01       │
┌ Raptor 04 · Option Compiling ──────────────────────────────┐
│ Compiling results · storing data     Flank: BR-SP-02       │
4 isolated instances running on Chromium //content · 0 Flares
```

- One card per Raptor: number + role, state/phase (`active`, `Parsing 42 items · DOM
  stable`, `Scanning flights >18:00`, `Compiling results · storing data`), Flank with numeric
  suffix (`BR-SP-01` etc. — see C14).
- Header mixes `PACK #HUNT-741` (see **C10**), `0m42s` clock and `65%` progress
  (**C15**); footer claims `Chromium //content` (**C9**) and `0 Flares` (**C11**).

#### Tab 3 — Automated Packs (Workflows)

```
3. AUTOMATED PACKS
Automated Workflows                                   [+ New Pack]
🔎 Search automations...
┌ SP-RJ Friday Flight Scan ─ Daily · 18:00 · 4 Raptors      [toggle] [Run] ┐
┌ LinkedIn Lead Extraction ── Weekly · Monday · 8 Raptors    [toggle] [Run] ┐
┌ ERP Invoice Auto-Download ─ Monthly · 2 Raptors · vault://erp        [Run] ┐
┌ Cloud Server Price Monitor ─ Trigger: < $120 · 3 Raptors               [Run] ┐
```

- Same Pack portfolio as mobile (§3.3), now all with a `Run` action (mobile used
  `Run`/`View`); toggle turns scheduling on/off on the first two; inline `vault://erp`
  on the third (ref only, C14). No `All/Scheduled/Completed` filters and no FAB in this image.

### 8.4 Honest corrections C9–C15 (image × real repo)

- **C9 — `Chromium //content` is false today.** Tab 2 footer promises instances on
  `Chromium //content`. Phases 0–5 use **headless Chromium process-per-Raptor via
  CDP/extension** (`browse-cdp`, `spawn_raptor`); `//content`/CEF is only **Phase 6**: P6-03 is
  a recorded operator directive to execute the phase, a CEF runtime spike ran on 2026-12-16,
  but §12-6 is **not closed** and there is no `//content` runtime. Do not promise
  `//content` in the UI nor in product copy.
- **C10 — `PACK #HUNT-741` mixes the taxonomy.** Hunt = synchronized parallel wave of
  N Raptors; Pack = control plane/collection of automations. Tab 2 header should read
  `HUNT #741` (or separate Pack × Hunt explicitly). `Automated Packs`/`Workflows` as
  product copy is ok. The next concept iteration should fix the label.
- **C11 — `0 Flares` does not exist as a metric today.** Flare = ephemeral HITL handoff; the
  counter in the UI is concept/future. There are **metadata-only** audit/EventLog, but no
  exposed `0 Flares` metric. Do not promise the number.
- **C12 — `64 isolated Raptors idle` / `Pack ready` with no endpoint.** Capacity/slots are
  real in the scheduler (`PackLimits`/semaphores), but **no idle-slots endpoint/telemetry
  for a UI exists**; `64` is illustrative, not fixed capacity. Do not fix the number in
  copy/contract.
- **C13 — `my.ephemeral.co/rowser` is a concept domain.** Today: docs at
  `rowser.ephemeral.co`, private control plane at `cloud.ephemeral.co`. UI/auth/
  multi-tenant nonexistent; final hostname, auth and tenancy are an **operator decision**
  (§8.6). The wireframe marks this point with `†`.
- **C14 — Flank IDs and `vault://` are labels/refs, not values.** `BR-SP-01`/`BR-RJ-02`/etc.
  = product label (region+slot); real Flank = TZ/locale/UA/viewport/geo/proxy per
  process-Raptor. `vault://airline/auth`/`vault://erp` = logical refs, never a value;
  secret/B10 never on screen (§6.2). `Run Hunt`/`Run`/`+ New Pack` trigger **future** Hunt/Pack
  actions: the intent→structured-Hunt planner does not exist and arbitrary JS/CSS remains
  prohibited (§6.1).
- **C15 — Clock/progress/steps do not exist aggregated today.** `0m42s`, `65%` and steps
  per Raptor are illustrative: Raptor states exist in the engine, but progress aggregation
  per Hunt/Raptor does not exist. A future UI would derive this from metadata-only telemetry
  to be built (§7) — do not draw the numbers as if already measured.

### 8.5 Desktop table → real primitives/gaps (complements §4)

| Desktop concept | Real primitive today | State / gap |
|---|---|---|
| Browser shell `my.ephemeral.co/rowser`, Hunt/Swarm/Packs tabs | No web UI; stdio CLI/MCP with profile selection | C13: domain/auth/tenancy = decision; UI nonexistent |
| Tab 1 `Run Hunt` + suggestion chips | MCP `hunt`, `browser-pack` scheduler (P1-07/P1-09) | C14: intent→Hunt planner does not exist; chips are copy |
| `● Pack ready · 64 isolated Raptors idle` | `PackLimits`/RAII semaphores | C12: no idle-slots telemetry/endpoint; 64 illustrative |
| `PACK #HUNT-741 · ACTIVE`, `0m42s`, `65%` | `hunt_id`, `CollectAll`/`FailFast` modes, Raptor states | C10/C15: label mixes Pack×Hunt; no progress/time aggregation |
| Raptor 01–04 cards (role/state/Flank) | `spawn_raptor`/`destroy_raptor`, `RaptorSession` actor, Phase 3 AX/SoM, Phase 2 Imprint | Roles = copy over real capabilities (§4); C14 for Flank IDs |
| `vault://airline/auth` on the card | Blind `vault_fill`/`fill_secret`, OpenBao refs | Displayable ref only; value never rendered; Vault tab absent on desktop |
| Footer `Chromium //content` | Headless Chromium CDP process-per-Raptor (Phases 0–5) | **C9: `//content` is Phase 6 (P6-03 recorded as a directive, CEF runtime spike only) — false today** |
| Footer `0 Flares` | `request_flare`/`human_control` (Phase 4/7), metadata-only audit | C11: no counter/metric exposed today |
| Tab 3 scheduled/triggered Packs + `+ New Pack` | Pack taxonomy = control plane/scheduler; on-demand `hunt` | Automatic Packs do not exist — private cloud backlog (§4/§5) |
| *(absent)* Vault / Metrics tabs | Vault refs/audit exist in the engine; P1-13 telemetry | Desktop gap: decide tabs (§8.1/§8.6); UI does not exist |

**Relation to [`RESEARCH-INTERVENTION-BRIDGE.md`](research/RESEARCH-INTERVENTION-BRIDGE.md):** this
desktop console is the **operations surface** (where I go: intent, swarm, reusable Packs);
the intervention bridge is the **blocking surface** (only when a Raptor
stops asking for a human: CAPTCHA, secret/TOTP approvals). The Raptor card on Tab 2 is the
natural point to open that Raptor's handoff — it pauses only it, siblings continue, single-use
out-of-band token never in the UI (§6.3).

**Desktop guardrails (add to §6):** secret only as a `vault://` ref and B10 before any
thumbnail/frame; metadata-only audit/Metrics; a11y (§6.6) also in browser tabs (visible focus,
`aria-live` for Hunt state, keyboard between tabs); intent never becomes JS;
`//content` (C9) not promised; C11/C12/C15 numbers enter the UI only when there is
real telemetry behind them; C13 domain only after an auth/tenancy decision.

### 8.6 Operator decisions / next step (desktop)

- **Decisions:** final hostname (`my.ephemeral.co` vs `rowser.ephemeral.co` vs
  `cloud.ephemeral.co`), UI auth/tenancy model, do Vault/Metrics enter desktop v1?,
  fix `PACK #HUNT-741` → `HUNT #741` in the next concept image, and whether the illustrative
  numbers (64 idle, 0 Flares, 65%, 0m42s) become real metrics or leave the copy.
- **Next step:** no UI before the product gates (§7); when the product layer
  opens, the read-only Hunt-state API + metadata-only telemetry (slots, progress,
  counters) feeds Tabs 1–2, and the Pack scheduler feeds Tab 3 — always over
  the current engine, without touching P6-03/`//content` (C9) nor the legacy 35-tool default.

## 9. V1 consolidation (2026-12-16) — index

This concept (§1–§8) remains the intent north star. Over it, Phase 7 delivered:
[`V1-VISUAL-DISCOVERY.md`](V1-VISUAL-DISCOVERY.md) (Gemini/Drive sources crossed with the repo),
[`V1-UI-UX.md`](V1-UI-UX.md) (desktop+mobile/PWA spec/wireframe — **not implemented**) and
[`V1-LAUNCH-VISUAL.md`](V1-LAUNCH-VISUAL.md) + [`assets/v1/`](assets/v1) (launch kit;
preferred brand = multi-raptor swarm, D-VD2-s). Single state and backlog:
[`V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md) · [`V1-BACKLOG.md`](V1-BACKLOG.md). Open decisions
inherited from here: desktop/Vault-Metrics nav, C3, UX-03, C11/C12/C15→telemetry,
hostname/auth/tenancy C13, i18n — all the operator's.

Links: [`BRAND.md`](BRAND.md) · [`ARCHITECTURE.md`](ARCHITECTURE.md) · [`ROADMAP.md`](ROADMAP.md)
§14–§15 · [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) · [`SECURITY.md`](SECURITY.md) ·
[`RESEARCH-INTERVENTION-BRIDGE.md`](research/RESEARCH-INTERVENTION-BRIDGE.md) ·
[`assets/product-visual-wireframe.svg`](assets/product-visual-wireframe.svg) (mobile) ·
[`assets/product-visual-desktop-wireframe.svg`](assets/product-visual-desktop-wireframe.svg) (desktop).
