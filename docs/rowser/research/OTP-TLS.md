# Rowser — OTP IMAP over implicit TLS: dated evidence note

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> **Status (2026-12-16):** lane `f8-otp-tls` (branch `f8-otp-tls`, base
> `240fabf`) in `rowser-vault`. Closes the documented code gap "IMAP TLS 993 not
> implemented; adapter injectable" with an offline-tested TLS transport. **No
> real mailbox, network, credential or deployment was involved:** the real
> mailbox remains the operator's `handoff` gate (P5-07 parked). No MCP tool or
> count changed (35/36 OFF and 46/47 ON untouched by construction).
>
> **Markers:** `[C]` local repo/code/test verified at the named ref; `[P]`
> proposal, estimate or judgement, not a fact.

## 1. Scope and method

- **Question:** can `OtpResolver`'s IMAP source speak IMAPS (implicit TLS,
  typically port 993) with certificate verification on by default, without a
  new crate and without contacting a mailbox?
- **Method:** `[C]` read `rust/crates/rowser-vault/src/otp/{mod,imap}.rs`,
  `docs/rowser/OTP.md` and `p5-otp-report.md` at base `240fabf`; checked
  `rust/Cargo.lock` (rustls 0.23.46 + rustls-platform-verifier 0.7.1 are already
  locked transitively through `ureq`); implemented and tested offline in
  `rowser-vault`.
- **Not done:** no real IMAP server, no mailbox credential, no public-CA server,
  no network egress test, no relay wiring (`browse-relay/src/rowse.rs` is owned
  by another lane).

## 2. What the base had

`[C]` `ImapTransport` was an injectable async trait with a single shipped
implementation, `TcpImapTransport`, which is **plaintext TCP**. The module doc
and `OTP.md` said implicit TLS 993 needed a caller-provided adapter because
`rustls` was not a direct dependency of the crate. There was no TLS adapter,
no `connect_tls`, and no offline TLS test.

## 3. What this lane adds

`[C]` In `rust/crates/rowser-vault/src/otp/imap_tls.rs` (new):

- `TlsImapTransport` (implements `ImapTransport`) over `tokio::net::TcpStream`
  wrapped in a `rustls::ClientConnection`, driven manually via the tokio
  readiness API (`try_read`/`try_write` + rustls `read_tls`/`write_tls`/
  `process_new_packets`); no blocking IO, no new runtime.
- **Verification always on:** production config uses
  `rustls-platform-verifier` (platform/native root store; webpki hostname
  verification where the platform delegates). SNI comes from the validated
  `ServerName` of the configured host. There is **no insecure flag** and **no
  plaintext fallback**: `TcpImapTransport` stays explicit for loopback/local
  servers only.
- **Custom root only for the fixture:** `connect_with_roots` is `#[cfg(test)]`,
  compiled out of production builds.
- **Timeout:** TCP connect + TLS handshake share one validated timeout
  (default `DEFAULT_OTP_TIMEOUT` 10 s); the IMAP exchange keeps its own
  whole-exchange timeout inside `ImapClient::fetch_code`.
- **Bounded reads:** `read_line`/`read_exact` keep the caller's caps
  (`MAX_IMAP_LINE_BYTES` 8 KiB, literal cap checked before `read_exact`), and
  the TLS layer never buffers more than one 8 KiB record chunk of its own.
- **Closed errors:** every IO/TLS/certificate failure collapses to
  `OtpError::Unavailable` (timeout → `OtpError::Timeout`, over-long line →
  `OtpError::Protocol`); no certificate text, credential, body or code is ever
  formatted into an error or `Debug`.
- **Shutdown:** `shutdown()` sends `close_notify`, flushes and shuts the TCP
  write side; `Drop` does a best-effort non-blocking `close_notify`.
- `ImapClient::connect_tls(config, provider)` builds the transport from
  `ImapConfig` (host/port/timeout) and returns the client; the existing
  `ImapClient::new` API is unchanged.
- `DEFAULT_IMAPS_PORT = 993`; re-exported from `otp` and the crate root.

## 4. Dependency evidence

`[C]` `rowser-vault/Cargo.toml` gained exactly two direct dependencies, both
already in `Cargo.lock` (no new crate, no version change):

