# Rowser — Architecture (Phase 0 and the phase 1–6 design)

> **Current state (2026-12-16):** pilot 0.0.1, not GA; formal acceptance = operator;
> §12-6 remains open. This is the architecture of the Rust control plane (relay/CLI/MCP)
> that drives Chrome-family via extension (protocol v3) and Firefox-family via WebDriver
> BiDi (beta). The `rowser` binary runs the Rowser profile by default (46/47 tools); the
> legacy `browse`/`ephemeral-browse` aliases stay OFF (35/36). Source of truth for the code:
> `rust/crates/*`. Dated integration log moved to
> [`history/ARCHITECTURE-LOG.md`](history/ARCHITECTURE-LOG.md); canonical index
> [`README.md`](README.md); limits [`LIMITATIONS.md`](LIMITATIONS.md).

## 1. What exists today (do not invent beyond the code)

`rowser` is a **Rust control plane** (crates `browse-*` + `rowser-vault`/`rowser-flare`) that
drives browsers:

| Crate | Role |
|---|---|
| `browse-core` | Pure contracts: traits `BrowserDriver`/`TabDriver`/`CaptureDriver`, secrets + zeroize, origin/sha256, per-tab registry. |
| `browse-cdp` | CDP client: frames/OOPIF, eval, input, network, screencast, screenshot/PDF; `browser.rs`: Raptor browser-level driver (`launch_raptor`/`FlankConfig`, process-per-Raptor; `RaptorDriver::send_browser_command` raw browser-level, used by `browser_context_lifecycle` — 100 create/dispose inside the Raptor process, `ace2d10`). |
| `browse-bidi` | WebDriver BiDi (Firefox/Zen). |
| `browse-page` | 18 page tools (+ `vault_totp` via `rowse_tools()` in the Rowser profile): snapshot, actions, emulate, challenge, hitl, fill_secret. |
| `browse-capture` | 11 tools: screenshot/diff, PDF, network/HAR, console, recording, extract, download/jobs. |
| `browse-relay` | Relay: extension WS (protocol v3), tabs, handoff, lease, settings, guardrails, secret resolver. |
| `browse-script` | `execute` (Playwright-style QuickJS). |
| `browse-conformance` | Cross-driver sweep CDP × BiDi. |
| `rowser-vault` | Offline lib: `SecretValue` (zeroize/redacted) + injectable TOTP RFC 6238/4226; dependency of the relay/page, used by `vault_totp` in the Rowser profile. |
| `rowser-flare` | Lib: single-use HMAC token + per-Raptor pause actor + `EventLog`/`PauseJournal`; `request_flare` was unified into `HumanControl` (`FlareActor`, `8304a9c`); WebRTC/QUIC transport not wired. |
| `rowser-raptor` | Lib (P1-06): per-Raptor actor — states, bounded `mpsc` + `oneshot`, own parent→child cancellation token, no `Mutex`, pause/resume and `Failed`→replacement via `attach`. Injectable executor; real driver adapter is P1-07/P1-08. |
| `rowser-pack` | Lib (P1-07/P1-13/P1-12): `PackLimits` + RAII semaphores, `JoinSet` scheduler, `Hunt` validate/barrier/`CollectAll`/`FailFast`/timeout/drain, metadata-only telemetry (Swarm ids only), failpoints/supervisor behind the `fail` feature. The `hunt` tool (P1-09) is registered in the Rowser profile on top of this crate, with a `supervise` arg (default `true`, `CollectAll` only; replaces ≤1× `driver_lost` — single test `hunt_kill_supervisor`, `dd41727`). |
| `rowser-stream` | **Merged into the integration @ `3cc43c1`** (was P0 prototype `1abf27f` + P1 evolution `86833c0`): native `HumanControl`/`SessionLease`, single-use `rstr1` token, binary JPEG WS with ack, full CDP input, `GatedTab`, pixel-crop, `WebhookNotifier` and metadata-only audit. `human_control` tool in the relay, Rowser profile (`659309c`). |
| `rowser-engine` | **New in Phase 6 (P6-05 `e3f16ad`, merge `8b14bf0`; `p6-05b` `46f4406`, integrated @ `2716885`):** `trait Engine` boundary (= one Raptor and its tabs) with a `CdpEngine` adapter over `browse-cdp`/`browse-core`, minimal AX parser without `value` (caps 20k/2M) and a conformance suite. `ContentEngine` moved from the Wave 1 fail-closed seam (17 tests) to driving a **separate host process** over closed JSONL v1 (`HostBackend`/`HostConfig`; `EngineConfig.content_host`; `rollback()` resets the host) — **26 tests** in the crate, with contract parity ×`CdpEngine` and rollback with tripwire proven **over an in-memory host double** (no `capture()`; no real CEF/Chromium host). Default `Cdp`; phases 1–5 not coupled to `cxx` (no `cxx` in `Cargo.lock`). Details in [`P6-ENGINE.md`](research/P6-ENGINE.md) §5–§6. The C++ scaffold lives outside the Rust workspace in `engine/**` (P6-04). |
| `browse` (package `rowser`) | `rowser` CLI/MCP binary (alias `ephemeral-browse`), setup, update, `mcp serve`/`serve`. |

Current topology:

```text
agent (MCP stdio) ──► rowser mcp (stdio) ──HTTP──► rowser serve (relay :19988)
                                                      │
                                   ┌──────────────────┴─────────────────┐
                                   ▼                                    ▼
                         Chrome extension (protocol v3)          WebDriver BiDi
                         chrome.debugger per tab                 (Firefox/Zen)
                         (user's single profile)                 (process per profile)
```

- The live extension (0.3.1 on the remote Chromium) speaks protocol v3; pairing
  `opencode-browser-pairing-v3`, env `OPENCODE_BROWSER_*`, ports `19988` + fallback
  `19990–19997` and state directories remain untouched in Phase 0.
