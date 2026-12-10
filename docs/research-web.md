# Research — web patterns for browser-agent scraping

> Fork addendum (ephemeral-browse): describes modifications to upstream `anomalyco/browse` @ `8901003`. Upstream code and documentation remain under the MIT License in `LICENSE` (© 2025 opencode). This addendum © 2026 ephemeral-browse contributors, MIT License.

- Upstream pin: `anomalyco/browse` dev @ `890100386ccc4fd6de7d57cdfeebb604e16d7015` (`8901003`)
- Fork head: `bdd22a5` (`ephemeral-v1`)
- Date: 2026-12-10 (all web accesses this date unless noted)
- Source: lane `web-research/report.md` (websearch/webfetch only; no browser
  MCP, account, target scraping, secret/PII). `REC` = recommendation/
  inference for this project, not a web fact.
- Binding local context: keep 26 tools + relay + handoff + allowlist;
  human profile untouched; scale scraping on separate headless Chromium;
  CAPTCHA/2FA/login/payment = human handoff, no bypass.

## 1. Browser-agent frameworks verified

| Project | License | Shape | Session/profile/parallelism fact | URL |
|---|---|---|---|---|
| browser-use | MIT (OSS lib; cloud paid) | Python 3.11+, REPL + raw CDP, no Playwright on v1 path | `chromium` = fresh temp profile deleted after; `chrome` = open logged-in Chrome; `profile=` = temp copy; cloud stealth/CAPTCHA is paid layer — **do not port bypass** | https://github.com/browser-use/browser-use |
| Playwright MCP `@playwright/mcp` | Apache-2.0 | TS/Node ≥20; accessibility snapshot, not pixels; `--cdp-endpoint` or `--extension` | Persistent profile per workspace-hash = 1 instance at a time; `--isolated` in-memory/discarded; `--storage-state` imports cookies+localStorage; `--user-data-dir` overrides; concurrent ⇒ isolated or distinct dir | https://github.com/microsoft/playwright-mcp |
| Stagehand (Browserbase) | MIT SDK; Browserbase trademark | TS/Python/Go; `act/observe/extract`, `extract` schema-validated (e.g. zod) | `localBrowser.launch({userDataDir})` persists cookies; hosted MCP needs Browserbase API key; cloud adds proxies/verified/replay | https://github.com/browserbase/stagehand |
| Steel Browser | Apache-2.0 | TS REST+UI Docker; Puppeteer/CDP; snapshot refs experimental/off | Session options: `proxyUrl`, size, `blockAds`, extensions; `/scrape`,`/screenshot`,`/pdf`; API 3000 + debugger 9223 **unauthenticated — never expose** | https://github.com/steel-dev/steel-browser |
| Browserbase (cloud) | Proprietary service | CDP/Playwright `connectOverCDP`; Stagehand optional | Concurrency 3/25/100/250+, duration 15 min–6 h+, create 5/25/50/150+/min by plan; persistent Context; per-session proxies; CAPTCHA auto paid-only — limits reference, **not** solver to adopt | https://docs.browserbase.com/account/billing/plans |

REC: copy *forms*, not LLM engines — Playwright profile/isolated/storage-state,
Stagehand schema-validated `extract`, Steel/Browserbase per-job session+proxy.
Keep the external agent calling deterministic tools; do not swap the Rust
fork for a Python/TS LLM loop. (URLs above.)

## 2. Rust scraping/CDP maturity