| Dependency | Locked version | Why already present |
|---|---|---|
| `rustls` (`default-features = false`, `ring`, `std`, `tls12`) | 0.23.46 | via `ureq` (already a direct dep) |
| `rustls-platform-verifier` | 0.7.1 | via `ureq`'s `platform-verifier` feature |

`[C]` `rust/Cargo.lock` diff is 2 added lines in the `rowser-vault` package
dependency list:

```diff
 dependencies = [
  "base64 0.22.1",
  "getrandom 0.3.4",
  "hmac",
+ "rustls",
+ "rustls-platform-verifier",
  "serde",
```

## 5. Test evidence (offline)

`[C]` Fixture: loopback blocking `rustls::ServerConnection` on a std thread with
a **synthetic test PKI** embedded in the test module only (throwaway CA + a
localhost leaf, EC P-256, SAN `localhost`, valid until 2036). It is test
material, guards nothing and is not a secret.

| Test | Proves |
|---|---|
| `tls_imap_transport_handshakes_and_resolves_the_code` | handshake with the CA root; SNI `localhost` observed by the server; scripted `LOGIN`/`SELECT`/`UID SEARCH UNSEEN`/`UID FETCH BODY.PEEK[TEXT]`; 6-digit code extracted; password on the wire only, absent from `Debug` |
| `tls_imap_transport_refuses_an_untrusted_certificate` | empty root store → `Unavailable` (fail-closed) |
| `tls_imap_transport_refuses_a_wrong_hostname` | trusted chain but `wrong.invalid` name → `Unavailable` (hostname verification) |
| `tls_imap_transport_times_out_waiting_for_the_greeting` | silent server → `Timeout` after the exchange timeout |
| `tls_imap_transport_refuses_an_oversized_line` | line above `MAX_IMAP_LINE_BYTES` → `Protocol` |
| `tls_imap_transport_refuses_an_oversized_literal` | FETCH literal above `MAX_IMAP_LITERAL_BYTES` → `Protocol` (literal never read) |
| `tls_imap_transport_validates_the_server_name_offline` | `DEFAULT_IMAPS_PORT == 993`; invalid server name → `InvalidConfig` before any socket |

`[C]` Gates on the lane worktree (`--locked`, `--test-threads=1`):

| Gate | Result |
|---|---|
| `cargo fmt --all -- --check` | exit 0 |
| `cargo clippy -p rowser-vault --all-targets --locked -- -D warnings` | exit 0 |
| `cargo test -p rowser-vault --locked -- --test-threads=1` | exit 0: **116 passed / 0 failed / 0 ignored** |

`[C]` Counts before (same worktree, base `240fabf`, same target dir) → after:
**109 → 116 passed** (+7 TLS unit tests). Breakdown after: 87 unit (was 80) +
`otp_imap` 6 + `otp_resolve` 5 + `otp_webhook` 6 + `p7_vault_stress` 3 +
`registry_zeroize` 3 + `rfc6238` 6 + 0 doc-tests. Zero failed/ignored.

## 6. Honest limits

- **Real mailbox still not measured:** no IMAP server or credential was used;
  P5-07 remains a human `handoff` gate. Tests use a loopback fixture only.
- **Platform roots at runtime are not exercised against a real server:** the
  production verifier path is compiled and its config is built in one offline
  test, but no public-CA handshake happened here.
- **Implicit TLS only:** no STARTTLS (143 + upgrade). The plaintext transport
  remains for loopback/local explicit use.
- **Timeout tested with a silent server**, not a slow trickle or a stalled
  handshake; it bounds the whole exchange, not each byte.
- The rest of the IMAP limits documented in `OTP.md` (SASL/PLAIN only, UTF-7
  mailbox names, 6–8 digit extraction) are unchanged.
- `[P]` `docs/rowser/OTP.md` still says TLS 993 "not delivered"; that line is
  stale after this lane and should be updated by the docs owner (not touched
  here).

## 7. Follow-ups

1. Docs lane: update `docs/rowser/OTP.md` (TLS adapter now shipped; mailbox gate
   still parked) and index this note in `research/README.md`.
2. Relay lane: wire `OtpResolver::resolve_before_flare` before `request_flare`
   (`browse-relay/src/rowse.rs`), still open.
3. Operator: authorize a real mailbox via `handoff` to measure live IMAPS;
   then consider STARTTLS only if a provider requires it.