- **There is no** built `//rowser`/`//content` embedder, multi-context Chromium pool,
  real IndexedDB snapshot, SOCKS auth measured in the driver, WebRTC/QUIC transport,
  Chromium build, K8s/Terraform. **There is a scaffold outside the Chromium tree**
  (`engine/**`, P6-04 `f0bcc4a`): minimal C++ `core/` + bidirectional `cxx` hello-world
  bridge standalone 5/5 in `engine/rust/rowser-ffi` — no checkout, no
  `gn gen`, no Chromium build (infeasible on the lane host); and the Rust
  boundary `rowser-engine` (P6-05/`p6-05b`) **without** linked FFI — `ContentEngine`
  talks to the host over stdio JSONL, not via `cxx` in the workspace. (HTTP 407 proxy auth **exists** in the driver via
  `flank.proxyRef`+`Fetch` pump, `a373bc7`.) **There is
  partial, exposed through the Rowser profile:** Raptor = its own headless Chromium process via
  `browse-cdp::browser::launch_raptor` (`driver:cdp:<raptor_id>` driver in the relay, direct
  tabs), 11 Rowser tools (10 from the relay: `spawn_raptor`/`destroy_raptor`/`ax_snapshot`/`act`/
  `imprint_save`/`imprint_clone`/`request_flare`/`vault_fill`/`hunt`/`human_control`, +
  the page's `vault_totp`), encrypted imprint (atomic 0600 store only with a stable env key;
  cookies + local/sessionStorage, `PartialCapture` without IndexedDB), `request_flare`
  unified into `HumanControl` (`FlareActor`, `8304a9c`) and the libs
  `rowser-raptor`/`rowser-pack` (actor + scheduler/Hunt;
  `hunt` v1 registered without `steps`/JS). The Swarm taxonomy remains a
  target/semantic layer outside these crates.
- Blind security already exists and is preserved: `fill_secret` with HMAC capability v1, bind
  `ref/origin/tab/fh`, replay cache, opt-in lease, egress guards and revealed-password guard
  (details in [`SECURITY.md`](SECURITY.md)).

## 2. Honest gap vs the Gemini spec (6 pillars)

| Gemini pillar | Exists today | Real gap | Close without `//content` (phases 1–5) | Requires `//content` (phase 6) |
|---|---|---|---|---|
| 1 Process topology | Tokio relay + MCP; extension in the user's Chrome; direct BiDi (≤8 drivers) | No own pool, no BrowserContext/StoragePartition, no K8s/Terraform | Launch a headless Chromium pool via `browse-cdp` (`--user-data-dir` per identity already tested) | `//content` embedder, `NetworkContext`, own UI thread |
| 2 Raptor isolation & Imprint | Tabs in the same profile via `chrome.debugger`; no cookie/storage isolation | No isolated Raptor, no state snapshot/restore | `Target.createBrowserContext` (or process per identity), `Storage.*` + localStorage JS; IndexedDB custom dump/profile | `StoragePartition`, native CoW serialize/hydrate |
| 3 C++↔Rust bridge | Extension protocol v3 + WS; `browse-cdp`; `backendNodeId` internal only | No `cxx::bridge`/lock-free callbacks | CDP/BiDi adapters; expose `backendNodeId` as a stable ref in the AX snapshot | Bidirectional bridge + native callbacks |
| 4 Perception | Compact DOM/aria `snapshot`; `Accessibility.getFullAXTree` allowed but unused | No filtered AXTree with bounds/IDs, no SoM, no token measurement | Implement `ax_snapshot` in `browse-page` via CDP AXTree + `DOM.getBoxModel` | `ui::AXTreeUpdate` filtered in Rust in-process |
| 5 Zero-trust vault | `fill_secret`, HMAC capability, HTTP/OpenBao resolver, lease, zeroize in the core | OTP IMAP/webhook delivered in the crate (P5-07, IMAP TLS 993 transport 2026-12-16, real mailbox = `handoff`, not wired into Flare); TOTP in the Rowser profile (`vault_totp`); capability default off; injection via CDP/JS | Current resolver/capability + `rowser-vault` with TOTP RFC 6238/OTP IMAP/webhook ([`OTP.md`](OTP.md)) | `RenderWidgetHost` native channel |
| 6 Flare | Per-tab `handoff`, `hitl` (rect/crop/click), `demonstrate`, stream + single-use token | No WebRTC/QUIC, no `PausedForHuman`, no per-Raptor tunnel | Per-tab/Raptor pause + current transport; evolve the stream | Native E2E framebuffer/input |

## 3. Decisions already made (do not reopen)

1. Phases 0–5 on the **CDP/extension** base; `//content` only in phase 6 with an objective trigger and 1.5–2 C++ FTEs.
2. Phase 0 = minimal rename of the CLI/package to `rowser` (crates `browse-*`, env, dirs, protocol v3 and
   MCP surface preserved), alias `ephemeral-browse`, updater isolated from upstream.
3. Phase 1 = `Target.createBrowserContext` + Flank (per-context proxy; mandatory acceptance: distinct
   egress IP + 407 auth; fallback = process per identity). Track 1a process-per-identity and 1b
   dense contexts in the same process.
4. Imprint = cookies via `Storage.*` + localStorage via JS; IndexedDB via custom dump (or
   dedicated user-data-dir). Do not promise partition CoW without a fork.