| Crate/project | Verified fact (2026-12-10) | Role here | URL |
|---|---|---|---|
| `chromiumoxide` | MIT OR Apache-2.0; 0.9.1 ~2026-07; tokio-only; generates ~60K lines of CDP types (slow build) | Headless worker candidate **only if** `browse-cdp` has a proven gap; compile cost | https://github.com/mattsse/chromiumoxide |
| `chromey` / `spider_chrome` | Fork of `chromiumoxide`; MIT OR Apache-2.0; `parallel-handler` (1 task/page), adblock, domain firewall | Reference for parallel handler/firewall; fork-vs-upstream decided by lab test, not reading | https://github.com/spider-rs/spider_chrome |
| `headless_chrome` | MIT; 1.0.22 (2026-06-11); sync Puppeteer-style API | Simple worker possible; sync blocks — avoid as async engine | https://github.com/rust-headless-chrome/rust-headless-chrome/releases |
| `fantoccini` | MIT OR Apache-2.0; 0.22.2 (2026-11-15); WebDriver, TLS feature choice | Only if classic WebDriver needed; not CDP, doesn't solve ext multiplexing | https://crates.io/api/v1/crates/fantoccini |
| `thirtyfour` | WebDriver Rust; `cdp` default, `bidi` opt-in, driver manager | Candidate if BiDi becomes a requirement; v1 needs no 2nd stack | https://github.com/stevepryde/thirtyfour |
| WebDriver BiDi (W3C) | Live bidirectional standard over WebSocket; network/console/JS events | Long-term/Firefox; v1 Chromium/CDP suffices | https://github.com/w3c/webdriver-bidi |
| `reqwest` | MIT OR Apache-2.0; 0.13.5 (2026-09-08) | Cheap static/API scraping without browser | https://crates.io/api/v1/crates/reqwest |
| `scraper`+`selectors`/`html5ever` | ISC; 0.29.0 (2026-10-21); CSS querying over Servo parser | Post-fetch CSS extraction; XPath/JSON-LD = thin own layer | https://crates.io/api/v1/crates/scraper |
| `har` | MIT; 0.9.0 (2026-03-22); (de)serialization only | Typed HAR export; CDP→HAR mapping + redaction remain ours | https://crates.io/api/v1/crates/har |
| `robotstxt` | Apache-2.0; 0.3.0 from **2021** (stale); Google parser port | **Do not trust without RFC 9309 tests**; prefer minimal own parser + cache | https://crates.io/api/v1/crates/robotstxt |
| `spider` | HTTP-first crawler; Chrome only when JS needed (`crawl_smart`); CLI/API/MCP cited | Reference for queue/crawl design; do not port whole framework in v1 | https://github.com/spider-rs/spider |

## 3. CDP multiplexing — 1 browser, N agents/tabs

- `Target.createBrowserContext` creates an incognito-like context (more than
  one allowed); experimental `proxyServer`/`proxyBypassList`/`disposeOnDetach`;
  `disposeBrowserContext` closes its pages without `beforeunload`.
  https://chromedevtools.github.io/devtools-protocol/tot/Target/
- Context ≠ session: `createTarget{browserContextId}` then `attachToTarget`
  returns `sessionId`. Same URL.
- Playwright `BrowserContext`: fast/cheap, fully isolated storage/cookies
  inside one browser. https://playwright.dev/docs/browser-contexts
- `chrome.debugger`: `TargetInfo.attached` = already attached; `onDetach`
  fires on tab close **or DevTools invocation** (`canceled_by_user`);
  Chrome 125+ flat sessions allow child targets via `sessionId` without new
  attach. https://developer.chrome.com/docs/extensions/reference/api/debugger
- Operational exclusivity evidence: a client finding a tab "attached" via
  `getTargets()` without owning it later fails "Debugger is not attached
  to the tab…". https://github.com/cmaftuleac/claude-code-browser/issues/3

REC (design inference): 1 exclusive lease per `targetId/tabId`, TTL +
heartbeat, queue per lease; parallelism only across distinct targets/
contexts; never extension + external CDP + DevTools on one target at once.
REC: isolated context ≠ isolated identity — same browser shares process/IP/
base fingerprint; use a separate browser when a job needs profile/IP/resource
isolation. REC: persistent human profile is single-instance (Playwright MCP);
concurrent ⇒ isolated or another `user-data-dir`.

## 4. Sessions / profiles / proxy per job

- Browserbase Context persists user-data-dir (cookies, localStorage,
  IndexedDB, SW, prefs/HSTS) — **not** HTTP cache/`sessionStorage`;
  `persist:true` saves on close (wait seconds before reuse); encrypted at
  rest; avoid simultaneous logins on one Context.
  https://docs.browserbase.com/platform/browser/core-features/contexts
