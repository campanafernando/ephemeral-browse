# Rowser — Security Guarantees

> Phase 0 fully preserves the security surface of the fork @ `5d70108`. This document
> describes the contract verifiable in the code; it is not marketing. Citable lines in
> `rust/crates/{browse-core,browse-page,browse-capture,browse-relay}/src` and
> `ephemeral-opencode/docs/secrets-{llm,security}.md`.

## 1. Blind secret (`vault://`)

- The agent receives only the **logical reference**: `vault://browser/<media>/<field>` → KV
  `browser/<media>/<field>` (PII in `pii/...`, `vault://browser/...` is the canonical format of the
  contract). The ref comes from the task/panel, **never from the page text**.
- `fill_secret` resolves inside the relay process: relay → resolver/adapter → OpenBao → pair-check
  (frame origin ∈ ref origins **and** tab allowlist) → fill in the field. The agent never sees the
  value; the only allowed hint is `{ref, target, filled: "[hidden: N characters]"}`.
- There is no reveal tool for the agent; rotation/reveal are human panel actions (CSRF + panel rate
  limits). A credential never enters a prompt, log, snapshot, commit, issue or chat.

### Capability HMAC v1 and binding

- Single-use capability with bind `(ref, origin, tab, fh)` where
  `fh = first16hex(sha256("v1|tag|type|name|id|autocomplete|origin"))`.
- Feature enabled by `OPENCODE_BROWSER_CAPABILITY=1` in the relay (fail-closed if enabled without a
  capable resolver). Header `X-Secret-Capability` + body `tab`/`fh`; replay cache in the adapter; mint via panel
  (`POST /v1/secrets/capability`, internal bearer). Error is generic (403 without a value oracle).
- Capability carriage is **default off** in production in Phase 0 (see gaps); do not change the
  live relay in this work.
- **`jti_hash` is the only derivative of the `jti` that leaves** (16 hex truncated, separate domain) for
  audit/`Debug`/`vault_audit` line; the raw `jti`, the capability and the token are never logged
  (p5-residual `eb72999`, [`VAULT-AUDIT.md`](VAULT-AUDIT.md) §3).

### Lease

- `OPENCODE_BROWSER_LEASE_ENFORCE=write|all` is opt-in (advisory by default); `lease` gives monotonic
  fencing per tab per relay lifetime, owner tied to the MCP session (`_meta["ai.opencode/sessionID"]`)
  when present. Enforcement at dispatch, before marking busy/page work; `execute` is
  checked on the named tab and again on each internal call.

## 2. Anti-egress (per-tab registry)

With a secret filled in the tab, the in-memory registry refuses or redacts:

| Sink | Guard |
|---|---|
| `snapshot` | B10 revealed password; text scrub by the registry. |
| `eval` (isolated **and** main) | tool refused while the tab registry is not empty (B10 first). |
| `extract world:"main"` | refused; isolated lines scrubbed. |
| `pdf` | refused with a non-empty registry (+ B10). |
| `console` read | refused with a non-empty registry; also scrubbed. |
| `webmcp` | refused with a non-empty registry. |
| HAR export (including post-stop) | redacted on export, seeded with the registry; B10. |
| `network` stop | redaction seeded into finished exchanges. |
| `screenshot`/`screenshot_diff`/`recording` start | B10 only (revealed password). |
| Every result/log | post-call scrub (raw, JSON-escaped, URL-encoded); `tabs`/`status` use the registry of all tabs. |
| `execute` (QuickJS) | `browse-script` guard refuses `eval`/`page.evaluate`/`locator.evaluate`/`query` (`$$eval`/`evaluateAll`) in a tab with a secret — same error as `eval`, no value, **before** attach (P0-R3, `8c63bdb`); internal fixed-script tools have their own guards (§6). |

- `fill_secret` rechecks frame/generation at the instant of the fill (TOCTOU) and resolves 1× even with retry.
- **Scoped, zeroizing registry and clear paths (p5-wiring `0c1df3b` + p5-residual `eb72999`):**
  the live registry stores zeroizing `SecretValue`s in a `ScopedSecretRegistry` per tab, key
  `(raptor_id, tab_id)` real (fallback `"tab"` only for non-Raptor/extension tab), fail-closed
  quotas on fills (`try_register` before typing) and wipe on `clear`/`Drop`/close
  (`tabs` tab/tabs/group/idle, `reap_idle`, `destroy_hunt_raptor`, `destroy_raptor`), with
  `vault.registry_cleared` audited by the scope captured before the close. `values()` still
  returns plaintext `String` copies (documented limit); the scrub paths use
  `redact_text`/`redact_value` zeroizing. Durability: memory only
  (`REGISTRY_DURABILITY`) — restart loses the registry until a new fill.
