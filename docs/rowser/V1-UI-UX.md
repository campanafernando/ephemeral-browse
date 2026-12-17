# Rowser V1 — UI/UX specification

> **Status note (2026-12-17):** F12 implements a **P0 static preview shell** served by the
> relay at `/ui/` — Handoff/Hunts/Vault/Settings hash routes, disabled `Example only — static,
> not live` previews, no live data, no wired actions, no bearer/token in page, no
> cookies/storage/service worker (see
> [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md) and
> [`CONSOLIDATION.md`](CONSOLIDATION.md)). The **product/data UI remains specification**,
> blocked on operator gates Q2/OP-5, C13, UI/UX-03, OP-6 and others; the spec body below is
> preserved as the product design target.
>
> **Status (2026-12-16):** design spec (Phase 7, lane `p7-visual-discovery`). **No
> product/data UI is implemented** in the engine today; a P0 static preview shell exists at
> `/ui/` (see dated note above). This document specifies the human surface for the product
> layer to come, over the primitives that exist. Rowser pilot = **0.0.1** (initial version, in
> evolution, to be tested); this is **not GA** and not an acceptance of phases 0–6.
>
> Markers: **[E]** measured/read · **[C]** code/doc local · **[P]** proposal (not fact, not measured).
> Base: `rowser-integration` @ `11028a5`. Companion: [`V1-VISUAL-DISCOVERY.md`](V1-VISUAL-DISCOVERY.md)
> (sources), [`V1-LAUNCH-VISUAL.md`](V1-LAUNCH-VISUAL.md) (launch kit), prototype in
> [`assets/v1/prototype.html`](assets/v1/prototype.html).

## 1. Product shape and principles

Rowser is a **swarm operations console**: the person declares an intent, Rowser runs a Hunt of
isolated parallel Raptors, and the person is interrupted only when something needs a human
(CAPTCHA, 2FA, consent, secret/TOTP approval, high-impact confirmation).

1. **Calm by default** — no pending item, no noise. `[C]` (RESEARCH-WORKFLOW-LEARNER-UX §C)
2. **Intent first** — one field, one primary action, no browser jargon.
3. **One active item at a time** in the human queue; the next one is visibly queued.
4. **Metadata only** — closed enums, origin `scheme://host`, ids, TTL, refs; never page text, a
   secret value, a TOTP code/seed, typed text or a takeover token.
5. **No number without telemetry** — no decorative counters, bars or timers.
6. **Exception queue, not remote desktop** — mass supervision is an explicit anti-pattern.
7. **Progressive disclosure** — technical detail collapses under “Details”.
8. **Honest copy** — 0.0.1 pilot, no `//content`, no GA, no fake capability.
9. **Accessible floor** — WCAG 2.2 AA target, keyboard-first, 44 px targets, reduced motion.
10. **One accent** — burnt rust only for primary action/progress/active state.

**Surfaces:** desktop/web (supervision: full queue, tabs, details) and mobile/PWA (quick queue:
one-hand approvals, no redirect banner). Both share components and tokens.

## 2. Information architecture

```text
rowser (product shell)
├── Hunt            intent → Hunt (launch) + recent Hunts
├── Swarm           per-Raptor execution cards of the active Hunt
├── Packs           reusable workflows (scheduler = [P] product layer)
├── Handoff         human intervention queue (challenge / 2FA / secret approvals)
│   └── Challenge card (crop + input)
├── Vault           refs, grants, metadata-only audit (management UI = [P])
├── Metrics         metadata-only counters/limits (aggregation = [P])
└── Settings        theme, language, quiet-hours [P]
```

Desktop: top tab bar (browser-like) + content. Mobile/PWA: bottom nav (Hunt, Packs, Handoff,
Vault, Metrics) with Handoff badged only by a real pending count when telemetry exists; until then
no badge.

## 3. Design system and tokens

Source of truth in code: [`assets/v1/tokens.css`](assets/v1/tokens.css) [P]. Palette is official
`BRAND.md` [C]; light extensions are documented UI tones, not brand changes.

### 3.1 Color

