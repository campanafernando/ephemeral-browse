# Rowser — security, 2FA and step-up: current boundaries and gap map

> **Status (2026-12-17), F14 Lane A consolidation, base `83fea04` (historical).** Pilot
> **0.0.1** (internal `0.4.0`); formal acceptance = **operator**; **no GA**; **§12-6 open**;
> **M3 open**; **35/36 OFF** and **46/47 ON**; protocol **v3**; no `//content`. The F13
> isolated gate was **GREEN @ `83fea04`** (1460 passed / 0 failed / 2 ignored;
> F/G1/DOC/fallback/docs/gscan 0). **F16 status (2026-12-18):** current integration is
> `rowser-integration` @ **`dc84157`** clean; latest full gate **F16 @ `dc84157`** (1483
> passed / 0 failed / 2 ignored, 139 result lines; F/G1/G2/DOC/G2_fallback/`verify_docs`/
> gscan 0); F16 delivered harness/relay/UI-QA/release/Railway-smoke items, **no security
> capability or 2FA/step-up behavior change**; all operator gates below remain open.
> This document is a **consolidation and gap map only**: it implements nothing, changes no
> code/config/deploy state, and declares no new security capability. It never contains a
> secret, token or PII value; operator gates remain open.
>
> **Reconciliation note.** The operator's consolidated dossier (2026-12-16, Tópico 6 and
> Parte II Lane A) is **stale research guidance** written before code inspection and before
> the F13 lanes. Every statement below is anchored to current repo evidence (`path:line`),
> which wins over the dossier. The contract's `rowse-relay` paths map to this tree's
> `browse-relay` crate; there is no `auth.rs`/`vault.rs` there — the auth/2FA engine lives in
> `rowser-stream/src/auth.rs`, the vault crate is `rowser-vault`, and the relay surfaces are
> `browse-relay/src/{rowse,human_control,secrets,vault_resolver,http_resolver}.rs`.
> F13 already delivered the relay/stream hardening (`RELAY-HARDENING.md`), OTP IMAPS TLS 993
> (`OTP.md`), Auth P1 end-to-end exercise (`V1-BACKLOG.md`), and the r9 security audit;
> none of it is redone here.

## 1. Markers and sources

- **`[C]`** verified in current repo code/docs/tests or measured in the F13/V gates.
- **`[G]`** dossier or research guidance, external candidates/claims **not measured here** and
  not product facts (dossier baseline 2026-12-16; Tópico 6, Parte II Lane A).
- **`[P]`** proposal/trigger/ADR needed; **`[O]`** operator gate (never auto-approved).

