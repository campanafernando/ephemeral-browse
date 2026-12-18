# OTP (P5-07) — resolution before Flare

> Lane `p5-otp` (Phase 5). Base `6956257` (`rowser-integration`). No push/deploy.
> Library in `rust/crates/rowser-vault/src/otp/`; no new tool/schema.
> English; ids EN; no secret/PII.
> **2026-12-16 update:** the IMAP **TLS 993** transport is delivered (`f8-otp-tls`,
> commit `0bac305`); the real mailbox remains the human `handoff` gate.

## Contract

`rowser-vault` resolves an OTP from configured sources (HTTP webhook and/or IMAP)
**before** opening a Flare:

- `OtpResolver::resolve()` tries the sources in the configured order within a
  total deadline (default 30 s; max 300 s). A code that resolves is burned in an
  in-memory single-use cache and returned as `OtpCode` (inside a zeroizing
  `SecretValue`; no `Display`/`Clone`; redacted `Debug`).
- `OtpResolver::resolve_before_flare(open_flare)` calls the Flare hook
  **exactly once** only when no code resolved, with a closed `FlareReason`
  (`no_code`/`timeout`/`unavailable`/`auth_refused`/`protocol`/
  `malformed`/`reused`/`misconfigured`). OTP success never calls the hook.
- `OtpCode::into_secret_value()` hands the opaque code to an authorized fill
  path (e.g. `ResolvedFillSecret::new` in the relay).

## Closed errors

`OtpError` (`InvalidConfig(&'static str)`, `Timeout`, `Unavailable`,
`AuthRefused`, `Protocol`, `NotFound`, `Malformed(&'static str)`, `Reused`).
No variant carries URL, credential, message body or code; `Display`
and `Debug` are safe for log/audit. The cache stores only the truncated
SHA-256 digest (`otp-use-v1|` + code), never the code.

## Sources

- **Webhook** (`WebhookClient`): GET (default) or empty POST, per-request
  timeout, bounded retry/backoff (1–10 attempts, cap 5 s; retries only on
  5xx/429 and transport unavailability; timeout/401/403 return immediately),
  bearer or basic auth via `SecretValue` (header `Authorization` zeroized after
  use; `max_redirects(0)`), body limited to 256 KiB and zeroized. Strict
  extraction: configurable JSON fields (`code`/`otp` by default, 1–8 names) with
  exactly one 6–8 digit candidate; body scan only with
  `CodePolicy::with_body_scan`; ambiguity → `Malformed`, never guesses.
- **IMAP** (`ImapClient`): minimal conversation `greeting → LOGIN → SELECT →
  UID SEARCH UNSEEN → UID FETCH BODY.PEEK[TEXT]` of the newest messages
  (cap 1–20), single timeout for the exchange, lines ≤8 KiB and literal ≤64 KiB,
  strict 6–8 digit extraction. The password goes only on the wire (`LOGIN`), in a
  line zeroized after the write; errors/`Debug` never show it. IMAP
  `401/403`-equivalent (`NO`/`BAD` on LOGIN) → `AuthRefused`.

## Credential

Credential is never an inline logged string: `OtpCredential::VaultRef(vault://…)`
resolved at use time by `OtpSecretProvider` (injected trait; the relay's
resolver is the real implementation) or `OtpCredential::Value(SecretValue)`.
`Debug` of config/client/credential is redacted.

## Relay wiring point (not done)

`rust/crates/browse-relay/src/rowse.rs:2929-2995` registers the `request_flare` tool
(`RequestFlareTool`/`run_flare`) and opens the Flare without an OTP step. The correct wiring is to call
`OtpResolver::resolve_before_flare` before opening the Flare and only open when
`OtpResolution::NeedsFlare`; `rowse.rs` is owned by another lane and was **not**
edited. The Phase 5 consolidation (p5-residual/OpenBao) did not wire it either:
the state remains API + documentation. No tool surface changed (OFF 35/36,
ON 46/47 intact by construction).

## Honest limits

- **Real mailbox = human gate `handoff` (parked):** no real IMAP server
  or real credential was used; tests only with fake/loopback transport.
- **IMAP TLS 993 transport delivered (2026-12-16, `f8-otp-tls` `0bac305`):**
  `TlsImapTransport` (rustls over tokio `TcpStream`, certificate verification
  always on with platform roots, SNI, no insecure flag and no plaintext
  fallback; custom roots only in `#[cfg(test)]`) + `ImapClient::connect_tls`;
  7 offline loopback TLS tests with a synthetic test PKI; `rowser-vault`
  116 passed / 0 failed. `TcpImapTransport` remains explicit plaintext for
  loopback/local. Limits: platform roots were not exercised against a public
  server, no STARTTLS, and the real mailbox is still the `handoff` gate.
- The single-use cache is **memory only** (`OTP_CACHE_DURABILITY`): restart
  loses burned codes.
- Webhook accepts only JSON string fields (JSON number loses leading zeros and
  is refused) and does not validate the OTP provider's signature.
- IMAP extracts the code from the body of the newest message with 6–8
  unambiguous digits; an ambiguous message is refused and the next one is tried.
- A resolved OTP fills nothing by itself: the relay fill path fills it
  (`vault_fill`/`fill_secret`), outside this lane.
