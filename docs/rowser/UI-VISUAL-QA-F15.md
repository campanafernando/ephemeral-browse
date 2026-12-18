# UI visual QA — F15 static shell (local headless Chrome)

> **Scope.** Honest local visual/contract evidence for the F15 static `/ui/` product shell
> (`ui/index.html`, `ui/src/tokens.css`, `ui/src/shell.css`, `ui/src/main.ts`) as embedded in a
> pinned release binary, measured with local headless Chrome over loopback only. This note adds
> evidence; it fixes no UI. Operator gates stay open (UI/UX-03, C13, Q2/OP-5, OP-3, OP-4, OP-6,
> OP-10, OP-13, §12-6, M3, formal acceptance/GA). Railway still serves the previous shell; nothing
> was deployed. Prior state: [`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md),
> [`UI-EXT-HANDOFF-NEXT.md`](UI-EXT-HANDOFF-NEXT.md) §1/§4.
>
> **F16 integration/gate status (2026-12-18).** Committed at `002ed1a`, integrated in
> `rowser-integration` @ `dc84157` (clean). Full isolated gate @ `dc84157`: F/G1/G2/DOC/
> G2_fallback/`verify_docs`/gscan 0; G2 **1483 passed / 0 failed / 2 ignored** (139 result
> lines). The measured evidence below is unchanged by integration; the script is unchanged.
> Railway still serves the previous F13 shell (index 8,051 B, deployment `54bac4f9`);
> nothing was deployed; all operator gates remain open.

## Method

- Reusable script: `scripts/ui-visual-qa.mjs` (Node stdlib only, no new dependencies).
  Usage: `node scripts/ui-visual-qa.mjs --bin <pinned-rowser-binary> --chrome <chrome-binary> --out <artifacts-dir>`.
  The script starts an isolated relay (`serve`) on an ephemeral loopback port (refuses the live
  port), with isolated home/config/data/state/cache/browse dirs, autostart and update checks off,
  then a private-profile headless Chrome (`--disable-extensions`, host-resolver rules blocking
  everything except loopback). It stops both process groups (SIGTERM, SIGKILL fallback), removes
  the isolated root, and asserts the live relay process is still alive and no Chrome remains.
  Screenshot/result artifacts are caller-chosen outputs; they are not committed to this repo.
- Viewports: desktop 1440×900 and mobile 390×844, each in light and dark
  (`prefers-color-scheme` emulation) — four screenshots of the default `#handoff` view.
  Routes were exercised by clicking the nav links (hash router, focus to heading), with a short
  settle wait so 120 ms state transitions finish before color measurement.
- Contrast is hand-computed in the script from rendered computed styles: foreground color plus an
  effective background composited from ancestor backgrounds in-page (WCAG 2.x relative luminance;
  AA thresholds 4.5:1 normal text, 3:1 large text ≥24 px, or ≥18.66 px at weight ≥700).
  **No axe or pa11y was present in the run environment** (the script checks PATH executables and
  local packages and records the result), so this is sampled contrast evidence, **not** an axe
  crawl and **not** a full WCAG conformance claim.
- Environment pins for the recorded run: binary 10,324,272 B, sha256
  `9bb92dc988d7bd370a3f8aae8a3ddc7fa9ed5af85a6ae4e1053bc3a37d893a8b`; Chrome for Testing
  `159.0.8154.59` (CDP protocol 1.3); served `/ui/` index 8,126 B, sha256
  `9e0edbe938e769bd91a5c351d2d9623a36a6ffee4afe29ea149eff42b7d3c412` (matches the F15 pin).

## Measured results

### HTTP contract (loopback self-requests)

| Check | Measured |
|---|---|
| `GET /ui/` | 200, 8,126 B, strong quoted SHA-256 ETag equal to body hash |
| `HEAD /ui/` | 200 |
| `GET /ui` | 308 → `/ui/` |
| CSP | `default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:; connect-src 'self' ws://127.0.0.1:*; font-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'` |
| Other headers | `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `Cache-Control: no-cache`, no `Set-Cookie` |
| Relay version | runtime `rust`, version `0.4.0`, extension protocol 3/3, pid = spawned isolated pid (not the live relay) |

### Layout, overflow, navigation geometry

| Check | Desktop 1440×900 | Mobile 390×844 |
|---|---|---|
| Horizontal overflow | `scrollWidth` 1425 ≤ `innerWidth` 1440 — none | `scrollWidth` 390 ≤ `innerWidth` 390 — none (light and dark) |
| Header | sticky top strip (`position: sticky`) | static compact header |
| Nav (4 links) | flex row in header; each link 44 px tall | `position: fixed`, bottom 844 = viewport height, height 57 px (56 px links + 1 px top border), 4 columns |
| Body bottom clearance | 0 px | 72 px (nav height + safe-area term; see limitation below) |
| Safe-area | n/a | CSS `env(safe-area-inset-bottom)` present (`ui/src/shell.css:570`), computed padding-bottom measured **0 px** in headless emulation (no notch) — real-device safe-area not proven |

### Routes, intent tile, disclosure

| Route | Visible section | `aria-current` link | Focus after nav click |
|---|---|---|---|
| `#handoff` (default) | `handoff` only | `#handoff` | `h1#handoff-title` |
| `#hunts` | `hunts` only | `#hunts` | `h1#hunts-title` |
| `#vault` | `vault` only | `#vault` | `h1#vault-title` |
| `#settings` | `settings` only | `#settings` | `h1#settings-title` |

- Intent tile (`#hunts`, `ui/index.html:55-60`): heading text exactly
  `What are we running after today?`; button `→ Hunt` present, `disabled`,
  `aria-disabled="true"`, described by `hunt-action-note` ("Static preview — no intent field,
  planner, or launch in pilot 0.0.1; controls disabled.").
- Disclosure: 7 `<details>` in the document, **0 open** by default in every measured state;
  summaries are native `Technical notes` / settings entries (`ui/src/shell.css:412-430`).
- All 7 buttons in the DOM are disabled with `aria-disabled="true"` (handoff 2, hunts 2, vault 3).

### Keyboard focus and skip link

Fresh load, then trusted Tab presses (CDP `Input.dispatchKeyEvent`):

| Stop | Element | Measured style |
|---|---|---|
| 1st Tab | skip link `a[href="#main"]` "Skip to content" | revealed at top 8 px (43 px tall), `outline: 3px solid rgb(178, 58, 15)`, `:focus-visible` true |
| 2nd Tab | brand link (`#handoff`, "rowser") | same 3 px solid outline, `:focus-visible` true |
| 3rd Tab | nav link "Handoff" | same outline |
| 4th Tab | nav link "Hunts" | same outline |

Focus ring source: `ui/src/shell.css:38-41` (`:focus-visible` 3 px solid accent-text).
The skip link targets `#main` and keeps the current view (`ui/src/main.ts:15-18` lens:
skip branch focuses `main` without routing to Handoff). Disabled buttons are not tab stops.
Only the first four Tab stops were enumerated; a full keyboard walk was not measured.

### Reduced motion

With `prefers-reduced-motion: reduce` emulated: `matchMedia` reports reduce true and computed
`transitionDuration` for nav links and buttons drops from `0.12s` to `0s`
(`ui/src/shell.css:662-670`). Before emulation, nav-link transitions are
background-color/color/border-color at 0.12 s.

### Contrast (sampled, rendered colors)

13 visible-text samples per main configuration (skip-link, brand, nav current/other, pilot badge,
notice, visible h1/h2/small/button/summary, footer, preview label); 12 on Vault (no `<small>`),
10 on Settings (no `<small>`/button/preview label). Every sample in every configuration passed its
AA threshold. Representative measured ratios (desktop `#handoff`; mobile values identical except
nav rows noted):

| Sample | Light ratio (AA 4.5; h1 AA 3) | Dark ratio |
|---|---:|---:|
| skip-link | 17.85 | 13.82 |
| brand | 15.60 | 14.69 |
| nav-current | 17.85 | 13.82 (mobile dark 11.17 on composited accent wash) |
| nav-other | **6.62** (minimum, light) | 7.06 desktop / 6.64 mobile |
| pilot-badge / notice / small / summary text | 7.58 | 6.64 |
| visible h1 (large text) | 16.51 | 15.19 |
| visible h2 | 17.85 | 13.82 |
| disabled button (first visible) | 7.24 | 6.93 |
| footer | 7.01 | 7.30 |
| preview label | 7.24 | 6.93 |

Smallest measured ratio overall: 6.62:1 (light nav-other). Disabled buttons also pass 4.5
numerically in this shell, so no inactive-component exemption was needed. Text inside collapsed
`<details>` bodies was not sampled separately (closed by default); their color token is the same
secondary foreground measured at 7.58 light / 6.64 dark via notice/summary samples.

### JS-off, console/CSP, network, storage, forms

- **JS-off:** in a separate target with CDP scripting disabled
  (`Emulation.setScriptExecutionDisabled`), all four sections render (`display: block` for
  handoff/hunts/vault/settings via `@media (scripting: none)`, `ui/src/shell.css:48-52`), with
  empty-state, static-preview and intent copy present (body text 2,372 chars). The served
  `aria-current="#handoff"` default is untouched, confirming the router did not run.
- **Console/CSP:** 0 console errors, 0 page exceptions, 0 CSP violations, 0 failed requests
  across the whole run (25 same-origin requests).
- **Network:** every request was to the isolated relay's own `/ui/` and `/ui/assets/*` (index,
  CSS, JS, icon PNG); 0 outside-origin requests (host-resolver rules also block external names),
  0 WebSocket creations.
- **Storage/cookies:** `localStorage` 0, `sessionStorage` 0, `document.cookie` empty,
  IndexedDB databases `[]`, Cache Storage keys `[]`, service-worker registrations 0.
- **Forms/inline:** 0 `form/input/textarea/select`, 0 `iframe/object/embed/progress/meter`,
  0 inline scripts (1 external module script), 0 `<style>` tags, 0 `style=` attributes,
  0 event-handler attributes, 0 external `src`/`href` refs.

## Screenshots

Four PNGs kept with the run evidence (not committed): desktop-light and desktop-dark at
1440×900, mobile-light and mobile-dark at 390×844, all of the default `#handoff` view.
Visual read of the captures: light desktop shows the Chrome-like tab strip with the active
"Handoff" tab inset; dark desktop applies the dark surfaces; mobile shows the compact header
and the fixed four-column bottom nav with icons. Other routes were verified by DOM/focus
measurement, not by screenshot.

## Findings and limitations (honest)

- **No defects found in the measured scope.** No contrast sample below AA, no horizontal overflow
  at 1440×900 or 390×844, no focus-outline gaps in the enumerated stops, JS-off readable,
  zero console/CSP/network/storage violations. This is the measured set only — not a WCAG claim.
- **Not proven here:** axe/pa11y crawl (tool absent); 320 px-wide layout (the ≤360 px rules at
  `ui/src/shell.css:656-660` were not measured); real-device safe-area inset (headless computes
  `env(safe-area-inset-bottom)` as 0 px); closed-`<details>` body contrast; a full Tab walk;
  screenshots of `#hunts/#vault/#settings`; zoom/text-scaling and forced-colors modes;
  non-Chrome engines.
- **Open operator gates unchanged:** UI/UX-03, C13, Q2/OP-5, OP-3, OP-4, OP-6, OP-10, OP-13,
  §12-6, M3 and formal acceptance/GA. Data-bearing UI remains unimplemented and unauthorized.
- Re-running the script with a different pinned binary reproduces this evidence shape; numbers
  above are from the pinned F15 binary and must not be carried over to other builds unverified.
