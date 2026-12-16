# Rowser — Egress, proxy and leak through the tool path

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> 2026-12-15. Worktree `/tmp/opencode/p1-egress`, branch `p1-egress` @ `a1f934c` (+ this doc and one
> new test, uncommitted). Chrome for Testing `159.0.8154.59` headless, own process/profile per
> Raptor, loopback fixtures on the host itself. No live relay, no operator browser, no public
> network.
>
> Marking: **[E]** measured in this lane · **[C]** read in code/config · **[P]** recommendation,
> decision or pending item.
>
> New file: `rust/crates/browse-relay/tests/egress_tool.rs` (3 tests, real Chrome). No
> production code was changed.
>
> **Update 2026-12-15 @ `eee9661` (supersedes decision 407 below):** 407 authenticated
> **through the tool** (`flank.proxyRef` + `Fetch` in `RaptorDriver`, `a373bc7`/merge `cab3b7c`) —
> HTTP and HTTPS `CONNECT` measured; see §2/§3/§4. The picture "407 authenticated through the tool NOT
> supported" remains only as history of the pre-`proxyRef` measurement (`4287ddc`).

## 1. Methodology

`browse-cdp/tests/flank_hardening.rs` proves Chrome's capabilities via raw browser-level CDP
(407 via `Fetch.handleAuthRequests`, HTTPS `CONNECT`+407 with TLS tunnel, SOCKS5, bypass, distinct egress).
This lane measures what the **integrated driver** does with the same Flank:

- test relay with the Rowser tools explicitly registered (`start`/`ServeOptions` as in
  `spawn_raptor.rs`), own Chrome via `OPENCODE_BROWSER_CHROME`;
- `spawn_raptor` with real `flank.proxy`/`flank.proxyBypassList` → `launch_raptor` →
  `--proxy-server`/`--proxy-bypass-list` on the Raptor process;
- loopback HTTP proxy fixture (optional Basic auth, optional relay/tunnel, egress bind
  127.0.0.1/127.0.0.2, log of each request line + auth verdict);
- loopback HTTP origin fixture (one page) on the host's real IPv4; echo origin returning the peer IP;
- minimal STUN (RFC 5389 binding + `XOR-MAPPED-ADDRESS`) on loopback to measure WebRTC's UDP source;
- reading the page through the `eval`/`navigate` tools on the Raptor tab.

## 2. Measured results

