# Rowser — Capacity and Trust

> **Status:** measured-state note, documentation only. Rowser is **pilot 0.0.1** (initial
> version, in evolution, to be tested); this is **not GA** and not a formal acceptance.
> Formal acceptance belongs to the **operator**. **§12-6 is not closed** (no `//content`
> runtime; the 2026-12-16 CEF runtime spike is not a production engine) — see [`P6-ENGINE.md`](research/P6-ENGINE.md) and [`V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md).
>
> Unless noted, capacity numbers were measured on **one shared x86_64 host** (Chrome for
> Testing 159, Linux, `--no-sandbox`, `--disable-gpu`) running inside a shared container
> cgroup of **8 GB memory guard / 8 CPUs** with a shared `pids.max=1000`. They are planning
> inputs, **not** production SLAs, and do not transfer to another host, architecture or
> Chrome version without re-measurement.
>
> Markers: `[E]` external source or measurement quoted with its date; `[C]` local repo/doc or
> local measurement; `[P]` proposal, estimate or judgement. Vendor prices were read on
> 2026-12-16 and change without notice.

## 1. Capacity measured today

### 1.1 Per-Raptor footprint

A Raptor is one headless Chromium process tree with its own temporary profile.

| Metric | Value | Source |
|---|---|---|
| PSS per Raptor, p50 | **~231 MB** (`236,205 KB`); ~245 MB in the later stress lane ⇒ **~231–245 MB** | `[C]` [`P6-01-CORPUS.md`](research/P6-01-CORPUS.md) §5; [`V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md) §4.1 |
| PSS per Raptor, p95 | **~372 MB** (`381,160 KB`); ~381 MB in the stress lane ⇒ **~372–381 MB** | `[C]` same |
| Total PSS of a 4-Raptor wave | 912 MB | `[C]` [`P6-01-CORPUS.md`](research/P6-01-CORPUS.md) §5 |
| Startup p50 / p95 | 158 ms / 181 ms | `[C]` same |
| Tasks (threads + processes) per Raptor | ~153 | `[C]` same |

### 1.2 What the host can hold