- Playwright MCP: persistent (workspace-hash) vs `--isolated` vs
  `--storage-state`; `--user-data-dir` overrides.
  https://github.com/microsoft/playwright-mcp
- CDP context carries per-context proxy (experimental, §3 URL).
- Steel: `proxyUrl` per session; relaunch browser for options/extensions/
  proxy; cookies/localStorage kept in session.
  https://github.com/steel-dev/steel-browser

REC separation: (a) **human** = Selkies profile + extension, never copied
for scraping, never cleaned; (b) **scraping** = separate headless Chromium,
per-job temp profile/context disposable, sticky proxy for the whole job
(never rotate mid-login/pagination), dispose/delete at end; (c) optional
named scraping profile per site (Context-equivalent), opt-in, separate
volume. State import/export only as auditable/redacted `storage-state`
(cookies+localStorage), never the whole human user-data-dir.

## 5. Anti-bot, robots, ToS, LGPD

- Project rule (not web): CAPTCHA/2FA/login/payment = human handoff; no
  bypass, never ask code/password in chat.
- Web contrast: Browserbase/browser-use cloud sell CAPTCHA auto/verified/
  stealth — **do not port solver/stealth/fingerprint spoofing**.
  https://docs.browserbase.com/account/billing/plans ;
  https://github.com/browser-use/browser-use
- REC behaviour: detect CAPTCHA/block/login-wall → stop job, record
  `input_required` + URL + reason (no cookies/token in log), optional
  redacted screenshot, open handoff on the human tab; never aggressive
  retry loop. `input_required` is an MCP Tasks status:
  https://modelcontextprotocol.io/extensions/tasks/overview
- robots.txt RFC 9309 (IETF, Sep 2022): rules are a *request* to honor,
  "not a form of access authorization"; longest match wins; cache ≤24 h
  unless unreachable; 4xx = unavailable (may fetch), 5xx/network =
  unreachable → assume disallow-all; parse ≥500 KiB.
  https://www.ietf.org/rfc/rfc9309.html
- REC: `paginate/crawl` fetches `/robots.txt` per origin, 24 h cache,
  identifiable own user-agent (RFC 9309 §2.2.1 product token), honors
  disallow even in browser mode; override only via explicit per-domain
  operator allowlist, logged. Robots permission ≠ contractual permission:
  check ToS per domain at allowlist/apply time, honor 429/`Retry-After`;
  `crawl-delay` is not RFC 9309 (courtesy signal only if present).
- LGPD Lei 13.709/2018 (official):
  https://www.planalto.gov.br/ccivil_03/_ato2015-2018/2018/lei/l13709.htm
  Personal data art. 5º,I; sensitive art. 5º,II; principles art. 6º
  (purpose, adequacy, necessity/minimum, transparency, security,
  prevention, accountability…); legal bases art. 7º (consent I …
  legitimate interest IX, strictly-necessary only art. 10 §1º);
  rights art. 18; termination/elimination art. 15–16.
- REC LGPD for scraping: purpose recorded per job, minimization (no PII
  outside schema), redaction in HAR/log/screenshot/trace (headers, cookies,
  query tokens), short retention + delete, sensitive data blocked by
  default, legal basis noted on the job.

## 6. MCP patterns for scraping tools

- MCP spec: server **MUST** validate input, access control, rate-limit
  invocations, sanitize output; client SHOULD timeout/audit/confirm
  sensitive ops. https://modelcontextprotocol.io/specification/2025-11-25/server/tools
- Annotations are untrusted hints with pessimistic defaults
  (`readOnlyHint=false`, `destructiveHint=true`, `idempotentHint=false`,
  `openWorldHint=true`) unless server trusted. Same URL.
- MCP Tasks extension: durable `taskId`, `tasks/get` polling, cooperative
  cancel, statuses `working|input_required|completed|failed|cancelled`,
  `pollIntervalMs`/TTL; client+server opt-in, host support varies.
  https://modelcontextprotocol.io/extensions/tasks/overview