| Token | Light | Dark | Use |
|---|---|---|---|
| `core` | `#0F172A` | `#0F172A` | primary ink / dark surfaces |
| `rust` | `#D9531E` | `#D9531E` | accent: primary action, progress, active tab |
| `slate` | `#475569` | `#475569` | secondary text/surfaces |
| `steel` | `#94A3B8` | `#94A3B8` | muted/disabled, borders on dark |
| `canvas` | `#F5F6F8` | `#0B1220` | app background |
| `surface` | `#FFFFFF` | `#111C30` | cards, inputs, nav |
| `border` | `#E2E8F0` | `#22314A` | 1 px card/divider borders |
| `rust.strong` | `#B23A0F` | `#F08A5D` | AA-safe accent for text/buttons on light / on dark |
| `ok` | `#067647` | `#75E0A7` | success text |
| `warn` | `#B54708` | `#FEC84B` | pending/attention |
| `danger` | `#B42318` | `#FDA29B` | failure/expired |

Rules: no gradients; rust never fills large backgrounds in-app (launch art may use it); status is
never conveyed by color alone (icon/label always present).

### 3.2 Typography

System stack only (no bundled font, no new dependency): `system-ui, -apple-system, "Segoe UI",
Roboto, "Helvetica Neue", Arial, sans-serif`; mono for ids/refs: `ui-monospace, SFMono-Regular,
Menlo, Consolas, monospace`.

| Role | Size/line | Weight |
|---|---|---|
| Display | 28/34 | 700 |
| Title | 20/26 | 650 |
| Card title | 15/20 | 600 |
| Body | 14/21 | 400 |
| Meta | 12/17 | 400 |
| Label (uppercase) | 11/14, tracking .08em | 600 |

Sentence case for headings; uppercase only for small labels; `rowser` always lowercase; `Rowser`
in prose [C].

### 3.3 Spacing, radius, elevation, motion

- Spacing: 4/8 grid (`4, 8, 12, 16, 20, 24, 32, 40, 48`); screen padding 16–20; card gap 10–12
  [C] (PRODUCT-VISUAL §2).
- Radius: cards 14, controls 10, pills 999.
- Elevation: flat; one soft card shadow max. No glow.
- Motion: state transitions only, 120–180 ms, `cubic-bezier(.2,0,0,1)`; `prefers-reduced-motion`
  → 0 ms. No parallax, no auto-play, no looping decoration.

### 3.4 Contrast (computed WCAG ratios) [P]

| Pair | Ratio | Verdict |
|---|---|---|
| `#0F172A` on `#F5F6F8` | **16.51:1** | AAA |
| `#0F172A` on `#FFFFFF` | **17.85:1** | AAA |
| `#475569` on `#FFFFFF` | **7.58:1** | AAA |
| `#475569` on `#F5F6F8` | **7.01:1** | AAA |
| `#94A3B8` on `#FFFFFF` | **2.56:1** | decorative/large only — never body text |
| `#94A3B8` on `#0F172A` | **6.96:1** | AA on dark |
| `#D9531E` on `#FFFFFF` | **4.03:1** | large text (≥24 px / ≥18.66 px bold) and graphics only |
| `#FFFFFF` on `#D9531E` | **4.03:1** | same limit; use `#B23A0F` for normal-size button labels |
| `#B23A0F` on `#FFFFFF` | **5.99:1** | AA normal text/buttons |
| `#F08A5D` on `#0F172A` | **7.22:1** | AA accent on dark |
| `#475569` on `#0F172A` | **2.36:1** | fails — do not use |

Practical rule: accent text/button labels on light use `#B23A0F`; `#D9531E` is for large display,
bars, borders, icons and dark surfaces.

### 3.5 Component inventory

Buttons (primary/secondary/ghost/destructive), icon buttons, chips, pills/badges, cards, Raptor
card, hunt header, progress (known/unknown), handoff item, challenge card, TOTP card, secret
confirmation, banner (takeover), toast, tabs, bottom nav, table, empty state, skeleton, error
block, offline banner, details disclosure.

Every interactive element: min 44×44 CSS px, visible `:focus-visible` ring (3 px rust, 2 px
offset), disabled state explained (tooltip or inline reason), no hover-only affordance.