5. Future hosting: Hetzner CAX11 + CPX42 ≈ US$ 81/month (control on CAX11, Rowser on CPX42);
   fallback exe.dev US$ 35–75 or Netcup ≈ US$ 38. Railway will be abandoned; nothing new on Railway.
   **Cost baseline superseded 2026-12-16** (operator directive): low-cost pluggable V1 ≈ €6–20/month
   on one scoped x86 host with the relay co-located, without embedding OpenCode or paying for the
   dev stack — see [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md) §4.2,
   [`RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md) §14 and
   [`LOW-COST-V1.md`](research/LOW-COST-V1.md). The Railway-abandonment decision stands.
6. Telegram leaves the priority list: `bot-gateway` frozen; do not evolve.
7. Live relay (`/root/.local/bin/ephemeral-browse`, port 19988) and extension are not touched in Phase 0.
8. **Human control is a native actor of the engine** (operator decision, 2026-12-15, ADDENDUM §7.2):
   `HumanControl`/`SessionLease` in the Raptor, `take_over`/`release` in the API/UX, same
   render/viewport/input/Flank/BrowserContext/lease/Flare pause pipeline; transport (WS/WebRTC/pipe) is an
   internal detail and never a "video stream" on the surface. The mirror-forwarder's `captcha-drag` is a
   temporary bridge; per-tab `handoff` is the fallback. **Flare Handoff/Human Relay is a first-class
   product capability (§7.1), not an ops stopgap.** Do not reopen without an operator decision.

## 4. Phases with acceptance criteria

Each phase is shippable in isolation and does not break previous production.

| Phase | Delivery | Technical base | Objective acceptance criteria |
|---|---|---|---|
| **0** (done in this session) | `rowser` CLI/package; alias `ephemeral-browse`; brand/docs; isolated updater; contract of the 9 tools | Fork @ `5d70108` | `cargo test --workspace --locked -- --test-threads=1` green with real Chrome; `cargo clippy --workspace --all-targets --locked -- -D warnings` = 0; `rowser --version` = `0.4.0`; `mcp`/`mcp serve`/`serve` unchanged; 35 MCP tools (pdf off) identical; `rowser update` without `OPENCODE_BROWSER_RELEASE_SERVICE` makes no network calls; live relay same pid/config; docs `ARCHITECTURE/MCP/SECURITY/BRAND/TOOLS`. |
| **1** | Isolated **Raptor** + **Flank**: N isolated contexts via CDP `Target.createBrowserContext` and/or headless Chromium process per identity; proxy/timezone/locale/viewport per Raptor | `browse-cdp` + headless Chromium pool | 2 Raptors do not share cookies/localStorage/storage (real test: cookie in A absent in B); `proxyServer` per context (or `--proxy-server` per process in fallback 1a) with distinct egress IP proven and 407 auth documented; `spawn_raptor` and `hunt` (barrier) working; no test touches the live relay. |
| **2** | **Imprint**: encrypted snapshot/restore (age/NaCl) of cookies/localStorage/IndexedDB; clone between Raptors | CDP `Storage.*`, per-origin JS, custom dump/profile | `imprint_save` writes only ciphertext + sha256; `imprint_clone` produces ≥2 Raptors logged in and isolated from each other; no secret/token in plaintext on disk/log; `imprint_save`/`imprint_clone` with a real test. |
| **3** | **Perception**: `ax_snapshot` via `Accessibility.getFullAXTree` + `backendNodeId` + bounds; SoM on demand; token measurement | current `browse-page` | ≥80% token reduction vs raw HTML on the test corpus; `eN` refs stable while the element exists; current snapshot preserved byte-for-byte; OOPIF covered or limitation documented. |
| **4** | **Flare**: per-Raptor HITL (`PausedForHuman`), pause only the blocked tab/Raptor; ephemeral single-use tunnel with TTL (current stream → WebRTC/QUIC later) | `handoff` + `hitl` + `browser-stream` | Pack siblings keep executing while one Raptor is in Flare; tunnel dies on resolve/timeout; single-use token proven; `request_flare` returns `{outcome}`; log without secret/code. |
| **5** | **Vault**: `rowser-vault` (OpenBao resolver + current capability), TOTP RFC 6238 and OTP IMAP/webhook before Flare; `zeroize` in Rust | current resolver/capability, OpenBao KV v2 | blind fill still has capability/replay/lease; TOTP auto-resolve proven with RFC 6238 vector; secret only in memory and zeroized; no value in log/snapshot. |
| **6** (trigger) | **Engine**: `//content` embedder + `cxx::bridge` only if necessary | Chromium source (+ CEF evaluated first) | **All** triggers: (1) production requirement impossible via CDP/headless after ≥1 cycle attempted with evidence; (2) measured impact (>30% sessions blocked by CDP/headless tells or >100 Raptors/host unreachable within budget); (3) ≥1 senior C++/Chromium + build/QA for ≥2 quarters approved. Operator decision. |

### Phase 1 prototype (branch `rowser-phase1`, commit `680b95d`)

Proof of concept in `rust/crates/browse-cdp/tests/browser_context.rs` (2 tests, Chrome for Testing
159 via direct CDP, without touching relay/extension/operator profile):

- `Target.createBrowserContext` ×2: `Storage.getCookies`, `document.cookie` and `localStorage` do not
  leak between contexts; `Target.disposeBrowserContext` invalidates the context.
- `proxyServer` per context routes HTTP through the fixture proxy (control without proxy = 0 requests);
  `Fetch.enable{handleAuthRequests:true}` + `Fetch.continueWithAuth{ProvideCredentials}` resolves
  `authRequired source=Proxy` (407 → 200).
- Not yet proven: HTTPS `CONNECT` tunnel with end-to-end auth, `proxyBypassList`, credentials in the
  URL/SOCKS, and whether `chrome.debugger`/the user's relay exposes `Target.createBrowserContext` (treat
  as a likely limit; an own headless pool is the phase 1 route).

### Phase 6 — measured state of the triggers (2026-12-15, Wave 1 @ `b6398f3` + `p6-05b` @ `2716885`)

> **P6-03 recorded:** operator directive of 2026-12-15 ~21:25 UTC to
> execute Phase 6 with a new top-level session. This is the recorded go; it does **not**
> declare the triggers below satisfied/signed nor formal acceptance
> (consolidation in [`P6-ENGINE.md`](research/P6-ENGINE.md) §1/§7):

| Trigger (§4, phase 6) | Measured | Honest reading |
|---|---|---|
| (1) Production requirement impossible via CDP/headless after ≥1 cycle attempted with evidence | No lane measured an impossible requirement on the current CDP path | **Not proven** |
| (2a) >30% of sessions blocked **by** CDP/headless tells | Corpus of 216 sessions: **40.1% blocked** (121 ok × 81 blocked, 0 inconclusive); tells (`webdriver`, headless UA, 800×600 screen, WebGL absent) in 202/202, **equal in ok and blocked**; single egress, no clean proxy | Number exceeded, **attribution not proven ⇒ trigger undefined**, not satisfied ([`P6-01-CORPUS.md`](research/P6-01-CORPUS.md)) |
| (2b) >100 Raptors/host unreachable within budget | By memory: 22 (8 GB) / 81 (25% of available); shared cgroup `pids.max=1000`: measured safe maximum 4, wave 6 failed at `pids.current` 957/1000 (2026-12-16), so ~6 is arithmetic only (wave of 8 also blew the cgroup) | **Not demonstrated** on this host |
| (3) ≥1 senior C++/Chromium + build/QA for ≥2 quarters approved | No evidence in the Wave 1 lanes (the P6-03 directive is a go to execute the phase, not staffing evidence) | **Not evidenced** — do not invent |

