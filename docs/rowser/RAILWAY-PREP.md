# Rowser — Railway / staging prep (pilot 0.0.1, 2026-12-17)

> **Status (prep, 2026-12-17):** this document was written as prep only: no Railway
> mutation, deploy, restart, service/volume/domain/variable/healthcheck change, Docker run
> or public URL test was performed *in that prep lane*. P0 `/ui/` remains the static,
> tokenless preview shell; data-bearing UI is **not implemented**. Railway is kept for now
> as the dev/operator environment (operator decision 2026-12-16); product V1 is a single
> low-cost host co-located with the relay. Gates **C13** (hostname/auth/tenancy),
> **OP-11** (Railway cost/hard limit/mutations) and the public-ingress gates remain
> open and operator-owned.
>
> **Dated update (2026-12-17, operator-authorized Mode B static web deploy):** a temporary
> web link now exists for the **static P0 `/ui/` shell only**:
> **https://opencode-thin-api-production.up.railway.app/ui/** — existing service
> `opencode-thin-api` (`ephemeral`, production), deployment
> **`54bac4f9-e7b1-484d-9669-3636c76dd783` SUCCESS**, **0 new services/volumes**, original
> `ephemeral-opencode` repo untouched (deployed from a temporary copy). The relay UI contract
> holds on the edge **with `Cache-Control: no-transform`** (Railway Hikari otherwise gzips,
> weakens the ETag and adds `Vary`), a documented deviation from the local exact
> `no-cache`/`immutable` strings; public `smoke_ui.py --url` gives **438/469** for that
> suffix plus the existing `/` panel route. Controlled public stress (cap ≤16 workers):
> **7,548 req, 0 errors**, RPS 142.8/467/652/625, p99 25.92/28.62/58.30/94.63 ms, CPU ≤0.006,
> mem ~0.065 GB, `/health` 200, service SUCCESS. Local real E2E (`v-e2e-real`) PASS 27/27;
> remote browser loopback is BLOCKED (public link loads). **PWA manifest/SW are NOT
> enabled**, no data-bearing UI exists, and the **APK is deferred** to an isolated research
> session. All open gates below remain unchanged; any further Railway mutation needs
> operator approval (OP-11/C13). The prep warnings and checklist below remain applicable to
> any future promotion.
>
> **Dated addendum (2026-12-18, smoke-contract explicitness — no deploy).** The local F15 UI
> (index 8,126 B, total 23,138 B) is **not published**: Railway still serves the previous
> 8,051 B shell (deployment `54bac4f9-e7b1-484d-9669-3636c76dd783` SUCCESS, 0 new
> services/volumes). The local relay contract is unchanged and exact (`no-cache`;
> `public, max-age=31536000, immutable`). On the temporary Railway edge only, the deployed
> bridge appends `, no-transform` to both strings (`no-cache, no-transform`;
> `public, max-age=31536000, immutable, no-transform`) because Hikari otherwise gzips,
> weakens the ETag and adds `Vary`; misses stay `no-store` on both surfaces. The historical
> public smoke on the old shell was **438/469** = 30 cache-string checks (6 index incl.
> named + 304 matrix, plus 4 assets × 6) + 1 panel `/` 303. `smoke_ui.py --url` stays
> strict by default; in an operator-approved window only it may be run as
> `python3 scripts/deploy/smoke_ui.py --url https://opencode-thin-api-production.up.railway.app --edge-no-transform --allow-panel-root-303 --out <workdir>/smoke-ui-public.json`
> (exact edge strings only — reordered/extra/bare directives still fail; `/` accepted
> only as 303 ending `/login` with no version JSON). `--edge-no-transform` and
> `--allow-panel-root-303` are valid only with `--url`; `--self-test` proves the pure
> helpers offline. Reconciliation: the §4 checklist prescription to block `/` at the edge
> and the §6 allowlist row remain the prep prescription for a dedicated ingress, but on
> this shared `opencode-thin-api` service `/` is the panel's own root (303 → `/login`), so
> blocking it would break the panel — superseded for this shared service, preserved above
> as history. Likewise every 438/469 mention below is tied to the old 8,051 B
> shell/deployment `@54bac4f9`, not to F15 or any current public pass. Accepting
> `no-transform` as the public contract, OP-11 (Railway cost/mutations) and C13 remain open
> operator decisions; no new deploy, service or volume, and no public pass is claimed.