### 3.6 Brand mark

- **Preferred:** the multi-raptor **swarm** mark (`brand/brand-identity-swarm.jpg`), per operator
  directive 2026-12-16. Secondary/alternative: single raptor (`brand/logo-raptor.jpg`).
- **Never redraw/recolor.** No vector original exists; the launch derivatives in `assets/v1/` are
  crops/scales of the original raster. Use them as PNG at their intended sizes (16/32/180/192/512)
  and do not trace the mark without an operator/brand decision.
- **Minimum sizes:** 32 px for the mark with wordmark, 16 px favicon-only. Below 24 px prefer the
  favicon asset, not a downscaled lockup.
- **Clear space:** at least 25% of the mark's height on all sides; never crop into a head.
- **On dark surfaces:** place the mark on a light chip/tile (the original artwork has a light
  background); do not attempt a “dark version” by inverting colors.
- **Empty states:** the swarm mark is allowed at 48–120 px as a quiet anchor, followed by one
  sentence and no urgency. It never replaces the status text (screen readers get the text, not
  the image; `alt=""` when the adjacent text already says it).
- App icon/maskable/PWA: see `pwa-manifest.example.json`; maskable keeps the mark inside the 80%
  safe zone.

## 4. Screens

For every screen: **data available today** vs **what the UI needs** is stated honestly.

### 4.1 Hunt (intent launch)

- Hero: “What are we running after today?”; one multi-line intent field; primary `Run Hunt`.
- Suggestion chips fill the field; they never dispatch.
- Recent Hunts list: id + terminal status (Completed / Partial failure / Failed-fast /
  Cancelled / Timed out).
- Capacity: show real `PackLimits` defaults (16 Raptors / 32 contexts / 128 CDP in flight) as a
  quiet line, **not** a “64 slots” pill.
- Empty: headline + input only. Error: inline, closed reason. Offline: input disabled with
  “Reconnect to continue”.
- **Today [C]:** MCP `hunt` accepts structured tasks; there is no natural-language planner.
  `Run Hunt` is therefore a labeled design target (`aria-disabled`) until the product layer ships.
- Mobile: full-width input, button below (stacked), keyboard-safe.

### 4.2 Swarm (execution)

- Header: `HUNT #<id>` + Hunt status; no fake timer/percent. Aggregate progress bar is rendered
  as **unknown** (hatched) with the note “not available today”.
- One Raptor card per instance: `Raptor NN · <role>`, state (`Ready/Busy/PausedForHuman/Failed/
  Closed` → plain language), last closed status line, `Flank: <region label>`, optional
  `vault://` ref, and a handoff link when `PausedForHuman`.
- Sibling rule surfaced: “Only this process is paused; the others continue.”
- Details disclosure: hunt id, raptor ids, tab hash (truncated), engine limits.
- **Today [C]:** Raptor/Hunt states exist in the engine; role labels are product copy over real
  capabilities; aggregate progress/time do not exist (C15).

### 4.3 Packs (automations)

- Search, tabs All / Scheduled / Active / Completed (only when counts are real; otherwise omit
  counts).
- Pack card: name, cadence/trigger (scheduled Packs = [P]), number of Raptors, optional `vault://`
  ref, contextual `Run`/`View`.
- `+ New Pack` and toggles are disabled with a visible “scheduler not shipped” tag until the
  product layer exists.
- **Today [C]:** Pack is the control plane; scheduled/triggered Packs, history and billing are
  product-layer backlog.

### 4.4 Handoff (intervention queue) — desktop and mobile

Canonical layout: header summary → active item → waiting items (stacked). One active at a time.

Header: engine state, pending count only if real, and the calm sentence when empty:
“Nothing waiting for you.”

Active item types:

1. **Challenge (CAPTCHA/visual)** — see §5.
2. **Consent / generic challenge** — title from closed `challenge_kind`, origin, scope, expiry,
   two actions.
3. **2FA / TOTP approval** — see §6.
4. **SecretValue confirmation** — see §7.

Waiting items: same card collapsed, badge `Queued · next` or `Waiting`, actions visible but not
primary.

