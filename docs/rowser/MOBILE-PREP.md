# Rowser mobile V1 prep — TWA/PWA decision and scaffold plan

> **Prep note (2026-12-17).** Dated, not canonical; records the mobile V1 decision (Option A
> TWA/PWA, conditional on open operator gates), the measured tooling/asset baseline and the
> placeholder-only scaffold under [`../../mobile/`](../../mobile/README.md). Product state:
> pilot **0.0.1** (internal `0.4.0`), acceptance = **operator**, **no GA**, **§12-6 open**,
> **M3 open**, **Railway kept for now**, **35/36 OFF** and **46/47 ON**, protocol **v3**, no
> `//content`. No APK was built, signed, installed or shipped; APK remains deferred to an
> isolated research session. Dated update (2026-12-17, historical): F13 build baseline was
> **18,348 B** total / index **8,051 B** (141 B headroom), and a temporary operator-authorized
> Railway **Mode B** static P0 `/ui/` link exists (existing `opencode-thin-api`, deployment
> `54bac4f9` SUCCESS, 0 new services/volumes, `Cache-Control: no-transform` edge deviation);
> **PWA manifest/SW are still NOT enabled** and the link is not a mobile/PWA/data UI (see
> [`RAILWAY-PREP.md`](RAILWAY-PREP.md)). Dated update (2026-12-18, F15 local): local `/ui/`
> build is **23,138 B** total / index **8,126 B** (66 B headroom) with the product-style
> static overhaul; it is **not deployed** — Railway still serves the old F13-baseline shell
> (index 8,051 B). No APK/PWA work was done; all mobile gates remain open (see
> [`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md),
> [`CONSOLIDATION.md`](CONSOLIDATION.md) §2.2). Dated update (2026-12-18, F16): integration
> @ `dc84157` clean with full gate **1483 passed / 0 failed / 2 ignored** (139 result lines;
> F/G1/DOC/G2_fallback/verify_docs/gscan 0); F15 local UI bytes unchanged and still **not
> deployed**; Railway still serves the old F13-baseline shell (index 8,051 B, deployment
> `54bac4f9`); local visual QA evidence in [`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md)
> (axe absent/no WCAG claim); no mobile/PWA/APK work was done; APK deferred; all gates open.
> Canonical docs:
> [`CONSOLIDATION.md`](CONSOLIDATION.md), [`LIMITATIONS.md`](LIMITATIONS.md),
> [`V1-UI-UX.md`](V1-UI-UX.md), [`V1-LAUNCH-VISUAL.md`](V1-LAUNCH-VISUAL.md),
> [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md), [`ROADMAP.md`](ROADMAP.md).

## 1. Baseline measured (2026-12-17, read-only)

| Item | Measured state | Evidence |
|---|---|---|
| `/ui/` shell | P0 static, tokenless bytes only: no live data, no actions, no bearer/token in page, no cookies/storage/service worker, hash routes only; **F15 local** build **23,138 B** (index 8,126 B, CSS 12,189 B, JS 533 B, icons 16/32 px 2,290 B; `ui-build.json` evidence excluded; product-style static overhaul, not deployed); **F13 baseline** build 18,348 B (index 8,051 B, CSS 7,474 B, JS 533 B, icons 2,290 B) historical and still served by the temporary operator-authorized Railway Mode B static link (existing service, deployment `54bac4f9` SUCCESS, `no-transform` edge deviation); PWA manifest/SW still absent | [`../../rust/crates/browse-relay/src/ui.rs`](../../rust/crates/browse-relay/src/ui.rs), [`../../ui/src/main.ts`](../../ui/src/main.ts), [`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md), [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md), [`RAILWAY-PREP.md`](RAILWAY-PREP.md) |
| Headroom | Proposed index cap 8,192 B → **66 B** headroom on the F15 local build (F13 baseline 141 B; F12 was 29 B); total cap 256 KiB; icons cap **16,384 B**; budget is an unsigned proposal (OP-3) | [`../../scripts/ui-budget.ts`](../../scripts/ui-budget.ts), [`research/FRONTEND-MINIMAL-TOUCH.md`](research/FRONTEND-MINIMAL-TOUCH.md) |
| PWA in `/ui/` | Absent: no `<link rel="manifest">`, no web manifest/SW in `ui-dist/`; `public/manifest.json` is the **MV3 extension** manifest, not a PWA manifest; `vite.ui.config.ts` sets `publicDir: false` | [`../../ui/index.html`](../../ui/index.html), [`../../public/manifest.json`](../../public/manifest.json), [`../../vite.ui.config.ts`](../../vite.ui.config.ts) |
| Relay reachability | Loopback HTTP only; non-local peers get 404 `{}` except `/extension`; Host allowlist is `localhost`/`127.0.0.1`/`::1`/configured host; Fetch-Site limited to absent/same-origin/none; CSP `default-src 'none'`; no TLS; stream WS loopback/JPEG | [`../../rust/crates/browse-relay/src/serve.rs`](../../rust/crates/browse-relay/src/serve.rs), [`../../rust/crates/browse-relay/src/origins.rs`](../../rust/crates/browse-relay/src/origins.rs), [`SECURITY.md`](SECURITY.md) |
| Auth boundary | Bearer authorizes the full tool API (including `/shutdown` and vault tools) and must never enter HTML/JS/URL/cookie; `/ui/` is served tokenless | [`research/FRONTEND-MINIMAL-TOUCH.md`](research/FRONTEND-MINIMAL-TOUCH.md), [`../../rust/crates/browse-relay/src/serve.rs`](../../rust/crates/browse-relay/src/serve.rs) |
| Official rasters | In `docs/rowser/assets/v1/` read-only: `swarm-icon-180.png` 27,629 B, `swarm-icon-192.png` 31,104 B, `swarm-icon-512.png` 169,642 B, `swarm-maskable-512.png` 107,158 B → **335,533 B total**; all 4 individually exceed the 16,384 B icon cap; total exceeds the 256 KiB bundle cap | [`assets/v1/`](assets/v1/), validator output |
| Android toolchain | Absent on this host (no installs in this lane): no `java`, `javac`, `gradle`, `adb`, `sdkmanager`, `emulator`; no Android SDK/NDK dirs; Rust 1.99.1 only `x86_64-unknown-linux-gnu` (no Android targets); Node v22.24.0 present; `bun` not on PATH | measured in lane, `node mobile/validate.mjs` |

## 2. Decision (Option A, conditional)

**Recommended V1 target: TWA/PWA via bubblewrap — conditional on operator gates, no APK now.**
TWA/PWA reuses the existing static `/ui/` bytes as-is (no second runtime or codebase) and
updates the shell through the web deploy. Data-bearing UI remains **not implemented** and must
not be added.

| Option | Pros | Blockers today | Verdict |
|---|---|---|---|
| **A. TWA/PWA (bubblewrap)** | Reuses `/ui/` bytes; thin Chrome-engine shell; official raster icons + PWA manifest example already documented; mobile CSS/nav already present | Needs HTTPS origin + `/.well-known/assetlinks.json`; C13 hostname/auth/tenancy/TLS edge open; loopback/remote gates reject non-local; Q2/OP-5/OP-6 auth unsolved; P0 bans SW/cache/storage; icons above OP-3 cap; index **66 B** headroom (F15 local; F13 baseline 141 B); JDK/Android SDK absent; release signing gate | **Chosen target, gated** |
| **B. Tauri v2 Mobile** | Native secure storage/biometric/push possible later | New heavy crates (`tauri`/`wry`) with no trigger/bench/ADR → violates no-new-library invariant + OP-3 stack sign-off; needs Android Rust targets/SDK/NDK/JDK (all absent); still needs C13/auth; native capability requirement unproven | Reject for V1; revisit only with an operator-approved native requirement + ADR |
| **C. Capacitor/WebView** | Reuses web assets; plugin ecosystem | Adds npm + Gradle Android project + WebView divergence; JDK/Android SDK/Gradle absent; same C13/auth/data gates; no specific plugin requirement proven | Reject for V1 |

## 3. Open gates (never auto-approved)

- **C13** — hostname/auth/tenancy policy, loopback vs remote, mobile/PWA and TLS edge.
- **UI/UX-03** — high-impact UI/UX policy; **OP-3** stack/budget (F15 local build 23,138 B,
  66 B index headroom; F13 baseline 18,348 B / 141 B headroom historical); **OP-4**
  vector/brand assets (official raster derivatives only; no redraw); **OP-10**
  copy/nav/i18n; **Q2/OP-5** data access without Bearer in the page; **OP-6** OOB token
  delivery; **OP-13** protocol gaps (reconnect/offline states); **OP-11** Railway cost/deploy.
- Release signing/publishing, GitHub workflow scope, Android toolchain installs, external
  DNS/provider, device/emulator testing, acceptance/§12-6/GA/M3.

## 4. Scaffold in tree (this lane — docs/config only)

| File | Role |
|---|---|
| [`mobile/pwa/manifest.webmanifest.template.json`](../../mobile/pwa/manifest.webmanifest.template.json) | Draft PWA manifest: `id`/`start_url`/`scope` = `/ui/`, `display: standalone`, four official raster icon entries with declared sizes/purposes. **Not** copied into `ui/` — OP-3/OP-4/C13 gates and budget first. |
| [`mobile/twa/twa-manifest.template.json`](../../mobile/twa/twa-manifest.template.json) | Draft bubblewrap manifest: `host` `<C13_OPERATOR_HOST>`, `packageId` `<PACKAGE_ID>`, `startUrl` `/ui/`, icon/maskable/web-manifest URLs via placeholder host, `enableNotifications: false`, empty `shortcuts`/`features`, **no signing keys or fingerprints**. |
| [`mobile/twa/assetlinks.template.json`](../../mobile/twa/assetlinks.template.json) | Draft Digital Asset Links array: relation `delegate_permission/common.handle_all_urls`, `namespace: android_app`, placeholder package and `<RELEASE_SIGNING_SHA256_FINGERPRINT>`. **Not wired into relay routes**; to be served at `https://<C13_OPERATOR_HOST>/.well-known/assetlinks.json` by the TLS edge **after** C13 exists. |
| [`mobile/validate.mjs`](../../mobile/validate.mjs) | Pure Node stdlib validator (`node mobile/validate.mjs`, `--help`): JSON parse, placeholder-only host/package/fingerprint, no real domains/keys/tokens/PII, `/ui/` scope, official icon names/dimensions, assetlinks structure, no data-bearing keys, relay wiring guard, read-only official raster + OP-3 budget report. Exit 0 on template success, non-zero on violation. |
| [`mobile/README.md`](../../mobile/README.md) | Short index, commands and hard non-claims. |

Templates contain placeholders only. Real hostname, package id, certificate fingerprint and
signing material are operator-supplied at execution time from the secret store; never commit
them. No APK build, no Android toolchain install, no icon copy into `ui/`, no relay/route edit
happened in this lane.

## 5. First-version plan (post-gate only)

1. **Operator decisions first:** C13 (hostname/auth/tenancy/TLS edge), OP-3 (stack/budget),
   OP-4 (raster derivatives/vector), UI/UX-03, Q2/OP-5 + OP-6 + OP-13 for any live data or
   reconnect state, release signing/publish, workflow scope.
2. **PWA manifest + icons (only after OP-3/OP-4):** copy
   `mobile/pwa/manifest.webmanifest.template.json` to `ui/manifest.webmanifest` only if
   budget and CSP (`manifest-src`) are approved; icons must be official raster derivatives
   that fit the icon cap (today the 4 official rasters total 335,533 B vs 16,384 B icon cap —
   needs downscaled/optimized derivatives, not redraws); index is only 66 B under cap on
   the F15 local build (141 B on the F13 baseline), so `<link rel="manifest">`/theme meta
   requires the headroom/minify fix or an approved OP-3 ratchet. Add shell tests (manifest
   link byte-identical, no SW/storage/fetch/token).
   **No service worker** and no Cache/localStorage/sessionStorage/IndexedDB unless C13 and the
   no-persistence policy explicitly approve a measured change.
3. **HTTPS edge + Asset Links:** after C13, expose only `/ui/` and
   `/.well-known/assetlinks.json` (`application/json`) over TLS at the operator host with the
   auth/tenancy design; do not weaken relay Host/peer/Fetch-Site gates blindly. Fill
   `assetlinks.template.json` from the release signing certificate (fingerprint in secret
   store, never repo).
4. **Bubblewrap build (operator-approved toolchain install):** JDK + Android SDK + Gradle
   install is a gate; build from `twa-manifest` with placeholder fields substituted locally,
   signing via operator keystore/secret store; no keys in repo or logs. No APK publish until
   signing/release gates pass.
5. **Device/emulator smoke** on a dedicated E2E lane after deploy; record versions and
   results without secrets/PII.

## 6. Validation and test plan

**Now (static, no build/install/browser):**

```sh
node mobile/validate.mjs          # exit 0 on valid placeholder templates
node mobile/validate.mjs --help
git status --short                # owned files only
```

Measured 2026-12-17: templates parse; placeholders only; no secret/PII/data-bearing keys;
`/ui/` scope and official icon names/dimensions match; assetlinks structure valid; relay
sources contain no `assetlinks`/`.well-known` route; official rasters present with matching
PNG dimensions; icon-budget overage reported as a gated blocker (expected, not shipped).

**Later (gated, isolated worktree, never live relay `:19988`):** `bun run typecheck`,
`bun test test/ui-shell.test.ts test/status-brand.test.ts`, `bun run build:ui`,
`bun run release:check`, `cargo test -p browse-relay --test ui`; isolated relay on an
ephemeral port; then dedicated E2E lane with its own browser tab (closed at end):

- HTTPS `/ui/` in Chrome Android; installed TWA via bubblewrap; Asset Links verified (no
  browser chrome/URL bar); standalone display; hash routes (`#handoff/#hunts/#vault/#settings`)
  + back/forward + unknown hash; empty state `Nothing waiting for you.`
- Mobile widths (320/360/390/768 px): bottom nav ≤720 px, 44 px targets, safe-area, dark
  scheme, reduced motion, keyboard/skip-link, no horizontal overflow.
- No service worker/cache/storage/cookie/network requests beyond static assets; CSP and
  security headers (`X-Content-Type-Options`, `Referrer-Policy`, `Cache-Control`, ETag/304)
  observed at the edge; network loss shows an honest error/offline message (no stale queue).
- Inspect built APK/bundle and web assets for no token/secret/PII/test data and no
  data-bearing UI; operator signing checks only in the authorized lane.

## 7. Non-claims

- No APK built, signed, installed or shipped; no bubblewrap/TWA artifact exists.
- No Android toolchain, emulator or device test was run; no mobile/remote connectivity exists.
- No PWA manifest, icon set, service worker or offline cache is wired into `/ui/`; the P0
  shell remains static and tokenless, and data-bearing UI is not implemented. F15's local
  static UI overhaul changes none of this and is not deployed.
- No operator gate (C13, UI/UX-03, OP-3/OP-4, Q2/OP-5, OP-6, OP-10, OP-11, OP-13, signing,
  workflow scope, acceptance/§12-6/GA/M3) is approved or implied by this preparation.
