# Rowser V1 — Visual Discovery (synthesis)

> **Status:** research/design (Phase 7, lane `p7-visual-discovery`). Not UI implemented, not GA.
> Rowser pilot is **0.0.1** (initial version, in evolution, to be tested). This note synthesizes
> visual discovery sources and separates what was **read** from what is **code/doc** and what is
> **proposal**. It does not change architecture, phases, tool counts or the default flag surface.
>
> Markers: **[E]** measured/read in this lane (sources below) · **[C]** local code/doc ·
> **[P]** proposal/judgement (not a fact, not measured).
>
> **Follow-up (2026-12-16, lane `p7-visual-swarm`):** operator directive adopted the
> **multi-raptor swarm mark** (`brand/brand-identity-swarm.jpg`) as the **preferred** Rowser
> symbol; the single raptor becomes secondary/alternative. See §6 (D-VD2 superseded) and
> [`V1-LAUNCH-VISUAL.md`](V1-LAUNCH-VISUAL.md).
>
> Worktree base: `/tmp/opencode/p7-visual-discovery` @ `11028a5` (`rowser-integration` HEAD,
> 2026-12-16). Date: 2026-12-16 UTC.

## 1. Sources and method

| Source | Where | What was done | Marker |
|---|---|---|---|
| Gemini web session **“Interface Rowser Browser”** (operator discovery) | `gemini.google.com`, own named browse tab opened 2026-12-16, closed after reading | Read 10 conversation turns: intent of the intervention bridge, bridge architecture research, learner UX research, installer research, 2FA/security research, captcha/puzzle research | [E] |
| Gemini web session **“Construindo o Rowser”** | same tab | Read turns: brand identity generation for EPHEMERAL, mobile UI map, 3-screen mobile iterations, desktop 3-tab iteration. Generated images were **viewed in-session only**; their descriptive alt text was used. Nothing was downloaded, and no image was committed | [E] |
| Drive `drive:rowser/docs/SPEC-GEMINI.md` | `backup-drive` service via `railway ssh` + `rclone cat` (base64), read-only | Downloaded to `/tmp/opencode/p7-visual-drive/` and read | [E] |
| Drive `drive:rowser/research/brand-org.md`, `reality-map.md` | same | Downloaded and read | [E] |
| Drive `drive:rowser/docs/rowser/` listing | same (`rclone lsf`) | Listed: ARCHITECTURE, BRAND, MCP, PRODUCT-VISUAL, README, RESEARCH-BRIDGE-ARCHITECTURE, RESEARCH-INTERVENTION-BRIDGE, RESEARCH-WORKFLOW-LEARNER-UX, ROADMAP, SECURITY, TOOLS, assets/ (3 wireframes) — mirrors the local docs, nothing newer | [E] |
| Local baseline | `docs/rowser/{PRODUCT-VISUAL,RESEARCH-WORKFLOW-LEARNER-UX,RESEARCH-INTERVENTION-BRIDGE,RESEARCH-BRIDGE-ARCHITECTURE,HUMAN-CONTROL,BRAND}.md`, `brand/`, `assets/`, `docs/rowser/assets/*.svg` | Read | [C] |
| `brand/brand-identity-swarm.jpg` (follow-up) | local brand folder | Inspected as raster (1344×756 sheet: 3-head swarm lockup, dark version, icon/scalability, palette). No vector original exists; derivatives are crops/scales of the original pixels, never a redraw | [E] |

**Privacy method [E]:** the Gemini sessions were read for design content only. No account
surface was captured, no screenshot or HAR was taken, no PII (names, e-mails, handles, session
ids) and no secret value was copied into this document, the assets or the report. Operator
uploads and generated images were not exported. The tab was closed at the end
(`tabs close` on the tab this lane opened).

**What could not be done [E]:** image-only turns cannot be quoted as text; their content is
represented here only through the textual concept already derived by the operator in
`PRODUCT-VISUAL.md` and the wireframes. No claim is made about pixels that were not read as text.

## 2. What the discovery sessions say (condensed)

### 2.1 Visual/brand exploration [E]

- Gemini generated brand sheets for **EPHEMERAL** (the org), not Rowser: Frutiger Aero / “I, Robot”
  glass aesthetics with a **cyan** accent (`#38E1FF`), silver `#C7D2DC`, graphite `#001220`, ice
  white `#F4F7FA`, and an aerated “e” mark. Alt text also uses the slogan “Light by design.
  Leave no trace.”