Beyond the triggers, §12-6 also requires honest CEF/bridge/parity/rollback:
**CEF evaluated with numbers and recommended, not superseded** (letter
of the criterion not met; prebuilt `156.0.35+…8078.149` measured, wrapper
179/179 in 19.0 s, and a **CEF runtime spike executed 2026-12-16**
(`f8-cef-host`, [`CEF-RUNTIME-SPIKE.md`](research/CEF-RUNTIME-SPIKE.md)): a minimal C++ host
speaking HostOp JSONL v1, driven through `ContentEngine`/`HostBackend`, AX honestly
`Unsupported` — still **no production engine and no browser parity**; the operator
decision/amendment on "CEF evaluated and passed over" is pending); `cxx` bridge
hello-world **standalone 5/5** without a Chromium tree (P6-04, re-measured 5/5
by `p6-05b` **without** linking to the workspace, Path B CEF recommended);
`ContentEngine` over a **host process** via closed JSONL v1 (`HostBackend`,
`p6-05b` `46f4406` @ `2716885`, crate **26 tests**) with **contract
parity ×`CdpEngine` and rollback with tripwire+Chrome proven** — over an
**in-memory host double** (`capture()` absent; AX/act/navigation of the
double), **without** a real CEF/Chromium host measured (no rendering/JS/RSS/
tells). Therefore §12-6 **remains not closed** even with `p6-05b`; see the
item-by-item table in [`P6-ENGINE.md`](research/P6-ENGINE.md) §7. No promise
of `//content`/CEF without evidence (C9).

## 5. Phase 1–5 details (design)

### Phase 1 — Raptor + Flank
- **Track 1b (dense):** one pinned headless Chromium per host, `Target.createBrowserContext`
  (`proxyServer`, `proxyBypassList`) per Raptor, `Target.createTarget{browserContextId}` for tabs,
  `Emulation.setTimezoneOverride/setLocaleOverride/setUserAgentOverride/setGeolocationOverride` per
  session. Risk: shared browser/net/renderer process (blast radius) — acceptable for logical
  cookie/storage isolation.
- **Track 1a (strong):** one Chromium process per identity with a dedicated `--user-data-dir` and
  global `--proxy-server`; unlocks Imprint via profile copy and real process isolation.
- **Mandatory acceptance of per-context proxy:** measure egress IP of two different contexts via a
  public/local endpoint and prove 407 auth (proxy requires credential; Chrome refuses credential in the
  URL — use `Fetch`/`handleAuthRequests` or a local proxy). Historical bug of ignored `proxyServer`
  requires a test pinned to the Chrome version. Documented fallback: process per identity.
- **CDP port:** loopback/UDS bind + mandatory local auth; never exposed on the network.
- **Measured limits (P1-11, [`CDP-LIMITS.md`](research/CDP-LIMITS.md)):** through the extension's tab session
  (`chrome.debugger`, Chrome 159), browser-level commands
  (`Target.createBrowserContext`/`disposeBrowserContext`/`getBrowserContexts`/
  `getTargets`/`attachToTarget`) answer `Not allowed` and
  `Emulation.setTimezoneOverride`/`setLocaleOverride` require trusted clients.
  Measured decision: **keep process-per-Raptor**; the extension stays in tab scope
  (Page/Runtime/DOM/AX/Network/Fetch/Input/Storage.getCookies, Emulation without
  TZ/locale) and the Raptor/browser level handles contexts, per-context proxy,
  TZ/locale, targets/child sessions and real isolation.

### Phase 2 — Imprint
- Cookies: `Storage.getCookies({browserContextId})` / `Storage.setCookies`.
- localStorage/sessionStorage: dump/restore per origin via a scoped page/isolated world.
- IndexedDB: there is no transactional CDP snapshot; track 1a copies a stopped profile; track 1b uses a
  custom per-origin dump (iterate objectStores) or accepts a documented limitation.
- Encrypt before persisting (age or NaCl/libsodium), key outside the snapshot; include `sha256` of the
  ciphertext and minimal metadata (`entries`, `bytes`, `origins`) — never plaintext.
