# Rowser V1 — Launch visual kit & checklist

> **Status:** design deliverable (Phase 7, lane `p7-visual-discovery`, 2026-12-16). Assets are
> static wireframes/brand-adjacent vectors, not product screenshots. Rowser pilot = **0.0.1**
> (initial version, in evolution, to be tested) — nothing here announces GA or a release date.
> No proprietary asset was copied; the original `brand/` files are untouched.
>
> Markers: **[E]** read/measured · **[C]** code/doc · **[P]** proposal.
> Companion: [`V1-UI-UX.md`](V1-UI-UX.md) · [`V1-VISUAL-DISCOVERY.md`](V1-VISUAL-DISCOVERY.md).
>
> **Follow-up (2026-12-16, lane `p7-visual-swarm`):** operator directive: the **multi-raptor
> swarm mark is the preferred Rowser symbol**. Derivatives below are composed from the original
> raster `brand/brand-identity-swarm.jpg`; the mark is not redrawn. `BRAND.md`,
> `PRODUCT-VISUAL.md` and the docs index now carry the same decision (D-VD2-s).

## 1. Kit contents

All launch assets live in [`assets/v1/`](assets/v1) (SVG/HTML/CSS/JSON plus the small derived
PNG icon set; no heavy binaries, no PII, no session pixels).

| File | Format / size | Purpose | Notes |
|---|---|---|---|
| `tokens.css` | CSS | Palette, type, spacing, radii, motion tokens | Shared by prototype and future UI |
| `prototype.html` + `prototype.css` | HTML/CSS (no JS) | Navigable wireframe: Hunt, Swarm, Packs, Handoff, Vault, Metrics, States, A11y; dark mode + mobile bottom nav + reduced motion via media queries | Placeholders only; gap labels where features do not exist |
| `wordmark-light.svg` | SVG 720×240 | Lowercase `rowser` wordmark on white + `ephemeral.co` | Symbol not redrawn; use the swarm icon (`swarm-icon-*.png`) as the preferred mark, `brand/logo-raptor.jpg` as secondary |
| `wordmark-dark.svg` | SVG 720×240 | Same on `#0F172A` | Dark surfaces |
| `og-card.svg` | SVG 1200×630 | Open Graph / link preview | Wordmark + tagline + pilot label; no fake metrics |
| `social-square.svg` | SVG 1080×1080 | Social square post | Rust field + slate block |
| `hero-launch.svg` | SVG 1600×900 | Landing hero wireframe | Intent screen with honest footer lines |
| `pwa-home.svg` | SVG 390×844 | Mobile/PWA home wireframe | Input, chips, recent, handoff card, bottom nav |
| `challenge-card.svg` | SVG 960×560 | Anatomy of the challenge card | Generic slider abstraction; crop/DPR/pointer/B10/no-solver callouts |
| `swarm-icon-{512,192,180,32,16}.png` | PNG | Preferred swarm mark, exact sizes for app/PWA/favicon | Derived crop+scale from `brand-identity-swarm.jpg`; original pixels, no redraw |
| `swarm-maskable-512.png` | PNG 512 | PWA maskable icon | Mark inside the 80% safe zone on `#F5F6F8` |
| `swarm-tile-dark-512.png` | PNG 512 | Dark-surface app tile | Original artwork kept on a white chip over `#0F172A` |
| `swarm-lockup-light.svg` / `swarm-lockup-dark.svg` | SVG 720×240 | Preferred lockups (mark + wordmark) | Mark is the embedded PNG |
| `swarm-app-icon.svg` | SVG 512 | Rounded app icon | Embeds `swarm-icon-512.png` |
| `swarm-favicon.svg` | SVG 32 | Favicon wrapper | Embeds `swarm-icon-32.png` |
| `empty-state.svg` | SVG 720×400 | Calm empty state | Swarm mark + one sentence; no urgency |
| `pwa-manifest.example.json` | JSON | PWA manifest example | any/maskable/apple-touch entries |

What is **not** in the kit, on purpose: a **vector** swarm symbol (does not exist; do not trace
without an operator/brand decision), fake product screenshots, generated Gemini images, and any
“64 Raptors/0 Flares/65%” art.

## 2. How to view / regenerate