> **Dated addendum (2026-12-18, F16 status pointer — no deploy).** F16 integration is
> `rowser-integration` @ `dc84157` clean with full isolated gate 1483 passed / 0 failed /
> 2 ignored (139 result lines; F/G1/G2/DOC/G2_fallback/`verify_docs`/gscan 0); the smoke
> contract flags described above (`--edge-no-transform`, `--allow-panel-root-303`,
> `--self-test` 35/35) landed at `08f3813`. Railway still serves the previous 8,051 B shell
> (deployment `54bac4f9-e7b1-484d-9669-3636c76dd783` SUCCESS); F15 local UI (index 8,126 B,
> total 23,138 B) is not deployed; no public smoke run or public pass claim; OP-11, C13 and
> all open gates remain operator decisions.

## 1. Railway read-only snapshot (measured 2026-12-17, no mutations)

Read-only MCP calls (`list_projects`, `list_services`, `environment_status`,
`get_service_config`, `list_domains`, `service_metrics`); variable values were never
read and no other config was opened.

| Item | Measured |
|---|---|
| Project / env | `ephemeral`, production; **no Rowser service** |
| Services (10) | `opencode`, `opencode-thin-api`, `browser-stream`, `browser`, `Postgres`, `backup-drive`, `opencode-backup`, `bot-gateway`, `openbao-adapter`, `openbao` |
| Deployments | 1 active deployment each; 9 `SUCCESS`, `opencode-backup` `SLEEPING` |
| Builders | `browser-stream` and `opencode` use `RAILPACK`; 4 variables defined each (names/values not read) |
| Domains | `browser-stream` active service domain; `opencode` active service domain with `target_port: 8787` |
| Metrics (last 1 h, query time) | `opencode`: memory current 5.44 GB / avg 1.78 GB / max 5.44 GB, CPU current 0.68 / avg 0.04; `browser-stream`: memory current 0.008 GB, CPU 0.0 |
| Mutations | None: no Railway config/domain/volume/healthcheck/service/deploy created, updated, restarted, redeployed or deleted |

The snapshot is time-varying; the dated Railway ledger in
[`LIMITATIONS.md`](LIMITATIONS.md) / [`V1-BACKLOG.md`](V1-BACKLOG.md) and
[`research/FRONTEND-MINIMAL-TOUCH.md`](research/FRONTEND-MINIMAL-TOUCH.md) remains
canonical for the cost/hard-limit/retention gates. No `railway.json`/`railway.toml`/
Dockerfile exists in the repo, and the workflows contain no deploy job (workflows are
also unpublished, operator `workflow` scope gate).

## 2. Deployment artifacts in this tree (static inspection)

| Artifact | Role / caveat |
|---|---|
| `deploy/systemd/rowser.service` | Optional user unit running `rowser serve` under a read-only sandbox; `ReadWritePaths=` only the four XDG browse roots; `ProtectKernelLogs=true`, `CapabilityBoundingSet=`. Stronger sandbox options (`PrivateDevices=`, `SystemCallFilter=@system-service`, `RestrictNamespaces=`, `MemoryDenyWriteExecute=`) are documented candidates only because the relay may spawn a browser child; validate with systemd + real browser before enabling. Not started/verified live in prep. |
| `deploy/rowser.env.example` | Keys only, never values. Optional secret-resolver/mint bearer keys documented; keep the env file `0600` if any bearer key is set, never commit/log it. |
| `deploy/docker/compose.yaml` | Optional Linux container, `network_mode: host`, port `19990`, bind-mounted binary. **Not run/tested** (`docker` absent on the prep host). `debian:bookworm-slim` is a mutable tag (no guessed digest pin); host networking exposes `0.0.0.0` if the relay config changes hostname; root/default caps/read-only hardening are candidates pending a Docker validation. |
| `scripts/deploy/smoke_ui.py` | Stdlib-only isolated `/ui/` smoke (local) plus read-only `--url` public/staging mode; see §3–§4. |
| `scripts/rowse-doctor-smoke.sh` | Existing isolated `rowser doctor --json` smoke; unchanged. |

