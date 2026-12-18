# Rowser P0 static shell and extension decoupling

> **Implementation note (2026-12-17).** Dated, not canonical; records the F12 pilot P0 static
> shell at `/ui/`, the `@opencode/ui` removal and the Rust frontend exploration at integrated
> commit `a0ed51e` (code gate `a0ed51e`). **Superseded for measurements by the F13/F14
> addendum in §10** (gate @ `83fea04` 1460/0/2; F13 UI 18,348 B, index 8,051 B; Railway Mode B
> static link) **and the F15 local addendum in §11** (local UI overhaul 23,138 B, index
> 8,126 B, 66 B headroom; not deployed; Railway still serves the old 8,051 B shell). Canonical
> docs start at [`../README.md`](../README.md); see also
> [`../PRODUCT-UI-CONSOLIDATION.md`](../PRODUCT-UI-CONSOLIDATION.md) and
> [`../ACTIVE-BACKLOG.md`](../ACTIVE-BACKLOG.md).
> Product state: pilot **0.0.1**, acceptance = **operator**, **no GA**, **§12-6 open**, **M3
> open**, **Railway kept for now**, **35/36 OFF** and **46/47 ON**, protocol **v3**, no
> `//content`. Tags: **[E]** measured/verified in tree or docs · **[C]** code/test contract at
> `path:line` · **[P]** planning/proposal. No metric is invented.

## 1. Scope and non-claims

- **P0 static preview shell** served by the relay at `/ui/`: no live data, no wired actions,
  no bearer/token in the page, no cookies/storage/service worker, no remote/mobile UI.
- **Extension decoupling:** `@opencode/ui` removed from the status pages; Rowser-owned
  components/tokens and official swarm icons; MV3/manifest key/protocol v3/content script
  unchanged.
- **No engine/protocol/count change:** 35/36 OFF and 46/47 ON, protocol v3, no `//content`,
  no new service/volume/persistent bytes.
- Data-bearing UI stays blocked on operator gates Q2/OP-5, C13, UI/UX-03 and OP-6; canonical
  docs ([`../CONSOLIDATION.md`](../CONSOLIDATION.md), [`../README.md`](../README.md),
  [`../LIMITATIONS.md`](../LIMITATIONS.md), [`../V1-UI-UX.md`](../V1-UI-UX.md),
  [`../ROADMAP.md`](../ROADMAP.md), [`../V1-BACKLOG.md`](../V1-BACKLOG.md),
  [`../LAUNCH-CHECKLIST.md`](../LAUNCH-CHECKLIST.md)) now record the P0 static preview shell
  while keeping product/data UI as spec (2026-12-17 docs consolidation).
- No remote publish in F12. Rust frontend exploration is recorded in the session report, not
  as an engine or UI rewrite.

## 2. What exists now (measured)

- **Relay `/ui/`** (`rust/crates/browse-relay/src/ui.rs`, `build.rs`, `ui-fallback/index.html`,
  `tests/ui.rs`, branch in `src/serve.rs` after Fetch-Site and before Bearer): tokenless
  GET/HEAD static branch using the raw path; `/ui` `308` → `/ui/`; `/ui/` and `/ui/index.html`
  index (`no-cache`, strong ETag); exact-match embedded table for `/ui/assets/*`
  (`public, max-age=31536000, immutable`, fixed MIME); misses → existing JSON 404 (no SPA
  fallback); non-GET/HEAD falls through to Bearer. Existing `/`, `/version`, API and remote
  peer behavior unchanged; `/ui/*` requests do not allocate the `/version` compatibility JSON.
- **Deterministic embed:** `browse-relay/build.rs` walks `ui-dist/` when `ui-dist/index.html`
  exists, else committed `ui-fallback/index.html` (`data-ui-fallback="1"`) with a
  `cargo:warning` (cargo-only builds never fail); sorted table, no timestamps, allowlisted
  `.html .js .css .png .svg .json .webmanifest`, skips `ui-build.json`, panics on `.map`,
  `relay-pairing.json`, hidden paths or stray extensions; strong ETag = quoted SHA-256 hex
  computed from bytes; `Bytes::from_static` zero-copy body and static header values.
- **Shell source:** `ui/` (`index.html`, `src/main.ts`, `src/shell.css`, byte copy of
  `docs/rowser/assets/v1/tokens.css`, official `swarm-icon-16.png` + `swarm-icon-32.png`),
  `vite.ui.config.ts` (Vite 8, base `/ui/`, hashed assets, no sourcemaps, emits
  `ui-build.json`), root script `bun run build:ui`.