- Clone only from an explicit `imprint_id` (the agent does not inherit another task's Raptor without a request).

### Phase 2 prototype (branch `rowser-phase2`, commit `83d8825`)

Proof of concept in `rust/crates/browse-page/tests/imprint.rs` (517 lines, 2 green tests +
clippy 0; `src/` untouched; real Chrome 159):

- Snapshot per `browserContextId`: `Storage.setCookies/getCookies` + `Runtime.evaluate` for
  `localStorage`/`sessionStorage`; envelope `{version, imprint_id, created_at, origins, entries,
  bytes, sha256, aad, ciphertext, nonce}` with ChaCha20-Poly1305, AAD `imprint_id|origin|version`,
  `sha256` of the ciphertext.
- Clone/restore in 2 contexts (B and C) via `Storage.setCookies` before navigation + storage script
  after navigation; B/C logged in and isolated from each other; pristine/default context without leakage;
  source A unchanged.
- Crypto: wrong key/tampered AAD/tampered imprint_id/tampered ciphertext fail; canary
  absent from the envelope in memory, stdout and disk (0 hits).
- Honest limits: IndexedDB outside the prototype; loopback HTTP origin; fixed test key/nonce
  (no RNG/rotation/OpenBao); 1 origin per envelope; Secure/Partitioned cookie keys not
  exercised.

### Phase 3 prototype (branch `rowser-phase3`, commit `ea7337c`)

Proof of concept in `rust/crates/browse-page/tests/ax_tree.rs` (309 lines, test only, `src/`
untouched; 1 green test + clippy 0) with real Chrome 159 and a rich fixture (form, password, select,
checkbox/radio, buttons, links, headings, table, list, iframe, verbose markup):

- `Accessibility.getFullAXTree` + `DOM.getBoxModel`/`getContentQuads` per `backendNodeId` →
  compact outline (290 raw nodes → 30 kept nodes, 27 with bounds); `eN` refs; name/value
  truncated; `type=password` field redacted (`value="[redacted]"`) with sentinel assert.
- Estimated tokens (`ceil(chars/4)` on both sides): HTML 13,920 chars ≈ 3,480 vs outline 1,391
  chars ≈ 348 → **−90.0%** (assert ≥80%); raw AX JSON 122,186 bytes → −98.9%.
- Real action by `backendNodeId` proven: click on a button (effect `#status`) and focus/fill
  of an input with the `input` event checked in the DOM.
- Honest limits: `getFullAXTree` of the main session did not include iframe/OOPIF
  (`--site-per-process`); the outline is an interactive+headings projection (lossy); the tokenizer is a proxy.

### Phase 3 — Perception
- `Accessibility.getFullAXTree` + `DOM.describeNode`/`DOM.getBoxModel{backendNodeId}` for
  `backendNodeId`, role, name, value, state, bounds.
- Filter in Rust (ignore invisible/generic/duplicate nodes), map stable `eN` refs, SoM
  on demand (overlay/annotated screenshot only when requested). Measure tokens against raw HTML and against
  the current snapshot; target ≥80% reduction without losing actionability.

### Phase 4 — Flare
- `PausedForHuman` state per Raptor, not per Pack; barrier/siblings continue.
- Reuse the current `handoff`/`hitl`/stream in the first delivery; single-use token with short TTL and
  tunnel destruction on resolve/timeout; WebRTC/QUIC is a transport evolution, not a prerequisite.
- Guards: never capture a revealed password; never log a code/captcha; output only `{outcome}`.

### Phase 5 — Vault
- Keep `vault://browser/<media>/<field>`, HMAC capability v1 and OpenBao paths (`browser/*`,
  `pii/*`); `rowser-vault` encapsulates resolver + capability + `zeroize`.
- TOTP RFC 6238 and OTP IMAP/webhook resolved **before** opening Flare when the site accepts it;
  the secret never leaves the resolver process.

### Phase 5 prototype (branch `rowser-phase5-totp`, commit `52631ed`)

New crate `rust/crates/rowser-vault` (787 lines, 12 unit + 6 integration tests; clippy 0):

- `SecretValue` without `Display`/`Serialize`, redacted `Debug`, `zeroize` on drop, `expose_secret`
  `pub(crate)`; strict RFC 4648 Base32 without optional padding.
- TOTP RFC 6238/4226 with HMAC-SHA1/256/512, 30 s step, 6–8 digits, limited skew, minimum secret
  16 bytes; injected clock; in-memory `ReplayCache` per step.
- Official RFC 6238 Appendix B vectors (T=59…20000000000) validated for SHA1/256/512; independent
  cross-check; skew ±1 ok/±2 fails.
- Limits at that prototype: no OpenBao/relay client yet. Since then (2026-12-16, `p8-auth-p1`):
  durable metadata-only replay store opt-in by env (`OPENCODE_BROWSER_TOTP_REPLAY_PATH` /
  `OPENCODE_BROWSER_OTP_REPLAY_PATH`) and `find_step` scans the whole skew window (no early
  return). HMAC/digests zeroized, but hmac crate internal state is library-owned.

### Phase 4 prototype (branch `rowser-phase4`, commit `15fed49`)

New crate `rust/crates/rowser-flare` (1712 lines; 25 passing tests, clippy 0, fmt 0):

- Token `flr1.<payload-b64url>.<mac-b64url>` with domain-separated HMAC-SHA256; bind
  `(raptor_id, tab_id, origin, exp_unix, jti)`; TTL 1–300 s (default 60 s); verification rejects
  malformed/signature/bind/expired/replay/full cache (fail-closed); wrong bind does not spend jti;
  `FlareKey`/token with `zeroize`/redacted Debug; in-memory replay cache with purge; RFC 4231
  unit vectors.
- Tokio actor per Raptor (bounded `mpsc` + `oneshot`; `watch` shutdown/exit) with states
  `Ready/Busy/PausedForHuman/Failed/Closed`; `request_flare` returns `FlareRequest` + `FlareAwait`;
  `resume`/`cancel`/timeout/drop resolve; `Tunnel` RAII closes on any exit.
- 3-Raptor test (virtual time): A pauses in Flare, B/C complete 6 units before A's `Resumed`;
  A returns to `Ready` only after resume; A's token verifies 1× and replay rejects; cancelling A does not
  cancel B/C.
- Limits: WebRTC/QUIC/stream transport not implemented (RAII guard only); MCP/relay integration not
  wired; key/rotation/OpenBao left for phase 5; token TTL × human timeout
  independent; in-memory replay cache.

### Partial integration (state measured 2026-12-15)

Source of truth: [`INTEGRATION.md`](INTEGRATION.md). Summary of the real state:

| Piece | State |
|---|---|
| Phase 0 | Done: `rowser` CLI/package, isolated updater, docs; default surface intact (35 Labs off / 36 registered) |
| Phase 1 (prototype + integration) | Prototype `browser_context.rs` proved isolation/proxy/407; **integrated = process-per-Raptor** (typed `launch_raptor` `isolated_context_not_available`, loopback endpoint, `0700` profile), without a `createBrowserContext` pool (P1-11 measured `Not allowed` via the extension — [`CDP-LIMITS.md`](research/CDP-LIMITS.md)); crates `rowser-raptor` (actor) and `rowser-pack` (scheduler/Hunt/telemetry) delivered and `hunt` P1-09 tool registered in the Rowser profile (v1 without `steps`/JS); Flank hardening + per-Raptor geo + egress/bypass/WebRTC via tool proven in real Chrome ([`EGRESS-MEASUREMENTS.md`](research/EGRESS-MEASUREMENTS.md), `4287ddc`; **authenticated 407 via tool CLOSED** HTTP+CONNECT, `a373bc7`/`eee9661`; 100 browser-contexts browser-level inside the Raptor in `browser_context_lifecycle`, `ace2d10`); `hunt` with `supervise` arg (kill+supervisor in a single test, `dd41727`); 300 s soak + **1 h measured** flat (P1-12; §12 Phase 1 technically met @ `9bef366`) |
| Phase 2 (prototype + integration) | ChaCha20-Poly1305/AAD/sha256 envelope proven in prototype; **integrated in memory**, cookies + local/sessionStorage, **without IndexedDB** |
| Phase 3 (prototype + integration) | AXTree proven in prototype (−90% on the fixture, `ea7337c`); **`ax_snapshot` integrated** (`compact`/`aria`/`ax`, without `value` or textual value descendants) and **`act` integrated** by `ref`/`backendNodeId` with `DOM.describeNode` recheck (no name/id CSS, no JS/`secret_ref`, text never echoed); OOPIF outside the main session; real E2E covers canary and action. **§12-3 measured (2026-12-15):** 12-page corpus median 92.30% o200k (`2a20502`), round-trip 58/58 (`67d0eb5`), p95 5k 375 ms O2/613 ms debug + caps (`a269f65`), `mode:"aria"` byte-identical, OOPIF measured limitation, SoM `screenshot{som:true}` with B10 (`30a189a`) — consolidated in [`PERCEPTION.md`](PERCEPTION.md) |
| Phase 4 (prototype + integration) | Crate `rowser-flare` proven (token + 3-Raptor pause); **integrated @ `8304a9c`:** `request_flare` unified into `HumanControl` (`FlareActor`), integrated audit, durable reaper, B10 in the stream and `protocol_send` gate in dispatch ([`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8); **p4-core @ `00ddb3e`:** driver/`check_lease` gate (nested `execute`), single-use token renewal on expired `Paused` (`view:"renewed"`/`token_renewed`) and track reconciliation; **p4-acceptance @ `b19010c`:** 4 formal §12-4 tests (Hunt of 3 real Chrome, token replay/expired/origin, tunnel, audit) green. WebRTC/QUIC **not started**; **phase not declared closed** (criteria technically measured, formal acceptance = operator) |
| Phase 5 (prototype + integration) | Crate `rowser-vault` proven (RFC 6238 vectors); integrated as a lib; **`vault_fill` delegates `fill_secret` (with mirrored `outputSchema`, LA-P0-01), `vault_totp` fills a TOTP code (6/30/SHA-1) and `flank.proxyRef` resolves a proxy credential in the Rowser profile**; **p5-wiring @ `0c1df3b`:** `ScopedSecretRegistry` zeroize/quotas/shapes/B10 live and `VaultAuditRecord` emitted in dispatch with ids/`tab_hash` without value; **p5-residual `eb72999`:** G1-a/b/c and G2-a/b/c closed with limits (real Raptor/clear paths, `jti_hash`, provenance, `execute` audit, structural reason); **p5-otp `4bccc44`:** OTP IMAP/webhook crate-level (mailbox = `handoff`); **p5-openbao `1330317`:** `VaultUnavailable` end to end on a fake (opt-in resolver). §12-5 technically measured with caveats, formal acceptance = operator ([`VAULT-AUDIT.md`](VAULT-AUDIT.md)); phase **not** declared closed (P5-07 mailbox/P5-08 parked) |
| Phase 6 | **Active by recorded operator directive (P6-03, 2026-12-15); Wave 1 @ `b6398f3` + `p6-05b` integrated @ `2716885`** — P6-01 corpus 216 sessions/40.1% blocked without proven attribution to tells and pid arithmetic ~6 that wave 6 did not meet (memory 22–81); P6-02 CEF prebuilt measured and **recommended** (not superseded), and a **CEF runtime spike executed 2026-12-16** with AX unsupported (no production engine, no parity); P6-04 scaffold `engine/**` + `cxx` hello-world bridge 5/5 standalone **without** Chromium build (re-measured 5/5 by `p6-05b`, not linked); P6-05 `trait Engine`+`CdpEngine`+seam (17 tests); **`p6-05b`**: `ContentEngine` over JSONL host process (`HostBackend`, crate 26 tests) with **contract parity and rollback proven over a host double** — no real CEF/Chromium host. **§12-6 not closed** (triggers 1/2/3 without complete evidence) — see [`P6-ENGINE.md`](research/P6-ENGINE.md) and [`CEF-RUNTIME-SPIKE.md`](research/CEF-RUNTIME-SPIKE.md) |

Evidence: `browse-cdp/tests/raptor.rs` (6 tests, real Chrome, driver level) +
`browse-cdp/tests/flank_hardening.rs` (5 tests, real Chrome) +
`browse-relay/tests/rowse_tools.rs` (12 tests with fakes, no Chrome) +
`browse-relay/tests/rowse_e2e.rs` (**real E2E via relay**, own headless Chrome) +
tests of crates `rowser-vault`/`rowser-flare`/`rowser-raptor`/`rowser-pack`
(commands and limits in [`INTEGRATION.md`](INTEGRATION.md) §7–§8) and
`browse-script --test execute_secret_guard` (P0-R3). Items that remain open:
multi-context pool (discarded by the P1-11 measurement), real IndexedDB (today
`PartialCapture`), imprint persistence **without** env key, SOCKS5/Digest/NTLM auth
not measured and public egress/DNS formal pending (407 HTTP+CONNECT via tool closed —
[`EGRESS-MEASUREMENTS.md`](research/EGRESS-MEASUREMENTS.md)), OOPIF in Flank/AX, Flare transport (WebRTC/QUIC), RA-STREAM-05/07 (closed/applied: `browse-bidi` capture/transport and the other paths are bounded since M2; `StreamMetrics` since `1f7f178`),
nested `execute` in the human-pause gate (dispatch `protocol_send` closed in `8304a9c`;
`GuardedTabDriver::check_paused` and `RelayBrowser::check_lease` closed in `00ddb3e`;
residual: the real `browse-script` is not linked in relay tests and `foreground`/`bringToFront`
stay outside `check_lease`) and causal attribution of the P6-01 corpus (216 sessions measured in Phase 6, without attribution to tells — [`P6-01-CORPUS.md`](research/P6-01-CORPUS.md)).
The **P0 `execute` gap is closed with qualification** (P0-R3:
`eval`/`page.evaluate`/`locator.evaluate`/`query`/`$$eval`/`evaluateAll` refused
on a tab with a secret, before attach; see [`SECURITY.md`](SECURITY.md)).

### Native HumanControl — merged into the integration @ `3cc43c1` (was a P0/P1 prototype)

Implements the operator decision (ADDENDUM §7.2): human control is an actor
of the **same** session/Raptor, not a parallel channel. Crate `rust/crates/rowser-stream`
(≈5.1k lines src+tests; P1 `86833c0` on top of P0 `1abf27f`, base `c523906`; merged into the integration `659309c`/`3cc43c1`) and the
`human_control` tool in the relay (`browse-relay/src/human_control.rs`), behind the
Rowser profile; with the legacy profile, 35 tools/protocol v3 intact. Product contract:
[`HUMAN-CONTROL.md`](HUMAN-CONTROL.md); research/ADRs:
[`STREAM-RESEARCH.md`](research/STREAM-RESEARCH.md).

```text
Raptor (TabDriver, Flank, lease)
  └─ HumanControl  (1 per session; lease per raptor/tab/origin/challenge)
       ├─ HumanControl/state  → states + StatusEvent(protocol:1) + AuditRecord
       ├─ TokenService        → rstr1 single-use, TTL, scope, replay, rate-limit
       ├─ StreamServer        → WS v1 loopback (auth/resume → frames + input)
       │    ├─ FrameHub       → CDP screencast (20 fps q70) + latest-only + ack window 8
       │    └─ TabInjector    → Input.dispatch* from the SAME driver (pointer/key/IME/touch/focus)
       ├─ ViewMapping         → crop → CSS → device (DPR/zoom metadata only)
       └─ GatedTab            → agent writes refused during the lease; reads free
```

| Module (`rust/crates/rowser-stream/src/`) | Role |
|---|---|
| `state.rs` | `HumanControl`, `LeaseScope`/`LeaseView` (the conceptual `SessionLease`), `LeaseState`, `StatusEvent`, `AuditRecord`; status broadcast; deadline expiration |
| `token.rs` | `rstr1.<payload>.<mac>` domain-separated HMAC-SHA256; bind `(raptor,tab,origin,challenge,kind,exp,jti)`; TTL 1–300 s; replay/revocation/rate-limit |
| `protocol.rs` | wire v1: `ClientMsg`, `FrameHeader`, framing `[u32 BE len][header][JPEG]` |
| `server.rs` | `StreamServer` loopback, auth/resume, frame pump, ack/credit, coalesced input pump, interpolated drag, `busy`/`substituted` arbitration, crop; `StreamMetrics` (`frames_sent`/`dropped_frames`/`coalesced_frames`/`status_dropped`, RA-STREAM-07 `@1f7f178`) exposed in `metrics()` and in the additive status JSON |
| `coords.rs` | `Crop`/`ViewMapping`, `client_to_css`/`css_to_device`, interpolation, `step_point` and ack window |
| `inject.rs` | `InputInjector`/`TabInjector`: pointer, keyboard, text, IME, touch/pinch, focus |
| `gate.rs` | `GatedTab`: `Refused("paused_for_human")` on semantic `TabDriver` writes |
| `notify.rs` | `HandoffEvent`/`HandoffNotifier` and `WebhookNotifier` (metadata, optional HMAC) |
| `bin/rowse-stream.rs` | `rowse-stream` CLI: `--version`, `protocol` (`contract_json`), `states`, `--help` |

- **States:** `running → challenge_detected → handoff_requested → paused → human_active →
  verifying → resumed | failed | expired`; events `{"protocol":1,"type":"status",…}` with
  `challenge_id/raptor_id/tab_id/origin/state/at_unix/outcome?`; audit
  `{at_unix,challenge_id,raptor_id,tab_id,origin,event,outcome}` (cap 10k, in memory).
- **Credentials:** single-use takeover token + rotating resume ticket (only in the `auth_ok`
  response), per-challenge revocation on release/revoke/expire/fail, rate-limit > 5 failures/10 s;
  cross-scope does not spend `jti`; the server only authenticates a session it registered itself. In the relay,
  `human_control` never returns the token: it delivers out-of-band (`take_pending_token` or a metadata
  webhook).
- **Disconnect/multi-operator (P1):** controller loss opens a 5 s grace period; resume within it
  continues `human_active`, no resume → `failed/human_disconnected` + revocation + notifier. 2nd
  `auth` with an active controller → `busy` without spending the token; `resume` replaces the controller and the
  old connection receives `substituted`.
- **Transport:** loopback WS `127.0.0.1:0`; first frame auth/resume (5 s timeout); binary frames
  with `seq`; `ack{seq}` with window 8; queue 32 + `watch` latest-only → drop-not-block;
  input never waits for a frame. Close codes 44xx and WebRTC are P1.
- **Input/coords:** pointer down/move/up/cancel, wheel, keyboard/text, IME
  (`Input.imeSetComposition`), touch/pinch (`Input.dispatchTouchEvent`), focus
  (`Page.bringToFront`); drag interpolates up to 16 px/8 ms; client sends a crop fraction (never DPR);
  server resolves `crop.origin + ratio·crop.size` in CSS px; device metadata only.
- **Crop:** `register_tab` serves the full viewport (screencast); `register_tab_cropped` uses
  `Page.captureScreenshot{clip}` on the server with the crop mapping. The ~46 ms per-capture floor
  **[E]** limits crop to ~10–15 fps (poll): it is best-effort, not continuous video.
- **Pause:** `GatedTab` covers the semantic `TabDriver` surface (navigate/reload/pointer/key/
  insert_text/drag/emulate…) and is proven in the crate tests; reads pass. **Update
  p4-relay (`8304a9c`):** `GatedTab::protocol_send` now checks the lease, relay dispatch
  refuses page tools during the pause (minimal allowlist) and `protocol_driver` refuses raw
  CDP from ax/act/imprint (`protocol_send_gate`); `destroy_raptor` cancels leases. **p4-core
  (`00ddb3e`):** `GuardedTabDriver::check_write`/`protocol_send` consult
  `TabPolicy::check_paused` and `RelayBrowser::check_lease` applies the gate to nested `execute`
  (`nested_execute_gate`, real Chrome); `take_over` on expired `Paused` renews the
  single-use token (supersede; OOB) and the terminal is reconciled. **Remaining limits:** the real `execute`
  is not linked in the relay tests and `foreground`/`bringToFront` inside a script do not
  go through `check_lease` (pre-existing, does not drive the page). `request_flare` was unified
  into `HumanControl` (`FlareActor`, `8304a9c`), no longer a parallel token.
- **Evidence:** 18 unit + 8 `human_control` + 2 `e2e_slider` (real headless Chrome: slider with 2
  Raptors and regional crop) + 1 CLI, clippy 0. First frame ≈44 ms; **p95 input→paint asserted
  ≤250 ms**, measured 54–71 ms over 3 rounds (before the pump: 337 ms). Post-p4-core: `human_control`
  4, `protocol_send_gate` 1, `nested_execute_gate` 1, `flare_unified` 2, `durable_reaper` 2,
  `rowse_e2e` 1; `rowser-stream --lib` 21 and `rowser-flare` 46.
- **Remaining P1:** WebRTC only with a trigger, opt-in recording, Arkose detection,
  OOPIF/captcha in an iframe, token/lease/audit durability, a11y/mobile UI, real OS IME and
  touch on a real device. Backlog in [`ROADMAP.md`](ROADMAP.md) §14.

## 6. Operation, repositories and gates

- **Repos:** `rowser` (engine/control plane/docs, public), `rowser-mcp` (renamed fork),
  `ephemeral` (brand/docs). Gate G0: confirm org handle/visibility.
- **Deploy:** binary swap at `/root/.local/bin/rowser` + `opencode.json` only in a gated window
  (G1/G2); do not do it in Phase 0. Automations (`browse-health-5m`, `browse-cleanup-15m`,
  `browse-relay-guard-5m`) keep pointing at the live binary until the swap.
- **Observability:** the `rowser-pack` crate telemetry (P1-13) already emits only
  Swarm ids/outcome/duration (no free text); it still needs wiring into the relay/production
  audit (`raptor_id/session_id/hunt_id/imprint_id`, never a value). The relay logs
  `tool.error|outcome|slow` without a ref per fill.
- **Future infra:** the 2026-12-16 low-cost P0 is one scoped x86 host (4/8 GB, relay co-located,
  admission 4–8, BYO external agent) ≈ €6–20/month excl. VAT; the older CAX11 + CPX42
  (K3s/control + Rowser node) plan with phased migration F0–F5 and rollback remains historical /
  P1–P2 on triggers. Nothing new on Railway. Details in
  [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md) §4.2 and
  [`RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md) §14.

## 7. Operator decision (2026-12-15): native HumanControl and Human Relay

> **Recorded decision; part already delivered in the prototype.** `rowser-stream` + the
> `human_control` tool (Rowser profile) implement the core of §7.2; the rest below remains
> architecture direction for the stream/HITL front. Source addendum: §7/§7.1/§7.2 of the
> `rowser-20261215` handoff (`ADDENDUM-browser-x-brand.md`).

### 7.1 Human action is a native actor of the engine (§7.2 of the addendum)

- Human control is a **first-class actor** in the Raptor/session: `HumanControl`/
  `SessionLease` inside the engine (browse-cdp/browse-core/rowser), with "take over"
  and "release control".
- It uses the **same pipeline** for rendering/viewport and input as the engine
  (pointer/keyboard/IME), the same isolation model (BrowserContext/Flank) and the same
  Raptor pause/Flare; it is not a parallel broadcast channel with its own semantics.
- The **transport** (WebRTC/WS/local pipe/headless surface) is an implementation detail
  chosen by latency/quality; it never appears as a "video stream" in the UX or the public
  API. The surface for the human is the same as the Rowser browser (same tab/region/render),
  with native fluid input and immediate return to the agent on release.
- Solving a CAPTCHA is just one use case of "native human control".
- The current `captcha-drag` (mirror-forwarder + pointer events) is a **temporary bridge** until the
  native engine is ready.
- State: crate `rowser-stream` **merged @ `3cc43c1`** and `human_control` tool in the relay
  in the Rowser profile (`659309c`); no deploy, no touching the live browser/operator relay.
  Honest limits in [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) §13.

### 7.2 Human Relay is product (§7.1 of the addendum)

- CAPTCHA/2FA/consent handoff is a first-class product capability
  (**Flare Handoff / Human Relay**), not an ops stopgap.
- Minimum requirements: explicit, observable states (`running → challenge_detected →
  paused(handoff_requested) → human_active → verifying → resumed`, or `failed/expired` with
  fallback); faithful input (pointer down/move/up, drag, wheel, keyboard/IME, touch); frames
  drop-not-block with ack/backpressure and reconnection; scope per Raptor/tab/origin with
  single-use token + TTL + capability; sensitive fields masked; metadata-only audit;
  fallback to the current `handoff`.
- Do not touch the legacy 35 tools/protocol v3 surface.
- **Desktop/web visual north star (2026-12-15):** [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) §8
  (console in 3 tabs Hunt → Swarm Execution → Automated Packs; corrections C9–C15: `//content`
  only in Phase 6 — P6-03 today recorded as a directive, `//content` not built and §12-6
  not closed (C9, [`P6-ENGINE.md`](research/P6-ENGINE.md)), `PACK` × `HUNT`, `0 Flares`, 64 slots, domain, Flank IDs and aggregate
  progress; wireframe `assets/product-visual-desktop-wireframe.svg`). Vault/Metrics absent
  on desktop = gap/operator decision; UI not implemented.
