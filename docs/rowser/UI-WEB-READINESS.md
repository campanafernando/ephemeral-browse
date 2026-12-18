# UI / web readiness — P0 static shell hardening

> **Implementation note (2026-12-17).** Dated record of Wave E lane
> `e2-ui-web-hardening` on worktree branch `f13-e2-ui-web-hardening` based on integration
> `e14f51b`. Product state remains pilot **0.0.1**, acceptance = **operator**, no GA, **§12-6**
> and **M3** open, 35/36 OFF, 46/47 ON, protocol **v3**, no `//content`. No public deployment
> proof is claimed. Canonical docs start at [`README.md`](README.md).

## 1. Scope and non-claims

- **Hardened:** the existing tokenless P0 static shell served at `/ui/` (skip-link routing, HTML
  inter-tag minification, validator/embed parity with fail-closed symlink rejection, one
  defense-in-depth header, focused relay contract tests).
- **Unchanged:** route/auth order and locality gates (loopback peer, Host, Fetch-Site, then UI
  branch, non-GET/HEAD falls to Bearer), exact CSP string, cache policy, ETag/304 semantics,
  embedded table/fallback mechanism, static copy and layout, budget ceilings.
- **Not implemented:** data-bearing UI, live API/WS/network calls, bearer token in the page,
  cookies/storage, service worker, PWA/web manifest, mobile install, remote access/TLS/auth/
  tenancy. No browser was launched for this lane; no screenshots or runtime public smoke exist.
- **No new dependencies/crates**, no new `unsafe`, no new production `unwrap`/`expect`/`#[allow]`.

## 2. Measured `/ui/` contract

- Routes: `/ui` GET/HEAD → 308 `Location: /ui/`; `/ui/` and `/ui/index.html` → embedded index
  (`no-cache`, strong quoted SHA-256 ETag); `/ui/assets/*` exact-match table (`public,
  max-age=31536000, immutable`); misses → existing JSON 404 (`no-store`, no SPA fallback);
  query strings do not change the route key; non-GET/HEAD falls through to the Bearer gate
  (401 without token, 404 JSON with token).
- Response headers on every UI-branch response (200/304/308/404, GET and HEAD): exact CSP
  (`default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:; connect-src
  'self' ws://127.0.0.1:*; font-src 'none'; object-src 'none'; base-uri 'none'; form-action
  'none'; frame-ancestors 'none'`), `X-Content-Type-Options: nosniff`,
  `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY`; no `Set-Cookie` or
  `Content-Encoding`.
- Conditional/HEAD: weak/quoted-comma/`*`/multiple `If-None-Match` lines → 304 with
  `cache-control`/`etag`/security headers, no `content-type`/`content-length`; HEAD matches GET
  headers and content-length; HEAD+304 matches GET 304.
- 308 remains as-is for caching: no explicit `cache-control`/`etag` (covered by test so a policy
  change is deliberate). Pre-UI Host/Fetch-Site/starting/stopping JSON 403/503 responses keep
  their existing JSON headers; adding UI security headers there was not in this lane's scope
  and remains a residual (see §6).
- Embed (`rust/crates/browse-relay/build.rs`): deterministic sorted SHA-256 table; source map,
  `relay-pairing.json` (case-insensitive), hidden path, non-allowlisted extension and now
  **symlinks** (including a symlinked `ui-dist` root) fail closed before any bytes are embedded.
  Fallback `ui-fallback/index.html` still embeds with its build warning when `ui-dist` is
  absent.

## 3. What was fixed

1. **Skip-link/router bug** (`ui/src/main.ts:15`, `ui/index.html:12`): `#main` is checked
   before view routing; it keeps the current view and focuses `main#main` with
   `preventScroll: true` instead of falling back to Handoff and focusing `handoff-title`.
   Initial and hashchange `#main` are safe; unknown hashes still map to Handoff as before.
   Only `hidden`, `aria-current` and focus are touched; no API/storage/network/timer.
2. **HTML minify plugin order** (`vite.ui.config.ts:41`): `uiHtmlMinify` is now an `enforce:
   "post"` plugin so its `generateBundle` runs after `vite:build-html` emits the final HTML
   asset. Built `ui-dist/index.html` is collapsed (`>\s+<` removed, no newlines) and
   `ui-build.json` bytes/evidence are computed after minification.
3. **Validator/embed parity** (`scripts/ui-budget.ts:82`, `rust/crates/browse-relay/build.rs:96`):
   `uiProblems` rejects hidden path components and `relay-pairing.json` case-insensitively;
   `uiDirFiles`/`uiProblems` flag symlinks; `build.rs` walk and `check` return errors and reject
   symlinks via `symlink_metadata` (fail closed). Budgets and existing exported helpers stay
   compatible; `release-check.ts` was not edited.