Systemd/heavy-host deployment is not part of a Railway deploy: Railway is the kept
dev/operator environment, not the V1 product host.

## 3. Local isolated staging rehearsal (allowed prep, no ingress/Railway)

Run against a built release binary (not the live `~/.local/bin` profile, never the
live relay port `19988` / pid `558`):

```bash
ROWSER_BIN=/path/to/rowser python3 scripts/deploy/smoke_ui.py --out <workdir>/smoke-ui.json
# or: python3 scripts/deploy/smoke_ui.py --bin /path/to/rowser --out <workdir>/smoke-ui.json
```

What the script enforces and checks:

- **Guards:** requires `--bin` or `ROWSER_BIN`; refuses port `19988`, any port held by
  pid `558`, missing/non-executable binary, non-http(s)/userinfo/path `--url`, and any
  `--url` aimed at port `19988` or a pid-558-held port. It never reads
  `service.json`, env secrets or the relay-token value (token file is checked by mode/
  size only).
- **Isolation:** creates a temp root under `<workdir>/f13-e5-smoke-*` with isolated
  `OPENCODE_BROWSER_HOME`, fake `HOME` and XDG dirs; builds a minimal child env (no
  inherited env names) with `OPENCODE_BROWSER_AUTO_UPDATE=off`,
  `OPENCODE_BROWSER_UPDATE_CHECK=0`, `OPENCODE_BROWSER_AUTOSTART=0`; picks a free
  loopback port; starts `<bin> serve` in its own session/process group; waits for
  `/version` 200 and asserts its `pid` is the spawned process (`runtime=rust`,
  `extensionProtocol {min:3, version:3}`, pairing v3).
- **`/ui/` contract:** `/ui` 308 → `/ui/` with security headers; `/ui/` 200
  `text/html; charset=utf-8`, `cache-control: no-cache`, strong quoted 64-hex SHA-256
  ETag, exact CSP, `nosniff`, `no-referrer`, no `Set-Cookie`/`Content-Encoding`/`Vary`,
  built shell (no `data-ui-fallback="1"`); `/ui/index.html` identical; HEAD parity;
  `If-None-Match` exact/weak/`*`/comma-list/duplicate-lines → 304 and stale → 200;
  every referenced asset 200 with fixed MIME, immutable cache, ETag/304 and HEAD parity;
  misses (unknown, `.map`, `ui-build.json`, `..`/`%2e%2e`/backslash/`//`) → JSON 404
  `{"error":"Not found","code":"not-found"}` `no-store`, no SPA fallback.
- **Gates/routes:** POST `/ui*` without Bearer → 401; bad/missing/mismatched-port Host
  → 403; `Sec-Fetch-Site: cross-site` → 403 while `same-origin`/`none` → 200; `/`,
  `/version`, `/version/` JSON 200; `/tools`, `/Uix` 401; no route shadowing.
- **No-data-bearing shell:** required honest empty-state/preview/fictional
  `vault://browser/example/*` copy present; every button disabled with type/described
  note; no forms/inputs/embeds/progress/meter/base; no inline JS/style/event handlers;
  href/src only `#` fragments or local `/ui/assets/`; no fake metrics/timers/GA/state
  words; CSS/JS have no remote URLs, network/storage/HTML-injection/timer APIs; no
  `Bearer`/`Authorization`/token/cookie strings; no `//content`.
- **Clean stop/hygiene:** SIGTERM to its own process group only; asserts exit code 0,
  port closed, no group members/children/new zombies, pid `558` alive and holding
  `19988` before/after, Chrome process count unchanged, temp root contains only the
  expected relay files (`browse/logs/relay.log`, `browse/relay-token` 0600,
  `browse/relays/<port>/{last-port.json,tabs.json}`, `logs/serve.log`), fake HOME empty,
  `relay.json` removed on stop, and metadata-only log checks. Writes a JSON result
  (checks + observed statuses/headers/ETag/asset list) and a `SUMMARY` line; exit 0 only
  on PASS.

Measured in the prep lane against the existing F12 release binary (isolated local
only): **513/513 checks PASS**; `/version` 0.4.0 pid matched the spawned relay; only
the expected temp files remained; no Chrome, no zombies, pid 558/`:19988` untouched.
That result is transient evidence outside the repo, not a public/staging test.