- **IA:** four destinations `Handoff` (default), `Hunts`, `Vault`, `Settings`; hash routes only
  (`#handoff`, `#hunts`, `#vault`, `#settings`, unknown → Handoff); desktop slim sidebar,
  mobile bottom nav ≤720 px, 44 px targets, skip link, focus to active heading, empty
  `role=status aria-live=polite aria-atomic=true` region, dark/light tokens, reduced motion,
  `[hidden]{display:none!important}` plus `@media (scripting: none)` readability.
- **Honest previews/copy:** calm default `Nothing waiting for you.`; each work view has a
  visible `Example only — static, not live` preview section with disabled controls and visible
  reasons; fictional `vault://browser/example/*` refs; `[hidden: N characters]` only as the
  documented result placeholder; B10 as capture veto, not pixel redaction; OTP parked; profile
  copy not wired; no fake metrics/counts/timers; doctor/installer copy matches `rowser doctor`
  and existing `rowser install` (Mode 1/2/Native Messaging are brainstorm ideas only, not
  adopted).
- **Extension:** `@opencode/ui` removed from `package.json`/`bun.lock`; Rowser-owned
  `src/status/components/` and `src/status/tokens.css`; CSS `--v2-*` vars replaced by Rowser
  tokens; `public/icons/swarm-{16,32,192}.png` are byte-identical official swarm assets
  (manifest icons 16/32/192, notification icons, status Brand); old generic icons removed.
  `cli/src/fs-durability.ts` no longer imports `effect` for a string check, so root-only
  `bun install` + typecheck do not need `cli/node_modules`.
- **Build/release/CI:** `scripts/release-check.ts` validates `ui-dist` (version, raw budget,
  no `.map`/pairing, every index-referenced asset listed/on disk, no fallback placeholder) via
  `scripts/ui-budget.ts`; `.github/workflows/{ci,release,perf}.yml` run `build:ui` in the
  required order; `rust/script/release.sh` header and `RELEASING.md` note the order; `.gitignore`
  ignores `ui-dist/`.

## 3. Relay `/ui/` contract, headers and CSP

Route/auth branch: loopback peer → Host → Fetch-Site → `/ui` static branch (tokenless bytes)
before Bearer; `POST /ui*` continues to the Bearer gate (401 without token, existing JSON 404
with token). Every UI-branch response (200/304/308/404) carries the exact CSP:

```text
default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:; connect-src 'self' ws://127.0.0.1:*; font-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'
```

plus `X-Content-Type-Options: nosniff` and `Referrer-Policy: no-referrer`; no `Set-Cookie`,
no `Content-Encoding`, no `Vary`; `If-None-Match` weak/quote-aware/`*`/multiple headers →
304; HEAD returns the same body type as GET and lets hyper emit `Content-Length`; misses reuse
the JSON not-found envelope (`no-store`). The bearer token never enters HTML/JS/URL/cookie;
static bytes grant no API access.

## 4. Measured budget

From `rust/crates/browse-relay/ui-dist/ui-build.json` (F12 final build, commit `a0ed51e`,
historical; F13 baseline in §10 is 18,348 B total / index 8,051 B; F15 local build in §11 is
23,138 B total / index 8,126 B, not deployed):

| Metric | Measured | Proposed ceiling [P] |
|---|---:|---:|
| index | 8,163 B | ≤8 KiB |
| CSS | 7,474 B | ≤32 KiB |
| JS | 473 B | ≤200 KiB |
| icons (2 PNG) | 2,290 B | ≤16 KiB |
| total raw | **18,400 B** | ≤256 KiB |

Budget is a proposal (OP-3 unsigned); `release-check.ts` asserts the ceilings; an index
growth needs a trim or an operator ratchet (29 B headroom in F12; 141 B in the F13 baseline;
66 B in the F15 local build). `binary-size.ts --update` remains
unseeded locally because `zig`/`cargo-zigbuild` are absent; CI seeds the real `linux-x64`
target (no host build is labeled `linux-x64`).

## 5. Extension decoupling and bundle numbers

- `@opencode/ui` (measured `node_modules` 8,717,743 B / 1,762 files before removal) removed;
  `@opencode/util` and its heavy transitive graph drop out of `bun.lock` (483 lines removed;
  206 lock entries; 153 packages remain).
- Rowser-owned components: `src/status/components/{button,field,switch,select,menu,tooltip,toast,icons}.tsx`
  + `components.css`; tokens `src/status/tokens.css` (official palette, dark semantic
  overrides `#75E0A7/#FEC84B/#FDA29B`, light `#B23A0F` / dark `#F08A5D` focus ring 3px + 2px
  offset, 44px targets, reduced motion, system fonts, flat surfaces).