States: empty, active, multiple queued, processing (actions disabled, single-use), expired (item
leaves the top; new request if the job asks again), error (generic, no values). Forbidden
transitions: revealing a value “to check”, approving a non-active item by shortcut, silent skip,
treating expiry as partial success [C].

### 4.5 Flare / HumanControl takeover

- Request state: card “Rowser needs you” + `Take over`.
- Active state: fixed banner **“You are in control”**, visible focus border, `Return control`
  button, `ESC` returns control.
- Hand-back: `verifying` (actions disabled) → toast “Control returned to the agent”.
- Disconnected/expired: “Session expired — the agent continues with the default handoff” +
  closed reason.
- Expectation copy before takeover [P] (RESEARCH-WORKFLOW-LEARNER-UX §8.2): “You will take over
  only this process, in its own session. Nothing in your main browser changes, and what you do
  here does not go back to it.” / “If you close this screen, the request keeps waiting until
  {time}, then expires.”
- **Today [C]:** takeover exists per Raptor/tab with OOB single-use token (never in the UI); the
  “redirect all tabs” banner is **gap C3** and must be disabled with a gap label or omitted.

### 4.6 Vault

- Ref list (`vault://<app>/<name>`), origin chips, grant state, and metadata-only audit
  (event, scope, outcome, truncated hashes). No value, no seed, no code.
- Management (create/edit/rotate/grants) is the panel/OpenBao today; a Vault UI is [P].
- Empty state: “No refs in this deployment.” Error: “Vault unavailable” (closed reason).

### 4.7 Metrics

- Cards of **real** metadata: PackLimits defaults, ResourceSnapshot fields when wired, stream
  counters (`frames_sent`, `dropped_frames`, `coalesced_frames`, `status_dropped`), handoff
  audit events.
- Explicit “intentionally absent” list: 0 Flares, % progress, elapsed timer, idle slots, live
  charts, until metadata-only telemetry exists.

### 4.8 Onboarding

- 3 short steps, skippable: (1) what Rowser does (intent → Hunt → exception), (2) what a Raptor is
  and that siblings keep running during a handoff, (3) what never appears on screen (secret
  values, codes, tokens) + link to docs.
- Pairing/browser-extension step belongs to the deployment surface (cloud private), not invented here.
- Empty/returning state: no modal; a quiet “where to start” card.

### 4.9 Global states

| State | Treatment |
|---|---|
| Loading | Skeletons matching final layout; no spinner-only screens; `aria-busy`. |
| Empty | One sentence + one action max; no illustration required. |
| Error | Generic message + closed reason + retry/skip; never a value or page text. |
| Expired | State badge; explanation; no reactivation. |
| Offline | Banner “Reconnect to continue”; inputs disabled; nothing queued silently. |
| Permission denied | “This action needs the deployment operator” + docs link. |
| Reduced motion | Instant state swap, no shimmer/transition. |

## 5. Challenge card and smooth crop

The card is the human shell of the existing `human_control`/`request_flare`/`rowser-stream`
contract [C], not a new capture pipeline.

Anatomy:

1. **Header (closed metadata):** `challenge_kind` label (CAPTCHA/2FA/consent/generic), Raptor + tab
   labels, origin `scheme://host`, expiry countdown derived from `expires_unix`.
2. **Instruction:** one short sentence from a template; never the page's own text or the detector's
   free `signal`.
3. **Crop viewport:** the challenge region only.
   - Bounds from the element box (AX/DOM) + 16–24 px padding; the crop **follows** the element.
   - Coordinate chain is server-authoritative: client coords → ratio 0..1 → crop CSS → CDP CSS px
     → device px (`css · dpr · zoom`). The client never computes DPR [C] (HUMAN-CONTROL §5).
   - Iframe/OOPIF is a known limitation (H7-11): do not promise cross-origin frame input until measured.
4. **Input faithfulness:** pointer `down` → N × `move` → `up`/`cancel`; 2D drag; wheel; key; touch
   where the device supports it. Preserve coalesced events when the platform provides them; no
   teleporting between points; interpolation is monotonic [C/P].