## 4. Operator-gated public/staging smoke checklist (not executed; gates first)

**Preconditions (all required before any non-local step):** explicit operator
directive naming environment and window; **C13** hostname/auth/tenancy/TLS/HSTS
decision; **OP-11** Railway cost/hard-limit/mutation decision (if Railway is used, Mode
B only); route allowlist/reverse-proxy plan approved; rollback plan recorded; never
touch the live relay `:19988` pid `558`, live profile/config/tokens, OpenBao, panel or
backups; never print token/query values or secret config.

### Manual / scripted public checks

```bash
python3 scripts/deploy/smoke_ui.py --url https://<approved-host> --out <workdir>/smoke-ui-public.json
```

`--url` is **read-only GET/HEAD**, sends no token/cookie/`Authorization`, verifies TLS
certificates (no bypass), does not follow redirects, and refuses non-http(s),
userinfo/query/fragment/path, port `19988` and any pid-558-held port.

- [ ] **TLS/HTTPS:** valid certificate chain for the approved hostname; HTTP redirects
      to HTTPS or is rejected; TLS terminates at the edge, never on a newly public
      relay listener. Relay stays loopback; reverse proxy connects to loopback and
      rewrites `Host` to `127.0.0.1:<relay-port>` or `localhost:<relay-port>` (relay
      rejects public Host with 403 and non-loopback peers with 404). HSTS and extra
      edge headers are an explicit operator decision; the relay adds none, and the
      edge must not duplicate/replace CSP or inject cookies.
- [ ] **Route allowlist at the edge:** only `/ui` + `/ui/` and hashed `/ui/assets/*`
      GET/HEAD. Block `/tools*`, `/instructions`, `/extension*`, `/drivers*`,
      `/tabs/show`, `/shutdown`, `/`, `/version*` from the public listener. Never
      publish a listener directly on `:19988`; never proxy WebSocket/extension traffic
      in this P0 shell.
- [ ] **`/ui` → `/ui/`:** GET returns 308 with `Location: /ui/`, empty body and the
      security headers.
- [ ] **`/ui/` 200:** exact `content-type: text/html; charset=utf-8`;
      `cache-control: no-cache`; strong quoted 64-hex SHA-256 ETag; exact CSP
      `default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:; connect-src 'self' ws://127.0.0.1:*; font-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`;
      `x-content-type-options: nosniff`; `referrer-policy: no-referrer`; **no**
      `Set-Cookie`, **no** `Content-Encoding` (even with `Accept-Encoding: gzip`), **no**
      `Vary`; body not the fallback marker (`data-ui-fallback="1"` absent) and byte-hash
      matches the staged built artifact.
- [ ] **`/ui/index.html`:** 200 with the same bytes/ETag/cache as `/ui/`.
- [ ] **HEAD parity:** HEAD `/ui/` 200, empty body, `Content-Length` equals GET body
      length, same content-type/cache/ETag/CSP/nosniff/no-referrer.
- [ ] **Conditional revalidation:** `If-None-Match` exact ETag, `W/<etag>`, `*`,
      comma-list and duplicate header lines → 304 empty body with retained ETag +
      `no-cache` (no `Content-Length`); stale tag → 200 full body.
- [ ] **Assets:** every `/ui/assets/...` referenced by the index → 200 with fixed MIME,
      `cache-control: public, max-age=31536000, immutable`, strong ETag; conditional
      match → 304; stale → 200; same security headers and no cookies/compression.
      Immutable hashed assets are cache-first; index is revalidated every load.
- [ ] **Misses:** unknown `/ui/*`, `.map`, `/ui/ui-build.json`, traversal (`..`,
      `%2e%2e`, `%2f`, backslash, `//`) → 404 JSON
      `{"error":"Not found","code":"not-found"}`, `application/json`,
      `cache-control: no-store`, security headers, **no SPA fallback**.
- [ ] **Denied probes (GET, no token):** `/`, `/version`, `/version/`, `/tools`,
      `/tools/list`, `/extension`, `/shutdown` are denied at the edge/relay (4xx, never
      200) and never return version JSON. POST/PUT/DELETE to `/ui*` are rejected
      (expected 401 if they reach the relay, or 403/405 at the edge — the script is
      GET/HEAD-only, so method rejection is a separate manual check).