- Extension `dist/` raw: **536,248 B → 319,236 B (-217,012 B, -40.5%)**; release zip:
  **157,349 B → 129,201 B (-17.9%)**; solid-js + `@kobalte/core` (Tabs/DropdownMenu/Switch
  tree-shaken) + Vite 8 retained; content script untouched; manifest key/permissions/version
  unchanged.
- A11y wiring: Kobalte switch/menu, native select, focusable tooltip trigger with
  `aria-describedby`, toast `role=status` polite, labelled fields/rows, live copy feedback.

## 6. Checks and gate evidence

Run in an isolated worktree @ `a0ed51e` (gate logs kept outside the repo); no parallel
Chrome; relay `:19988` pid 558 untouched.

- **Rust (F12 @ `a0ed51e`, historical; F13 rerun in §10):** F 0 / G1 0 / G2 0 / DOC 0 —
  **1449 passed / 0 failed / 2 ignored** (137 `test result:` lines; +10 tests vs `9f14af6`
  baseline; ignored unchanged:
  `screencast::tests::measure_base64_decode`, `tests::memory_after_big_results`); DOC 14
  pre-existing real warnings, no new warnings from `ui.rs`/`build.rs`; counts 35/36 OFF +
  46/47 ON and protocol v3 verified by the existing `mcp_protocol` test; fallback-only targeted
  run (`ui-dist` absent) passed **10/10** tests.
- **TypeScript/bun:** `bun install --frozen-lockfile`, `bun run typecheck`, `bun run build`,
  `bun run build:ui`, `bun test test/ui-shell.test.ts test/status-brand.test.ts` (36 pass),
  `bun run release:check` (UI shell 18,400 B; zip/tarball checks pass), `scripts/folder-shape.sh`
  (0 errors) — PASS. `bun test ./test`: 233 pass / 8 fail, all pre-existing at baseline
  (`file-size.test.ts` repo ceiling: 10 existing Rust errors; 7 `publish-cws` tests need `jq`,
  absent in this environment); no new failures from F12 files.
- **Scans:** `git diff 9b14860..HEAD` added lines have no secret/PII, no new `unsafe` outside
  `rowser-ffi`, no new `unwrap`/`expect`/`todo!`/`unimplemented!`/`#[allow]` in production
  (test-only where present), no unbounded channel, no new library beyond `@opencode/ui`
  removal; no fake metrics/`//content`/GA in served copy; `verify_docs` lists empty.
- **Hygiene:** Chrome 0 before/after; `pgrep chrome` 0; relay pid 558 alive; release/backups
  untouched; operator-authorized repo publish fast-forward 2026-12-17 (workflows unpublished; no live service deploy).

## 7. Open operator gates and parked features

- **Open gates:** UI/UX-03 (high-impact policy), C13 (hostname/auth/tenancy; remote/mobile),
  Q2/OP-5 (data access without bearer token in page), OP-6 (out-of-band token delivery),
  OP-7 OTP wiring, OP-8 vault hygiene (`browser/github/totp_secret` recovery code),
  OP-9 replay/registry defaults, OP-10 copy/nav/i18n/screenshot policy/C11–C15,
  OP-11 Railway, OP-12 release gate/binary baseline, OP-13 protocol gaps; OP-3 stack/budget
  sign-off; OP-4 vector brand asset; §12-6; M3; formal operator acceptance.
- **Parked / not implemented:** data-bearing queue/Flare viewer, OTP auto-fill
  (`resolve_before_flare` unwired; real mailbox = human handoff), profile copy (crate-only),
  capability enforcement default OFF, durable replay opt-in crate-only (relay factor replay
  in memory), remote/mobile/PWA, lightweight installer/managed runtime (Mode 1/2/Native
  Messaging are ideas only), real screenshots. The F15 local UI overhaul (§11) preserves
  these gates and does not deploy anything.
- **Rust frontend exploration (read-only, 10 lanes):** keep static P0 embedded in the relay and
  Solid extension pages; reject WASM/SSR runtime/native shell/new crates now; when data gates
  open, derive the read-only queue/resource projection in-process in the relay (existing
  `LeaseView` fields, no engine field), Phase 1 visible-only polling ≥5s `no-store` with a
  scoped short-lived read-only session; SSE/WS and SSR only with a measured trigger + bench +
  ADR; WASM requires a CSP gate; native viewer only with a measured client bottleneck.

## 8. Anti-claims

