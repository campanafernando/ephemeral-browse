# Rowser F17 — functional Chat Pesquisa + Handoff UI, bridge API, live deploy (2026-12-18)

> **Status:** delivered live on the existing `opencode-thin-api` service; **not a new full
> Rust gate** and **not operator acceptance**. F16 @ `dc84157` remains the last full measured
> gate. This note records the functional UI/backend slice, the live verification evidence and
> the open blockers honestly.

## Operator directive (2026-12-18)

Replace the static `/ui/` shell with a real minimal product: **screen 1 = Chat Pesquisa
(`#/`, default)** and **screen 2 = Handoff (`#/handoff`, never default)**; profile/API-key and
optional Vault as native dialogs; pt-BR; mobile-first; strict CSP/no inline; real parallel
Hunts via the existing private OpenCode server + resident `browse` MCP; operator OpenCode
Console API key configured server-side and working for the operator profile without ever
being revealed; general-use stress battery based on real harnesses/browsers; honest handling of
other browsers and Google surfaces; no new services or volumes.

## Delivered

### Frontend (`web/`, vanilla TypeScript + Vite)

- Exactly two screens:
  - `#/` Chat Pesquisa (default): conversation thread + auto-growing composer + parallelism
    selector `Auto/3/5/10` + compact real agent rows (state/activity/origin/disclosure, retry
    per failed agent) + Stop + source rail + safe markdown answer + inline claim citation
    chips `[n]` only when the marker exists and maps to a valid http(s) source + copy/export
    `.md`/new research/follow-up prefill + real recent chats.
  - `#/handoff`: intervention inbox with real pending badge, ledger-first context (`origin`,
    closed `kind`, `what_agent_tried`, `steps_done`, `step_failed`, closed reason, activity,
    timestamps only when real), actions rendered only when supplied (`Assumir`/`Devolver ao
    agente`/`Recusar`), persistent takeover banner “Você está no controle”, empty state
    “Nada aguardando você.”, no optimistic state.
- Native dialogs: Perfil (key status without value/prefix/last4, replace/remove, theme
  `system/light/dark`, Vault, logout), Conectar chave OpenCode (password input, write-only,
  autocomplete off, no reveal/prefill, goal preserved and auto-submitted after save), Cofre
  (read-only masked metadata only, no values).
- Security/a11y: DOM APIs only (no `innerHTML`/eval), markdown subset links http/https only,
  strict CSP `default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:;
  connect-src 'self'; font-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none';
  frame-ancestors 'none'`; `localStorage` only `rowser.theme`/`rowser.parallelism`; no key in
  URL/storage/DOM/log; landmarks/labels/focus ring/dialog focus restore/Esc/live region/44 px
  targets/320–1440 reflow/reduced motion/forced colors. axe/pa11y absent: **no WCAG claim**.
- Build budget: `index.html` 7,439 B; CSS 22,515 B; JS 75,242 B; three official brand rasters
  3,882 B (dark tile is a derivative of the official `swarm-tile-dark-512.png`, never redrawn);
  **total 109,078 B** vs 327,680 B budget (index 24 KiB / CSS 48 KiB / JS 200 KiB / icons
  16 KiB). SHA-256: index `bdb483a9…2ececf`, CSS `32855961…18e82ae`, JS `90f3f9eb…f38bd998fee`.
  Only the single hashed JS/CSS and icons are referenced; no source maps.

### Bridge backend (`bridge/`)

- Existing service only (`opencode-thin-api`); no new Railway service, volume, database schema or
  migration. New modules `app/rowser_api.py`, `app/rowser_hunts.py`, `app/rowser_keys.py`; small
  edits to `app/opencode.py`, `app/config.py`, `app/main.py`, `app/mobile.py`, `app/rowser_ui.py`.
- `/api/rowser/*`: `GET me`, `POST/DELETE key`, `GET/POST chats`, `GET chats/{id}`, `POST
  chats/{id}/stop`, `POST chats/{id}/agents/{aid}/retry`, `GET handoffs`, `POST
  handoffs/{id}/{take|return|decline}`, optional `GET vault` metadata. Auth reuses the panel
  cookie (`panel_session`, HttpOnly/Secure/SameSite=Lax) plus `X-Requested-With: panel` and
  `X-CSRF-Token` for mutations; errors use `{error:{code,message,retryable}}`; all responses
  `no-store`; no bearer/cookie/secret material in HTML/JS.