5. **Optimistic cursor (visual only):** the local handle follows the pointer immediately; the
   server-side frame is authoritative for the page. This is feedback, not an input shortcut [P].
6. **Freeze on submit:** while `Confirm solution` is in flight, actions disable and the last
   frame freezes; a new challenge = new session (no reuse of old refs).
7. **Backpressure:** frames are latest-only with ack window; input never waits for a frame [C]
   (`rowser-stream` server limits).
8. **B10 gate:** if a password field is revealed, no snapshot/screenshot/recording/HAR/eval is
   taken or published; the UI says “hidden for your security” instead of showing blank pixels
   [C]. Pixel content is not redacted by this document.
9. **No solver:** the human resolves; the agent only relays crop + input. No bypass service, no
   automatic solve, no captcha farm [C].
10. **Metrics (metadata only):** frame age, fps, dropped/coalesced counts, input→paint p95 when
    instrumented; never stored frames or HAR [C/P].

Actions: for a plain challenge, `Resolve`/`Skip` balanced. For a secret/TOTP item, no optimistic
primary (see §6–§7). `Skip` is never silent: outcome recorded in the metadata-only audit.

## 6. TOTP / 2FA approval (no value shown)

- Shows: `challenge_kind=2fa`, ref `vault://<app>/<name>`, origin, scope (Raptor/tab), expiry,
  and “Approve one-time code fill”.
- Never shows: the TOTP code, the seed, the QR/setup key, or any OTP in logs/snapshots.
- Actions: `Approve fill` (authorizes blind single-use `vault_totp`) / `Not now`.
- Result: “Confirmation code applied once” (never the code). Failure: closed reason only.
- Reuse: an expired item is a new request; never “reactivate”.
- **Today [C]:** `vault_totp` exists (RFC 6238, `SecretValue` zeroized, single-use); UI is [P].

## 7. SecretValue confirmation (metadata review)

- Review rows: ref, origin, target (field label if safe), requested-by (Raptor/tab), expiry,
  consequence in a closed template (“This will fill a saved credential on this site”).
- `Confirm blind fill` triggers `vault_fill`/`fill_secret`; the value is resolved inside browse and
  returned only as `[hidden: N characters]`.
- `Decline` records the outcome. Never a “show value” affordance, never a copy button.
- **Today [C]:** blind fill + origin-bound capability exist; UI is [P].

## 8. Copy system (deterministic)

Golden rule [C] (RESEARCH-WORKFLOW-LEARNER-UX §5): every human-facing sentence is a template fed
**only** by closed metadata (state enums, `challenge_kind`, normalized origin, timestamps, opaque
ids, closed outcomes). Never page text, never free LLM text, never a value.

| Key | EN |
|---|---|
| `lease.running` | Running |
| `lease.challenge_detected` | Needs your attention |
| `lease.handoff_requested` | Waiting for you |
| `lease.paused` | Waiting for you |
| `lease.human_active` | You're in control |
| `lease.verifying` | Handing back |
| `lease.resumed` | Done — continuing on its own |
| `lease.failed` | Couldn't be completed |
| `lease.expired` | Expired |
| `challenge.captcha` | Security check (visual challenge) |
| `challenge.2fa` | Two-step confirmation |
| `challenge.consent` | Your permission is needed |
| `challenge.generic` | Something needs your hand in this process |
| `vault.fill_succeeded` | Credential applied without showing the value |
| `vault.unavailable` | Vault unavailable right now |
| `totp.applied` | Confirmation code applied once |

Never hide, even when summarizing [C]: origin, declared irreversible action, scope, expiry, the
`vault://` ref (never its value), and why the screen cannot capture something (B10).

No fake numbers in copy: no “64 idle”, no “0 Flares”, no “65%”, no “0m42s” until telemetry exists.

## 9. Accessibility (WCAG 2.2 AA target)

