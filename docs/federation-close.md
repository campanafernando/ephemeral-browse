# Federation close-out — HITL S4b–S4d, lease enforcement, HTTP resolver, 5/3 drill

> Fork addendum (ephemeral-browse): describes modifications to upstream
> `anomalyco/browse` @ `8901003`. MIT License (see `LICENSE`). Complements
> `docs/federation-v1.md` (the session/lease/`fill_secret`/rect record) and
> `docs/openbao-lab.md` (lab and 5/3 drill evidence). **The frozen
> ephemeral-v1 binary (`bdd22a5`) includes none of this.**

One MCP only: the same `browse mcp` binary/config. No wrapper, second server,
service or Docker change. Nothing in this slice is deployed: it is branch
code, verified locally.

## Tool counts (verified from code, `pdf` Labs off)

From `browse-relay/src/surface.rs` (`EXECUTE_SURFACE`, `tools()`) and the
`tools()` registries (relay 6 + page 18 + capture 11 + `execute` 1):

| Surface | Count | Derivation |
|---|---|---|
| linked | 36 | 6 + 18 + 11 + 1 |
| Plain | 34 | linked − `execute` − `pdf` |
| Execute | 6 | `execute`, `status`, `tabs`, `lease`, `job_status`, `job_cancel` |
| all_mcp (All/CLI) | 35 | linked − `pdf`; `browse tools` lists 35 |

`hitl` is the 8th fork addition (Plain/All, not in `EXECUTE_SURFACE`);
`lease` is Plain+Execute; `fill_secret` is Plain/All.

## HITL `hitl` (S4b–S4d)

`browse-page/src/hitl.rs`, one session per tab:

| Action | Behaviour |
|---|---|
| `start {timeoutSeconds?}` | Re-probe; opens a session only for an interactive challenge with selector/frame/rect. Active session returned again (`reused:true`). No challenge → `cleared`; unusable → `ok:false, fallback:"handoff"`. |
| `frame {sessionId?, format?, quality?}` | Cropped image of the element (`png`/`jpeg`/`webp`) + `seq`, rect, size, `scale`, `dpr`, `pageZoom`, viewport, `expiresInMs`. |
| `click {fx, fy, button?}` | Fractions 0..=1 → CSS px in the element frame; rect re-resolved at dispatch; normal click path. |
| `status` | Re-probe: `active`, `cleared`, `completed`, `none`, `expired`, `mismatch`. |
| `resume` | Clears once the challenge is gone (tombstone; replay idempotent); still challenged → `blocked`, session kept. |

Crops come from a clip-less viewport capture, never a CDP `clip` on a visible
tab. Session state is in relay memory (lost on restart), deadline default
600 s (max 3600), no cancel action. A person chooses the fractions: browse
never solves a challenge; captcha/2FA/SMS/selfie/payment gates stay with the
operator through `handoff`. The phone/PWA UI is private by design and not in
this repo.

## Opt-in lease enforcement

`OPENCODE_BROWSER_LEASE_ENFORCE` on the relay, read per call:

| Value | Mode |
|---|---|
| unset, `0`, `false`, `off`, empty, unknown | off (advisory lease, unchanged) |
| `write` (also `1`/`true`/`on`) | gates `fill`, `fill_secret`, `click`, `type`, `press`, `select`, `upload`, `eval`, `execute`, `hitl` |
| `all` | `write` + `navigate`, `hover`, `drag`, `scroll`, `dialog`, `emulate`, `webmcp` |

The check runs at dispatch after tab resolution, before busy marking or page
work, and again for every tool `execute` calls in-process, on the tab that
call names; it refuses unless the caller (MCP session, else explicit
allowlisted `owner`) holds the tab's live lease. Read-only (`snapshot`,
`wait_for`) and bookkeeping/operator tools (`status`, `tabs`, `lease`,
`settings`, `handoff`, `demonstrate`) are exempt, as are lent user tabs and
dispatch calls without a numeric `tab`. Refusals are actionable and name the
holder/fencing; the relay log only records `lease refused`.

Limits: no mid-call re-check; session-less CLI callers may need an `owner`
argument their schema does not pass yet; and the session header is forgeable
by a relay-token holder — this is policy, not authentication. The variable is
listed in `settings::SECURITY_VARIABLES`.

## Generic HTTP secret resolver

`HttpSecretResolver` (`browse-relay/src/http_resolver.rs`) is installed at
relay startup when `OPENCODE_BROWSER_SECRET_RESOLVER_URL` is set (optional
bearer `OPENCODE_BROWSER_SECRET_RESOLVER_TOKEN`):