- **OpenCode Console API key:** write-only server-side flow. Bridge validates the candidate
  against the fixed `https://opencode.ai/inference/v1/models` endpoint (Bearer candidate, 5 s
  timeout, no redirects, streaming body discarded), then saves it to the **OpenCode server
  credential store** via authenticated `POST /api/credential` (`integrationID:"opencode"`,
  label `rowser-ui`, response discarded except id). Old `rowser-ui` credentials only are removed;
  env/OAuth/other labels are untouched. The bridge **never calls `GET /api/credential` or any
  reveal endpoint**, never persists the key in OpenBao/DB/files, never logs/returns it (no
  prefix/last4). Status comes from integration metadata (`/api/integration/opencode` with
  `/api/integration` fallback). `DELETE /api/rowser/key` removes only the `rowser-ui` credential.
- **Hunts:** in-memory `HuntManager`; one chat = goal + N real OpenCode sessions (request
  `auto|3|5|10`; server cap `HUNT_MAX_PARALLEL`, default 4, excess genuinely queued); agent
  briefs use the resident browse tools, require own tab, forbid child agents/sessions, and use
  the `NEEDS_HUMAN <origin> <reason>` marker; tool activity maps to closed labels and origins are
  reduced to `scheme://host[:port]`; tool inputs/page text/secrets are never exposed; child
  sessions detected under the agent are interrupted; optional synthesis falls back to labeled
  per-agent results with `summary_state:"failed"` when unavailable; sources are deduped http/https
  ≤20; `[n]` citations are mapped only when real; stop is idempotent; retry only failed/cancelled;
  retention ≤20 in memory; shutdown cancels tasks/interrupts sessions.
- **Handoffs:** ledger-first items with closed kinds/reason templates, real `steps_done` count,
  `step_failed`, `what_agent_tried`, optional real `expires_at`; states
  `pending/taken/returned/declined/expired`; take interrupts, marks takeover and suppresses that
  agent's activity/capture until return/decline/expiry; return prompts the same session to
  continue; decline interrupts and cancels the agent; no page text or secrets.
- **Login `next`:** validated same-origin relative path only; open-redirect payloads fall back to
  `/`; `/login?next=/ui/` works. `/ui/` stays publicly served static data-free shell; `/api/rowser/me`
  returns 401 until login.
- CSP on `/ui/` is strict with no inline/external/stream; HSTS and Permissions-Policy added; ETag/
  304/308/404/405/no SPA fallback and immutable assets kept.

### Stress/battery (`stress/general/`, deploy smoke)

- New `stress/general/{battery.sh,live_ui.mjs,live_api.mjs,README.md}` and
  `scripts/deploy/smoke_ui_functional.py` (separate from legacy `smoke_ui.py`). General-use only:
  no captcha/stealth, no third-party load, single-pass public allowlist; all load goes to local
  isolated relay or paced live tests; secrets from env only.
- Local baseline PASS before deploy: smoke 344/344, ramp 1/4/8/16 × 3 s = 240,452 requests with 0
  errors (p99 up to 2.177 ms), ws-burst 100/100, 30 s soak 3,000/3,000 0 errors p99 3.889 ms RSS
  flat; MCP harness counts 46/45/45/6; adapters OK; timeout drill PASS; hygiene clean.

## Verification (measured)

- Bridge pytest in worktree/deploy copy: **418 passed, 1 skipped**; new Rowser tests 76; compileall
  and `git diff --check` clean. Frontend `typecheck` + `build:web`: exit 0; web tests **41 pass**;
  headless Chrome QA **PASS 0 failures** (57 requests, all same-origin, no external network, no
  authorization headers, no CSP/console errors, key absent from DOM/storage, vault sentinel never
  rendered; axe absent → no WCAG claim). One integration pass fixed backend numeric `steps_done`
  display and allowed declining a taken handoff.
- Railway deploy: existing `opencode-thin-api` service, production `b7b4858e…`; deployment
  **`883e467b-dcfe-4476-83fc-a0eb889fa9fd` SUCCESS (2026-12-18T14:05:20Z)**; previous deployment
  `3ac6ca98-fb27-4546-8555-e321eb192b5a`. Deploy dir backed up before sync; explicit
  `railway up -s opencode-thin-api -e production -p c8233566-… --ci`.