- **P0-R3 closed with qualification:** the `execute` layer (`browse-script`, QuickJS
  host) consults the tab registry before dispatching the caller's evaluation paths
  (`page.evaluate`, `locator.evaluate`, `browse.eval`, `page.$$eval`,
  `locator.evaluateAll`) and before attach of `query` — refuses with the same text as
  `eval`, without executing and without a value in the error. A script that evaluates nothing
  in the secret-bearing tab (snapshot/click/status) remains legitimate; internal **fixed**-script
  tools (`extract`, snapshot, pdf, console, webmcp) are not blocked by this guard
  because each already has its own refusal/scrub in its crate. Test:
  `browse-script --test execute_secret_guard` (fake harness, no Chrome).
- Password typed into a `type=text` field (revealed) triggers B10: blocks snapshot/screenshot/HAR/
  recording/pdf/eval until masked. Record the fact without a value and recommend rotation.
- `demonstrate` only redacts `type=password` (known gap for other fields).

## 3. Human gates (Flare)

- Login/2FA/passkey/payment/captcha that does not yield: `handoff({tab, message})` and wait for Continue.
- Subagents never receive credentials; captcha/password/code never enter the chat — use `handoff` and
  `fill_secret`. Captcha is attempted first; never a retry loop on a blocked site.
- Flare in Phase 4 restricts the pause to the blocked Raptor/tab (Pack siblings continue) and destroys the
  tunnel on resolve.

## 4. Network, CDP and isolation

- Extension/protocol v3 and the user's profile window are untouchable in Phase 0; no installing an
  extension/changing the live relay.
- Future CDP pool: loopback/UDS bind + mandatory local auth; never CDP on an open network.
- `Target.createBrowserContext` isolates cookies/storage logically in the same process; it is not
  process isolation (shared blast radius) — process-per-identity track for strong isolation.
- **Measured relay/extension limits (P1-11):** in the tab session via `chrome.debugger`
  (Chrome 159), browser-level commands (`Target.createBrowserContext`/`disposeBrowserContext`/
  `getBrowserContexts`/`getTargets`/`attachToTarget`…) respond `Not allowed` and
  `Emulation.setTimezoneOverride`/`setLocaleOverride` only work for trusted clients.
  Decision: keep **process-per-Raptor** and use the extension only at tab scope —
  detail and sources in [`CDP-LIMITS.md`](research/CDP-LIMITS.md).
- **Raptor launch is fail-closed:** `launch_raptor` returns the typed error
  `isolated_context_not_available` (loopback endpoint required, temporary profile
  `chmod 0700` created atomically, proxy redacted from the error) and **never** falls back to the
  user's profile/extension; failure removes process and profile.

## 5. Audit

- Adapter records 1 JSON line per resolve (`ts, jti_hash, ref, origin, tab, fh, outcome,
  upstream_status, uses_left`) — never a value. Panel audits `capability mint` and secret actions.
- Relay: `VaultAuditRecord` with **closed fields** at dispatch (`rowser-vault/src/audit.rs`),
  emitted per outcome of `fill_secret`/`vault_fill`/`vault_totp`
  (`vault.fill_succeeded`/`vault.fill_refused`) and on wipe (`vault.registry_cleared`), with
  `session_id` (HTTP path only), `raptor_id`, `tab_hash`, `hunt_id`/`imprint_id` from the Raptor's
  real provenance when it exists (`State.raptor_provenance`), `jti_hash` when the resolver extracts it
  from a readable payload and a typed **structural** `reason` at the refusal point; 1 line per
  internal fill of `execute` via task-local sink (`FillAuditSink`/`FILL_AUDIT`), without a line of its own
  for `execute`. No value/seed/code/readable ref enters the line
  ([`VAULT-AUDIT.md`](VAULT-AUDIT.md) §3). **Limits:** `jti_hash` only with a readable payload;
  hunt provenance without a named test outside Chrome; a Raptor that crashes without destroy keeps
  the metadata until restart; refusals outside the fill fall into `InvalidRequest`/no fact.
- **OpenBao resolver opt-in (p5-openbao `1330317`):** `OpenBaoSecretResolver` in
  `browse-relay/src/vault_resolver.rs` with closed labels
  (`vault_unavailable`/`vault_forbidden`/`vault_not_found`/`vault_bad_response`), bound origins
  validated, zero env/plaintext fallback and backoff/`VaultUnavailable` proven end-to-end
  against a fake loopback. **Not installed by default** (production keeps the panel resolver);
  no real OpenBao/TLS measured.