4. **Defense-in-depth header** (`rust/crates/browse-relay/src/ui.rs:102`): added
   `X-Frame-Options: DENY` alongside the exact CSP `frame-ancestors 'none'`.
5. **Focused contract tests** (`rust/crates/browse-relay/tests/ui.rs`): asset 304 headers,
   HEAD/HEAD+304, `/ui/?query` and `/ui?query` behavior, extra verbs (PUT/PATCH/DELETE/OPTIONS)
   through the Bearer gate, 308 security/Location/cache policy, 404 and HEAD 404 headers,
   `X-Frame-Options` in the shared security assertion, plus build-script unit tests (hidden
   paths, pairing case, temp symlink walk).

## 4. Measured budget before/after

`bun run build:ui` evidence (`rust/crates/browse-relay/ui-dist/ui-build.json`):

| Metric | F12 before | This lane | Delta |
|---|---:|---:|---:|
| index | 8,163 B | **8,051 B** | −112 B |
| CSS | 7,474 B | 7,474 B | 0 |
| JS | 473 B | 533 B | +60 B |
| icons (2 PNG) | 2,290 B | 2,290 B | 0 |
| total raw | 18,400 B | **18,348 B** | −52 B |
| index headroom to 8 KiB | 29 B | **141 B** | +112 B |

Budget ceilings remain the proposed OP-3 values (`index ≤ 8 KiB`, `css ≤ 32 KiB`,
`js ≤ 200 KiB`, `icons ≤ 16 KiB`, `total ≤ 256 KiB`); OP-3 is still unsigned operator work.
The built index has 0 inter-tag whitespace runs and 0 newlines; `ui-build.json` lists 8,051 B
for `index.html` and 18,348 B total.

## 5. Checks run (worktree, no browser, no live relay)

- `bun run typecheck` — exit 0.
- `bun run build:ui` — exit 0; output above (index 8.05 kB gzip 3.06 kB; css 7.47 kB; js 0.53 kB;
  icons 0.60/1.68 kB).
- `bun test test/ui-shell.test.ts test/ui-web-readiness.test.ts` — 36 pass / 0 fail (352
  expectations), including built-output minification/evidence assertions and fake-DOM router
  behavior.
- `bun test ./test test/ui-shell.test.ts test/ui-web-readiness.test.ts` — 241 pass / 8 fail,
  all 8 pre-existing at baseline (7 `publish-cws` tests need absent `jq`; 1
  `file-size.test.ts` ceiling reflecting existing Rust errors); no new failure from this lane.
- `bun run release:check` — exit 0; version 0.4.0 agrees; `✓ UI shell 18348 B (index 8051,
  css 7474, js 533, icons 2290; budget 262144)`; extension zip and npm tarball checks pass.
- Rust (from `rust/`): `CARGO_TARGET_DIR=<workdir>/f13-e2-target CARGO_BUILD_JOBS=2
  PATH=$HOME/.cargo/bin:$PATH cargo test -p browse-relay --test ui --locked` — **13 passed / 0
  failed**, built `ui-dist` embed; same command with `ui-dist` temporarily moved aside (fallback
  embed) — **13 passed / 0 failed**. No Chrome used; relay `:19988` pid 558 untouched.

## 6. Residuals and operator gates

- **Operator-gated, not changed:** C13 (hostname/auth/tenancy, remote/mobile/PWA/TLS), Q2/OP-5
  (data access without Bearer in the page), OP-6 (out-of-band token delivery), UI/UX-03
  (high-impact policy), OP-3 (budget sign-off), OP-4 (vector/high-res brand assets), OP-10
  (copy/nav/i18n/screenshot policy), OP-13 (protocol gaps), OP-11 Railway cost/mutations, and
  any public/staging deployment or live relay/browser-profile mutation.
- **PWA/service worker:** not feasible in P0 under the current CSP/no-persistence/data-gate
  contract (see [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md)
  §PWA and [`research/FRONTEND-MINIMAL-TOUCH.md`](research/FRONTEND-MINIMAL-TOUCH.md)); not
  added. No manifest, SW, Cache Storage, localStorage/sessionStorage/IndexedDB or cookies.
- **Not proven here:** browser/CSP console/network zero-request run, keyboard/viewport/dark/
  reduced-motion screenshots, contrast/axe, public HTTPS ingress smoke, real release-binary
  smoke. Deferred to the dedicated E2E/stress wave and operator-approved staging window.
- **Pre-UI JSON responses** (Host/Fetch-Site 403, relay starting/stopping 503) do not carry the
  UI security headers (unchanged; `serve.rs` not owned by this lane). 308 cache policy remains
  as-is. Workflow ordering of built-shell tests before `build:ui` is unchanged (workflows not
  owned here and remain unpublished).
- No data-bearing UI, no executable live data, no deployment proof, no metric invented.