Read for this consolidation: [`SECURITY.md`](SECURITY.md), [`VAULT-AUDIT.md`](VAULT-AUDIT.md),
[`OTP.md`](OTP.md), [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md),
[`FLARE-AUDIT-TUNNEL.md`](FLARE-AUDIT-TUNNEL.md), [`IMPRINT.md`](IMPRINT.md),
[`LIMITATIONS.md`](LIMITATIONS.md), [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md),
[`OPENCODE-HARNESS-PREP.md`](OPENCODE-HARNESS-PREP.md),
[`RELEASE-PREP.md`](RELEASE-PREP.md), [`RELAY-HARDENING.md`](RELAY-HARDENING.md),
[`research/OTP-TLS.md`](research/OTP-TLS.md), [`research/LOW-COST-V1.md`](research/LOW-COST-V1.md),
[`research/RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md),
[`research/RESEARCH-MODERN-BROWSERS-AGENTIC.md`](research/RESEARCH-MODERN-BROWSERS-AGENTIC.md),
and the code cited in each section.

## 2. Implemented boundaries today `[C]`

### 2.1 Blind `vault://` fill and capability binding

- The agent receives only the logical ref `vault://...`; resolution happens inside the relay,
  never in the model/prompt (`SECURITY.md:8-30`). `fill_secret` parses the ref/target first,
  checks the frame origin/tab allowlist, resolves once, registers for scrub **before** typing,
  re-checks frame generation/origin (TOCTOU) and inserts in the isolated world
  (`rust/crates/browse-page/src/secret.rs:198-298`, `rust/crates/browse-page/src/secret.rs:397-428`).
- The crate-level blind fill verifies the capability before any target read, requires the
  ref↔origin pair binding, resolves once, re-checks target identity and inserts isolated
  (`rust/crates/rowser-vault/src/fill.rs:196-234`); frame origin must be `https://`
  (`rust/crates/rowser-vault/src/fill.rs:237-251`). Output is only
  `{filled: "[hidden: N characters]"}` (`rust/crates/rowser-vault/src/fill.rs:234`).
- **Capabilities (`cap1`)**: HMAC-SHA256, domain-separated, bound to
  `(origin, secret_ref, operation, lease_id, exp_unix, jti)`, TTL default 60 s / max 300 s,
  single-use `jti` spent only after signature/bind/expiry/lease/scope checks
  (`rust/crates/rowser-vault/src/capability.rs:1-42`, `rust/crates/rowser-vault/src/capability.rs:54-105`,
  `rust/crates/rowser-vault/src/capability.rs:284-352`). Relay wire `v1.<payload>.<mac>` is
  validated for shape only (`rust/crates/rowser-vault/src/capability.rs:370-390`).
- **Leases**: scoped read/write/all, default 60 s / max 3600 s, append-only fence, revoke/release
  (`rust/crates/rowser-vault/src/lease.rs:21-25`, `rust/crates/rowser-vault/src/lease.rs:203-223`).
- **Production defaults:** `OPENCODE_BROWSER_CAPABILITY` is off unless truthy
  (`rust/crates/browse-core/src/lib.rs:65-74`) and the HTTP resolver only mints when the flag
  and mint URL are set; mint failure fails closed before the adapter call
  (`rust/crates/browse-relay/src/http_resolver.rs:142-155`, `rust/crates/browse-relay/src/http_resolver.rs:229-261`).
  Lease enforcement is also opt-in via `OPENCODE_BROWSER_LEASE_ENFORCE` (default advisory)
  (`SECURITY.md:32-37`). **Gap/limit:** capability enforcement is **not enabled in production**
  (`SECURITY.md:133`, `CAPACITY-AND-TRUST.md:279-294`).

### 2.2 Secret containers, zeroize, anti-egress and B10

- `rowser-vault::SecretValue` is opaque, redacted in `Debug`, no `Display`/`Serialize`, wipes on
  drop and on explicit `zeroize()` (`rust/crates/rowser-vault/src/secret.rs:13-100`);
  `browse-core::secrets::SecretValue` also zeroizes on drop and displays only
  `[hidden: N characters]` (`rust/crates/browse-core/src/lib.rs:119-156`). `secrecy` is **not**
  a dependency in this tree (`rust/Cargo.lock` has `zeroize` only; `[G]` dossier named
  `secrecy` as a candidate, not adopted).
- Per-`(raptor_id, tab_id)` `ScopedSecretRegistry` stores `SecretValue`s, quotas 64 entries/tab
  and 4096 scopes fail-closed, `clear_tab`/`clear_raptor`/`Drop` wipe before removal; durability
  is **memory only** (`rust/crates/rowser-vault/src/registry.rs:32-45`,
  `rust/crates/rowser-vault/src/registry.rs:64-220`). The live adapter keeps one registry per
  tab and scrubs text/value forms (`rust/crates/browse-core/src/lib.rs:278-390`,
  `rust/crates/browse-core/src/lib.rs:435-470`). Honest limits: the preserved `values()` API
  returns transient plaintext copies, restart loses scrub state, non-Raptor tabs use the
  `"tab"` scope (`VAULT-AUDIT.md:258-302`, `SECURITY.md:58-66`).
- Anti-egress: `eval`, `extract world:"main"`, `pdf`, `console`, `webmcp`, HAR/network and
  capture paths refuse/scrub while a tab has registered secrets or a revealed password;
  `execute` (QuickJS) refuses caller evaluation paths (`eval`, `page.evaluate`,
  `locator.evaluate`, `$$eval`, `evaluateAll`, `query`) before attach (`SECURITY.md:39-78`,
  `rust/crates/browse-script/src/host.rs:344-399`, `rust/crates/browse-script/src/query.rs:43-46`).
  **Qualification:** `execute` is not a general sandbox; internal fixed-script tools keep their
  own guards (`SECURITY.md:128-135`).
- **B10:** a revealed password (`type=text`) blocks capture until masked; automatic TOTP fills
  open a ≤30 s sensitive window cleared by TTL/navigation/submit
  (`rust/crates/browse-page/src/secret.rs:33-35`, `rust/crates/browse-page/src/secret.rs:600-670`,
  `rust/crates/rowser-stream/src/auth.rs:1182-1187`). Stream/publish has a `FrameGate`
  (`SECURITY.md:346-356`). **Limit:** pixels are never redacted; native screencast composes
  internally and the gate bounds publication, not composition; `demonstrate` still redacts only
  `type=password` (`SECURITY.md:76-78`, `SECURITY.md:138`, `SECURITY.md:146`).

### 2.3 TOTP (RFC 6238), replay and OTP sources

- `rowser-vault` implements TOTP/HOTP primitives (default 6 digits, 30 s step, SHA-1; SHA-256/512;
  secret ≥16 bytes; skew capped at 10 steps in the crate verify API)
  (`rust/crates/rowser-vault/src/totp.rs:20-26`, `rust/crates/rowser-vault/src/totp.rs:88-140`).
  The `vault_totp` tool path uses strict base32 and derives the code inside the blind fill; seed
  and code stay in zeroizing containers, only the code is registered for scrub, output is
  `[hidden: 6 characters]` (`rust/crates/browse-page/src/secret.rs:333-338`,
  `SECURITY.md:205-211`, `SECURITY.md:143`). It is registered only in the Rowser profile.
- Single-use replay is bounded and stores truncated SHA-256 digests + step only; durable
  metadata-only store is **opt-in** via `OPENCODE_BROWSER_TOTP_REPLAY_PATH` /
  `OPENCODE_BROWSER_OTP_REPLAY_PATH` (0600 atomic file, caps 16,384 entries / 1 MiB)
  (`rust/crates/rowser-vault/src/replay.rs:35-48`, `rust/crates/rowser-vault/src/replay.rs:99-175`,
  `rust/crates/rowser-vault/src/totp.rs:146-233`). **Limits:** memory-only by default; FIFO
  eviction can re-allow an old code; no cross-process lock; relay providers use the in-memory
  cache unless envs are wired (`LIMITATIONS.md:75-79`, `V1-BACKLOG.md:73-79`).
- **OTP crate-level:** bounded single-use cache, closed errors (no URL/credential/body/code),
  webhook GET/POST with bearer/basic via `SecretValue`, redirects disabled, body ≤256 KiB
  zeroized, strict extraction; IMAP bounded conversation with `LOGIN` line zeroized,
  `BODY.PEEK[TEXT]`, line ≤8 KiB / literal ≤64 KiB
  (`rust/crates/rowser-vault/src/otp/mod.rs:65-83`, `rust/crates/rowser-vault/src/otp/mod.rs:90-160`,
  `rust/crates/rowser-vault/src/otp/imap.rs:35-37`, `rust/crates/rowser-vault/src/otp/webhook.rs:26`,
  `rust/crates/rowser-vault/src/otp/webhook.rs:244-290`).
- **IMAP TLS 993 delivered:** `TlsImapTransport` over rustls/tokio, platform/native root
  verification always on, SNI from validated `ServerName`, no insecure flag or plaintext
  fallback, shared connect/handshake timeout, bounded record chunk, `close_notify` shutdown;
  `TcpImapTransport` remains explicit plaintext for loopback only; 7 offline synthetic-PKI tests
  (`rust/crates/rowser-vault/src/otp/imap_tls.rs:1-20`,
  `rust/crates/rowser-vault/src/otp/imap_tls.rs:36-105`, `research/OTP-TLS.md:37-68`,
  `research/OTP-TLS.md:93-136`). **Gaps:** real mailbox = human `handoff` gate; no public-CA
  server measurement; no STARTTLS; webhook has no provider signature; relay wiring of
  `resolve_before_flare`/`check_paused` in `request_flare`/fill is **not done** — `request_flare`
  opens Flare directly (`docs/rowser/OTP.md:57-65`, `rust/crates/browse-relay/src/rowse.rs:2929-2995`)
  and `RelayFactorBackend::otp_resolve` always returns `OtpResolverUnavailable`
  (`rust/crates/browse-relay/src/human_control.rs:969-973`).

### 2.4 Auth P1 engine, FactorBackend and multi-step flows

- Closed `ChallengeKind` taxonomy (24 labels, unknown refused, legacy `2fa` → `generic`), closed
  `FactorClass`/`RelayKind`/provider/evidence/reject/unavailable sets
  (`rust/crates/rowser-stream/src/auth.rs:35-120`, `rust/crates/rowser-stream/src/auth.rs:390-480`).
  No seed/code/value/text/cookie field exists in the request/flow/audit/journal types
  (`rust/crates/rowser-stream/src/auth.rs:556-625`).
- Static policy: automatic only with a complete binding (`origin`, `tab_id`, `field_hash`,
  capability, lease, quota, feature flag) plus a provider; password/username/sudo step-up use
  blind fill, TOTP uses `VaultTotpProvider` with step replay, recovery code is single-use per
  ref, e-mail/magic-link use `OtpResolverProvider` only if configured; passkey/security key/SMS/
  push/device/consent/puzzles/HOTP/SSO/generic/flare are **always human handoff**
  (`rust/crates/rowser-stream/src/auth.rs:1002-1089`). Applied evidence requires ≥2 distinct
  closed signals, validated fail-closed (`rust/crates/rowser-stream/src/auth.rs:1091-1116`).
- `FactorBackend` seam (`rust/crates/rowser-stream/src/auth.rs:608-622`) is wired in the relay:
  `RelayFactorBackend` invokes the real registered tool through guards and derives evidence from
  the real driver (`rust/crates/browse-relay/src/human_control.rs:904-975`); `FactorEngine` uses
  shared in-memory replay state per relay (`rust/crates/browse-relay/src/human_control.rs:977-1082`);
  `apply` requires an active agent-paused challenge, builds bindings and advances multi-step
  flows (`rust/crates/browse-relay/src/human_control.rs:1084-1165`). Leases/flows support up to
  8 steps with metadata only; journal v2 is metadata-only, atomic 0600, no secret field
  (`rust/crates/rowser-stream/src/state.rs:350-430`, `rust/crates/rowser-flare/src/journal.rs:1-60`).
- The automatic path is exercised end-to-end with Rowser profile ON in `factor_p1_e2e`
  (real Chrome, synthetic loopback TLS TOTP fixture, replay rejected, no ref/seed/code in
  output/audit/journal; flag-OFF child remains `handoff`) (`V1-BACKLOG.md:73`,
  `HUMAN-CONTROL.md:483-495`). **Limits:** pre-checks are conservative (capability pre-check =
  resolver present; quota pre-check = registry reachable; the fill itself enforces the real
  checks); durable replay not wired by default; OTP mailbox/wiring absent; client UI is spec;
  real `execute` is not linked in relay tests and script `foreground`/`bringToFront` do not pass
  `check_lease` (`HUMAN-CONTROL.md:359-365`, `HUMAN-CONTROL.md:483-506`).

### 2.5 HumanControl / Flare tokens, pause gate and audit

- `rstr1` takeover token: HMAC-SHA256 domain-separated, bound to
  `(raptor_id, tab_id, origin, challenge_id, kind, exp_unix, jti)`, default 60 s / max 300 s,
  single-use (spent only on successful verification), rotating single-use `resume` ticket,
  revocation per challenge, `busy` for a second operator before spending the token, >5 failures
  in 10 s rate-limited, generic `StreamError` display without token/bind/text/frame
  (`rust/crates/rowser-stream/src/token.rs:1-42`, `rust/crates/rowser-stream/src/token.rs:224-304`,
  `rust/crates/rowser-stream/src/state.rs:483-620`, `SECURITY.md:270-296`).
- Token delivery is **out-of-band only**: the tool returns metadata with
  `token_delivery: "out_of_band"`; pending tokens live in memory for a single `take_pending_token`
  internal hook or a metadata-only operator webhook with optional HMAC
  (`rust/crates/browse-relay/src/human_control.rs:1-12`,
  `rust/crates/browse-relay/src/human_control.rs:465-470`, `rust/crates/rowser-stream/src/notify.rs:1-100`).
  **Webhook limit:** plain HTTP only, fire-and-forget, no TLS, no signing key configured by the
  relay env wiring (signature is crate-optional) (`rust/crates/rowser-stream/src/notify.rs:59-100`,
  `rust/crates/browse-relay/src/human_control.rs:103-107`).
- Pause gate: `GatedTab` refuses writes/raw `protocol_send` while a human holds the lease
  (`rust/crates/rowser-stream/src/gate.rs:1-95`); relay dispatch allowlist during pause and
  `check_lease` on nested `execute` (`HUMAN-CONTROL.md:355-365`). `Browser` stream WS inbound
  message/frame is explicitly capped at 1 MiB (`rust/crates/rowser-stream/src/server.rs:71-74`),
  and the in-memory audit is a capped 10k `VecDeque` (`rust/crates/rowser-stream/src/state.rs:26`,
  `rust/crates/rowser-stream/src/state.rs:941-960`).
- Audit/telemetry: `AuditRecord`/`StatusEvent`/`FlareEvent`/`PauseJournal`/`VaultAuditRecord`
  carry closed fields only (`rust/crates/rowser-vault/src/audit.rs:24-180`,
  `rust/crates/rowser-flare/src/audit.rs:1-16`, `rust/crates/rowser-flare/src/journal.rs:1-16`);
  pack telemetry is ids/outcome/duration only (`SECURITY.md:250-256`). **Limits:** metadata
  in memory/single-host; `jti_hash` is 16 hex correlation, not authentication
  (`VAULT-AUDIT.md:284-287`); no external audit sink; token/replay/key in memory, restart loses
  resume/leases/replay (`SECURITY.md:362-369`); no WebRTC/QUIC (`SECURITY.md:367`).

### 2.6 Loopback, Host/Bearer/CSP and local-only gates

- Non-local peers get JSON 404 except `/extension`; Host allowlist (`localhost`, `127.0.0.1`,
  `::1`, configured host) and port check; `Sec-Fetch-Site` allows only absent/`same-origin`/`none`;
  extension WS requires allowed chrome-extension origin
  (`rust/crates/browse-relay/src/serve.rs:542-577`,
  `rust/crates/browse-relay/src/origins.rs:21-85`). The relay binds `127.0.0.1` by default;
  `0.0.0.0` requires explicit `hostname` config (`rust/crates/browse-relay/src/serve.rs:315-333`).
- Bearer auth is **header only** (query fallback removed), constant-time SHA-256 comparison;
  install token is 43 chars, `0600`, created atomically with private write
  (`rust/crates/browse-relay/src/serve.rs:614-620`,
  `rust/crates/browse-relay/src/secrets.rs:12-55`). Body cap is 16 MiB
  (`rust/crates/browse-relay/src/serve.rs:186`).
- `/ui/` is a static, tokenless P0 shell after peer/Host/Fetch-Site gates and before Bearer;
  exact CSP (`default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob:;
  connect-src 'self' ws://127.0.0.1:*; font-src 'none'; object-src 'none'; base-uri 'none';
  form-action 'none'; frame-ancestors 'none'`), `X-Content-Type-Options: nosniff`,
  `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY`; exact-match embedded assets with
  `no-cache` index / immutable hashed assets, strong ETag/304; misses JSON 404 `no-store`
  (`rust/crates/browse-relay/src/ui.rs:25-103`,
  `rust/crates/browse-relay/src/serve.rs:578-585`, [`UI-WEB-READINESS.md`](UI-WEB-READINESS.md)).
  No data-bearing UI, live data, token in page, cookies/storage/service worker; data UI gates
  C13/Q2/OP-5/OP-6/UI/UX-03/OP-13 remain open (`LIMITATIONS.md:31-47`).
- **Residuals:** CSP `connect-src` allows any loopback WS port until a data UI/WS gate tightens
  it; no COOP/CORP/Permissions-Policy; no HSTS on loopback (remote C13 gate); pre-UI JSON
  403/503 responses do not carry UI headers (`UI-WEB-READINESS.md:122-126`,
  `research/FRONTEND-MINIMAL-TOUCH.md:112`).

### 2.7 Vault resolvers, OpenBao and Imprint

- Default relay secret resolver is the HTTP sidecar (`OPENCODE_BROWSER_SECRET_RESOLVER_URL` +
  optional bearer), accepts `https://` or loopback `http://` only, no embedded URL credentials,
  fail-closed on non-200/timeout/oversized/malformed/empty/origin mismatch, error text carries no
  body (`rust/crates/browse-relay/src/http_resolver.rs:1-24`,
  `rust/crates/browse-relay/src/http_resolver.rs:75-105`).
- `OpenBaoSecretResolver` is **opt-in, not installed by default**: pre-bound refs/origins
  validated at construction, no env/plaintext fallback, typed labels
  `vault_unavailable`/`vault_forbidden`/`vault_not_found`/`vault_bad_response`, token held as
  `SecretValue`, `supports_capability_context = false` fails closed under capability mode
  (`rust/crates/browse-relay/src/vault_resolver.rs:1-27`,
  `rust/crates/browse-relay/src/vault_resolver.rs:89-220`). Client backoff/attempts in
  `rowser-vault` (`rust/crates/rowser-vault/src/openbao.rs:46-104`,
  `rust/crates/rowser-vault/src/openbao.rs:163-260`). **Limits:** proven only against fake
  loopback; no real OpenBao/TLS; static bindings without reload/rotation; transient `String`
  copy in `read_kv_text` (`VAULT-AUDIT.md:187-200`).
- Imprint: ChaCha20-Poly1305, random 12-byte nonce per save, AAD
  `{imprint_id}|{origin}|1` plus metadata digest, ciphertext SHA-256 verified before decrypt,
  fail-closed on tamper/wrong key; plaintext zeroized after encrypt/decrypt; store is atomic
  0600 file in 0700 directory, caps 8 MiB ciphertext / 10,000 entries / 2 MiB storage / 256
  stored imprints, id whitelist prevents traversal
  (`rust/crates/rowser-imprint/src/crypto.rs:81-193`,
  `rust/crates/rowser-imprint/src/store.rs:94-200`, [`IMPRINT.md`](IMPRINT.md)). **Limits:**
  without `OPENCODE_BROWSER_IMPRINT_KEY` persistence is memory only; IndexedDB/Cache/SW are not
  captured (explicit `PartialCapture`); profile-copy is crate-only not wired; key env only, no
  KMS/rotation (`LIMITATIONS.md:65-71`, `VAULT-AUDIT.md:258-262`).

### 2.8 CDP guardrails and Raptor isolation baseline

- `guardrails.rs` always blocks destructive browser/profile commands, blocks **all**
  `WebAuthn.*` methods (no virtual authenticators), scopes cookies/storage to the tab's page
  hosts, restricts internal schemes, and keeps foreground activation off unless explicitly
  enabled (`rust/crates/browse-relay/src/guardrails.rs:7-22`,
  `rust/crates/browse-relay/src/guardrails.rs:109-260`; WebAuthn block at
  `rust/crates/browse-relay/src/guardrails.rs:173-177`).
- Raptor launch is fail-closed: unique temporary `--user-data-dir` (0700), headless process,
  `--remote-debugging-port=0` verified loopback, no fallback to the user's profile/extension,
  kill/profile removal on failure (`rust/crates/browse-cdp/src/browser.rs:167-236`,
  `SECURITY.md:88-104`). **Limit:** `no_sandbox()` adds `--no-sandbox` when running as root or
  when `OPENCODE_BROWSER_CHROME_NO_SANDBOX` is set
  (`rust/crates/browse-cdp/src/browser.rs:207-209`,
  `rust/crates/browse-cdp/src/browser.rs:321-329`); process-per-Raptor is isolation, **not** an
  OS sandbox (`CAPACITY-AND-TRUST.md:233-238`).

## 3. Gap map vs Tópico 6 `[C]/[G]/[P]`

| Area | Current `[C]` | Dossier / proposed `[G]` | Gap / verdict |
|---|---|---|---|
| WebAuthn / passkeys | Labels only: `Passkey`/`SecurityKey` in closed taxonomy; static policy → `HumanRelay` → `NeedsHuman`; all `WebAuthn.*` CDP blocked; no webauthn/passki crate in `Cargo.lock`; remote Chromium passkey partial support recorded (`rust/crates/rowser-stream/src/auth.rs:41-42`, `rust/crates/rowser-stream/src/auth.rs:1019-1035`, `rust/crates/browse-relay/src/guardrails.rs:173-177`, `LIMITATIONS.md:115-116`, `V1-BACKLOG.md:217`). | Research `webauthn-rs`/`passki`; safe WebAuthn/Passkeys in Rust. | **Not implemented — by design.** No credential provider, no virtual authenticator, no automated passkey ceremony; human relay/handoff only. Any future support needs an operator requirement + threat model/ADR + security review + dependency trigger/bench/ADR + real-device tests; do not weaken the CDP block. |
| Step-up / sudo mode | `SudoStepUp` label maps to blind vault fill automatic only with full binding (else handoff); multi-step `AuthFlow` (1–8 steps, one lease/token) metadata; no site-specific sudo-window detection, no automatic mid-flow re-auth trigger or policy table (`rust/crates/rowser-stream/src/auth.rs:48-49`, `rust/crates/rowser-stream/src/auth.rs:1012-1017`, `rust/crates/rowser-stream/src/state.rs:350-430`, `HUMAN-CONTROL.md:386-430`). | GitHub `sudo mode` analysis; pause + HITL for short window/mid-flow; no bypass. | **Partial.** Reauth must be driven by an explicit new flow/`human_control` `apply`/handoff; no GitHub-specific detector, origin policy allowlist or persisted re-auth grace. Future automation requires closed per-origin policy + binding + evidence + audit; default remains human. |
| OOB / mobile approval | Token out-of-band only: in-memory pending token + single internal `take_pending_token` hook + optional metadata-only plain-HTTP webhook (HMAC optional in crate, not wired with key by env); no mobile app/push approval; UI/remote/mobile gated (`rust/crates/browse-relay/src/human_control.rs:1-12`, `rust/crates/browse-relay/src/human_control.rs:103-107`, `rust/crates/browse-relay/src/human_control.rs:465-470`, `rust/crates/rowser-stream/src/notify.rs:59-100`, `LIMITATIONS.md:31-47`). | OOB/mobile approval flows. | **Gap.** No push/mobile approval product or signed HTTPS webhook by default; requires C13/TLS/auth/tenancy + OP-6 + OP-13; keep token never in tool/chat/log. An HTTPS+always-signed webhook is an operator-gated follow-up (no config edit here). |
| Reauth mid-flow / durability | Multi-step flows and factor replay in memory; journal v2 metadata 0600 single-host; leases/tokens/audit/key in memory; durable TOTP/OTP replay opt-in by env, not wired relay by default; restart loses resume/leases/replay (`rust/crates/rowser-flare/src/journal.rs:1-60`, `LIMITATIONS.md:75-79`, `CAPACITY-AND-TRUST.md:279-294`). | Short window, transition mid-auth flow, clean pause/HITL. | **Partial/gap.** Manual flow + `apply` works with limits; no durable lease/key/replay/cross-process lock, no automatic flow-state recovery after restart; FIFO eviction residual. Trigger: operator decision + bench/crash tests + ADR. |
| TOTP/HOTP/recovery/OTP | RFC 6238 TOTP + strict base32 tool path + replay + B10; recovery code single-use per ref; HOTP label only (human); OTP library webhook+IMAPS TLS 993; relay wiring absent; real mailbox `handoff`; webhook unsigned; OTP cache memory by default (`rust/crates/rowser-vault/src/totp.rs:20-140`, `rust/crates/rowser-vault/src/otp/mod.rs:65-160`, `docs/rowser/OTP.md:57-86`). | RFC 6238/4226; IMAP TLS 993; safe secret handling. | **Mostly delivered with limits.** Missing: relay `resolve_before_flare` wiring, real mailbox measurement, provider signature for webhook, STARTTLS if required, QR enrollment/rotation UI; HOTP automatic provider absent. Trigger/operator gate for mailbox/signature; no new tool surface. |
| Capability/lease/OpenBao enforcement | Capability env default off; lease enforcement opt-in; OpenBao resolver opt-in; fake loopback proven; no real OpenBao/TLS; no runtime binding reload; panel resolver default (`SECURITY.md:128-147`, `VAULT-AUDIT.md:187-200`). | Capability single-use/TTL/lease aligned with `vault://`. | **Design delivered, production enforcement gated.** Enabling capability/lease in prod or installing OpenBao is an operator window with fail-closed tests and rollback; never claim enforced-by-default. |
| Zeroize / secret memory | `zeroize` used in vault/core/stream/flare/cdp; `SecretValue`/`OtpCode`/tokens/keys redact Debug and wipe; registry wipes; imprint plaintext zeroized; `values()` plaintext copies; OpenBao transient String; no `secrecy`, no mlock/HSM; imprint key env only (`rust/crates/rowser-vault/src/secret.rs:13-100`, `rust/crates/rowser-vault/src/registry.rs:64-220`, `VAULT-AUDIT.md:258-302`, `LIMITATIONS.md:65-71`). | `zeroize`, `secrecy`; safe memory erasure. | **Partial.** Custom zeroizing types + zeroize crate; no secrecy crate, no off-heap/mlock/HSM/KMS; `values()` and transient copies are documented limits. New lib needs trigger+bench/ADR. |
| Indirect prompt injection / egress | Page content is untrusted in the trust model; `ax_snapshot`/SoM never emit values; caps 20k nodes/2 MB; anti-egress registry + scrub + `execute` eval guard; per-Raptor proxy, authenticated 407 closed; 40.1% blocked measured with no tell discriminator, no stealth/bypass; WebRTC does not follow HTTP proxy; public egress/STUN/DNS not measured (`CAPACITY-AND-TRUST.md:227-310`, `SECURITY.md:168-189`, `research/RESEARCH-INFRA-HOSTING.md:478-505`, `LIMITATIONS.md:51-68`). | Site isolation, BrowserContext isolation, FedCM/WebAuthn, prompt-injection/egress defenses. | **Partial.** No content sanitizer/instruction-boundary enforcement/classifier, no per-origin egress allowlist, no general sandbox; `execute` qualified; WebRTC bypasses proxy; MCP client receives page content. Prompt injection defense is operational/human-gate + registry, not a solved filter; no bypass/solver. |
| Isolation / sandbox | Process-per-Raptor, temp 0700 profile, loopback DevTools, fail-closed launch; systemd unit hardened (`UMask=0077`, `NoNewPrivileges`, `ProtectSystem=strict`, `ProtectHome=read-only`, `CapabilityBoundingSet=`, etc.) but stronger options not enabled; compose untested root/host-network; `--no-sandbox` as root/env (`deploy/systemd/rowser.service:17-35`, `deploy/docker/compose.yaml:1-24`, `rust/crates/browse-cdp/src/browser.rs:321-329`, `RAILWAY-PREP.md:35-46`). | OS sandbox (`bubblewrap`/`nsjail`/`seccomp`); container/VM boundary; isolation per BrowserContext. | **Gap.** No seccomp/bubblewrap/nsjail implementation; `execute` not sandboxed; Chrome runs `--no-sandbox` as root here; extension infobar/enterprise policy limits; blast radius shared per process. Optional sandbox spike/ADR is `[P]` (research guidance), not implemented; systemd stronger flags require real browser validation. |
| Remote/mobile/HITL product | P0 `/ui/` static tokenless only; no data-bearing UI, no WS/network JS, no mobile/remote/TLS/tenancy; C13/Q2/OP-5/OP-6/OP-13/UI/UX-03 open (`UI-WEB-READINESS.md:108-126`, `MOBILE-PREP.md:25-61`). | Remote/mobile approval and UI. | **Gated.** Nothing shipped; no mobile approval/passkey path; C13/TLS/auth first. |
| Token rotation / exposed local token | F13 r9 found the exposed local OpenCode service token incident (operator action); never read/print value; checklist in `RELEASE-PREP.md:128-133` (rotate via service/secret store, update callers, verify status codes only, do not delete `service.json`, backups residual operator-handled). | Recommended rotation of local exposed token. | **Open operator gate.** Agents must not read/print `service.json`/`.env`/`opencode.json` or rotate without authorization; completion recorded without value. |
| Supply chain / signing | See [`RELEASE-SECURITY-STATUS.md`](RELEASE-SECURITY-STATUS.md): dry-run workflows unpublished; no release signing/cosign/minisign/cargo-auditable/cargo-deny; prebuilt CEF unverified; upstream scripts/installers stale; `scripts/cws-auth.ts` prints refresh token to stdout by design (operator-only). | Audit/signing/checksums. | **Gated/partial.** Local checksums exist (`SHA256SUMS`, `release/SHA256SUMS`); signing/provenance/publish operator gates; one HIGH dormant unverified fetched `client.sh` in upstream publish script must not be wired without pinning/vendoring. |

## 4. Triggers, ADRs and operator gates

All items below are **proposals/gates only** (`[P]`/`[O]`); nothing here is approved or
implemented.

1. **WebAuthn/passkeys (`[P]`/`[O]`):** keep human handoff and the `WebAuthn.*` CDP block.
   Only if the operator requires automated passkey/security-key ceremony: separate ADR + threat
   model (phishing/credential scope, no virtual authenticators, no exportable keys), C13/TLS/
   origin design, dependency trigger + bench + ADR for any candidate (`[G]` dossier names
   `webauthn-rs`/`passki`; neither is in the tree and `webauthn-rs` license/stack review would
   be required), real-device tests, and a rollback path. No new library now.
2. **Step-up / sudo automation (`[P]`):** any automatic reauth needs a closed per-origin policy
   with allowed selectors/targets, full capability+lease+quota binding, replay guard, ≥2 closed
   evidence signals, metadata-only audit, and fail-closed handoff on any doubt; mid-flow
   re-auth stays explicit flow + human unless separately approved. No GitHub-specific bypass or
   SMS/passkey automation.
3. **OOB/mobile approval (`[P]`/`[O]`):** needs C13 hostname/auth/tenancy/TLS, OP-6 OOB delivery
   design and OP-13 protocol gaps; if a webhook is used, require HTTPS + mandatory signature
   (key from secret store) + metadata-only body + replay protection; mobile push approval is
   unimplemented and requires its own product/security decision.
4. **OTP relay wiring and real mailbox (`[P]`/`[O]`):** wire `OtpResolver::resolve_before_flare`
   before Flare only after operator approval; real mailbox credential stays in `handoff`/secret
   store, never in docs/chat; verify provider signature or documented alternative for webhooks;
   keep TLS verification always on (no insecure flag, no plaintext fallback); keep closed errors
   and zeroizing code.
5. **Durable replay defaults (`[P]`):** wiring `OPENCODE_BROWSER_TOTP_REPLAY_PATH`/
   `OPENCODE_BROWSER_OTP_REPLAY_PATH` into relay providers needs operator decision, crash/restart
   tests, cross-process locking/CAS design, and rollback to memory-only; FIFO eviction residual
   stays documented until fixed.
6. **Production capability/lease enforcement (`[P]`/`[O]`):** enable
   `OPENCODE_BROWSER_CAPABILITY=1` with mint sidecar + `OPENCODE_BROWSER_LEASE_ENFORCE=write|all`
   in an operator window with fail-closed tests (missing mint, wrong tab/origin/fh, replay,
   expired/revoked lease) and rollback to defaults off; no live relay `:19988` change here.
7. **OpenBao resolver (`[P]`/`[O]`):** choose an explicit wiring point (default stays panel HTTP),
   run a real OpenBao/TLS smoke using `vault://` refs only, decide binding reload/rotation and
   transient-copy cleanup; never add env/plaintext fallback.
8. **Sandbox/isolation study (`[P]`):** separate spike/ADR with threat model, reset path and
   measurements for `execute`/page workloads (container/bubblewrap/nsjail/seccomp candidates);
   validate systemd stronger options (`PrivateDevices=`, `SystemCallFilter=@system-service`,
   `RestrictNamespaces=`, `MemoryDenyWriteExecute=`) and container hardening with a real browser
   child; no sandbox claim before measurement. Run as non-root/container user without
   `--no-sandbox` where feasible.
9. **Token rotation (`[O]`):** operator action for the exposed local OpenCode token; never read/
   print secret configs; verify with status codes only; do not delete `service.json`; backups
   preserved.
10. **Standing gates (`[O]`):** acceptance of phases 0–7; §12-6 amendment/GA; M3; workflow
    `workflow` scope/publication; release signing/publish; C13 and UI gates (UI/UX-03, Q2/OP-5,
    OP-6, OP-13, OP-3/OP-4/OP-10); OP-11 Railway cost/hard-limit/mutations; pairing/2FA/captcha/
    payment custody; backups deletion; low-cost V1 provider/DNS/deploy.

## 5. Guardrails for the current priority (container-loopback E2E + OpenCode-first harness)

The active priority is a container-loopback E2E simulating direct `/ui/` use and a real
OpenCode-like harness connected via an API key with multiple simultaneous automations, without
weakening the multi-harness/multi-connection logic. No code is changed here; the binding
guardrails for that lane are:

- **Two separate credentials, never mixed.** (1) The **provider API key** belongs only to the
  external harness's own config/secret store; Rowser never reads, stores or forwards it, and
  the detached relay is spawned with an env allowlist, never the agent's API keys
  (`OPENCODE-HARNESS-PREP.md:16-30`, `rust/crates/browse/src/relay.rs:225-275`). Do not put the
  provider key in Rowser config, the MCP entry `environment` block, chat, logs or reports.
  (2) The **Rowser relay token** is a per-install 43-char Bearer credential, `0600`, header-only
  on loopback, not a model key and not per-harness (`OPENCODE-HARNESS-PREP.md:20-30`,
  `rust/crates/browse-relay/src/secrets.rs:20-55`). The universal path stays intact: MCP stdio
  is pooled; client name/requested surface/per-request session claim only; no hardcoding to a
  single harness (`OPENCODE-HARNESS-PREP.md:66-104`; Phase C check passed all 46 tools, OpenCode
  plain 45, claude-code plain 45, other default execute 6, 24 concurrent API requests across 2
  identities with 0 failures, 2 concurrent MCP stdio sessions 45 tools each).
- **Isolation from live state.** Use a throwaway `OPENCODE_BROWSER_HOME`/XDG/fake HOME, an
  ephemeral loopback port **never** `:19988` and never a port held by pid `558`; never contact the
  live relay, live profile, `opencode.json`, OpenBao, panel or backups
  (`RAILWAY-PREP.md:48-96`, `scripts/harness/check_local.py` behavior in
  `OPENCODE-HARNESS-PREP.md:217-236`). The isolated relay is stopped only with SIGTERM to its
  own process group; verify port closed, pid 558 alive, Chrome count and zombies unchanged, and
  only expected files in the temp root (relay-token mode `0600`, value never read/printed).
- **Browser discipline.** Browser work only via `tools.browse.*` in the dedicated E2E lane,
  with its own named tab closed at the end; login/2FA/passkey/captcha/payment stay human via
  `handoff` — never ask for passwords/codes in chat, never bypass or solve CAPTCHA, never use
  CDP/Playwright fallback. The remote Chromium host cannot reach container loopback (Phase A
  BLOCKED); do not rebind publicly or use `:19988` as a workaround — needs operator decision or
  a local run (`FINAL-REPORT.md` in the handoff docs; [`RELEASE-SECURITY-STATUS.md`](RELEASE-SECURITY-STATUS.md)).
- **No data-bearing UI.** `/ui/` stays static, tokenless, loopback-only; no bearer in page/URL/
  cookie/storage/service worker, no live data/actions; C13/Q2/OP-5/OP-6/UI/UX-03/OP-13 remain
  open. CSP/Host/Fetch-Site/peer/Bearer gates stay as implemented (`rust/crates/browse-relay/src/ui.rs:25`,
  `rust/crates/browse-relay/src/serve.rs:543-620`).
- **Secret lifecycle.** `vault://` refs only; `fill_secret`/`vault_totp` never reveal values;
  canaries may be used in tests but never printed in reports/logs/artifacts; no raw token or
  page secret in snapshots; never screenshot while a password field is revealed in plain text
  (B10); scan artifacts for token-like strings and record only statuses/hashes/counts; runtime
  registry/live relay state is never modified by the lane.
- **No provider API call or real OpenCode install in agent lanes.** Phase C proves the
  API-key/harness boundary at harness-check level only; the real OpenCode client/provider-key
  personal test remains an operator gate (`OPENCODE-HARNESS-PREP.md:238-275`).

## 6. Explicit non-claims

- This document implements nothing: no WebAuthn/passkeys, no step-up/sudo automation, no
  mobile/OOB approval app, no reauth watcher, no prompt-injection classifier, no egress
  allowlist, no OS sandbox (bubblewrap/nsjail/seccomp), no durable replay default, no real
  OpenBao/TLS or real OTP mailbox verification, no production capability/lease enforcement.
- No CAPTCHA solving/bypass, no virtual authenticators, no stealth/bypass claim; P6-01 measured
  40.1% blocked from one egress with unproven attribution (`LIMITATIONS.md:61-68`,
  `CAPACITY-AND-TRUST.md:80-130`).
- No secrets/tokens/PII appear here; no live relay/profile/config/OpenBao/Railway contact or
  mutation; no browser launched; no build/test run by this lane.
- No GA, no formal acceptance, no §12-6/M3 closure, no publish/deploy; the green gate at
  `83fea04` is code evidence, not operator acceptance. Current release/security reconciliation
  and residual operator gates are in [`RELEASE-SECURITY-STATUS.md`](RELEASE-SECURITY-STATUS.md).