- [ ] **No token/data-bearing:** no Authorization/Bearer token/cookie in requests,
      responses, HTML, JS or CSS; no token in URL/query; no forms/inputs/inline JS/
      external resources; fictional `vault://browser/example/*` refs and empty-state
      copy only; no storage/service worker/network calls; no `//content` or fake
      metrics. No data-bearing UI exists in this phase.
- [ ] **Reconnect/reload:** today `/ui/` is a static shell with no polling/timers/WS/
      network JS, so reconnect behavior = reload the page and revalidate the index
      ETag (`/ui/` 304 or 200) with immutable assets served from cache by content hash;
      verify zero background requests/retry loops and that stopping/restarting the
      isolated relay leaves the cached shell usable until reload. Any future
      authenticated WS/bridge (2 s → ×2 → 8 s backoff, stop hidden/offline, no immediate
      retry on 401/403/expired/revoked, latest-only/ack bounds) is unimplemented and
      gated (Q2/OP-5, C13, UI/UX-03, OP-6, OP-13).
- [ ] **Health/readiness (internal only):** the relay has **no** `/health`, `/ready`,
      `/healthz` or `/readyz` routes. Internal readiness = loopback `/version` 200 JSON
      (`runtime=rust`, `extensionProtocol` v3, `pid`) plus read-only
      `rowser doctor --json` state `running`; never expose `/version` publicly.
      Platform healthchecks are an operator gate (R5): do not add one as part of this
      smoke; if later approved, the safe first candidate is `browser-stream /healthz`,
      `/readyz` only with an alarm because a GET can wake the edge, and never a
      platform healthcheck on `opencode`/`browser`/`openbao`.
- [ ] **Rollback:** revert to the previous operator-approved `SUCCESS` deployment or
      stop the staging unit; verify live relay `:19988` pid `558` is untouched, Chrome
      count is unchanged, no stray processes/listeners, and only expected logs exist;
      keep evidence to statuses/headers/ETag/body hashes/log metadata (never secrets,
      tokens, query strings or request bodies).

### Script coverage vs manual

`smoke_ui.py --url` covers the read-only GET/HEAD portion automatically: `/ui`,
`/ui/`, `/ui/index.html`, HEAD parity, conditional ETag matrix, all referenced assets,
misses, no-data-bearing shell checks, and denied probes `/`, `/version`, `/version/`,
`/tools`, `/tools/list`, `/extension`, `/shutdown`. It does not perform POST/PUT/DELETE,
edge-config inspection, DNS/cert checks, browser rendering/console/network inspection
or reconnect behavior (dedicated Wave V E2E/stress lane under operator gates).
**Dated note (2026-12-18):** on the shared panel service the `/` denied probe is the one
exception above — see the dated addendum at the top: with `--allow-panel-root-303` only,
`/` passes as 303 → `/login` (no version JSON); every other probe still requires 4xx, and
the default remains strict. `--self-test` covers both predicates offline.

## 5. Railway containment modes and gates

From [`research/FRONTEND-MINIMAL-TOUCH.md`](research/FRONTEND-MINIMAL-TOUCH.md) §9:

| Mode | Scope | New Railway workload | Gate |
|---|---|---|---|
| **A. Default (now)** | No Rowser frontend/WS/HTTP on Railway; relay `:19988` untouched, loopback-only; UI spec/prep only | none | none |
| **B. Dev-only pilot** | Only in an operator window, on an existing service/ingress if approved; zero new services/volumes; zero new persistent bytes; rollback = previous `SUCCESS` deployment | 0 new services/volumes | **OP-11** (cost/hard limit/mutation) + **C13** (hostname/auth/tenancy) + explicit operator directive |
| **C. Product V1** | Single x86_64 low-cost host co-located with the relay; Railway not in product cost | target host only | provider/plan/DNS/TLS/auth + operator gates |