| Measurement through the tool path | Result | Mark |
|---|---|---|
| HTTP egress via `spawn_raptor` + proxy | Raptor A (proxy bound 127.0.0.1) → echo sees `peer=127.0.0.1`; Raptor B (proxy bound 127.0.0.2) → `peer=127.0.0.2`; distinct IPs | [E] |
| `proxyBypassList` honored | entry with the host's real IPv4 → direct origin, proxy A with 0 requests to the host; the same host without an entry → proxy B with ≥1 request | [E] |
| Implicit loopback bypass | 127.0.0.1 **and** 127.0.0.2 are direct without an entry (all of 127.0.0.0/8); hence the explicit-bypass test uses the host's real IPv4, not loopback | [E] |
| DNS of the proxied host | `origin.test` (no local resolution) loads through the proxy and the proxy log sees the **hostname**, not a pre-resolved IP → DNS is done at the proxy | [E] |
| Proxy on the path | proxy sees the Raptor's requests (real hostnames), and Chrome background/preconnect traffic (`update.googleapis.com`, `redirector.gvt1.com`) also appeared at the proxy | [E] |
| HTTP 407 without `proxyRef` (regression) | proxy replies `407 Proxy Authentication Required`; `spawn_raptor` fails: `net::ERR_INVALID_AUTH_CREDENTIALS`; the page never receives the proxy body | [E] |
| 407 authenticated through the tool — HTTP | `flank.proxyRef` (`vault://…`, resolved via the secret resolver before launch, binding `https://proxy.invalid`, no inline credential) + `Fetch` pump (`Fetch.enable{handleAuthRequests:true}` pre-navigate, `Fetch.authRequired` `source=Proxy`→`Fetch.continueWithAuth{ProvideCredentials}`, `Fetch.requestPaused`→`Fetch.continueRequest`): `proxied-ok` body via proxy (only exists with auth; proxy saw challenge and retry with expected `Proxy-Authorization`); JSON form of the credential likewise | [E] |
| 407 authenticated through the tool — HTTPS CONNECT | idem with `proxyBypassList:"<-loopback>"`: proxy saw CONNECTs without auth (407), retry with auth and **tunnel bytes** client→upstream > 0 (TLS ClientHello flowing); page reports `ERR_SSL_PROTOCOL_ERROR` (stub's self-signed cert, no insecure flag on the Raptor) — tunnel proved at the proxy, page TLS does not load | [E] |
| `proxyRef` negatives (through the tool) | `proxyRef` without `proxy`; non-`vault://` ref; inline `username`/`password`; userinfo+`proxyRef`; malformed credential without `:`; binding on the wrong origin; no resolver → generic error, **zero launches**, canary absent from the error/output | [E] |
| 407 authenticated via CDP (browser-level) | `flank_hardening` (5/5) proves HTTP 407→`continueWithAuth`→200 and HTTPS `CONNECT`+407→TLS tunnel — Chrome capability, regression kept | [C] |
| `flank.proxy` with userinfo | Chrome refuses: `net::ERR_NO_SUPPORTED_PROXIES`; no `Proxy-Authorization` derived from userinfo reached the proxy; tool output without user/password; public `flank.proxy` = `"configured"` | [E] |
| HTTPS via proxy (tool) | with `proxyBypassList: "<-loopback>"` the proxy receives `CONNECT 127.0.0.2:port`; the page does not load (`net::ERR_SSL_PROTOCOL_ERROR`) because the Raptor launch has no `--ignore-certificate-errors` and there is no trusted fixture cert | [E] |
| WebRTC host candidates | mDNS (`<uuid>.local`): the interface IP is not exposed in the host candidate | [E] |
| WebRTC srflx with local STUN | with the Raptor's HTTP egress on 127.0.0.2, the local STUN (direct UDP) returns `srflx 127.0.0.1` → WebRTC does **not** follow the HTTP proxy | [E] |
| WebRTC with public STUN / real public IP | not measured: no authorized public network in this lane | [P] |
| DNS leak by interception | not measured: no DNS fixture server; only the proxy side was measured (who resolves) | [C] |

Observations:

- The Flank proxy is applied to the Raptor's whole process (`--proxy-server`), so all of
  that Raptor's Chrome (pages, background, preconnect) uses the proxy — there is no per-tab proxy
  on this path.
- WebRTC/UDP is a channel separate from the HTTP proxy: the `srflx` candidate revealed 127.0.0.1 even with
  HTTP egress on 127.0.0.2. This is the classic WebRTC leak, measured locally.
- Host candidates come out obfuscated by mDNS; without mDNS (or with `--disable-features`), the interface IP
  would appear.

## 3. Honest limitations

- **[E] 407 authenticated through the tool path (HTTP + CONNECT):** `flank.proxyRef` is resolved
  by the relay's secret resolver (same slot as `fill_secret`) **before any launch**
  (`spawn_raptor`/`imprint_clone`/`hunt`), with a mandatory binding to `https://proxy.invalid`;
  the value (`username:password` or JSON) becomes a zeroized-on-drop `ProxyAuth` (`Debug` redacted:
  `ProxyAuth([redacted])`), never in argv/URL/log/serialization; `flank_public` remains only
  `"proxy":"configured"`, with no `proxyRef`/credential. `RaptorDriver` arms `Fetch.enable` as the
  session's 1st command (before navigate), a dedicated pump answers only `source=Proxy`
  (`continueWithAuth`); `source!=Proxy` (origin 401) → `Default` — a proxy credential never
  goes to the origin server. Without `proxyRef`: no pump/`Fetch.enable` (previous behavior).
- **[P] `proxyRef` limits:** the real resolver must bind the proxy ref to
  `https://proxy.invalid` (only the test fake does so today); a resolver with capability-mint enabled
  **fails closed** on this path (no tab/`fh` to mint); a per-child-session handler
  (`Target.attachedToTarget`→`Fetch.enable`) is best-effort — a child that navigates before the asynchronous enable
  may fail the 407; under extreme broadcast lag an `authRequired` may be lost
  (typed navigation failure, no leak/hang). SOCKS5 with auth and Digest/NTLM **not measured**
  (Basic fixture). Userinfo in the proxy remains refused by Chrome (measured).
- **[E] HTTPS through the proxy: tunnel proved, page TLS does not load:** the authenticated CONNECT flows
  (tunnel bytes > 0 at the proxy), but the page does not validate without a trusted certificate; the Raptor
  does not receive `--ignore-certificate-errors` (do not add an insecure flag for a test).
- **[P] Public egress not measured:** the distinct IPs are loopback binds (127.0.0.1/127.0.0.2), not
  a public egress IP. A public echo endpoint would require authorized public network and would bring no
  gain over the proxy bind proof.
- **[C] DNS leak partially measured:** it was proved that proxied hosts have their DNS resolved by the proxy
  (hostname reaches the proxy). There is no DNS resolver fixture to prove the absence of local queries
  on all paths (e.g. preconnect, WebRTC, bypassed host).

## 4. Decision on criterion §12 (Phase 1)

Criterion 1 of `ROADMAP.md` §12 asks for: distinct egress IP + authenticated 407 (HTTP and HTTPS CONNECT) +
honored bypass, with zero secret in logs.

- **Distinct egress through the tool path: measured [E].**
- **Bypass honored: measured [E]** (including the gotcha of the implicit loopback bypass).
- **407 authenticated through the tool path: CLOSED for HTTP and HTTPS CONNECT/tunnel [E]**
  (`a373bc7`, merge `cab3b7c`/`eee9661`): `flank.proxyRef` via the secret resolver (binding
  `https://proxy.invalid`) + `Fetch` pump in `RaptorDriver`; HTTP `proxied-ok`, CONNECT with
  authenticated retry and tunnel bytes > 0; zero-launch negatives with the canary absent. Limits:
  page TLS does not load (self-signed cert, no insecure flag), capability-mint fails closed,
  SOCKS5/Digest/NTLM not measured, child session best-effort.
- **WebRTC leak: measured [E]** (direct UDP, mDNS on host candidates); DNS leak partial [C]; public IP
  [P].

**[P] Recommendation (updated):** the 407 through the tool is measured as written; what remains is
operator acceptance of the local evidence (and public egress/public STUN/formal DNS interception,
still not measured) or authorized future external measurement. Egress/bypass/WebRTC already have sufficient measurement
for acceptance.

## 4.1 Formal acceptance / caveats (2026-12-15)

Lane `p1-caveats` @ `b7080cd`, worktree `/tmp/opencode/p1-caveats`; local measurements (loopback,
own headless Chrome, no public network, no live relay `:19988`). Marking as in §1.
No production code was changed.

| Item | Measured state | Decision |
|---|---|---|
| HTTPS page through the authenticated CONNECT | **[E] loads now**, with a narrow pin: cert generated in the lane (`openssl req -x509`, SAN `IP:127.0.0.2`) + executable wrapper in `OPENCODE_BROWSER_CHROME` that only adds `--ignore-certificate-errors-spki-list=<sha256 of the SPKI>`; Basic 407 proxy + `flank.proxyRef`; `cert-ok` body read from the page via `eval` (`egress_tool.rs`, `tls_pin` module, `#[cfg(unix)]`). Honest: **not** a publicly trusted certificate; it is a test pin for one leaf, **not** the broad `--ignore-certificate-errors` flag; the wrapper exists only in the test scratch, production untouched | Accepted as fixture evidence [P]: tunnel **and page** proved; production remains without an insecure flag |
| Formal DNS leak | **[P] limitation:** proving the absence of a local DNS query would require changing `/etc/resolv.conf`, iptables or the host/container netns — forbidden in this lane. Current evidence **[E]**: `origin.test` does not resolve locally and loads through the proxy, and the proxy log sees the **hostname** (DNS resolved at the proxy) | Operator acceptance of the local evidence, or authorized future external measurement |
| Public egress / public STUN | **[P] not measured** (no authorized public network). **[E]** evidence is local: 127.0.0.1/127.0.0.2 binds at the proxy and STUN on loopback | Operator acceptance; does not block §12 (the criterion asks for measured distinct egress, done locally) |
| capability-mint in `proxyRef` | **[P] contract kept: fails closed.** `proxyRef` resolves via `resolve_in_context(ref, Some("https://proxy.invalid"))`; there is no honest tab/field to mint. New test `egress_caveats.rs`: a resolver with capability-mint without context (the real `HttpSecretResolver`) and a canary resolver that refuses → generic error, **zero driver/tab**, no request to the resolver/mint, canary/capability absent from the error. The `vault://` ref appears in the error because the relay cites it by design (a locator, not a secret) | Accepted: fail-closed is this path's contract; opening a real-resolver/bind lane only with an operator decision |
| 100 browser-contexts vs process-per-Raptor | **[P] accepted as meeting §12 Phase 1, with process-per-Raptor kept:** the measured item (`browser_context_lifecycle`, `ace2d10`, 100 create/dispose 512 ms, flat baselines) is browser-level **inside** the Raptor ≠ pool; relay/extension still has no `createBrowserContext` ([`CDP-LIMITS.md`](CDP-LIMITS.md)), and product isolation is a Chromium process per Raptor | Accepted; no pool required |
| SOCKS5 / Digest / NTLM auth | **[P] accepted caveat:** §12 asks for authenticated 407 in HTTP and HTTPS `CONNECT`; Basic is measured ([E], §2). SOCKS5/Digest/NTLM are not required by the criterion and **not measured** | Accepted as outside the criterion; measure only if the operator asks |

Commands of this lane (same environment as §5; `egress_caveats` does not use Chrome):

| Command | Result |
|---|---|
| `cargo test -p browse-relay --test egress_tool --locked -- --test-threads=1` | **5 passed**, 0 failed (4 previous + `tls_pin::spawn_raptor_https_page_loads_through_the_authenticated_connect_with_a_pinned_cert`) |
| `cargo test -p browse-relay --test egress_caveats --locked -- --test-threads=1` | **1 passed**, 0 failed |
| `cargo test -p browse-cdp --test flank_hardening --locked -- --test-threads=1` | **5 passed**, 0 failed (regression) |
| `cargo clippy -p browse-relay -p browse-cdp --all-targets --locked -- -D warnings` | exit 0 |
| `cargo fmt --all -- --check` | exit 0 |

## 5. Commands and results

Environment: `PATH=/root/.cargo/bin:$PATH CARGO_TARGET_DIR=/tmp/opencode/target-p1-egress
CARGO_BUILD_JOBS=2 OPENCODE_BROWSER_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome`
(and `BROWSE_TEST_CHROME` likewise for the `browse-cdp` test).

| Command | Result |
|---|---|
| `cargo test -p browse-relay --test egress_tool --locked -- --test-threads=1` | **3 passed**, 0 failed (~2.3 s) in the original lane; **4 passed** after `proxyRef` (`spawn_raptor_with_proxy_ref_answers_http_407_and_refuses_bad_refs_before_spawn`: HTTP+CONNECT+negatives) |
| `cargo test -p browse-cdp --test flank_hardening --locked -- --test-threads=1` | **5 passed**, 0 failed (regression) |
| `cargo clippy -p browse-relay -p browse-cdp --all-targets --locked -- -D warnings` | exit 0 |
| `cargo fmt --all -- --check` | exit 0 |

No leftover Raptor process or temporary profile remained after the tests (`pgrep
rowse-raptor-<pid>` empty; the scenario destroys the Raptors even on failure).