No GA/general release · no `//content` · no production CEF engine · no live data or actions
in the P0 page · no bearer token in page/DOM/URL/storage/cookie · no remote/mobile UI · no OTP
auto-fill (parked; real mailbox = handoff) · no profile copy · no CEF AX support · no M3
pass · no §12-6 closure · no Railway migration/cancel · no fake counters/bars/timers/
percentages · no CAPTCHA solver · no secret value/seed/code/token ever in DOM/URL/storage/
log/UI · no operator acceptance.

## 9. Evidence index

[`../README.md`](../README.md) · [`../LIMITATIONS.md`](../LIMITATIONS.md) ·
[`../V1-UI-UX.md`](../V1-UI-UX.md) · [`../BRAND.md`](../BRAND.md) ·
[`../HUMAN-CONTROL.md`](../HUMAN-CONTROL.md) · [`../SECURITY.md`](../SECURITY.md) ·
[`../OTP.md`](../OTP.md) · [`../QUICKSTART.md`](../QUICKSTART.md) ·
[`../V1-BACKLOG.md`](../V1-BACKLOG.md) · [`../V1-VISUAL-DISCOVERY.md`](../V1-VISUAL-DISCOVERY.md) ·
[`../V1-LAUNCH-VISUAL.md`](../V1-LAUNCH-VISUAL.md) ·
[`../assets/v1/tokens.css`](../assets/v1/tokens.css) ·
[`FRONTEND-MINIMAL-TOUCH.md`](FRONTEND-MINIMAL-TOUCH.md) ·
[`EXTENSION-HANDOFF-RESOURCES.md`](EXTENSION-HANDOFF-RESOURCES.md) ·
[`../PRODUCT-UI-CONSOLIDATION.md`](../PRODUCT-UI-CONSOLIDATION.md) ·
[`../ACTIVE-BACKLOG.md`](../ACTIVE-BACKLOG.md) ·
[`README.md`](README.md). Code anchors: `rust/crates/browse-relay/src/{ui,serve}.rs`,
`rust/crates/browse-relay/build.rs`, `rust/crates/browse-relay/ui-fallback/index.html`,
`ui/index.html`, `ui/src/main.ts`, `ui/src/shell.css`, `vite.ui.config.ts`,
`scripts/ui-budget.ts`, `scripts/release-check.ts`, `src/status/components/`,
`src/status/tokens.css`, `test/ui-shell.test.ts`, `test/status-brand.test.ts`.

## 10. F13/F14 addendum (2026-12-17; historical gate baseline; still Railway-served shell)

> F15 local UI verification supersedes these numbers for local builds; it is recorded in
> §11 and is **not deployed**. The F13 gate remains the last full isolated gate.

- **Integration/gate (at the F13/F14 point):** `rowser-integration` @ **`074edf0`** clean;
  code gate **@ `83fea04`**:
  F 0 / G1 0 / DOC 0 / G2 fallback 0 / `verify_docs` 0 / gscan 0; G2 clean rerun **1460 passed
  / 0 failed / 2 ignored** (138 result lines; original run hit a `hunt_kill_supervisor` flake
  and the rerun was green; same two pre-existing ignored). TS: typecheck/build/build:ui/UI
  tests **44 pass**/release:check/folder-shape 0; `bun test ./test` **241 pass / 8 fail**
  pre-existing (7 `publish-cws` need `jq`; 1 `file-size` ceiling for 10 existing Rust errors).
- **Fresh `ui-dist` budget:** index **8,051 B** (141 B headroom under 8 KiB), total **18,348 B**
  (CSS 7,474; JS 533; icons 2,290). ui-index sha256 `d788bb98…fb91047`; pinned binary
  10,320,176 B sha256 `e5e88e24…e6ce64`. F12 numbers in §4/§6 (18,400 B / 8,163 B / 29 B /
  1449) are historical at `a0ed51e`.
- **Railway Mode B static web link (operator-authorized, only `/ui/`):** existing service
  `opencode-thin-api`, deployment **`54bac4f9-e7b1-484d-9669-3636c76dd783` SUCCESS**, **0 new
  services/volumes**, link https://opencode-thin-api-production.up.railway.app/ui/ (temp-copy
  deploy; original `ephemeral-opencode` repo untouched). Edge requires `Cache-Control:
  no-transform` (Hikari otherwise gzips, weakens ETag and adds `Vary`) — documented deviation
  from local exact strings; public `smoke_ui.py --url` 438/469. Controlled public stress
  (cap ≤16 workers): **7,548 req, 0 errors**, RPS 142.8/467/652/625, p99 25.92/28.62/58.30/
  94.63 ms, CPU ≤0.006, mem ~0.065 GB, `/health` 200, service SUCCESS. PWA manifest/SW not
  enabled; APK deferred to isolated research.