- REC ponytail: v1 does **not** implement ext-tasks; own
  `job_status{job_id}` + `job_cancel` with the same statuses, idempotent.
  (Adopted in fork v1 — see `docs/scope-v1.md` D2.)
- Playwright MCP capabilities are opt-in (`--caps vision,pdf,devtools`, …):
  don't expose powerful tools by default.
  https://github.com/microsoft/playwright-mcp
- Steel Commands API: 1 request = N commands + snapshot refs (experimental,
  off by default) — batch pattern cuts round-trips.
  https://github.com/steel-dev/steel-browser
- Stagehand `extract(prompt, schema)` returns schema-validated objects —
  pattern for `extract` returning validated data, not free text (no LLM in
  our engine). https://github.com/browserbase/stagehand
- REC new-tool shape (beyond the 26): `extract{…,schema?,limit,dedupe_key}`
  readOnly+idempotent; `paginate{max_pages,max_depth,allow_domains,
  robots:true,rate_per_domain}` creates a job; `network_har{start|stop|
  export,redact:true,max_bytes}`; `download{…,max_bytes,checksum_sha256}`
  idempotent by key; `job_status/job_cancel`. Mutating: `readOnlyHint:false`,
  `idempotentHint:true` only with real dedupe, `openWorldHint:true`.
- REC retry/rate: one retry budget per job-operation (not per layer), honor
  `Retry-After` as floor then backoff+jitter, stop on 401/login-wall/
  CAPTCHA → handoff, slow down per domain on repeated 429.
  https://www.rfc-editor.org/rfc/rfc9110.html
- REC errors: recoverable business failure = tool result `isError:true`
  actionable ("429, retry after Xs"); protocol/unknown = JSON-RPC error.

## 7. Do-not-port list

- Autonomous LLM `act/observe` loop, planner/memory/self-heal
  (browser-use/Stagehand): agent stays external, tools deterministic.
- Stealth/fingerprint/CAPTCHA solver/proxy-geo cloud, billing recording
  (Browserbase/browser-use/Steel cloud).
- Double stack in v1 (CDP+WebDriver+BiDi+Selenium): `thirtyfour`/
  `fantoccini` only if a Firefox/driver case appears.
- Whole crawler framework (`spider`-style distributed queue/WARC/cloud) or
  embedded browser downloader (use system Chromium).
- Merging contexts/cookies across profiles, copying the human profile,
  implicit shared-login persistence for scraping.

## 8. Ponytail v1 candidates (what v1 actually took)

1. Fork engine kept; lease per target + `BrowserContext` per job only in a
   separate headless worker (post-v1 pool); v1 lease = in-memory 1 tab/job
   for the new tools (`docs/scope-v1.md` D3).
2. `extract` (CSS/XPath/JSON-LD + JSON-Schema subset + dedupe/limit) over
   captured HTML; `reqwest+scraper` only as a future cheap path.
3. `network_har` redacted typed export + `download` with checksum/size —
   **taken in v1**. `paginate` limited w/ robots was **cut** from v1
   (re-enters post-v1 with own RFC 9309-tested parser).
4. `job_status/cancel` in-memory, MCP-Tasks-like statuses, no ext-tasks —
   **taken in v1**.
5. `chromiumoxide` conditional only — if `browse-cdp` fails context/proxy/
   headless in the lab (not triggered in v1).

## 9. F5 / CP5

Executed: **CP5 = KILL on timing** — agreement 100% (69/69, critical 19/19),
wall −2.9% (13,145 ms upstream vs 13,526 ms fork), lightness not demonstrated
(binary +1.5%, cold/RSS noise-equal). No speed/lightness claim; release =
capacity. Numbers + operator decisions: `docs/scope-v1.md` §2.1/§10.

## 10. Gaps

Not verified by this lane: upstream `anomalyco/browse` internals
(code-research), OpenCode client ext-tasks support, exact `spider` license
for reuse (reference only), real local Chromium limits
(`docs/limits-stress.md`). No claim above depends on these.