At prep time the state was **Mode A** (no Rowser service/volume/domain/config existed).
**Dated update (2026-12-17):** the operator authorized a temporary **Mode B** static web
link only (existing `opencode-thin-api` service, deployment `54bac4f9` SUCCESS, 0 new
services/volumes, original repo untouched, `no-transform` edge deviation); no Rowser-owned
service/volume/domain was created. Any further Railway mutation, deployment, restart,
domain/variable/healthcheck change or volume action is an operator gate (**OP-11**); do not
create new services or volumes, do not enable platform healthchecks, and do not delete
backups or prune volumes. Public exposure of `/ui/` requires **C13**
(remote/mobile/hostname/auth/tenancy) and **UI/UX-03** for any non-temporary/product step;
data-bearing UI additionally requires **Q2/OP-5**, **OP-6**, **OP-13** (and stays
unimplemented). PWA manifest/SW are not enabled; APK deferred.

## 6. Caching / header contract matrix (edge must preserve)

| Response class | Cache / validators | Required security headers | Must not |
|---|---|---|---|
| `/ui/`, `/ui/index.html` (index) | `cache-control: no-cache`; strong quoted SHA-256 ETag; revalidate every load; 304 on exact/weak/`*`/list match | exact CSP, `x-content-type-options: nosniff`, `referrer-policy: no-referrer` | inject cookies, compress (`content-encoding`), add `vary`, turn 404 into HTML fallback, or strip/duplicate CSP |
| `/ui/assets/*` (content-hashed immutable) | `cache-control: public, max-age=31536000, immutable`; strong ETag; 304 on match | same three headers | override cache-control, merge versions, or serve a miss as SPA HTML |
| Misses under `/ui/*` | `cache-control: no-store`; `application/json` 404 envelope | same three headers | SPA fallback or HTML error page |
| `/ui` redirect | 308 `Location: /ui/`, empty body | same three headers | 301/302 or body |
| `/`, `/version*`, `/tools*`, `/extension*`, `/shutdown` | Dynamic JSON / Bearer-gated; `no-store` on JSON errors | not UI-shell pages | be publicly reachable in Mode B/C ingress allowlist; return 200 without auth |

**Dated edge deviation (2026-12-17):** on the temporary Railway Mode B link, the public edge
requires `Cache-Control: no-transform` on index and assets (Hikari otherwise gzips, weakens
the ETag and adds `Vary`). The local relay strings stay `no-cache` / `public,
max-age=31536000, immutable`; the `no-transform` suffix is the documented public deviation
(public `smoke_ui.py --url` reported 438/469 on the old shell at that date because of it
and the existing `/` panel route — see the 2026-12-18 addendum at the top for the explicit
opt-in flags and the F15-not-published status).

## 7. Non-claims and open gates

- **At prep time** no public URL was tested or deployed; no staging ingress, DNS, TLS
  certificate, HSTS, auth or tenancy exists, and no Railway mutation/config/service/
  volume/domain/healthcheck/variable change was made. **Dated update (2026-12-17):** the
  operator-authorized Mode B static `/ui/` link now exists on the existing
  `opencode-thin-api` service (deployment `54bac4f9` SUCCESS, 0 new services/volumes,
  temporary copy deploy); it is a temporary static P0 preview link, not a product ingress —
  no auth/tenancy/HSTS/PWA/data UI exists and the edge requires `Cache-Control:
  no-transform`. Public stress (7,548 req, 0 errors) and local E2E `v-e2e-real` (PASS 27/27)
  are recorded above; remote browser loopback remains BLOCKED.
- Docker was not invoked and compose is untested; no image digest is pinned; systemd
  unit was not started live (stronger sandbox candidates deliberately left for
  verification with a real browser child).
- P0 `/ui/` stays static and tokenless (locally loopback-only; temporarily reachable on the
  public Railway link above for the static bytes); data-bearing UI, WS/reconnect
  bridge, remote/mobile/PWA and any token in the page remain unimplemented and gated; APK
  deferred to isolated research.
- Open operator gates (unchanged): acceptance/§12-6/GA/M3; workflow scope/publish;
  release signing/publishing; C13/remote/mobile/TLS/HSTS/auth; UI/UX-03; Q2/OP-5;
  OP-6; OP-13; OP-3/OP-4/OP-10; OP-11 Railway cost/hard-limit/mutations; live relay
  `:19988` switch/restart/profile/tokens; pairing/2FA/captcha/payment; DB VACUUM/
  retention; backups deletion; token rotation for the exposed local token; low-cost V1
  provider/purchase/DNS/deploy.