| Bound | Value | Reading |
|---|---|---|
| **Safely measured concurrently** | **4 Raptors** | `[C]` the 2026-12-16 real-Chrome bench completed waves 1 and 4 cleanly (1/1 and 4/4; PSS wave peak 351,662 / 975,937 KB; per-Raptor p50 221,578 / 134,914 KB, p95 351,662 / 282,523 KB; fds 443 / 1,934; zombies 0; 0 leftovers); 4 remains the measured safe ceiling. |
| Arithmetic ceiling by the shared pid cgroup | **~6 Raptors** | `[C]` `pids.max=1000` ÷ ~153 tasks/Raptor; **not a capacity number** — wave 6 actually failed (2/6) at sampled `pids.current` 957/1000 (Chrome `failed to spawn thread ... Resource temporarily unavailable`; 3 transient zombies reaped; 0 leftovers), reproduced in an earlier run (1/6). Fewer if other lanes run Chrome. |
| Capacity by memory, 8 GB budget | **22 Raptors** | `[C]` [`P6-01-CORPUS.md`](research/P6-01-CORPUS.md) §5 (memory-only estimate); planning with a 400 MB/Raptor p95 guard + 2 GB reserve gives **15** ([`RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md) §14). |
| Capacity at 25% of available memory (~30 GB of 121,624 MB available) | **81 Raptors** | `[C]` same. |
| **>100 Raptors/host** | **Not demonstrated** | `[C]` never reached; the pid cap prevents measuring it here. |

The practical limit in this container is **not memory**: it is the shared pid cgroup. On a
host without that cap, memory would allow ~22 Raptors under an 8 GB budget and ~81 at 25% of
available memory `[C]`. Neither number was run to completion, and neither is a product
claim. The 8-Raptor burst failed with `fork: Resource temporarily unavailable` in Chrome's
crashpad `[C]` (`P6-01-CORPUS.md` §5), and the dedicated wave-6 attempt failed the same way.
The relay `hunt` now refuses overload with a typed error before spawning any Raptor
(weighted admission + bounded queue; `OPENCODE_BROWSER_HUNT_MAX_RAPTORS`,
`OPENCODE_BROWSER_HUNT_MAX_INFLIGHT`, `OPENCODE_BROWSER_HUNT_MAX_QUEUE`, clamped 1–8 / 1–8 /
0–8, defaults 8/8/8; [`CAPACITY-ADMISSION.md`](research/CAPACITY-ADMISSION.md) §4.1).

### 1.3 Latency and throughput under the same host

| Metric | Value | Source / caveat |
|---|---|---|
| AX end-to-end p95, 5k nodes | **375 ms** O2 / **613 ms** debug; final Phase 3 gate re-run **462 ms** (p50 381 / max 492, n=30) | `[C]` [`PERCEPTION.md`](PERCEPTION.md)-related gate in [`ROADMAP.md`](ROADMAP.md) §12 |
| AX e2e p95 under contention | dedicated isolated run 2026-12-16 @ `9f14af6`: debug p95 **741 / 674 / 868 ms** (3 sequential runs; p50 600 / 583 / 619) — all pass the debug budget (<1000 ms), **none below the 500 ms O2 budget**; release-profile re-measure 2026-12-16 (`--release`, `opt-level="z"`, loadavg 28–38): **FAIL 586.7 ms / FAIL 610.3 ms / PASS 491.0 ms** (1/3 under 500 ms); historical release attempts 518.75 ms FAIL / 481 ms PASS (loadavg ~30) | `[C]` finding M3 (**still open**), [`V1-BACKLOG.md`](V1-BACKLOG.md) §1 |
| AX prune CPU p95, 5k | 5.20 ms (no regression vs baseline) | `[C]` [`V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md) §4.1 |
| Token reduction, 12-page corpus | median **92.30%** (`o200k`, provisional target) | `[C]` [`P6-01-CORPUS.md`](research/P6-01-CORPUS.md) neighbours; [`V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md) §1 |
| HumanControl input→paint p95 | **66.9 ms** in the stress lane (gate ≤250 ms); 54–71 ms in three earlier rounds | `[C]` [`V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md) §4.1; [`ARCHITECTURE.md`](ARCHITECTURE.md) §5 |
| Stream throughput | 59.9 fps full stream; crop 400×200 ~9.3 fps | `[C]` [`V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md) §4.1 — crop is poll-based, not continuous video. |
| 1 h soak (Phase 1 harness) | requested 3600 s, elapsed 3600.16957 s; RSS slope −0.1 kB/s; fds 10→10; threads 6→6; zombies 0→0; 7 passed / 0 failed | `[C]` [`ROADMAP.md`](ROADMAP.md) §12 Phase 1 — **not re-run** in the Phase 7 stress lane. |
| MCP surface | 35/36 tools OFF, 46/47 ON (Labs off/on), protocol v3 intact | `[C]` [`V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md) §5 |

A performance number is only valid with its environment named: the same AX test flipped
between FAIL and PASS on the same host depending on neighbouring load `[C]` (M3), and the
dedicated 2026-12-16 runs under loadavg 21–32 produced only debug numbers, so no 500 ms pass is
claimed.

### 1.4 Why these numbers are not a product promise

- One Chrome version, one x86_64 host, one launch configuration, inside a shared cgroup
  `[C]`.
- p95 from a small sample (7 Raptors for the capacity wave), with PSS apportioning shared
  memory `[C]`.
- No test was run up to the memory limit, deliberately `[C]`.
- ARM Chrome exists but **Rowser has not measured it**; all numbers above are x86_64 `[C]`
  (see [`RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md) §6.1).

## 2. Detection and egress measured (not stealth)

### 2.1 The P6-01 corpus

| Metric | Value |
|---|---|
| Sessions | **216** (14 loopback fixtures + 202 public: 186 default + 16 Flank) |
| Public outcome | **121 `ok` × 81 `blocked` × 0 `inconclusive`** |
| **Blocked** | **40.1%** (default 40.9%, Flank 31.2%) |
| HTTP status | 200: 141 · 202: 1 · 403: 54 · 429: 6 |
| Blocks served as 200/202 challenge pages | 21 |
| Challenge families observed | PerimeterX/HUMAN (`px-captcha`) 14 · Cloudflare (`challenges.cloudflare.com`) 8 · Cloudflare title/`cdn-cgi` 6 · DataDome 6 · hCaptcha 6 · "access denied" 6 · AWS WAF 1 |

`[C]` [`P6-01-CORPUS.md`](research/P6-01-CORPUS.md) §3–§4.

### 2.2 Why 40.1% is not a stealth result

- The measured tells were present in **202/202** public sessions: `navigator.webdriver=true`,
  `HeadlessChrome` UA, 800×600 screen, WebGL unavailable `[C]`.
- **No tell discriminates** blocking: the same tells appear in the 81 blocked and the
  121 ok sessions `[C]`.
- The corpus used a **single egress** and one profile; IP reputation and headless tells
  cannot be separated `[C]`. Supporting evidence: `curl` from the same host already got 403
  from stackoverflow.com, zillow.com, datadome.co, akamai.com, paypal.com and ebay.com `[C]`.
- Cloudflare, Google, GitHub and Imperva served the headless Raptor normally, while
  nowsecure.nl and zillow.com blocked 100% `[C]` — the block is site policy/reputation, not a
  uniform property of headless.

Therefore trigger 2 of §12-6 (" >30% of sessions blocked **by** CDP/headless tells") is
**numerically exceeded but undefined, not satisfied**: attribution is unproven `[C]`
([`ARCHITECTURE.md`](ARCHITECTURE.md) §4, [`P6-01-CORPUS.md`](research/P6-01-CORPUS.md) §7). The 40.1%
is a measurement of how the web treated one headless Raptor from one egress; it is **not**
evidence that Rowser is or will be undetectable.

### 2.2.1 What Rowser does not promise

No bypass, no solver, no captcha farm, no "stealth mode". CAPTCHA, 2FA, passkeys, consent and
payment are human gates (Flare/HumanControl/`handoff`). A proxy changes the egress IP; it
does not make the browser undetectable `[P]` (same conclusion as
[`RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md) §10).

### 2.3 Egress controls measured

`[C]` ([`EGRESS-MEASUREMENTS.md`](research/EGRESS-MEASUREMENTS.md)):

- Proxy per Raptor through `--proxy-server`; distinct egress IPs measured (loopback binds
  127.0.0.1/127.0.0.2); `proxyBypassList` honored; DNS resolved at the proxy for proxied hosts.
- **407 authenticated through the tool: closed for HTTP and HTTPS CONNECT** via
  `flank.proxyRef` + `Fetch` (`proxied-ok`; CONNECT tunnel bytes > 0). The credential is
  zeroized, `Debug`-redacted, never in argv/URL/log.
- Not measured: public egress, public STUN, formal DNS-leak interception, SOCKS5/Digest/NTLM
  auth. WebRTC **does not follow** the HTTP proxy (srflx candidate revealed the host on
  loopback STUN). A TLS page through the authenticated CONNECT needs a pinned test
  certificate; production adds no insecure flag.
- Limits: capability mint fails closed on the `proxyRef` path; child-session auth is
  best-effort.

## 3. Numbers that are illustrative copy, not facts

The visual concept uses counters that have **no telemetry behind them today**. They come
from the wireframe/concept copy, not from the engine `[C]`
([`LIMITATIONS.md`](LIMITATIONS.md) §1; [`V1-UI-UX.md`](V1-UI-UX.md) §11;
[`V1-VISUAL-DISCOVERY.md`](V1-VISUAL-DISCOVERY.md) §2.4; PRODUCT-VISUAL §8 corrections
C11/C12/C15).

| Copy | Status |
|---|---|
| `64 slots` / idle-slot counter | **Not a fact** — no idle-slots endpoint; the real `PackLimits` defaults are 16 Raptors / 32 contexts / 128 CDP in flight. |
| `65%` aggregate progress | **Not a fact** — no aggregate progress endpoint; the UI should render progress as unknown (hatched). |
| `0m42s` elapsed timer | **Not a fact** — no per-Hunt elapsed telemetry in the product surface. |
| `0 Flares` | **Not a fact** — no Flare counter endpoint. |
| `Pack online · N Raptors` | Not exposed today. |
| `Chromium //content` label in concept art | **Not true** — `//content` is not built; the engine is CDP/headless Chromium today. |

Rule `[P]`: a counter is drawn only when a metadata-only endpoint backs it. Until then the
UI shows `unknown`, a hatched bar, or nothing. Illustrative art must stay labeled as a
concept. These numbers must never appear in launch copy, docs, or a demo as if measured.

## 4. Sizing and cost planning

### 4.1 Inputs and assumptions

Measured inputs `[C]`: PSS p50/p95 above, startup, ~153 tasks/Raptor, safe 4 concurrent.

Planning assumptions `[P]` ([`RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md) §2):
**400 MB per Raptor** (p95 rounded up), **2 GB reserved** for OS + relay + page cache per
worker, **0.3 vCPU per actively browsing Raptor** (not measured; the corpus measured memory
and startup, not CPU), 0.5–1.5 vCPU for a streamed Raptor from earlier internal research.

### 4.2 Pilot deployment

> **Superseded for V1 cost (2026-12-16, operator directive; lane `f8-infra-lowcost`):** Rowser
> is a pluggable control plane/engine consumed by external agents and models
> (Codex/GPT/Claude/local/BYO key) via MCP/CLI/API/adapters; V1 does **not** embed OpenCode and
> provisions no OpenCode server/DB/volume, OpenBao, panel, Postgres or OTel. The recommended P0
> is **one scoped x86 host 4/8 GB** (≤8/16) with the relay co-located, admission 4–8 + bounded
> queue, a BYO external agent and €0–3.20 encrypted backup: **≈ €6–20/month excl. VAT**
> (typical €8–15) instead of the CPX42+CAX11 baseline below (€65.98–76.48), saving
> ≈ €46–71/month. Dated prices, trade-offs and P1/P2 triggers:
> [`RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md) §14 and
> [`LOW-COST-V1.md`](research/LOW-COST-V1.md). **No purchase or provisioning was done**;
> provider/plan and the monthly ceiling are operator gates.

Historical baseline (pre-2026-12-16 research; kept for comparison):

| Item | Price | Source |
|---|---|---|
| Worker: Hetzner **CPX42** (8 vCPU / 16 GB / 320 GB, x86_64) | **€59.49/month** HEL1 · €69.99 NBG1 | `[E]` vendor list price 2026-12-16 |
| Control plane: Hetzner **CAX11** (2 vCPU / 4 GB / 40 GB) | **€6.49/month** | `[E]` same |
| **Total (excl. VAT)** | **≈ €66–76/month** (≈ **$71–82** at 1 EUR = 1.0733 USD) before proxies, backups, object storage | `[P]` arithmetic on `[E]` prices |

This matches the order of magnitude of the architecture decision recorded in
[`ARCHITECTURE.md`](ARCHITECTURE.md) §3 (CAX11 + CPX42), with the CPX42 price varying by
location.

### 4.3 How many Raptors fit a 16 GB node

Planning arithmetic `[P]` ([`RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md) §5.1):

- **By memory:** `floor((16 − 2) / 0.4)` = **35 Raptors**.
- By CPU for active headless browsing: `floor(8 × 0.8 / 0.3)` ≈ **21**.
- By CPU for streamed live view: `floor(8 × 0.8 / 1.0)` ≈ **6**.

**35** is a planning number, not a measurement; a heavy page can exceed 400 MB. **Admission is
4–8 concurrent Raptors** (implemented as a bounded admission gate in the relay): 4 is the
measured safe ceiling, 8 requires a real pids budget and a dedicated-host measurement. A
bounded queue, not the OOM killer, must reject a Hunt.

### 4.4 Cost per Raptor and per Hunt

`[P]` arithmetic on `[E]` prices (node-class comparison; for V1 cost see the low-cost P0 in §4.2):

| Node | €/Raptor-month (memory column) |
|---|---:|
| Hetzner CX43 16 GB x86 | €0.47 |
| Hetzner CAX31 16 GB ARM | €0.61 |
| Hetzner CPX42 16 GB x86 (measured baseline) | €1.70 |
| Railway 16 GB + 8 vCPU | ≈ $9.14 |

A Hunt is small next to an always-on node: 8 Raptors × 15 min on CPX42 ≈ **€0.0047** `[P]`.
Plan capacity as a fixed floor plus a queue, not per-Hunt cost. Egress can invert this:
Hetzner includes 20 TB/month and displays ~€1/TB after it, while Railway charges $0.05/GB
(10 TB ≈ **$512** at Railway vs €0 at Hetzner) `[E]/[P]` (§5.4 of the research).

x86_64 stays the P0 worker because every measured Rowser number is x86_64; ARM is cheaper per
GB but unmeasured for Rowser `[P]` ([`RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md) §6.1).

## 5. Trust model

### 5.1 Assets and boundaries

| Principal | Can | Cannot / limit |
|---|---|---|
| **Agent (MCP client)** | Call tools, read page content and metadata, request fills, open a Flare. | See a secret value, receive a takeover token, bypass origin/tab binding. |
| **Rowser pack (relay/control plane)** | Resolve `vault://`, mint capabilities, hold leases, pause a Raptor, emit metadata-only audit. | Be trusted with the page: page content is untrusted input, not instructions. |
| **Raptor (Chromium process)** | Isolate one identity: profile, proxy, storage, CDP endpoint. | Be an OS sandbox; protect against a determined page exploit inside the browser. |
| **Page content** | Request resources, run JS, try to fingerprint or challenge. | Directly write outside its Raptor; it is data, never instructions to the agent. |
| **Vault / OpenBao** | Store secrets; resolve refs for the relay. | Return a value to the agent or the model. |
| **Human** | Take over a paused Raptor, solve a CAPTCHA, approve 2FA/consent/payment, manage the vault in the panel. | Receive a token in chat; the token is delivered out of band. |

### 5.2 Zero-trust controls delivered `[C]`

- Raptor launch is fail-closed: typed `isolated_context_not_available`, loopback DevTools,
  temporary `0700` profile, kill + profile removal on failure, **never** a fallback to the
  user's profile ([`SECURITY.md`](SECURITY.md) §4).
- Capability HMAC v1 bound to `(ref, origin, tab, fh)`; single-use `jti`, replay cache,
  generic 403 without a value oracle; lease fencing per tab; origin checked byte-by-byte.
- Blind fill resolves inside the relay, rechecks frame/generation at fill time (TOCTOU),
  resolves once even on retry.
- `execute` refuses the caller's evaluation paths in a tab that holds a secret (P0-R3,
  qualified: it is not a general sandbox).

### 5.3 Blind secret and B10 `[C]`

- The agent sees only `vault://` refs and `{ref, target, filled: "[hidden: N characters]"}`.
  There is no reveal tool; rotation/reveal are human panel actions.
- Per-tab `ScopedSecretRegistry` stores zeroizing values, fails closed on quotas, wipes on
  clear/close/drop, and audits `vault.registry_cleared` without a value.
- **B10:** while a password is revealed (`type=text`), snapshot, screenshot, HAR, recording,
  PDF, eval, SoM and the human stream are blocked until it is masked again. Pixels are not
  redacted; the protection is **not capturing**.
- Audit is metadata-only: closed fields, ids, `tab_hash`, `jti_hash` (16 hex, a separate
  domain), structural reason; never a value, seed, code or readable ref.

### 5.4 Human in the loop `[C]`

Lease per Raptor/tab/origin/challenge; `rstr1` token single-use, TTL 1–300 s, bind to the
challenge, delivered out of band; rotating resume ticket; replay/revocation/rate-limit
(>5 failures/10 s); second operator gets `busy` without spending the token; 5 s disconnect
grace then `human_disconnected`. Only the blocked Raptor pauses. **No solver or bypass
exists**: the human resolves, Rowser relays crop + input.

### 5.5 Metadata-only observability `[C]`

`rowser-pack` telemetry emits Swarm ids/outcome/duration only. `AuditRecord` and
`PauseJournal` carry ids, origin, closed enums, TTL and outcome, with an in-memory cap
(10k). `StreamMetrics` exposes `frames_sent`/`dropped_frames`/`coalesced_frames`/
`status_dropped`. No page text, typed text, token or frame is logged.

### 5.6 What is not guaranteed (honest limits)

| Limit | State |
|---|---|
| Capability enforcement | Default **off** in production; operator decision. |
| `execute` | Qualified guard, **not** an OS sandbox. |
| Pixels | Not redacted; a revealed password must be masked before any capture. |
| Secret registry | Memory only; restart loses it; `values()` returns plaintext copies. |
| Replay caches | In memory by default; durable metadata-only store opt-in by env (`OPENCODE_BROWSER_TOTP_REPLAY_PATH`/`OPENCODE_BROWSER_OTP_REPLAY_PATH`), not wired to the relay by default. |
| Imprint key | Environment variable only; no KMS/rotation; no real IndexedDB. |
| OpenBao | Resolver opt-in; real OpenBao/TLS not measured; no env/plaintext fallback. |
| OTP mailbox | IMAP TLS 993 transport delivered 2026-12-16 (`TlsImapTransport`, verification always on); the real mailbox is a human `handoff` and the relay wiring is not done. |
| Extension path | Debugger infobar visible; enterprise policy can block `chrome.debugger`. |
| MCP client | Receives page content; it is not a trusted display. |
| Flare transport | WS loopback/JPEG; WebRTC/QUIC not started; UI is spec. |
| State durability | Leases/tokens/audit/journal are largely in memory or single-host. |

### 5.7 Egress and anti-bot posture

Per-Raptor proxy is the isolation unit; 407 auth is measured for HTTP and CONNECT. WebRTC/UDP
is a separate channel and does not follow the HTTP proxy (measured locally). Public egress,
public STUN and a formal DNS-leak test are not measured. Anti-bot outcomes are site policy +
IP reputation + tells mixed together; Rowser neither attributes them without controlled
egress nor promises to defeat them. The product answer is isolation, honesty and human
handoff.

### 5.8 Privacy and LGPD posture

`[C]` technical posture: data minimization (metadata-only logs, no page text), secrets kept
in the Vault/panel rather than prompts, Imprints encrypted with the key outside the
snapshot, human gates for CAPTCHA/2FA/passkey, and no PII or secret in the documentation
corpus.

`[P]` What that is **not**: a compliance certification. LGPD (or GDPR) obligations depend on
the deployment, the operator as controller, retention, legal basis, data-subject requests and
processor agreements. No retention policy exists beyond the in-memory audit caps today, and
no legal review is claimed here. The operator decides the deployment's privacy terms; this
document only states which data Rowser does and does not handle.

## 6. Resolution plan (measurable)

The point of this plan is to replace planning numbers and open gates with evidence. Each
item has an observable acceptance; none of them is promised as delivered.

### P0 — next, blocks honest claims

| # | Goal | Experiment | Acceptance evidence |
|---|---|---|---|
| P0-1 | **Attribute the P6-01 block rate (controlled egress)** | Re-run the same 216-session corpus from a clean proxy + fresh profile vs the current egress, same Chrome/config. | Per-tell and per-site comparison published; the block is attributed to tells or to reputation, or explicitly declared undecidable. No stealth claim in either direction. Feeds §12-6 trigger 2 only with attribution. **PARTIAL 2026-12-16:** opt-in clean-egress/fresh-profile harness prepared (`research/P6-01-EGRESS.md`); loopback proxy fixture validated PASS (`BROWSE_TEST_P6_EGRESS_FIXTURE=1`, 0.57 s); host has no clean second egress → operator gate. |
| P0-2 | **Measure real capacity and admission** | Capacity waves on a dedicated host without the shared pid cap: 1, 2, 4, 8, 16, 32… until the memory or pids limit; record PSS p50/p95, startup, pids/Raptor, failures. | **PARTIAL 2026-12-16** ([`CAPACITY-ADMISSION.md`](research/CAPACITY-ADMISSION.md)): admission implemented (weighted gate + bounded queue, env-clamped) and waves 1/4/6 measured on the shared host (4 clean and safe; wave 6 partial failure at the pid cap, not a number). A dedicated host without the shared pid cap is still due; replaces "4 safe / ~6 / 22 / 81" only when measured there. >100 only if measured. |
| P0-3 | **CEF runtime spike** | Run the pinned prebuilt CEF `156.0.35+…8078.149` in a minimal host and drive one page through `ContentEngine` (load, JS, AX snapshot, act). | **DELIVERED with limits 2026-12-16** ([`CEF-RUNTIME-SPIKE.md`](research/CEF-RUNTIME-SPIKE.md)): minimal C++ CEF host headless without X11 speaking HostOp JSONL v1, driven through `ContentEngine`/`HostBackend`; handshake 93 ms, navigate 43 ms, smoke 737 ms; open/read/fill/click/close real, **AX honestly `Unsupported`**, no parity measurement. §12-6 remains open; no `//content` promise. |
| P0-4 | **Rowser profile default ON + daemon/doctor** | **DELIVERED 2026-12-16** (`p9-rowser-profile`, `p9-daemon-doctor`): `rowser` profile ON, legacy OFF, overrides `--profile`/`ROWSER_PROFILE`/boolean envs; read-only `rowser doctor [--json]` + `deploy/` artifacts. | Counts per profile preserved (35/36 legacy and 46/47 Rowser), tests for both profiles, one-env rollback, doctor metadata with zero writes. Relay `:19988` untouched; live switch = operator gate. |
| P0-5 | **Documentation canon** | One current truth per canonical doc; dated history moved to an index under `docs/rowser/history/`; no session-scratch paths or superseded truths. | Link check passes; claims scan finds no `//content`/GA/stealth/fake-number claim; no superseded truth in the same document. |

### P1 — after P0 evidence

- **ARM A/B:** same corpus and capacity waves on CAX31; decide a tolerance before looking at the result.
- **Second worker + queue + drain:** relay on a dedicated control node, cold standby, documented RPO/RTO.
- **Durable security state:** replay store exists but is opt-in and not wired to the relay; journal/leases across restarts; real OpenBao/TLS resolver; OTP mailbox via `handoff`.
- **Imprint completeness:** wire or remove profile-copy; real IndexedDB decision; KMS/rotation for the key (A1/B1 are fixed).
- **Target tokenizer:** resolve LA-P1-03 and re-measure AX token cost.
- **Product UI MVP:** Handoff queue first, with real metadata-only endpoints for any counter shown (otherwise omit).
- **Metrics decision:** make C11/C12/C15 real telemetry or remove them from copy.

### P2 — scale and the long horizon

- **>100 Raptors** on bare metal (AX42/AX102 class) with a formal SLO and admission control.
- **Engine decision** after the CEF spike: stay CDP/headless, adopt CEF as host, or open `//content` only if §12-6 evidence and staffing justify it.
- **HA/multi-region control plane** once there is more than one worker.
- **Agent interop** (A2A/MCP extensions) only if a concrete integration asks for it.
- **Multi-tenant private cloud** with the trust boundaries of §5 re-audited per tenant.

## 7. Links

- Measured state: [`V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md) · [`ROADMAP.md`](ROADMAP.md) · [`P6-01-CORPUS.md`](research/P6-01-CORPUS.md)
- Limits and backlog: [`LIMITATIONS.md`](LIMITATIONS.md) · [`V1-BACKLOG.md`](V1-BACKLOG.md)
- Engine: [`P6-ENGINE.md`](research/P6-ENGINE.md) · [`ENGINE-EVAL.md`](research/ENGINE-EVAL.md)
- Trust: [`SECURITY.md`](SECURITY.md) · [`VAULT-AUDIT.md`](VAULT-AUDIT.md) · [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) · [`IMPRINT.md`](IMPRINT.md)
- Egress: [`EGRESS-MEASUREMENTS.md`](research/EGRESS-MEASUREMENTS.md)
- Sizing sources: [`RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md) · [`RESEARCH-MODERN-BROWSERS-AGENTIC.md`](research/RESEARCH-MODERN-BROWSERS-AGENTIC.md)
- Vision: [`VISION.md`](VISION.md) · Docs index: [`README.md`](README.md)