- **Local real E2E (`v-e2e-real`):** **PASS 27/27** (Part 1 UI 15, Part 2 real automations 12;
  Chrome CfT headless local + extension + isolated relay + MCP OpenCode-like plain 45 /
  claude-code concurrent; local stress and universal harness PASS; remote browser loopback
  **BLOCKED**).
- **Unchanged:** all operator gates remain open; data-bearing UI/PWA not implemented; UI
  consolidation is local-only awaiting a separate operator-authorized deploy; no
  market/benchmark claims. F13/F14 notes start at [`../CONSOLIDATION.md`](../CONSOLIDATION.md)
  §2.1 and [`../RAILWAY-PREP.md`](../RAILWAY-PREP.md).

## 11. F15 local addendum (2026-12-18; local only, not deployed)

- **Integration:** `rowser-integration` @ **`0ed147d`** clean; local commits `339a127` (UI
  overhaul) + `0ed147d` (docs) on `074edf0`; code gate remains `83fea04`; no push/deploy.
- **Local UI overhaul (static P0 contract preserved):** product-style static shell —
  desktop browser-like tabs, mobile fixed bottom nav ≤720 px, static intent tile
  `What are we running after today?` + disabled `→ Hunt`, progressive `<details>/<summary>`
  cards, single English copy, light/dark tokens; routes
  `#handoff/#hunts/#vault/#settings` preserved; no forms/inputs/network/storage/token/
  data-bearing/PWA/deps (detail: [`../PRODUCT-UI-CONSOLIDATION.md`](../PRODUCT-UI-CONSOLIDATION.md)).
- **Measured bytes (`bun run build:ui`):** index **8,126 B** sha256
  `9e0edbe938e769bd91a5c351d2d9623a36a6ffee4afe29ea149eff42b7d3c412` (66 B headroom under
  8,192 B); CSS **12,189 B**; JS **533 B**; icons **2,290 B**; total **23,138 B** raw
  (budget 262,144 B); `ui-build.json` 0.4.0 / totalBytes 23138. Local release binary
  **10,324,272 B** sha256
  `9bb92dc988d7bd370a3f8aae8a3ddc7fa9ed5af85a6ae4e1053bc3a37d893a8b`.
- **Checks (local):** Rust G2 full **1460 passed / 0 failed / 2 ignored** (138 result lines);
  TS `typecheck`/`build:ui`/`release:check` (`UI shell 23138 B (index 8126, css 12189, js
  533, icons 2290; budget 262144)`)/`folder-shape` exit 0; UI tests **44 pass / 0 fail** (453
  expectations); tracked tree clean. Not a full isolated F/G1/DOC/`verify_docs`/gscan gate
  rerun; not operator acceptance.
- **Local stress PASS:** smoke **344/344**; ramp 1/4/8/16 × 3 s **303,380 req**, 0
  errors/mismatches/timeouts (RPS 14,987.4 / 26,603 / 30,252.1 / 29,296.7; p99 0.332 /
  0.704 / 1.007 / 1.885 ms; RSS 9,416→11,380 kB; fds/threads/pids flat); ws-burst
  **100/100**, 0 errors/timeouts/unexpected (bytes 273,640); soak 30 s @100 **3,000/3,000**,
  0 errors, p99 **2.044 ms**, RSS 13,228 kB slope 0, flatness true, SIGTERM exited true
  201 ms, zombies_after 0; final checks pid 558 alive, Chrome 0, relay/port gone, expected
  files only, token mode 0600, unchanged config. A pre-existing external zombie PID was
  exempted in a temporary harness copy only (own/new zombies still fail-closed).
- **Local E2E (headless Chrome 159): 24 PASS / 3 FAIL** — 24 functional PASS (Part 1 14/14
  + Part 2 10/10; pins/served bytes/headers/CSP/304/HEAD/308/404/405/network/storage/forms/
  views/skip-link/viewports/JS-off and MCP/extension/fixture checks PASS); the 3 failures
  are solely pre-existing external zombie assertions (`cleanup_hygiene` Part 1,
  `preconditions_pins_isolation` and `cleanup_hygiene` Part 2) from zombie processes that
  were children of the live `railway mcp local` process, not lane-owned; Chrome/relay/
  fixture/MCP cleanup ok.
- **Railway/gates:** Railway still serves the old P0 shell (index 8,051 B; deployment
  `54bac4f9-e7b1-484d-9669-3636c76dd783` SUCCESS); no new deploy/push; PWA manifest/SW/
  data-bearing UI not implemented; APK deferred; all operator gates remain open. Active
  workstreams map: [`../ACTIVE-BACKLOG.md`](../ACTIVE-BACKLOG.md).
