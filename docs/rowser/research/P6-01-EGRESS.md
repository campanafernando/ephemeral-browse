# Rowser — P6-01: controlled egress for attribution (readiness note + operator gate)

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that
> have since changed. Canonical current documentation: [`../README.md`](../README.md).

> Lane `f8-p6-01-egress`, worktree `/tmp/opencode/f8-p6-01-egress` (branch `f8-p6-01-egress`, base
> `240fabf`). Phase 1 only: the opt-in harness support is prepared and the non-Chrome checks ran; **no
> Chrome was started and no attribution number was produced**. Complements
> [`P6-01-CORPUS.md`](P6-01-CORPUS.md) (the corpus measurement) and
> [`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md) (proxy/WebRTC/DNS behaviour through the tool path).
>
> Markers: **[E]** measured in an earlier run and quoted from its note · **[C]** read in local code or
> environment · **[P]** plan, question or proposal (not a measurement).

## 1. Why this note exists

The P6-01 corpus measured **40.1% blocked** over 202 public sessions from a **single egress**
[E, [`P6-01-CORPUS.md`](P6-01-CORPUS.md) §4.1]. The same tells (`webdriver=true`, headless UA,
800×600, no WebGL) appear in **100%** of those sessions, in both the 81 blocked and the 121 ok, so the
corpus **does not attribute** the block to a CDP/headless tell [E, §4.4]. From the same host, plain
`curl` already received 403 from several sites in the pre-selection [E, §6], which points at edge/IP
reputation at least for part of the blocks. §12-6 trigger 2 therefore remains **undefined/unproven**
[E/P]: the 30% term was exceeded numerically, but attribution to tells is not established.

The only honest way to separate the two is a **controlled egress** run: the same Chrome, the same
corpus and the same probe, from a second clean egress and with an explicitly fresh profile, compared
arm by arm. This note records what was prepared, what the host offers today, the exact protocol to run
later, and the operator gate that blocks it.

## 2. Prepared in this lane (code)

`rust/crates/browse-cdp/tests/detection_matrix.rs` (test-only; no tool, count or production change):

| Env name (value never logged) | Effect |
|---|---|
| `BROWSE_TEST_P6_PROXY` | Opt-in: every session's Flank gets `proxy = <value>`; the per-session record stores only `"egress": {"proxy": "configured"}`. Unset → `"direct"` and the default corpus path is unchanged. |
| `BROWSE_TEST_P6_PROFILE_FRESH` | Opt-in marker `"profile_fresh": true` when exactly `1`. Each Raptor already gets its own temporary profile per session [C], so this records the arm instead of changing profile behaviour. |
| `BROWSE_TEST_CORPUS_JSONL` (existing) | Per-session JSONL evidence, now including the `egress` field. |
| `BROWSE_TEST_CORPUS_REPEATS`, `BROWSE_TEST_CORPUS_OFFLINE`, `BROWSE_TEST_CAPACITY_LEVELS` (existing) | Unchanged. |

Tests added:

| Test | Chrome? | State |
|---|---|---|
| `p6_egress_arm_is_opt_in_and_never_records_the_proxy` | no | Written; proves the default is the unchanged direct path, the two names are parsed through an injectable lookup (no process-env mutation: `set_var` is unsafe in edition 2024), and the metadata never contains the proxy value. |
| `p6_egress_proxy_fixture_reaches_the_proxy` | yes, opt-in | Written; returns early with a skip message unless `BROWSE_TEST_P6_EGRESS_FIXTURE=1` (and Chrome is found), so the default gate stays green with no Chrome and no new ignored test. **Not run in this lane** (no Chrome window was authorized). It starts a loopback recording proxy, navigates to `http://p6-egress.invalid/` (never resolvable locally) and asserts the proxy saw the request, so it can only pass if the egress path is really used. Run later in an isolated window: `BROWSE_TEST_P6_EGRESS_FIXTURE=1 cargo test -p browse-cdp --test detection_matrix p6_egress_proxy_fixture -- --test-threads=1`. |

Honest limits of the code: the fixture sessions are loopback URLs, and Chrome bypasses loopback
implicitly [E, `EGRESS-MEASUREMENTS.md` §2], so the proxy applies to the public corpus only; the
`egress` field records the arm configuration, not the effective route of each fixture. WebRTC/UDP
does **not** follow the HTTP proxy [E, §2] and the proxy does not hide the host IP from a WebRTC
`srflx` candidate; DNS for proxied hosts is resolved at the proxy [E, §2].

## 3. Available egress on this host (read-only, names only)

Checked 2026-12-16 without changing anything (no network, DNS or iptables mutation, no Railway
mutation, no public proxy):

- Environment variable **names** related to proxying: `NO_PROXY`, `no_proxy` only; no
  `HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY` name is set (values never read or printed) [C].
- Interfaces: `lo`, `railnet0` (up), `tunl0` (down) [C]. Exactly one default route in
  `/proc/net/route` [C].
- No proxy/VPN client binary found on `PATH` (`proxychains`, `tor`, `openvpn`, `wg`, `tailscale`,
  `socat`, `mitmproxy`, `tinyproxy`, `squid`, …) [C].

**Conclusion [C/P]: there is no second clean egress on this host.** A clean public egress needs an
external proxy or VPS (with its own reputation) provided by the operator, or authorized
infrastructure spend. This is an **operator gate**, not something this lane may improvise.

## 4. Protocol for the attribution run (when a clean egress exists)

Fixed across all arms: same Chrome for Testing `159.0.8154.59` headless, same 31 public URLs, same
repeats (6 default / 2 Flank), same probe and classifier, one Raptor per session [C, corpus code].

| Arm | Egress | Profile | Purpose |
|---|---|---|---|
| A (baseline, already measured [E]) | current host | fresh temp per session | 40.1% blocked reference. |
| B | clean proxy (`BROWSE_TEST_P6_PROXY`) | fresh (`BROWSE_TEST_P6_PROFILE_FRESH=1`) | Does the rate move with a different IP reputation and the same tells? |
| C (only after B) | clean proxy | fresh, Flank subset without UA override | If B still blocks, does removing a launch tell change it? |
| D (needs production change, out of scope) | clean proxy | persisted profile | Separates cookie/profile history from IP; not prepared here. |

Analysis rules [P]:

1. Report per site and in aggregate, always with `blocked/(blocked+ok)` and `inconclusive` separate;
   never count an inconclusive as a block.
2. Separate HTTP 403/429/503 (edge status) from 200/202 challenge markers: the 21 challenge-page
   blocks are the tell-relevant set, the 54×403 + 6×429 are the reputation-relevant set [E, §4.1].
3. Give a confidence interval (e.g. Wilson) for the aggregate difference; 202 sessions over 31
   sites with 6 repeats is coarse per site, so only large aggregate shifts are readable.
4. Record the arm metadata per session (`egress.proxy` configured/direct, `profile_fresh`) and never
   the proxy value, credentials or headers.
5. Keep the same corpus size and repeat count in both arms; do not tune the corpus after seeing B.

## 5. What is proven, what is not

| Claim | State |
|---|---|
| 40.1% of public sessions blocked from this host | Proven [E], single egress. |
| No measured tell discriminates blocked from ok | Proven for the probed tells [E]. |
| Part of the blocks is edge/IP rather than CDP | Supported by `curl` 403s from the same host [E]; not proven per site. |
| A clean egress changes the block rate | **Not proven**; no run yet. |
| The 40.1% is caused by CDP/headless tells | **Not proven**; trigger 2 stays undefined. |
| A datacenter proxy is a "clean" client egress | **Not assumed** [P]: a proxy ASN is itself a reputation signal; the result will bound "this host's IP reputation vs tell set", not all reputation. |

No number in this note is invented: the only figures quoted are the ones already measured in
`P6-01-CORPUS.md`/`EGRESS-MEASUREMENTS.md`.

## 6. Operator gate / questions

1. **Egress**: provide a clean proxy (scheme://host:port, no userinfo in the URL; credentials via
   the existing `proxyRef`/secret path, never in chat) or authorize a VPS/infrastructure spend.
   Without it, B/C cannot run and trigger 2 remains undefined.
2. **Authorization**: is running the 31 public URLs through that egress acceptable (rate, ToS,
   cost)? The corpus is polite (one Raptor, no interaction, 6 repeats), but the egress operator is
   responsible for its capacity.
3. **Chrome window**: the run needs an isolated Chrome window (one Chrome lane at a time); schedule
   it with the orchestrator.
4. **Proxy geography/type**: datacenter vs residential and the country change what the arm means;
   the answer must be recorded with the result (the proxy inference is only as good as that label).
5. **Scope**: no captcha solving, no stealth patching, no UA spoofing in this lane [C, lane contract].

## 7. Repro

Non-Chrome checks of this lane (from `rust/`):

```bash
export PATH=/root/.cargo/bin:$PATH CARGO_HOME=/root/.cargo RUSTUP_HOME=/root/.rustup \
       CARGO_TARGET_DIR=/tmp/opencode/f8-p6-01-egress-target CARGO_BUILD_JOBS=2 \
       HOME=/tmp/opencode/f8-p6-01-egress-home TMPDIR=/tmp/opencode
cargo fmt --all -- --check
cargo clippy -p browse-cdp --all-targets --locked -- -D warnings
cargo test -p browse-cdp --test detection_matrix p6_egress_arm --locked -- --test-threads=1
```

Opt-in loopback proxy fixture (isolated Chrome window; the default gate only prints a skip):

```bash
OPENCODE_BROWSER_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome \
BROWSE_TEST_P6_EGRESS_FIXTURE=1 \
cargo test -p browse-cdp --test detection_matrix p6_egress_proxy_fixture --locked -- --test-threads=1
```

Controlled run later (Chrome window; proxy value supplied by the operator, never logged):

```bash
OPENCODE_BROWSER_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome \
BROWSE_TEST_P6_PROXY=<proxy-url> BROWSE_TEST_P6_PROFILE_FRESH=1 \
BROWSE_TEST_CORPUS_JSONL=/tmp/opencode/f8-p6-01-egress-logs/corpus-p6-controlled.jsonl \
cargo test -p browse-cdp --test detection_matrix detection_matrix_over_a_raptor_corpus --locked -- --test-threads=1
```

## 8. Evidence

- Code/tests: `rust/crates/browse-cdp/tests/detection_matrix.rs` (`P6Egress`, `run_session` `egress`
  field, `p6_egress_arm_is_opt_in_and_never_records_the_proxy`,
  `p6_egress_proxy_fixture_reaches_the_proxy`).
- Prior measurements: [`P6-01-CORPUS.md`](P6-01-CORPUS.md),
  [`EGRESS-MEASUREMENTS.md`](EGRESS-MEASUREMENTS.md), [`P6-ENGINE.md`](P6-ENGINE.md).
- Lane report: `f8-p6-01-egress-report.md` (Rowser session handoff directory, Phase 8).


## 9. Update 2026-12-16 — loopback fixture validated

Lane `f10-m3-release-egress` (isolated Chrome window, Chrome 0 before/after) ran the opt-in
loopback proxy fixture:

```
BROWSE_TEST_P6_EGRESS_FIXTURE=1 cargo test -p browse-cdp --test detection_matrix p6_egress_proxy_fixture_reaches_the_proxy --locked -- --test-threads=1 --nocapture
```

Result: **PASS** (1 passed, 0 failed, 3 filtered out; 0.57 s test). The local recording proxy
saw a request for `p6-egress.invalid`, the page title was `p6 egress proxy fixture`; no
credentials or real external egress used. The controlled public-corpus arm with a clean proxy
and fresh profile remains the **operator gate** (this host has no clean second egress).