```bash
# open the interactive wireframe (Chrome/Chromium)
xdg-open docs/rowser/assets/v1/prototype.html
# or serve the folder
python3 -m http.server -d docs/rowser/assets/v1 8080   # http://localhost:8080/prototype.html

# render an SVG to PNG when a PNG is needed (any tool, e.g. rsvg-convert or Chrome)
rsvg-convert -w 1200 docs/rowser/assets/v1/og-card.svg -o og-card.png
```

No build step, no dependency, no network. The prototype uses `:target` navigation and prints to
PDF as a design sheet (`@media print` shows all screens).

> **Note on composed SVGs:** `swarm-*` SVGs reference sibling PNGs (`swarm-icon-*.png`) with
> relative `href`s. Open them from this folder (or render them to PNG) so the references resolve.
> Copying an SVG alone to another location will drop the mark.

## 3. Where each asset goes

| Surface | Asset | Rule |
|---|---|---|
| README / repo docs | `wordmark-light.svg` (or dark in dark README) | Keep tagline “Enterprise browser — built in Rust” only where it is true of the engine surface; do not add product claims. |
| Docs site (`rowser.ephemeral.co`) | `hero-launch.svg`, prototype link | Label “wireframe, not product”. |
| Link preview / OG | `og-card.svg` → PNG 1200×630 | No fake numbers; pilot label allowed. |
| Social posts | `social-square.svg` | One accent, no emoji, no mascot beyond original brand files. |
| Mobile/PWA spec | `pwa-home.svg` | Placeholder ids only. |
| Handoff/2FA docs | `challenge-card.svg` | Never a real CAPTCHA image; no bypass hints. |
| App icon / favicon | `swarm-app-icon.svg`, `swarm-icon-*.png`, `swarm-favicon.svg` | Derived from the original raster; no vector original. Replace only with an operator-approved vector. |

## 4. OG / metadata snippet (static)

```html
<meta property="og:type" content="website">
<meta property="og:site_name" content="rowser">
<meta property="og:title" content="Rowser — parallel agentic browser">
<meta property="og:description" content="Rust control plane, zero-trust vault, HITL Flare. Pilot 0.0.1, in evolution.">
<meta property="og:image" content="/assets/v1/og-card.png"> <!-- render og-card.svg to PNG -->
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta name="twitter:card" content="summary_large_image">
<meta name="theme-color" content="#0F172A">
<link rel="icon" href="/brand/favicon.ico"> <!-- from original brand identity sheet; do not redraw -->
```

Hostnames are the documented ones [C]: `ephemeral.co` (org/docs), `rowser.ephemeral.co` (product
docs), `cloud.ephemeral.co` (private control plane). No new domain is invented.

## 5. Tone of voice for launch copy

- Short, imperative, no adjectives (“zero-bloat” tone [C]).
- Always: **pilot 0.0.1, in evolution, to be tested**; never GA/“production-ready”.
- Never: `//content`, “solves CAPTCHA”, “unlimited Raptors”, “64 slots”, “0 Flares”, fake latency
  or fake benchmark numbers.
- Human surface says what the person does; engine terms stay in docs, not in the UI.
- PT-BR and EN both acceptable; do not bake critical copy into images.

Example (honest):

> **Rowser** — parallel agentic browser.
> Declare the outcome; isolated Raptors work in parallel. You step in only when a challenge or a
> credential needs a human. Rust control plane · zero-trust vault · HITL Flare.
> Pilot 0.0.1 · in evolution · docs at rowser.ephemeral.co.

## 6. Brand consistency checklist

- [ ] Official palette only: `#0F172A`, `#D9531E`, `#475569`, `#94A3B8` (+ documented UI tones).
- [ ] `rowser` lowercase in marks/CLI; `Rowser` in prose [C].
- [x] **Preferred mark = multi-raptor swarm** (`brand-identity-swarm`); single raptor is
  secondary/alternative. Never redraw, recolor or invert; use the derived PNGs at native sizes.