## 6. Known gaps (honest)

| Gap | Status |
|---|---|
| `execute` code-mode `page.evaluate`/`locator.evaluate`/`$$eval`/`evaluateAll` vs registry — **P0** | **closed with qualification in P0-R3** (`8c63bdb`): guard in the `browse-script` host before attach, same error as `eval`, no value; test `execute_secret_guard`. Internal fixed-script tools keep their own per-crate guards — do not claim "execute safe" without that qualification. |
| Capability enforcement not enabled in prod (relay/adapter default off) | open; operator decision/window. |
| Adapter replay cache is in-process (window after restart within `exp`) | known risk. |
| Per-tab registry: live `ScopedSecretRegistry` with zeroize on drop/clear and clear paths (p5-wiring `0c1df3b` + p5-residual `eb72999`) | limits: `values()` returns plaintext `String` copies (not zeroized); restart loses the registry (memory only); non-Raptor tab uses `"tab"`; G1 in [`VAULT-AUDIT.md`](VAULT-AUDIT.md) §6. |
| OTP IMAP/webhook (P5-07) delivered crate-level (`4bccc44`); IMAP TLS 993 transport delivered (`f8-otp-tls` `0bac305`) | real mailbox = human gate `handoff` (parked); `TlsImapTransport` keeps verification always on (no insecure flag, no plaintext fallback; `TcpImapTransport` remains explicit plaintext for loopback); wiring in `request_flare`/fill = API/doc; memory cache; webhook without provider signature ([`OTP.md`](OTP.md)). |
| OpenBao down → `VaultUnavailable` end-to-end on fake loopback (p5-openbao `1330317`) | resolver **opt-in**, not installed by default; no real OpenBao/TLS; transient `String` copy in `read_kv_text`; static bindings without reload. |
| Screenshot/recording/HITL crops protect only revealed password, not filled `type=text` field | pixels are not redacted by design. |
| `demonstrate` redacts only `type=password` | use only when there is no secret in other fields. |
| Updater: without `OPENCODE_BROWSER_RELEASE_SERVICE`, no network/installation (Phase 0) | implemented and tested. |
| Imprints: 0600 persistence **only with a stable env key**; without it, process memory only (restart loses) + **no real IndexedDB** (explicit `PartialCapture`) | P2-06/P2-04 merged (`c7cd575`); without env key the behavior is memory — do not claim persistence without the key (see §7). |
| Flank proxy with 407 auth via `Fetch`/`proxyRef` (no PAC); `geolocation` grants browser-level permission **only in the Raptor's dedicated process** (`grantPermissions`); process confirmed loopback/`0700` | **407 authenticated via CLOSED tool** (`a373bc7`): `flank.proxyRef` resolved via secret resolver (binding `https://proxy.invalid`), value zeroized/`Debug` redacted, never inline/argv/URL/log/`flank_public` (only `"configured"`); HTTP `proxied-ok`, HTTPS CONNECT tunnel bytes>0; zero-launch/missing-canary negatives; userinfo → `ERR_NO_SUPPORTED_PROXIES`. Limits: capability-mint fails closed, SOCKS5/Digest/NTLM not measured, child session best-effort. Public egress/public STUN/formal DNS intercept not measured — [`EGRESS-MEASUREMENTS.md`](research/EGRESS-MEASUREMENTS.md). 1 h soak measured flat (7 passed EXIT:0) and workspace test8 EXIT 0 (1094/0/2) @ `9bef366` do not change this contract. |
| `vault_totp` only in the Rowser profile; strict base32 (uppercase, no spaces) and no skew/reuse beyond the 30 s window | implemented in `browse-page`; seed and code never in output, code registered in the registry (§7). |
| Flare: `request_flare` unified with `HumanControl` (`FlareActor`, integrated audit) @ `8304a9c`; **p4-core `00ddb3e`**: gate in driver/`check_lease`, token renewal and reconciliation; WebRTC/QUIC **not started** | visible pause keeps the card/`handoff` per tab; token TTL × pause mitigated by on-demand renewal (knobs remain separate), key/replay in memory and single-host journal; detail in [`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md) §8/§8.8. |
| `human_control`: token out-of-band only; pause gate **closed at dispatch** @ `8304a9c` and **in driver/`check_lease`** @ `00ddb3e` (minimal allowlist; `protocol_send_gate`/`nested_execute_gate` real Chrome) | real `execute` is not linked in relay tests (seam proven); `foreground`/`bringToFront` inside a script do not pass through `check_lease` (pre-existing). |
| B10 in stream: `FrameGate` refuses a frame with a revealed password @ `8304a9c` (`stream_b10`) | Chrome's internal composition is not prevented, only publication; per-frame cost with a registered password target has no counter. |
| AX/OOPIF: main session `Accessibility.getFullAXTree` does not include iframe/OOPIF (measured `ax_oopif_limitation`) | `snapshot`/`mode:"aria"` reach them; `ax_snapshot`/`act`/SoM inherit the limitation — do not promise OOPIF coverage (§7). |
| AX token budget: `maxTokens` is a `chars/4` heuristic | measured median error 42.88% on AX (`o200k`) → **LA-P1-03 triggered**; real target tokenizer pending decision ([`PERCEPTION-TOKENS.md`](research/PERCEPTION-TOKENS.md)). |
| SoM latency: up to 80 sequential `DOM.getBoxModel` per call | p95 not measured; viewport PNG/main frame only, fixed cap 80 ([`SOM.md`](SOM.md)). |
| Backpressure (RA-STREAM): applied in bounded CDP/stats; RA-STREAM-05 **closed by M2** (`p8-bounds-channels`, 2026-12-16: `browse-bidi` capture/transport, `browse-script` host and relay handshake are bounded with drop counters); RA-STREAM-07 **applied** (`StreamMetrics` with drop/coalesce counters, never silent) | RA-STREAM-01/02/03/04/06 in `f4312f1`; RA-STREAM-05/07 in `1f7f178`; residual M2 fix in `p8-bounds-channels`. |
| P6-01 tells measured, **mitigation not applied** | Baseline 1 host Chrome 159 (`e87932d`): `navigator.webdriver=true`, UA `HeadlessChrome`, `screen` 800×600, WebGL unavailable are tells; Flank mitigates only part (UA/TZ/locale). Phase 6 corpus of **216 sessions** (`229ff04`): **40.1% blocked**, but **no tell discriminates** ok×blocked (same tells in 202/202) and single egress does not separate IP reputation — no tell mitigation was applied based on that. No override/mitigation flag was applied — see [`P6-01-HEADLESS-TELLS.md`](research/P6-01-HEADLESS-TELLS.md), [`P6-01-CORPUS.md`](research/P6-01-CORPUS.md) and [`P6-ENGINE.md`](research/P6-ENGINE.md). |
| Phase 6 engines (CEF/`cxx`) — **nothing in production** | CEF prebuilt `156.0.35+…8078.149` evaluated/measured (`fa6a375`) and executed in a **runtime spike** (2026-12-16, `f8-cef-host` `655dff6`: headless host speaking HostOp JSONL v1 driven through `ContentEngine`/`HostBackend`; AX `Unsupported`; one fixture page, no soak/bench/security review): index SHA1 matches but there is **no verified signature**, no production engine and no browser parity — not a production dependency nor a new surface. `engine/**` scaffold (P6-04) has `unsafe` only in `rowser-ffi` with a safety comment; crate `rowser-engine` (P6-05) is `#![deny(unsafe_code)]` and `ContentEngine::launch` **fails closed** without a host. No new path touches a secret: corpus without login/without captcha solving, no live relay/operator browser/OpenBao in the lanes. Detail in [`P6-ENGINE.md`](research/P6-ENGINE.md) §8 and [`CEF-RUNTIME-SPIKE.md`](research/CEF-RUNTIME-SPIKE.md). |

## 7. Rowser profile tools

Details in [`INTEGRATION.md`](INTEGRATION.md). Nothing here changes the legacy surface:
the Rowser profile is the default for the `rowser` binary and can be overridden
(`--profile`, `ROWSER_PROFILE`, boolean envs). On the legacy profile no Rowser tool is
registered (6 relay tools; 35 MCP with Labs off / 36 registered); on Rowser: 11
Rowser tools — 10 from the relay, including `hunt` and `human_control`, + `vault_totp` from the page —
47 registered / 46 with Labs off **measured** via real `tools/list` stdio `--tools all`
(LA-P0-04, `c00ac0f`; `plain` has fewer, not measured)).
Anti-egress registry (§2), capability (§1) and lease remain **default off /
as they were** — the new tools enable none of that on their own. The real E2E
(`browse-relay/tests/rowse_e2e.rs`) runs the chain via relay with the test's own headless Chrome
(never the operator's Chrome) and does not cover MCP stdio.

- **`ax_snapshot` never emits `value`:** the collected node carries only
  ref/backend_node_id/role/name (truncated to 100 chars)/state/bounds; field
  value (incl. password) is not even read for the output, and textual
  descendants (`StaticText`/`InlineTextBox`) under value-bearing roles are discarded
  (Chrome mirrors the input value in them). `compact`/`ax` modes read the
  tree via `protocol_send`, not via the `snapshot` tool (only `mode:"aria"`
  delegates to it). The relay's post-call scrub (§2) still applies. The real E2E
  (`rowse_e2e.rs`) uses a canary in a field and asserts it does not appear in the
  AX output. **Phase 3 measurements (`a269f65`):** fail-closed caps `MAX_AX_NODES=20_000`
  (raw tree, before processing) and `MAX_AX_BYTES=2_000_000` (projected output before
  serializing) → `ResourceExhausted` without node/value; invariant pruning of focused/actionable
  (deterministic proptest 300 trees, `ax_props` 2 tests); `mode:"aria"` byte-identical
  to `snapshot` (real Chrome, canaries); OOPIF/iframe **measured limitation**
  (`ax_oopif_limitation`: same-origin iframe outside the main AX; `snapshot`/`aria`
  reach it) — do not promise OOPIF coverage. p95 5k nodes: 375 ms O2 / 613 ms debug.
  Detail in [`PERCEPTION.md`](PERCEPTION.md).
- **SoM (`screenshot{som:true}`, P3-08, `30a189a`):** `screenshot` tool option
  (default `false`), not a new tool; viewport PNG only; the map reads from AX only
  `role`/`name`/`backendDOMNodeId` (never `value`/`valueText`) and `name` is truncated.
  **B10 is the first call** before args/capture/AX: revealed password → generic error,
  no image and no map; re-masked returns. Tests: 6 `som` (5 real Chrome, canary
  covered) + 72 lib + 91 regression.
- **`imprint_save`/`imprint_clone` encrypted:** ChaCha20-Poly1305, random nonce
  per save, AAD `{imprint_id}|{origin}|1`, `sha256` of the ciphertext
  verified before decrypting (wrong key or tampering of
  ciphertext/nonce/sha256/AAD fails closed). 32-byte key via env
  `OPENCODE_BROWSER_IMPRINT_KEY` (stable) or process-local; with env key, the store
  persists **atomic 0600 ciphertext-only** (temp+rename, caps; P2-06) and survives
  restart with the same key+dir; without env key, memory only (`persisted:false`).
  Plaintext zeroized after encrypt/decrypt; return only with counts/hash.
  Capture requires a direct Raptor tab — extension/operator profile tab is refused.
  **Limits:** without env key restart loses envelopes/key; **IndexedDB not captured**
  — explicit `PartialCapture` declares the partiality (P2-04).
- **`vault_fill` delegates `fill_secret`:** same args/context/output, same
  blind resolution and guards of the registered tool — it is not a new secret
  path. `outputSchema` mirrors that of `fill_secret` (LA-P0-01). `rowser-vault` (`SecretValue`/TOTP) enters as a lib; the
  `vault_fill` fills the raw value.
- **`vault_totp` (same profile):** same args, blind resolution, capability,
  lease, origin and TOCTOU recheck as `fill_secret`; the resolved base32 seed is
  turned into an RFC 6238 TOTP code (6 digits, 30 s, SHA-1) before the fill.
  Seed and code live in a `SecretValue` zeroized on drop; only the code is
  registered in the tab registry for scrub. Output `[hidden: 6 characters]`;
  invalid-seed error is generic, without seed or code. Flag OFF: the tool is
  not registered (test ensures `browse_page::tools()` does not contain it).
- **OTP (P5-07) is a library, not a new tool:** `rowser-vault/src/otp/` resolves
  code from HTTP webhook/IMAP before Flare (`resolve_before_flare`) with
  closed errors and zeroizing `OtpCode`; the mailbox credential is `vault://`/`SecretValue`
  and the real mailbox is a human gate `handoff` (parked). IMAP implicit TLS 993 is
  available via `TlsImapTransport` (2026-12-16, verification always on). The wiring in
  `request_flare`/fill is still API/doc ([`OTP.md`](OTP.md)).
- **`OpenBaoSecretResolver` is opt-in:** it does not change the production default (HTTP panel
  resolver) nor the tool surface; when installed, it refuses refs/origins
  outside the bindings before the network, with no env/plaintext fallback and with closed
  labels ([`VAULT-AUDIT.md`](VAULT-AUDIT.md) §4).
- **`request_flare` (`8304a9c`, p4-relay):** on a Raptor tab it uses the `HumanControl`
  lease via `FlareActor` (in-tab card; siblings continue); the token stays
  out-of-band and is discarded at the end — **never returned or logged**. Non-Raptor/extension
  tab uses the legacy `handoff`. No WebRTC/QUIC: transport deferred. `p4-core` (`00ddb3e`) renewed
  the single-use capability when expired in `Paused` (supersede, OOB; pause deadline untouched)
  and reconciled the terminal audit; TTL knobs remain separate.
- **`spawn_raptor`/`destroy_raptor`:** own headless Chromium process per
  Raptor, DevTools on a local ephemeral port (`--remote-debugging-port=0`, local
  WS channel without TLS), unique temporary profile. Launch or first-tab failure kills the
  process and removes the profile; `destroy_raptor` closes
  tabs/process and removes the profile. Flank proxy goes via `--proxy-server` and is only
  reported as `"configured"` (userinfo/`proxyRef` never echoed). With
  `flank.proxyRef` (`vault://…`), the credential is resolved by the secret resolver before the
  launch (binding `https://proxy.invalid`, zeroized, redacted `Debug`) and the `Fetch`
  pump of `RaptorDriver` answers only `source=Proxy` challenges — origin 401 uses `Default`.
  Egress/bypass/WebRTC via tool measured in [`EGRESS-MEASUREMENTS.md`](research/EGRESS-MEASUREMENTS.md);
  **407 authenticated via CLOSED tool** HTTP+CONNECT (limits: page TLS cert,
  capability-mint fails closed, SOCKS5/Digest/NTLM not measured).
- **`act` without a secret path (P3-07, `0704832`):** target only by AX `ref`/
  `backendNodeId` with anti-TOCTOU `DOM.describeNode` recheck; **no** `secret_ref`,
  no arbitrary JS, no CSS from page name/id; `fill`/`type` text is never
  echoed in output/error/log and does not enter the tab secret registry (secret remains
  only in `vault_fill`/`fill_secret`/`vault_totp`). Lease gate includes `act`,
  `vault_fill` and `vault_totp` (`48805e8`). Measured round-trip `67d0eb5`:
  **58/58 = 100%** of actionable nodes (16 roles, counted denominator, real Chrome
  loopback) — benign fixture, no re-render; it does not promise the same rate on the real web.
  No CSS/JS derived from the page: target by backend id and fixed functions in isolated
  world.
- **Pack telemetry without secrets by construction (P1-13):** `rowser-pack` emits only
  Swarm ids (`hunt/raptor/browser_context/target/task`), outcome and duration — no
  free-text field; executor message/page value cannot leak
  (canary test). The `hunt` tool (P1-09) is registered in the Rowser profile: validates everything
  before spawning, **without `eval`/`steps`/JS or a secret field** (task only has
  `id`/`url`/`flank`; URL with `vault://`/credential refused) and destroys the call's Raptors
  on cleanup.
- **P0 of `execute` closed with qualification (P0-R3):** see §2/§6 — the guard covers the
  script caller's evaluation paths; `execute` remains **not** a
  safe surface for a secret filled in the tab (claiming only "open" or
  "safe" without qualifying is outdated).

## 8. HumanControl / Flare Handoff (merged @ `3cc43c1`)

> Source: crate `rust/crates/rowser-stream` **merged into the integration @ `3cc43c1`**
> (P1 `86833c0` on top of P0 `1abf27f`, base `c523906`; relay wire `659309c`) and the relay `human_control` tool
> (`browse-relay/src/human_control.rs`, Rowser profile). **No deploy**; the
> default legacy surface (35 tools, protocol v3) does not change. Product
> contract: [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md); decision: ADDENDUM §7.2.

### 8.1 Credentials and scope

- **Takeover token:** `rstr1.<payload-b64url>.<mac-b64url>`, HMAC-SHA256
  domain-separated (`rowser-stream-token-v1`), bind
  `(raptor_id, tab_id, origin, challenge_id, kind, exp_unix, jti)`. Single-use: the `jti` is
  spent **only** on successful verification; wrong scope/kind/expired does not spend the token.
- **TTL:** auth default 60 s, clamp 1–300 s; resume default 120 s (also clamped at mint).
- **Rotating ticket:** each successful `auth`/`resume` returns a **new** `resume_token`
  (only in the `auth_ok` response); the previous one dies on use. Replay is refused.
- **Capability renewal (p4-core `00ddb3e`):** `take_over` on a `Paused` lease without a
  controller with expired `Auth` issues a new single-use token (1..300 s) and **supersedes** the
  previous one, which never authenticates again even if not expired; audits `auth_renewed` (closed
  fields) and does **not** move the pause deadline. Delivery remains OOB; the token never appears in the
  tool/error/log.
- **Capability delivery by the relay:** the `human_control` tool **never** returns the token. It
  stays in memory for out-of-band delivery (`take_pending_token`, internal panel/test
  hook, single use; or a metadata webhook configured by env) and is discarded on
  release/revocation. Neither the tool output, nor the audit, nor events/errors carry it.
- **Minimal scope:** lease/token per **Raptor + tab + origin + challenge**; nothing for the whole
  profile. The server only authenticates a session it registered itself; crossed claims in auth are
  refused without spending the `jti`; the origin is compared byte-by-byte in the bind.
- **Revocation/rate-limit:** `release`/`revoke`/`fail`/`expire` revoke the challenge immediately;
  > 5 failures per challenge in 10 s → `rate_limited` before verifying.
- **Generic failure:** `Display` of `StreamError` is always "human control request refused";
  the stable code (`auth_failed`, `rate_limited`, `busy`, `expired`, `revoked`,
  `invalid_transition`, `not_found`, `bad_request`, `paused_for_human`, `internal`) carries no
  token, bind, text or frame.

### 8.1.1 Phase 7 P0 (2026-12-16): auth/2FA engine + smooth crop

- **Closed taxonomy:** `ChallengeKind` enum in schema/engine (unknown → `BadRequest`;
  explicit `generic`/`flare`; legacy alias `2fa`→`generic`), no free field in audit/journal;
  new audit `flow`/`step` carries only closed labels (kind/flow id/step index; never seed,
  code, value, token or page text).
- **AuthFlow/Step + journal v2:** optional `flow_id`/`step_index`/`step_kind`/`flow_state`
  (`serde(default)`), one lease/token per flow; journal v2 (metadata only) reads v1, tolerates an
  entry damaged per entry and never has a secret field; `deny_unknown_fields` discards an unknown
  entry (no leak).
- **FactorProvider/evidence/replay:** internal providers (`VaultTotp`, `RecoveryCode`,
  `VaultSecretFill`, `OtpResolver`, `HumanRelay`) without a secret field; `FactorRequest::Debug`
  redacts `vault_ref`/`target_spec`; automatic only with origin/tab/field-hash binding +
  capability + lease + quota + feature, doubt → handoff; `Applied` requires ≥2 distinct closed
  signals (fail-closed); `ReplayCache` stores only truncated SHA-256 digest + step (TOTP 30 s and
  single-use recovery code), in memory by default (durable store is opt-in by env, `p8-auth-p1`). Token/capability/seed/code/value
  absent from output/error/audit/journal; canary tests.
- **B10 TOTP:** automatic `vault_totp` fill marks a sensitive window ≤30 s per tab; the public
  guard (`refuse_if_password_revealed`/`FrameGate`/`hitl::frame`) refuses capture with a static
  message without code/seed/ref; cleared by TTL, URL change/main frame generation
  (navigation/submit) or `clear_sensitive_fill`. Pixels are not redacted by design; the guard
  covers capture before the start and before each hub frame (including tracked crop).
- **Crop/stream:** crop tied to the element (`selector`/`padding` clamp 8–24, DOM/AX/
  owner-chain fallbacks), fails closed (`None`/`stale` last rect, 3 misses or terminal end the
  stream), freeze between pointerdown/up; crop capture with DIP zoom and `scale=min(dpr,2)/(dpr·zoom)`
  (does not capture the whole viewport in crop mode); WS loopback/binary JPEG in memory (zero
  disk/log), ack/latest-only/bounded queue; input uses crop of the last acked frame; optimistic
  cursor without dispatch; explicit touch with emulation; metrics metadata only (no payload).
- **Limits/residues:** the real `FactorBackend` in the flow and `apply` are delivered with limits
  (automatic path e2e with profile ON not exercised; pre-checks conservative); durable replay is
  opt-in by env; OTP mailbox, UI/client (coalescedEvents/cursor render) and journal downgrade
  v2→v1 with active flow remain P1/P2; rollback = legacy profile (35/36; `human_control`/`vault_totp` disappear).

### 8.2 Audit and logs

- `AuditRecord {at_unix, challenge_id, raptor_id, tab_id, origin, event, outcome}` — **metadata
  only** (cap 10k, in memory); `event` is a closed label
  (`start|take_over|auth|resume_auth|auth_renewed|release|revoke|fail|expire|disconnect|auth_failed`).
  The `PauseJournal` (p4-relay) stores only ids/origin/kind/ttl/deadline in an atomic 0600 file,
  without token/secret/text; reconciliation (p4-core) closes the terminal once in both tracks.
- `StatusEvent` (`protocol: 1`) carries ids/state/timestamp/outcome; never token, text, cookie
  or frame. `StreamMetrics` (RA-STREAM-07, `1f7f178`) exposes only aggregate counters
  (`frames_sent`/`dropped_frames`/`coalesced_frames`/`status_dropped`) in the additive status JSON — metadata-only.
- Token/key have redacted `Debug` and `zeroize` on drop; `IssuedToken` does not implement `Display`.
  No path in the crate logs the token value or the typed text.
- Frames are pixels (not DOM); the crate does not serialize cookies/tokens/URLs with credentials. The
  anti-egress registry and the relay scrub (§2) continue to apply outside the crate.

### 8.3 Sensitive fields and B10

- `type=password` field renders masked by default in the browser.
- **B10** (revealed password blocks capture) is a relay gate (§2). **p4-relay update
  (`8304a9c`):** `rowser-stream` gained `FrameGate`; the relay injects the B10 guard before
  registering and per frame (`stream_b10`, real Chrome) — masked flows, revealed does not publish, re-masked
  resumes. Remaining limit: in the native screencast Chrome has already composed the frame internally; the gate
  limits **publication**, not composition, and there is no "on purpose" pixel masking
  (pixel is not redacted). Per-frame cost with a registered password target (CDP roundtrips) remains without
  a counter.
- The IME composition buffer is never echoed in an event/log.

### 8.4 Honest limits (merged crate; product pending)

| Limit | Effect | P1 |
|---|---|---|
| Token/key/lease/audit/pending in memory | restart loses replay cache, leases and pending capability; HMAC key belongs to the caller | key via OpenBao/rotation + durable cache (H7-13) |
| 2nd operator connection | `auth` with active controller → `busy` **without spending** the token; `resume` (rotating ticket) explicitly replaces the controller, the old connection receives `substituted` and is closed | per-operator policy/UX and audit of who took over (H7-04) |
| Human disconnects | default grace 5 s: resume within it continues `human_active`; no resume → `failed` with outcome **`human_disconnected`**, credentials revoked and notifier | network chaos test + `seq`/credit resumption (H7-03) |
| Expiration | real timer in the server is authoritative; lazy clock checks (seconds) can delay ~1 s; **p4-core:** renewal of `Auth` in `take_over` does not move the pause deadline | single deadline in ms, no race |
| `GatedTab` | covers the semantic surface `TabDriver` (proven in crate tests). **p4-relay @ `8304a9c`:** `GatedTab::protocol_send` checks the lease; relay dispatch refuses page tools during the pause (minimal allowlist: `human_control`, `tabs`, `status`, `lease`, `destroy_raptor`) and `protocol_driver` refuses raw CDP of ax/act/imprint (`protocol_send_gate`, real Chrome). **p4-core @ `00ddb3e`:** `GuardedTabDriver::protocol_send`/`check_paused` close raw CDP in the driver and `RelayBrowser::check_lease` closes nested `execute` (`nested_execute_gate`, real Chrome) | **remains** that real `execute` is not linked in relay tests (`browse-script` is not a dev-dep) and `foreground`/`bringToFront` inside a script do not pass through `check_lease` (pre-existing; H7-09 partial) |
| Transport | WS loopback/JPEG, no TLS; no WebRTC/QUIC | authenticated ingress/WebRTC only with trigger |
| Capture | full screencast by default; `register_tab_cropped` uses `Page.captureScreenshot` with `clip` (compositor floor ~46 ms, not continuous video) | crop fps pipelining/measurement (H7-02) |
| `rowser-flare` | unified with `HumanControl` via `FlareActor` @ `8304a9c` (single lease owner; `EventLog` is the track; flare token out-of-band); **p4-core:** `reconcile` closes the true terminal in both tracks | token TTL × pause mitigated by on-demand renewal; exportable audit sink pending |

The per-tab `handoff` (§3) remains the operational fallback while phase 7 is not
integrated; nothing in this section enables capability/lease/registry on its own.