- **Keyboard:** all actions via Tab/Enter/Space; `ESC` releases takeover; focus order follows visual order; focus trap only inside a real modal.
- **Focus visible:** 3 px rust ring, 2 px offset, never removed.
- **ARIA:** landmarks (`header/nav/main/complementary`), `aria-live="polite"` for Hunt/handoff state changes, `aria-busy` while loading, labels on all fields, `role="img"` + text for the crop area (the DOM status layer is authoritative for screen readers, never pixels).
- **Targets:** ≥44×44 CSS px; no hover-only controls.
- **Motion:** `prefers-reduced-motion` removes transitions/shimmer; no auto-playing media.
- **Contrast:** see §3.4; accent limits respected.
- **Screen reader:** reads state + instruction, never pixels; refs are text; no secret ever in the accessible name.
- **i18n:** PT-BR/EN by template key; layout tolerates +30% text growth; no text baked into images for critical copy.
- **Zoom/reflow:** usable at 200% zoom and 320 px width without horizontal scroll for content.

## 10. Desktop vs mobile/PWA

| Aspect | Desktop/web | Mobile/PWA |
|---|---|---|
| Purpose | Supervision, full queue, details | Quick approvals, one hand |
| Nav | Top tab bar | Bottom nav (5 items max) |
| Queue | Active + waiting + details + audit | Active card + compact waiting list |
| Redirect-all-tabs banner | Only if C3 is decided and implemented; otherwise gap-labeled/omitted | Never |
| Challenge card | Crop + side details | Crop full width, actions stacked, thumb-reachable |
| Tables/audit | Full | Collapsed under Details |
| Offline | Banner | Shell cache + banner; no silent queue |

## 11. Honest state map (today)

| Area | Engine today | UI today |
|---|---|---|
| Hunt execution | `hunt` MCP with structured tasks [C] | None [C] |
| Raptor/Hunt states | Enums + telemetry metadata-only [C] | None [C] |
| Intent planner | Does not exist [C] | Design target only |
| Handoff/takeover | `human_control`, `request_flare`, `rowser-stream` [C] | None [C] |
| Vault fill/TOTP | `vault_fill`, `vault_totp`, blind fill [C] | None; panel is admin |
| Packs scheduler | Control plane only [C] | [P] |
| Metrics aggregation | Raw audit/counters only [C] | [P] |
| Mobile/PWA | — | [P] |
| `//content` | Phase 6; P6-03 recorded as a directive, CEF runtime spike only, §12-6 open [C] | Must not be promised |

## 12. Decisions needed (operator)

1. Final navigation and whether Vault/Metrics are in the V1 desktop shell.
2. Hostname/auth/tenancy of the UI (C13) and whether the UI is cloud-private or local.
3. High-impact policy (UX-03): closed enum vs origin+action allowlist.
4. Anti-fatigue policy: quiet-hours, notification cap, who may break silence.
5. C3: implement or retire the “redirect all tabs” banner.
6. Do C11/C12/C15 numbers become real telemetry or disappear from copy.
7. i18n default locale (EN chrome + PT-BR examples is the current discovery pattern, not a decision).
8. Screenshot policy for launch: wireframes until UI exists (see `V1-LAUNCH-VISUAL.md`).
9. Brand mark: the operator already directed the **swarm mark as preferred** (2026-12-16),
   and the canonical brand docs carry the D-VD2-s note now. Still open: whether a proper vector
   swarm symbol is commissioned.

## 13. Links

- Prototype: [`assets/v1/prototype.html`](assets/v1/prototype.html) · tokens [`assets/v1/tokens.css`](assets/v1/tokens.css)
- Baseline: [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) · [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) ·
  [`RESEARCH-WORKFLOW-LEARNER-UX.md`](research/RESEARCH-WORKFLOW-LEARNER-UX.md) ·
  [`RESEARCH-INTERVENTION-BRIDGE.md`](research/RESEARCH-INTERVENTION-BRIDGE.md) ·
  [`RESEARCH-BRIDGE-ARCHITECTURE.md`](research/RESEARCH-BRIDGE-ARCHITECTURE.md) · [`BRAND.md`](BRAND.md) ·
  [`SECURITY.md`](SECURITY.md)
- Discovery synthesis: [`V1-VISUAL-DISCOVERY.md`](V1-VISUAL-DISCOVERY.md) · Launch kit: [`V1-LAUNCH-VISUAL.md`](V1-LAUNCH-VISUAL.md)