- Public checks: `/health` 200; `/ready` 200 (`pg:ok`, `opencode:ok`); `/ui/` 200 7,439 B with
  strict CSP/HSTS/Permissions-Policy; `/ui` 308 → `/ui/`; 404 JSON; 405 JSON; asset 200 with
  immutable cache + ETag matching built SHA; `/api/rowser/me` 401 JSON without login;
  `/login?next=//evil.example` yields hidden `next="/"`, `/login?next=/ui/` yields `/ui/`.
- Authenticated live: login POST 303 `/ui/`; `GET /api/rowser/me` 200 with profile
  `{id:"operator",label:"Operador"}`, limits `{max_parallel:4,parallel_choices:["auto",3,5,10],
  max_goal_chars:2000}`, capabilities (Google false), CSRF present; operator key applied via
  `POST /api/rowser/key` → `configured:true, verified:true, source:"credential"` (key never
  printed); real Hunt created 3 parallel OpenCode sessions and tool activity; **browser infra
  blocker below** caused agents to report `NEEDS_HUMAN`; real handoffs created; live `take` →
  `return` → `decline` actions verified with takeover flags and states; `stop` 202 → chat
  `cancelled`, active chat cleared.
- Live stress: `functional` smoke **49/49 PASS**; legacy `smoke_ui.py` **FAIL 71/525** expected
  because it asserts the retired static F15 shell copy/CSP/controls (kept separate, not weakened);
  `live-ui` 60 s @10 rps: 599 requests / 0 errors, p50 9.138 ms / p95 17.963 ms / p99 34.988 ms
  (n=599; Railway edge, not product p99); `live-api` 3/4 endpoints pass (`status`, `browser`,
  `browser/tabs` 200, no secret pattern), `browser/screenshot` timeout at 8 s due to browser
  fault. All hygiene checks clean, relay pid 558 alive, Chrome 0, zombies 0.

## Open blocker — remote Chromium CDP attach/navigation fault

- During/after the research swarm the shared remote Chromium on the `browser` service became
  unable to attach to new tabs: `Page.enable did not answer within 10000 ms on tab N`; existing
  tabs returned `net::ERR_ABORTED` for benign navigations (`example.com`, `github.com`,
  `docs.railway.com`). The relay log recorded 55 `create.attach-failed` events between
  13:31–13:50Z and 22 `ERR_ABORTED` across 5 tabs/11 hosts; `docs.railway.com` itself returns 200
  text/html with no download header.
- The `read-rowser-mcp-errors` research lane traced it to `browse-page/src/navigation.rs:211-213`
  (ERR_ABORTED umbrella message; `isDownload` ignored), hardcoded 10 s attach timeout
  (`browse-relay/src/tabs.rs`), no global attach admission control, and target-crash handling;
  upstream fix `a52af0a` (#548/#549, 25 s Page.enable for fresh background tabs) is not in the
  current local/integration tree. Proposed P0s: Page.enable timeout/retry, attach admission
  semaphore, ERR_ABORTED classification, allowlist×abort race fix, structured MCP error envelope.
- **No browser/relay restart or profile mutation was performed.** Live page-navigation success
  for a completed Hunt therefore remains unverified until a browser-fault window/fix. The API,
  UI build/QA, key flow, handoff state machine and stop path are verified independently.

## Honest limits / non-claims

- Only Chrome/Chromium is verifiable; Firefox/Edge/Brave/Vivaldi/Opera/Safari binaries are absent
  (install + pairing is operator-gated). No headed/Xvfb run.
- Rowser has **no Google account/OAuth/Gmail/Drive product integration**; Google sites are
  ordinary web targets with challenge handoff, Gemini model works via OpenCode, Gemini web is
  signed out. `backup-drive` is personal `ephemeral-opencode` infrastructure, not a Rowser tool.
- Local SLM/orchestrator research (fine-tuned Qwen + minified Raptor models / local Qwen Hunt
  orchestrator + N dynamic Raptors) is **research-only, NO-GO for production/V1**; current host
  has 8 GB cgroup/no GPU/no ML stack; conditional lab spike only after operator gates.
- No operator acceptance, no GA, §12-6 and M3 remain open. Secret-exposure incidents from the
  session are recorded without values; rotation of the exposed OpenCode Console key remains
  recommended. `source` key error/success logs contain only action/outcome/ids, never key/page
  text/PII.