```
POST <url>  {"ref":"vault://<path>","frame_origin":"https://host[:port]"|null}
     ->     {"value":"…","origins":["https://host[:port]", …]}
```

URL must be `http`/`https` with a host, no userinfo/fragment. Default timeout
5 s, body cap 64 KiB. Fails closed on non-200, timeout, connect error,
oversized/malformed body, empty value, empty/non-origin origins; error text
carries the status only. `http` is loopback-only (bearer and value are
unencrypted); use `https` off-loopback. No provider-specific client ships;
the sidecar/adapter behind the URL is private, not in this repo. Unset URL =
nothing installed and `fill_secret` refuses.

## Production-like OpenBao drill (5/3)

Local config-mode Raft on the pinned 2.7.3 binary, **5 shares / threshold 3**
(no 1/1), volume in the drill dir, loopback only: **110/110 checks**. Proven:
init 5/3 and three distinct unseal combos (`progress=1/3`, `2/3`, unsealed at
the third); declarative audit (API enable still 400); KV v2; AppRole
least-privilege 403 matrix; snapshotter `read,update` 200 vs `update`-only 403;
same-node snapshot RPO restore; restart sealed → unseal → persisted; KV
destroy, secret-id accessor destroy, token revoke; fresh-node `-force` restore
unsealed with the **original** shares; audit log zero canary hits; node
stopped afterwards. This closes local Shamir/snapshot/restore evidence, not a
production deployment.

## Gates

Integrated run on this branch with a real headless Chromium
(`BROWSE_TEST_CHROME`, `--test-threads=1`):

| Gate | Result |
|---|---|
| `cargo test --workspace` | green (every test binary + doc-tests) |
| `browse-page` lib + chromium (real Chrome, skips=0) | **105** + **52** |
| `browse-relay` lib | **213**, +1 ignored |
| `browse-script` lib + chromium | **11** + **6** |
| `browse-capture` lib + `blind_guards` + `live` | **66** + **7** + **6** |
| `browse-core` lib | **20** |
| `browse --test mcp_protocol` | **7** |
| `openbao_it` | 9 (no private adapter/lab configured here: the lab rows stay unverified) |
| OpenBao 5/3 drill | **110/110** (earlier drill, not rerun here) |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo fmt --check` | not a gate: the tree is not rustfmt-formatted (~4.6k hunks) |

The relay binary was not rebuilt, installed or restarted: the fork's `rust/`
tree carries the fixes and the orchestrator deploys them.

## Remaining limits

1. **Not deployed.** Live remains the v1 binary (`34` tools) until a signed-off
   deploy; rollback is the timestamped backup of the known-good v1 binary.
2. **OpenBao production (private hosting):** design only, zero production
   writes. Restore drill with real shares, seal monitor, TLS, rekey/barrier
   rotation and audit shipping remain operator gates.
3. **Phone/PWA UI:** private by design, not in the public fork.
4. **Stress box:** scenarios for session racing, enforcement, `fill_secret`
   and HITL are designed but not in this tree; the relay is a singleton, so a
   wrapper must restart it and assert a new pid per phase.
5. **Tab policy:** no general ownership policy beyond the lease and its opt-in
   gate; session is correlation, not authentication; leases reset on restart.
6. **Secret residuals:** the destination site still receives the value;
   screenshot/recording pixels can show text-type secrets; per-tab redaction
   has no TTL and is unbounded; cross-tab echoes are not scrubbed; no
   real-Chromium OOPIF e2e for `fill_secret`.

## Next commands (local, no secrets)

```sh
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR=/tmp/opencode/target-<lane>
export BROWSE_TEST_CHROME=/path/to/chrome
cd rust
cargo test -p browse-relay -- --test-threads=1
cargo test -p browse --test mcp_protocol -- --test-threads=2
cargo test -p browse-page --test chromium -- --test-threads=2 2>&1 | tee /tmp/page.log
! grep -qi skipping /tmp/page.log
OPENCODE_BROWSER_LEASE_ENFORCE=write cargo test -p browse-relay lease_enforce -- --test-threads=1
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

For `openbao_it`, set `OPENBAO_TOKEN_FILE`, `BROWSE_TEST_CHROME` and (for the
adapter-backed case) `OPENCODE_BROWSER_SECRET_RESOLVER_URL`/`_TOKEN`; a skip is
not a pass.