- A separate iteration explored a custom uppercase “E” and explicitly avoided legacy browser
  logos.
- **Cross-check [C]:** the Rowser brand on disk is different and authoritative: deep slate
  `#0F172A`, burnt rust `#D9531E`, tactical slate `#475569`, cool steel `#94A3B8`, flat, no
  gradients, raptor symbol as the single mark (`BRAND.md`, `brand/BRAND.md`) — single mark
  at discovery time; superseded by D-VD2-s (§6). The cyan/aqua
  direction is an **exploration**, not adopted here. Whether the org-level ephemeral identity
  will diverge from Rowser's is an operator decision (recorded in §6).
- No generated image was copied: they are AI-generated references of unverified provenance,
  and the contract forbids copying proprietary assets without a license [P/C].

### 2.2 Mobile UI map [E]

Gemini's mobile map proposed: splash/welcome with brand + “Pack online” status, the intent
headline “What are we running after today?”, a simple search field that launches background
automation, a swarm dashboard with Raptor cards, a minimal HITL/Flare panel for CAPTCHA and
secrets, and a bottom nav Hunt / Packs / Vault / Metrics. Calm states and minimal intervention
were explicit.

**Cross-check:** this is compatible with `PRODUCT-VISUAL.md` §3 [C], with one correction:
“Pack online · N Raptors” counters are **not** exposed today (see §3).

### 2.3 Mobile 3-screen concept and iterations [E]

Successive Gemini images refined the same three screens:
`screens="1. Intent Launch | 2. Parallel Swarm | 3. Automated Packs"`. The operator asked for a
more professional, less cluttered direction (“less info”, no emoji-ish styling), and Gemini moved
to a restrained enterprise look referencing modern browsers, with thin type, muted tags and one
rust accent. The last mobile iteration matches `PRODUCT-VISUAL.md` §3 closely [C].

### 2.4 Desktop 3-tab concept [E]

The operator asked for the “web version”, then “3 distinct tabs, one per topic, much cleaner,
inspired by modern browser chrome”. The result: a browser-like shell with three tabs
`Hunt (New Command)` / `Swarm Execution (#HUNT-741)` / `Automated Packs (Workflows)`.
This is exactly the desktop concept already corrected in `PRODUCT-VISUAL.md` §8 (C9–C15) [C]:
`PACK #HUNT-741`, `Chromium //content`, `0 Flares`, `64 Raptors`, `65%`, `0m42s` are **not real
today**.

### 2.5 SPEC-GEMINI pillars [E] → reality [C]/[P]

`SPEC-GEMINI.md` (operator Gemini research, saved on Drive) describes Rowser as
“Rust Control Plane + Chromium //content”, with BrowserContext pools, cxx bridge, AXTree
perception, zero-trust vault and WebRTC/QUIC Flare.

| SPEC-GEMINI claim | Reality read in this lane | Marker |
|---|---|---|
| `//content` embedder | Phases 0–5 run Chromium headless process-per-Raptor over CDP/extension; `//content`/CEF is Phase 6: P6-03 recorded as an operator directive, a CEF runtime spike ran 2026-12-16, but §12-6 is open and there is no `//content` runtime | [C] |
| BrowserContext pool / StoragePartition | Relay/extension has no `Target.createBrowserContext` (`-32000 Not allowed`); isolation is process-per-Raptor | [C] |
| WebRTC/QUIC Flare | Transport today is WS/JPEG loopback; WebRTC only with a measured trigger + ADR (H7-08) | [C] |
| Extension protocol | v3, 35 MCP tools on legacy (36 registered) / 46–47 on Rowser profile | [C] |
| Vault zero-trust | Real (`vault://` refs, blind `fill_secret`, TOTP single-use, `SecretValue` zeroized) | [C] |
| AXTree perception | AX/SoM exists in Phase 3; token-efficient `ax_snapshot` is measured there | [C] |

So the spec is a useful north star, but it must not be used as launch copy: it promises a
`//content` engine that does not exist in V1.

## 3. What survives the cross-check (direction for V1)

Principles that are consistent across Gemini discovery, the local research docs and the real
engine [P], in priority order:

1. **Calm by default.** No pending item = a clean screen that says so and stops. No blinking
   counters, no urgency theater. (Matches `RESEARCH-WORKFLOW-LEARNER-UX` §C [C].)
2. **Intent first.** One plain-language field, one primary action. No browser jargon (tab, CDP,
   MCP, selector) on the human surface. (PRODUCT-VISUAL §1 [C].)
3. **One accent, flat surfaces.** Burnt rust only for primary action, progress and active tab;
   everything else slate/steel on light. No decorative gradients, no extra mascots.
4. **One active item at a time in the human queue.** Active first, the rest visibly queued;
   resolving the active one promotes the next visibly. (RESEARCH-INTERVENTION-BRIDGE §4 [C].)
5. **Metadata-only everywhere.** Origins, closed enums, timestamps, ids, TTL, refs. Never page
   text, never a secret, never a token, never typed text.
6. **No number without telemetry.** Slot counters, % progress, elapsed timers and Flare counters
   stay out until a real metadata-only endpoint backs them (PRODUCT-VISUAL C11/C12/C15 [C]).
7. **Exception queue, not remote desktop.** The bridge is for CAPTCHA/2FA/consent/secret
   approvals; mass human supervision is explicitly discouraged (scale-honesty copy [C]).
8. **Progressive disclosure.** Ids, tab hashes, audit and engine state live under “Details”;
   the decision surface shows only origin, scope, expiry, consequence and ref.
9. **Balanced actions for sensitive items.** No single optimistic primary for secrets/TOTP;
   skip is always recorded.
10. **Mobile = quick queue, desktop = supervision.** Mobile has no redirect banner; it opens a
    specific Raptor. Desktop can show the full queue. (RESEARCH-INTERVENTION-BRIDGE §6 [C].)
11. **Accessible floor.** Keyboard, visible focus, 44 px targets, `aria-live`, reduced motion,
    contrast-checked palette. (HUMAN-CONTROL §9, UX-04 [C].)

## 4. Visual direction for V1 (derived)

- **Light-first**, dark mode as parity (the brand says light is the primary version [C]).
- **Quiet enterprise browser**: dense but legible, card-based, 1 px borders, one soft shadow at
  most, 12–16 px radii, 4/8 px spacing grid (PRODUCT-VISUAL §2 [C]).
- **Type-led identity**: the wordmark is lowercase `rowser`; in prose `Rowser`. The **preferred
  mark is the multi-raptor swarm** (pack/hunt idea, operator directive 2026-12-16); the single
  raptor is secondary/alternative. Both are used only from the original brand files
  (`brand/brand-identity-swarm.jpg`, `brand/logo-raptor.jpg`) — no redraw, no extra mascot [C/E].
- **Rust accent discipline**: `#D9531E` on white is 4.03:1, so it is limited to large text,
  graphics and non-text UI; normal-size text and button labels use `#B23A0F` (5.99:1) or the
  dark surface [P] (see `V1-UI-UX.md` §3.4).
- **Honest labels in prototypes**: anything not shipped is tagged `[P]` / “gap” instead of being
  drawn as if it existed [P].
- **Motion minimal**: state transitions and progress only; `prefers-reduced-motion` removes them.

## 5. What was explicitly rejected

- Copying Gemini-generated brand images or the cyan/aqua EPHEMERAL direction into Rowser V1
  without an operator decision [P].
- Reusing the aspirational `//content`, WebRTC/QUIC, “64 Raptors”, “0 Flares”, “65%” or timer
  copy from concept images [C].
- Emoji-laden or cartoonish UI, extra mascots, decorative gradients [P/C].
- Any UI that renders a secret value, TOTP code/seed or takeover token [C].
- Any layout that makes CAPTCHA solving automatic or hides the human's role [C].

## 6. Decisions recorded / open

Recorded in this lane (reversible, low impact):

- **D-VD1:** Rowser V1 keeps the official palette (`#0F172A/#D9531E/#475569/#94A3B8`) plus the
  documented UI extensions (`#F5F6F8`, `#FFFFFF`, `#E2E8F0`); the Gemini cyan/aqua EPHEMERAL
  exploration is not adopted for Rowser.
