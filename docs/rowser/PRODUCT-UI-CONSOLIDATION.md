# Product UI consolidation — static P0 shell visual overhaul

> **Implementation note (2026-12-18).** Lane `lane-ui-overhaul` on worktree branch
> `f15-ui-overhaul`, baseline integration `074edf0` (F13 code gate `83fea04`). Product state:
> pilot **0.0.1**, acceptance = **operator**, no GA, **§12-6** and **M3** open, 35/36 OFF,
> 46/47 ON, protocol **v3**, no `//content`. Canonical docs start at
> [`README.md`](README.md); this note records a visual overhaul of the existing static `/ui/`
> shell under the same P0 contract. Railway still serves the previous UI; nothing was deployed.
>
> **F16 integrated status (2026-12-18).** Integrated in `rowser-integration` @ **`dc84157`**
> (clean; 5 local commits on `0ed147d`: `a22369e`, `bb95108`, `08f3813`, `002ed1a`, `dc84157`;
> F15 UI commit `339a127`; no push/deploy). Full isolated gate @ `dc84157`: F/G1/G2/DOC/
> G2_fallback/`verify_docs`/gscan 0; G2 **1483 passed / 0 failed / 2 ignored** (139 result
> lines); debug build 0; isolated `check_adapters_local.py` 0. Local verification now includes
> the F15 local stress and local headless E2E (below, §5) and the F16 local headless visual QA
> in [`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md) (`scripts/ui-visual-qa.mjs`, PASS 0
> failures, sampled contrast min 6.62 light / 6.64 dark, zero external network/storage/forms;
> axe absent/no WCAG claim). Railway still serves the previous F13 shell (index **8,051 B**,
> total 18,348 B; deployment `54bac4f9-e7b1-484d-9669-3636c76dd783` SUCCESS); this F15 local
> UI (index **8,126 B** / total **23,138 B**, 66 B headroom) is **not deployed**; all operator
> gates remain open and no public smoke/acceptance is claimed.

## 1. Baseline and directive reconciliation

- **Baseline:** `/ui/` is the tokenless P0 static preview shell embedded in the relay
  (`rust/crates/browse-relay/ui-dist`, built by `vite.ui.config.ts`). It has four hash routes
  (`#handoff` default, `#hunts`, `#vault`, `#settings`), no live data, no forms/inputs, no
  wired actions, no bearer token in the page, no cookies/storage/service worker, and exact
  relay headers/CSP/ETag rules documented in
  [`UI-WEB-READINESS.md`](UI-WEB-READINESS.md) and
  [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md).
- **Reconciled with the operator directive:** the product mockups
  ([`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md), [`V1-UI-UX.md`](V1-UI-UX.md)) are design intent,
  not shipped data-bearing UI. The directive's intent launch, swarm rows, packs/vault/settings,
  Chrome-like desktop tabs and mobile bottom nav were applied only as static,
  non-interactive presentation; where the directive and P0 contract disagreed, P0 security and
  gate rules won.
- **Rejected from the directive/mockups:** live intent input/form, active API calls, metrics or
  counters (`64 slots`, `65%`, `4 Raptors`, `0 Flares`, timers, `Online`/`Ready` states),
  real task/customer names, real vault refs (`vault://airline/...`), `//content`, mixed
  Portuguese/English copy, a fifth `Metrics` destination with no data, PWA manifest/service
  worker/icons, high-resolution/vector brand redraws, new dependencies or frameworks.
- **Kept existing architecture:** route IDs and deep-link behavior, skip-link router, official
  raster icons (`swarm-icon-16.png`, `swarm-icon-32.png`) as byte copies, relay Rust/embed/
  header code, `ui-fallback/index.html`, `scripts/ui-budget.ts`, `scripts/release-check.ts`,
  and canonical docs (not edited here).

## 2. Implemented visual and IA summary

- **Design tokens** (`ui/src/tokens.css`): official BRAND palette (`#0F172A`, `#D9531E`,
  `#475569`, `#94A3B8`) plus documented neutral light surfaces, a subtle accent wash and
  AA-safe accent text (`#B23A0F` light, `#F08A5D` dark), system font stack only, spacing/
  radius/shadow/motion/target tokens. `color-scheme: light dark`, `prefers-color-scheme: dark`
  surfaces and `prefers-reduced-motion` are honored; no remote fonts/resources.
- **Desktop:** browser-like top strip with brand mark and the four existing destinations as
  tabs (`header nav a[aria-current="page"]` gets a distinct surface, top radius and rust inset
  indicator). No fake tab close/plus controls. Calm pilot badge on the right.
- **Mobile (`≤720 px`):** fixed four-column bottom navigation with 56 px targets, safe-area
  inset padding, no horizontal overflow assumptions at 320–390 px (fluid columns, wrapping
  code, stacked command/action buttons). Brand target remains ≥44 px.
- **Handoff (`#handoff`, default):** calm `Nothing waiting for you.` empty state; existing 2FA
  approval preview card with disabled controls/reasons; technical notes (expiry metadata,
  parked OTP/`vault_totp`, blind-fill `[hidden: N characters]` count only, B10 capture veto
  and re-mask caveat) behind native `<details>/<summary>`.
- **Hunts (`#hunts`):** static intent command tile `What are we running after today?` with a
  visibly disabled `→ Hunt` button and honest static-only note; no input/textarea/form and no
  fake task names/numbers. Compact example Hunt rows (`Example only — static, not live`),
  status dots paired with text, disabled `+ New Hunt` with described reason, notes in
  `<details>`.
- **Vault (`#vault`):** masked-reference preview with the four fictional
  `vault://browser/example/*` refs, status pills, disabled actions with reasons and notes in
  `<details>`; no reveal/copy control, no real refs.
- **Settings (`#settings`):** calm cards for pilot/shell honesty; `Known limits`,
  `Open operator decisions` (UI/UX-03, C13, Q2/OP-5, OP-6, OP-7..OP-13, §12-6, M3),
  `Setup — planned scope` (CLI + MV3 extension, no Mode 1/2/managed runtime/Native Messaging
  adoption, not a shipped installer) and `Doctor` (read-only, never launches Chrome, exit
  status) behind native `<details>/<summary>`.
- **Copy:** single English language, calm product wording, all required honest claims and
  disabled-control reasons via `aria-describedby`, one empty `role=status` live region, skip
  link first, visible focus ring, 44 px minimum targets.

## 3. Kept invariants

- Exact `/ui/` relay contract untouched: routes, CSP, X-Frame-Options, nosniff, no-referrer,
  strong ETag/304/HEAD, 308, JSON 404, 405, embed allowlist and `no-transform` deploy policy
  documented in [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md)
  and [`UI-WEB-READINESS.md`](UI-WEB-READINESS.md).
- No `<script>` without `src`, no inline `<style>`, no `style=` attributes, no event handlers,
  no `data:`/`javascript:` URLs, no external URLs/fonts, no inline SVG, no forms/inputs/
  textarea/select/iframe/object/embed/progress/meter/base.
- JS remains the tiny hash router + focus management only (`ui/src/main.ts` unchanged): no
  fetch/WS/storage/cookies/SW/IDB/timers/eval/innerHTML/Date/pushState/replaceState.
- Official icon bytes unchanged (607 B and 1,683 B, byte-identical to `docs/rowser/assets/v1/`).
- Index budget unchanged (≤8,192 B; OP-3 still unsigned); no new dependencies/packages.

## 4. Measured bytes and checks

`bun run build:ui` evidence (`rust/crates/browse-relay/ui-dist/ui-build.json`):

| Metric | Baseline `074edf0` | This lane | Budget |
|---|---:|---:|---:|
| index | 8,051 B | **8,126 B** | ≤8,192 B (66 B headroom) |
| CSS | 7,474 B | **12,189 B** | ≤32,768 B |
| JS | 533 B | **533 B** | ≤204,800 B |
| icons (2 PNG) | 2,290 B | **2,290 B** | ≤16,384 B |
| total raw | 18,348 B | **23,138 B** | ≤262,144 B |

Checks run in the worktree (no browser, no live relay, no deployment):

- `bun run typecheck` — exit 0.
- `bun run build:ui` — exit 0; built index is minified (`index.html` 8,126 B, CSS 12,189 B,
  JS 533 B, icons 2,290 B, total 23,138 B).
- `bun test test/ui-shell.test.ts test/ui-web-readiness.test.ts` — **44 pass / 0 fail**
  (453 expectations), including new desktop tab strip, mobile bottom nav/safe-area, static
  intent tile, `<details>/<summary>` disclosure, English-only copy, icon byte equality and
  no-network/no-storage/no-form/no-inline/no-fake-metrics checks.
- `bun run release:check` — exit 0; `✓ UI shell 23138 B (index 8126, css 12189, js 533, icons
  2290; budget 262144)`; extension zip and npm tarball checks pass.
- `bash scripts/folder-shape.sh` — exit 0, 0 errors, 0 warnings.
- `bash scripts/file-size.sh` — 10 pre-existing errors (unchanged Rust/TS baseline files);
  no new errors from this lane's files.
- `git diff --check` — clean. Static check against
  `scripts/deploy/smoke_ui.py` required/forbidden copy/tag/token lists: 0 missing, 0 forbidden.

**Post-integration verification (F15/F16, 2026-12-18, local only):** the separate F15
verification lane measured G2 full 1460/0/2, TS 44/44 (453 expectations), local stress PASS
(smoke 344/344; ramp 303,380 req 0 errors; ws-burst 100/100; soak 3,000/3,000, p99 2.044 ms,
RSS flat, zombies_after 0; pre-existing external zombie exempted only in a temp copy) and
local headless E2E 24 PASS / 3 FAIL (3 failures = pre-existing external zombie assertions
only; functional Part 1 14/14 + Part 2 10/10). F16 added the reusable local headless visual
QA (`scripts/ui-visual-qa.mjs`, [`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md)): PASS 0
failures, sampled contrast min 6.62 light / 6.64 dark, zero external network/storage/forms,
JS-off/console/CSP/focus/overflow checks; axe/pa11y absent (no WCAG claim). Full isolated
gate @ `dc84157` is green (1483/0/2; §2.3 of [`CONSOLIDATION.md`](CONSOLIDATION.md)). No
public staging smoke and no deploy.

## 5. Non-claims and open gates

- **Not implemented:** data-bearing UI, live API/WS/network, intent planner, wired actions,
  bearer token in page, cookies/storage, PWA/manifest/service worker, mobile install, APK,
  remote access/TLS/auth/tenancy, vector/recolored brand, new frameworks/dependencies.
- **Operator gates still open:** OP-3 (budget/stack sign-off), OP-4 (vector/high-res brand),
  OP-10 (copy/nav/i18n/screenshot policy), UI/UX-03 (high-impact policy), C13
  (hostname/auth/tenancy/remote/mobile/PWA), Q2/OP-5 (data access without a bearer token in
  the page), OP-6 (out-of-band token delivery), OP-7 OTP wiring, OP-8 vault hygiene, OP-9
  replay/registry defaults, OP-11 Railway, OP-12 release gate, OP-13 protocol gaps, §12-6 and
  M3.
- **Not proven here / still open:** an axe/pa11y rendered crawl (tool absent; no WCAG
  claim), 320 px layout, full Tab walk, real-device safe-area inset, closed-`<details>` body
  contrast, zoom/forced-colors and non-Chrome engines, screenshots of all routes, public
  staging smoke, data-bearing UI, deploy. Local E2E and local stress are measured (F15
  verification 24 PASS / 3 FAIL external-zombie-only; stress PASS) and local headless visual
  QA is measured in [`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md) (PASS 0 failures, sampled
  contrast min 6.62/6.64, zero external network/storage/forms), but these are local-only
  evidence, not operator acceptance. No deployment, push, merge or redeploy; Railway remains
  the old F13 shell (index 8,051 B).