- [ ] Mark on dark surfaces sits on a light chip (the original has a light background).
- [ ] Flat: no decorative gradients/glows in product UI (launch art may use flat rust fields).
- [ ] One accent per screen; rust limited to action/progress/active.
- [ ] No Chrome/Google/OpenCode/anomalyco marks [C].
- [ ] Contrast: accent text on light uses `#B23A0F`; `#94A3B8` never body text (2.56:1).
- [ ] Typography: system stack; no unlicensed font embedded.
- [ ] Copy declares 0.0.1 pilot; no GA, no `//content`, no fake numbers.
- [ ] No PII/secret/token/session/real handle in any asset, alt text or meta tag.
- [ ] Alt text on every SVG/OG asset; decorative images `alt=""`.
- [ ] Links resolve inside the repo (check with the link check below).

## 7. Launch readiness checklist (visual scope)

- [x] Design tokens + dark mode + reduced motion defined (`tokens.css`).
- [x] Desktop and mobile/PWA wireframes exist (prototype + SVGs).
- [x] Handoff queue, challenge card, TOTP, secretValue, Flare states specified.
- [x] Empty/loading/error/expired/offline states specified.
- [x] Accessibility rules + contrast table documented.
- [x] Launch kit (swarm app/PWA/favicon icons, lockups, OG, social, hero, empty state, challenge anatomy) versioned.
- [x] Preferred mark switched to the multi-raptor swarm (operator directive); raster limitation recorded.
- [x] No PII/secret in assets (manual scan; see report).
- [x] Honest gap labels in prototype (`[P]`, “gap”, “not available today”).
- [ ] **Operator**: approve final nav/hostname/auth/tenancy (C13) and high-impact policy (UX-03).
- [ ] **Operator**: decide whether cyan/aqua EPHEMERAL exploration influences Rowser (recommended: no for V1).
- [ ] **Product**: real screenshots only after the UI exists; replace wireframes then (never fake them).
- [ ] **Product**: real telemetry before showing any counter/progress/timer.
- [ ] **Design**: run a contrast/axe check on the rendered prototype in the pinned Chrome.
- [ ] **Design**: PT-BR/EN template review for all copy keys.

## 8. Decisions and gaps

| # | Item | State |
|---|---|---|
| 1 | EPHEMERAL org identity (cyan/Frutiger Aero) vs Rowser rust/slate | **Open** — operator. V1 Rowser keeps official palette. |
| 2 | Desktop nav scope (Vault/Metrics in V1?) | **Open** — operator (PRODUCT-VISUAL §8.6). |
| 3 | C3 “redirect all tabs” banner | **Gap** — disabled/gap-labeled until decided. |
| 4 | High-impact gate (UX-03) | **Open** — operator. |
| 5 | C11/C12/C15 numbers → telemetry or remove | **Open** — operator. |
| 6 | Hostname/auth/tenancy of UI | **Open** — C13. |
| 7 | App icon/favicon | **Derived** from the swarm raster (PNG set + SVG wrappers). A true vector needs an operator/brand decision. |
| 8 | Real screenshots | **Blocked** until UI exists; never fabricate. |
| 9 | Drive mirror of new docs/assets | **Not done** in this lane (read-only Drive use); the consolidation lane may upload with the standard rclone flow. |
| 10 | `BRAND.md`/`PRODUCT-VISUAL.md`/docs index carry the swarm preference | **Done** (D-VD2-s note in each; original `brand/` untouched). |

## 9. Files and links

- Assets: [`assets/v1/`](assets/v1) (`tokens.css`, `prototype.html`, `prototype.css`,
  `wordmark-light.svg`, `wordmark-dark.svg`, `swarm-lockup-light.svg`, `swarm-lockup-dark.svg`,
  `swarm-app-icon.svg`, `swarm-favicon.svg`, `swarm-icon-{512,192,180,32,16}.png`,
  `swarm-maskable-512.png`, `swarm-tile-dark-512.png`, `empty-state.svg`,
  `pwa-manifest.example.json`, `og-card.svg`, `social-square.svg`, `hero-launch.svg`,
  `pwa-home.svg`, `challenge-card.svg`)
- Original brand: [`../../brand/`](../../brand) (untouched) · [`BRAND.md`](BRAND.md)
- UI spec: [`V1-UI-UX.md`](V1-UI-UX.md) · Discovery: [`V1-VISUAL-DISCOVERY.md`](V1-VISUAL-DISCOVERY.md)