- **D-VD2 (superseded 2026-12-16 by D-VD2-s):** the original text said “no raptor redraw; vector
  launch assets are wordmark/type-only, and the original raster symbol is referenced, not
  recreated.” It is kept here for history, not as the current rule.
- **D-VD2-s (current, operator directive 2026-12-16):** the **preferred Rowser symbol is the
  multi-raptor swarm mark** from `brand/brand-identity-swarm.jpg`; the single raptor
  (`brand/logo-raptor.jpg`) becomes **secondary/alternative**. Because no vector original
  exists, derivatives are **crops/scales of the original raster** (icons, maskable, lockups,
  OG/social/hero compositions); the mark is never redrawn or recolored. Raster limitation is
  registered in §7 and in the launch doc.
- **D-VD3:** no fake metrics in any asset or copy; numbers only from measured defaults.
- **D-VD4:** handoff items for secrets/TOTP use balanced actions, never a single optimistic
  primary.

Open (operator decision, `UX-03`/product):

1. Is the EPHEMERAL org identity allowed to diverge from Rowser's rust/slate palette? (Cyan
   exploration vs brand files.)
2. Final desktop navigation: Hunt/Swarm/Packs only, or + Handoff/Vault/Metrics? (PRODUCT-VISUAL
   §8.6 already lists Vault/Metrics as open.)
3. Does the C3 “redirect all tabs” banner exist in V1, or is it retired? (Gap C3.)
4. High-impact action policy (`UX-03`): closed enum per Hunt/Pack vs origin+action allowlist.
5. Do C11/C12/C15 numbers become real telemetry (`UX-06`) or disappear from copy?
6. Hostname/auth/tenancy of the UI (C13).

## 7. Limits and risks

- **No UI exists**; everything here is a design target over real engine primitives. Any asset is a
  wireframe and must be labeled as such [C].
- Gemini-generated images are references, not measured product; their text often contains
  impossible claims (`//content`, fake counters) [E].
- The discovery sessions are the operator's private chats; only design substance was extracted,
  nothing account-identifying was retained [E].
- Drive access was read-only and limited to `drive:rowser/`; no operator ref was overwritten [E].
- The remote browser is shared; this lane opened exactly one named tab and closed it. No cookie,
  profile, login or other session's tab was touched [E].
- Contrast ratios are computed WCAG approximations; final verification needs a checker on the
  rendered screens [P].
- **Raster limitation (swarm mark):** the only source is a JPEG presentation sheet; there is no
  vector original. Icons are derived by cropping the mark from the sheet and scaling with
  Lanczos resampling, so edges are soft at large sizes and small sizes (16 px) lose detail. A
  true vector or standalone high-resolution swarm symbol must come from the brand owner
  (operator) before print/large-format use. Do not trace/redraw it without that decision.
- **Brand docs:** the consolidation lane updated `BRAND.md`, `PRODUCT-VISUAL.md` and the
  docs index to the preferred-swarm decision (D-VD2-s); `brand/BRAND.md` remains the
  untouched original source.

## 8. Links

- Local: [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) · [`RESEARCH-WORKFLOW-LEARNER-UX.md`](research/RESEARCH-WORKFLOW-LEARNER-UX.md) ·
  [`RESEARCH-INTERVENTION-BRIDGE.md`](research/RESEARCH-INTERVENTION-BRIDGE.md) ·
  [`RESEARCH-BRIDGE-ARCHITECTURE.md`](research/RESEARCH-BRIDGE-ARCHITECTURE.md) ·
  [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) · [`BRAND.md`](BRAND.md) ·
  [`V1-UI-UX.md`](V1-UI-UX.md) · [`V1-LAUNCH-VISUAL.md`](V1-LAUNCH-VISUAL.md)
- Assets: [`assets/v1/`](assets/v1) (prototype + launch kit; swarm icon set:
  `swarm-icon-{512,192,180,32,16}.png`, `swarm-maskable-512.png`, `swarm-tile-dark-512.png`,
  `swarm-lockup-{light,dark}.svg`, `swarm-app-icon.svg`, `swarm-favicon.svg`, `empty-state.svg`,
  `pwa-manifest.example.json`)
- Drive refs (read-only, 2026-12-16): `drive:rowser/docs/SPEC-GEMINI.md`,
  `drive:rowser/research/{brand-org,reality-map}.md`
