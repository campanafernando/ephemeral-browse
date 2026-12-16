# Rowser — Flare: tunnel, audit and concurrency (P4-03/P4-06/P4-07) + relay (P4-04/P4-05)

> **Status (2026-12-15):** P4-03/P4-06/P4-07 closed in crate `rowser-flare` (lane
> `p4-flare-core`, base @ `c0f7030`). The `p4-relay` lane (§8) closed the relay gaps: B10 in the
> stream (P4-04), `request_flare` ↔ `HumanControl` unified with integrated audit
> (P4-05/P4-07), `protocol_send` gate at dispatch, durable reaper and the `audit.rs`
> `expect`. The `p4-core` lane (§8.8) closed the gate in the driver/`check_lease`, the
> token × pause TTL with renewal and the track reconciliation; `p4-acceptance` delivered the 4
> formal §12-4 tests. WebRTC/QUIC remains **not started** (ADR-2 trigger only). **Phase 4
> is not declared closed:** the §12-4 criteria are measured technically with reservations and
> formal acceptance is the operator's. No push/merge/deploy; the live relay `:19988` and the
> operator's browser were not touched.
>
> Evidence marked **[E]** measured, **[C]** read in the code, **[P]** proposed.

## 1. Measured [E]

Commands (cwd `rust/`, `CARGO_TARGET_DIR=/tmp/opencode/target-p4-flare`, `CARGO_BUILD_JOBS=2`,
toolchain 1.99.1):

```bash
cargo test -p rowser-flare --locked -- --test-threads=1
cargo clippy -p rowser-flare --all-targets --locked -- -D warnings
cargo fmt -p rowser-flare -- --check
```

| Gate | Result |
|---|---|
| test | **46 passed, 0 failed**: 4 unit (token) + 6 `audit` + 4 `flare_concurrency` + 9 `pause` + 12 `token` + 11 `tunnel` |
| clippy `-D warnings` | 0 warnings |
| fmt `--check` | clean |

Files of this lane:

| File | State |
|---|---|
| `rust/crates/rowser-flare/src/tunnel.rs` | new (P4-03) |
| `rust/crates/rowser-flare/src/audit.rs` | new (P4-06) |
| `rust/crates/rowser-flare/src/pause.rs` | refactored into the two modules + `hunt_id`/registry in `RaptorConfig` |
| `rust/crates/rowser-flare/src/lib.rs` | additive re-exports (`EventContext`, `Tunnel`, `TunnelRegistry`) |
| `rust/crates/rowser-flare/tests/tunnel.rs` | new, 11 tests |
| `rust/crates/rowser-flare/tests/audit.rs` | new, 6 tests |
| `rust/crates/rowser-flare/tests/flare_concurrency.rs` | new, 4 tests |

Existing `tests/pause.rs` and `tests/token.rs` remain green **without edits**: the old public API
(`EventLog`, `FlareEventKind`, `TunnelHandle`, `RaptorConfig::with_log`, …) remains re-exported.

## 2. P4-03 — tunnel lifecycle (closed in the crate)

`src/tunnel.rs`:

- `Tunnel` is the RAII owner: `Drop` closes the shared flag and, if registered, removes the entry from the
  registry. `TunnelHandle` is the clonable **view**: `is_closed`, `origin`, `deadline`, `is_expired`,
  `remaining`. `Debug` of both is metadata-only (origin, flag, deadline), without token.
- `TunnelRegistry` (supervisor): `register(origin, ttl) -> Tunnel`, `reap_expired(now) ->
  Vec<TunnelHandle>` (closes and returns the leaked ones for audit), `live()`. It does not create a task:
  whoever drives the reaper is the registry owner.
- `RaptorConfig::with_tunnel_registry(Arc<TunnelRegistry>)` registers the actor's tunnel with
  `ttl = pause_timeout`; `drop(tunnel)` removes it on every exit. The deadline is always `now +
  pause_timeout`, so the actor normally closes before the reaper.

Closed on all paths [E] (`tests/tunnel.rs`): resolve, timeout (virtual time), resolver drop, `RaptorHandle` drop,
`shutdown`, `FlareRequest` drop (= cancel), registry reaper and metadata-only debug. After each path:
`is_closed == true`, actor `Ready`/`Closed`, no observable orphan handle or stream.

**Honest limit:** RAII does not run on crash, `SIGKILL` or process restart. The registry lives in the
same process, so it also dies with it; it covers a stuck/leaked actor, not durability. A durable reaper
needs an owner in the supervisor/relay (e.g. lease in DB/file) — **open gap** (§6).

## 3. P4-06 — audit (closed in the crate)

`src/audit.rs`: `EventContext { raptor_id, hunt_id: Option, origin: Option, ttl_seconds: Option }`,
`FlareEvent { …, kind, at: Instant, at_unix_ms }`, `EventLog::{record, push (legacy), snapshot,
clear, lines}`. Field set **closed**: `raptor_id`, `hunt_id`, `origin`, `ttl_seconds`,
`event`, `outcome`, `at_unix_ms` — there is no field for token, code, typed text, cookie or
page content, so those values do not enter through this API.

Events emitted by the actor: `opened` (tunnel created), `paused`, resolution `resumed`/`timed_out`/
`cancelled`, and `closed` on actor exit (including panic → `Failed`). `outcome` is
`resumed|timeout|cancelled` (the same product vocabulary as P4-05). `ttl_seconds` comes from
`FlareIssuer::ttl()`; `hunt_id` is optional (`RaptorConfig::with_hunt_id`).

Coverage [E] (`tests/audit.rs`): fields present on open/resolve; one outcome per pause for
cancel/timeout/shutdown; `closed` last; JSON line with only the 7 keys; token and
`jti` canary never appears in the lines; `FlareResolver` in debug shows only `pending`; work label stays
outside the line.

**Honest limits:** in-memory log (restart loses everything), no sink/file/export; `at` monotonic
orders, `at_unix_ms` is wall clock; the `jti` appears in `Debug` of `FlareRequest`/`IssuedFlare`
via `bind` (it is a replay id, not a credential, and does not go to the audit line).

## 4. P4-07 — concurrency and TTL (closed in the crate)

`tests/flare_concurrency.rs`, all with `#[tokio::test(start_paused = true)]` and `advance` (no real sleep):

- 3 Raptors in the same Hunt: A in Flare, B and C complete 3 units each; A remains paused; virtual resume;
  A's token verifies 1× and replay is refused.
- Independent decisions: A resume, B cancel, C timeout (50 ms virtual) in the same test.
- Failpoint: `FlareRequest` drop (resolver + handle) → `Cancelled`, tunnel closed, registry
  back to 0, actor `Ready`.
- Audit consistency in 3 rounds: per Raptor `opened < paused < 1 resolution < closed`, with
  correct `hunt_id`/`origin`/`ttl` at resolution.

**Honest limit (TTL × pause):** the token uses wall clock (`unix_now`, default TTL 60 s,
max 300 s) and the pause uses monotonic time (default 600 s). The virtual test does not move the
token clock; the token limit is covered in `tests/token.rs` (expiry edge, replay, full cache).
In production the token can expire while the pause continues: renewing on connect or aligning the knobs
remains a product decision.

## 5. Decisions

| Decision | Why |
|---|---|
| `Deadline` in the tunnel = `pause_timeout` | single authority for the end of the pause; the reaper is a safety net, not a second concurrent timeout |
| Registry without its own task | avoids an orphan timer and keeps the crate testable; the supervisor decides the reaper cadence |
| `reap_expired` returns handles | the supervisor can audit the expiration without the crate imposing a sink |
| Closed audit fields, no free `serde_json::Value` | prevents PII/secret by accident; `deny_unknown` is structural |
| Old variants preserved + `Opened` | compatibility of current tests/consumers; the tunnel opening event is explicit |
| `ttl_seconds` from the issuer (not the bind) | same value the token carries; `exp_unix` is already in the verified bind |
| `protocol_send`/B10/relay **outside** this lane | crate-level scope; documented as gaps with `file:line` |

## 6. Gaps / limitations (do not pretend closed)

| Gap | Real state [C] | Risk | Next step |
|---|---|---|---|
| ~~**P4-04 B10 in stream/capture**~~ | **closed in the `p4-relay` lane** (§8): `FrameGate` in `rowser-stream`; the relay injects the B10 guard before registering and per frame; real-Chrome test `stream_b10` | pixel is not redacted, but no frame leaves while revealed | review per-frame check cost when there is a password target |
| ~~**P4-05 `request_flare` wiring**~~ | **closed in the `p4-relay` lane** (§8): single `FlareActor` (`HumanControl` + `EventLog` + journal); Raptor `request_flare` uses the lease; legacy `run_handoff` only for non-Raptor/extension | — | keep the legacy adapter until the extension migrates |
| ~~**Unified actor `rowser-flare` ↔ `HumanControl`**~~ | **closed in the `p4-relay` lane** (§8): single owner = `rowser-stream::HumanControl`; `rowser-flare` `EventLog` is the flare track; flare token stays out-of-band; `p4-core` reconciled the tracks (§8.8) | crate `pause.rs` still exists | reduce `pause.rs` to an adapter if nobody else uses it |
| ~~**`protocol_send` gate at dispatch**~~ | **closed in the `p4-relay` lane** (§8): `GatedTab::protocol_send` checks the lease; `protocol_driver` refuses; dispatch gate in the relay with allowlist; test `protocol_send_gate`. **Closed in the driver in `p4-core`** (§8.8): `GuardedTabDriver::check_write`/`protocol_send` consult `TabPolicy::check_paused` and `RelayBrowser::check_lease` applies the same gate to nested `execute` (`nested_execute_gate`) | real `execute` is not linked in relay tests (`check_lease` seam proven); `foreground`/`bringToFront` inside a script do not pass through `check_lease` (pre-existing, does not drive the page) | keep the seam test when `browse-script` becomes a dev-dep |
| ~~**Crash/durable reaper**~~ | **closed in the `p4-relay` lane** (§8): atomic 0600 `PauseJournal` + reap at startup/tick/status; `destroy_raptor` cleans up. **Reconciliation in `p4-core`** (§8.8): `FlareActor::reconcile`/`Runtime::reconcile_terminals` close the pause resolved outside the actor with the true outcome before the reap | local file, single host, no distributed clock; a live lease is not resumable after restart without the in-memory key | reaper in the multi-host supervisor when there is one |
| **WebRTC/QUIC** | only ADR-2 (`docs/rowser/ROADMAP.md:220`, P4-08); **not started** | WS/JPEG latency/quality | do not start without a measurement that fails the current stream |
| ~~**Integrated audit in relay/MCP**~~ | **closed in the `p4-relay` lane** (§8): `EventLog` + `HumanControl` audit per lease, closed fields, no token; `flare_audit` exposes the lines; terminal reconciliation in `p4-core` (§8.8) | in-memory tracks; no external sink | external sink (file/export) when the product asks |
| ~~**Token TTL × pause**~~ | **mitigated in `p4-core`** (§8.8): `take_over` on a `Paused` lease with expired capability renews the single-use token (`view:"renewed"`/`token_renewed`, OOB delivery) and supersedes the previous one; the pause deadline does not change | token 60 s default × pause 600 s remains as separate knobs; renewal is on demand, not continuous | align the knobs or automatic renewal on connect (Phase 7 product) |
| **Key/replay** | HMAC key in memory (`StreamKey`), replay cache in memory; restart invalidates resume | restart zeroes replay; manual rotation | `rowser-vault`/OpenBao + durable cache |

## 7. Next step

1. Integrate this lane and run the workspace gate in the orchestrator (not here).
2. Relay lane: **B10 first** in stream/recording; then unify `request_flare` ↔
   `HumanControl`; then the `protocol_send` gate at dispatch.
3. Durable reaper in the supervisor when the actor is unique.
4. WebRTC/QUIC only with a measurement that fails the current transport (P4-08).

## 8. Lane `p4-relay` — relay gaps closed (2026-12-15)

Base `rowser-integration` @ `07b2f3c` (post-merge p3-core/corpus/som/p5-vault); worktree
`/tmp/opencode/p4-relay`, branch `p4-relay`; `CARGO_TARGET_DIR=/tmp/opencode/target-p4-relay`;
own headless Chrome `/tmp/opencode/chrome/chrome-linux64/chrome`; logs
`/tmp/opencode/p4-relay-logs/`. No push/merge/deploy; live relay and operator browser untouched.

### 8.1 Measured [E]

| Gate | Result |
|---|---|
| `cargo fmt --all -- --check` | clean |
| `cargo clippy -p rowser-flare -p rowser-stream -p browse-relay --all-targets --locked -- -D warnings` | 0 warnings |
| `cargo test -p rowser-flare --locked -- --test-threads=1` | **46 passed, 0 failed** |
| `cargo test -p rowser-stream --lib --locked -- --test-threads=1` | **20 passed, 0 failed** |
| `cargo test -p browse-relay --test stream_b10 -- --test-threads=1` | **1 passed** (real Chrome) |
| `cargo test -p browse-relay --test flare_unified -- --test-threads=1` | **1 passed** |
| `cargo test -p browse-relay --test protocol_send_gate -- --test-threads=1` | **1 passed** (real Chrome) |
| `cargo test -p browse-relay --test durable_reaper -- --test-threads=1` | **2 passed** |
| `cargo test -p browse-relay --test human_control -- --test-threads=1` | **3 passed** (real Chrome) |
| `cargo test -p browse-relay --test rowse_e2e -- --test-threads=1` | **1 passed** (real Chrome; extended flare flow) |

### 8.2 P4-04 — B10 in the stream

- `rowser-stream/src/server.rs`: trait `FrameGate` (async `allow_frame`, generic error) +
  `AllowAllFrames`; `FrameHub::spawn_for_tab_gated`/`spawn_for_tab_cropped_gated` and
  `StreamServer::register_tab_gated`/`register_tab_cropped_gated`. The gate runs **before** capture in the
  screenshot/crop poll (no `Page.captureScreenshot` leaves) and before publishing each frame of the
  native screencast. The old API without a gate was kept (delegates with `None`).
- `browse-relay/src/human_control.rs`: `BrowsePageFrameGate` calls
  `browse_page::refuse_if_password_revealed(&ctx, tab)`; the refusal becomes `StreamError::CaptureRefused`
  (`capture_refused`, generic Display, without value/HTML). `take_over`/continuous `take_over` also
  consults the guard before creating lease/stream. `browse-page` moved from dev-dependency to
  dependency of `browse-relay` (necessary wiring; no new lib, `Cargo.lock` unchanged).
- Decision: per-frame refusal (the stream returns when the field is re-masked), and hard refusal at
  register. In the native screencast Chrome has already composed the frame internally; the gate limits
  **publication**, not composition. Crop capture semantics are the tightest.

### 8.3 P4-05/P4-07 — `request_flare` ↔ `HumanControl` unified

- `FlareActor` (`browse-relay/src/human_control.rs`): single HITL owner per relay =
  `rowser_stream::HumanControl` (lease/challenge/TTL/revocation/out-of-band token), with
  `rowser-flare` `EventLog` (closed fields) and `PauseJournal` (durability). Methods:
  `begin_at`, `take_over`, `resume`, `cancel`, `timeout`, `reap_due`, `record_outcome`.
- `request_flare` on a Raptor tab uses `run_flare`: creates lease, audits `opened`/`paused`, shows the in-tab card
  (human surface), races card × lease terminal event and resolves once:
  `continued → resume → resumed`, `timeout → timeout`, `cancelled/closed/released/revoked → cancelled`.
  Legacy `run_handoff` remains only for non-Raptor/extension tab; `mint_flare_token` was removed.
  The flare token is never returned: it stays in the out-of-band map and is discarded at the end.
- `flare_audit(relay)` exposes the `EventLog` lines (metadata only). `rowse_e2e` now measures the lease
  `paused`/`agent_paused`/`challenge_kind=flare` during `request_flare`, the `paused_for_human` gate
  on the same tab, the sibling running and the `timed_out` in the audit, without token.
- Decision: flare does not open the `StreamServer` WS; the in-tab card is the `request_flare`
  surface and the lease is what pauses the agent. `human_control` remains the surface with stream.

### 8.4 `protocol_send` gate at dispatch

- `rowser-stream/src/gate.rs`: `GatedTab::protocol_send` calls `check()` before delegating.
- `browse-relay/src/serve.rs` (dispatch): with an active human lease on the tab, every tool that drives the
  page is refused before marking busy or touching Chrome (`paused_for_human: …`). Allowlist:
  `human_control`, `tabs`, `status`, `lease`, `destroy_raptor`.
- `browse-relay/src/rowse.rs`: `protocol_driver` (raw CDP of ax/act/imprint) refuses during the pause;
  the ungated stream/human-card driver does not go through there. `destroy_raptor` cancels the
  Raptor leases (`release_raptor`) and cleans the journal.
- Test `protocol_send_gate` (real Chrome): during the lease, `eval`/`ax_snapshot`/`act`/`navigate`
  are refused with `paused_for_human` and the canary expression **never** reaches Chrome; sibling B
  responds; after release everything returns and the canary runs. `GatedTab` with real driver: `protocol_send`
  refused on the lease, accepted after release.
- Honest limit [C]: in `p4-relay` the gate covered the Rowser paths via `protocol_driver` and the
  HTTP/MCP dispatch, not nested `browse.eval`. **Closed in `p4-core` (§8.8):**
  `GuardedTabDriver::protocol_send`/`check_paused` and `RelayBrowser::check_lease` refuse nested
  `execute` on the paused tab (`nested_execute_gate`); it remains that real `execute` is not
  linked in relay tests and `foreground`/`bringToFront` do not pass through `check_lease`.

### 8.5 Durable reaper

- `rowser-flare/src/journal.rs`: `PauseJournal` + `JournalEntry` (ids, origin, kind, ttl,
  unix deadline; **no** token/secret/text field). Single JSON file rewritten
  atomically (tmp in the same dir, 0600, fsync, rename, dir fsync); put/remove/reap; a
  corrupted file loads empty instead of bringing the relay down.
- Relay: `<state>/relays/<configured_port>/human-control-journal.json`; `put` on take_over,
  `remove` on release/cancel/timeout, reap at startup, 15 s tick and on `status`; the reap audits
  `timed_out` and terminates a still-live lease. Limits: local FS, single host, host clock, no lock
  between processes; after restart there is no in-memory lease to resume (the HMAC key was in memory),
  so live entries are kept until the deadline and then reaped.
- Test `durable_reaper`: restart = new instance re-reading the file; expired reaped, live
  kept, 0600, no token/canary, truncated file tolerated, idempotent reap.

### 8.6 Audit `expect`

- `rowser-flare/src/audit.rs` `EventLog::lines`: `expect` removed; a line that does not serialize is
  skipped (`filter_map(...ok())`), API `Vec<String>` kept. Clippy `-D warnings`: 0.

### 8.7 WebRTC/QUIC

**Not started** (§4): only with the ADR-2 trigger (measurement that fails WS/JPEG). No new transport code,
dependency or doc in this lane.

### 8.8 Lanes `p4-core` + `p4-acceptance` — driver gate, TTL renewal, reconciliation and §12-4 (2026-12-15)

`p4-core`: worktree `/tmp/opencode/p4-core`, branch `p4-core` @ `9533637`, local commit
**`00ddb3e`** (9 files: 8 modified + new `nested_execute_gate.rs`, +442/−9; no
push/merge/deploy). `p4-acceptance`: worktree `/tmp/opencode/p4-acceptance`, branch
`p4-acceptance` @ `9533637`, local commit **`b19010c`** (1 new file
`browse-relay/tests/flare_acceptance.rs`, +707). Live relay `:19988` and operator browser
untouched; own headless Chrome per lane; no secret/PII.

#### Measured [E]

| Gate | Result |
|---|---|
| `p4-core`: `cargo fmt --all -- --check` | clean |
| `p4-core`: `cargo clippy --workspace --all-targets --locked -- -D warnings` | **0 warnings** (whole workspace) |
| `p4-core`: `cargo test -p rowser-flare --locked` | **46 passed, 0 failed** |
| `p4-core`: `cargo test -p rowser-stream --lib --locked` | **21 passed, 0 failed** (+1: `auth_renewal_supersedes_the_previous_capability`) |
| `p4-core`: `cargo test -p browse-relay --test protocol_send_gate --locked` | **1 passed** (real Chrome) |
| `p4-core`: `cargo test -p browse-relay --test nested_execute_gate --locked` | **1 passed** (real Chrome; new file) |
| `p4-core`: `cargo test -p browse-relay --test human_control --locked` | **4 passed** (real Chrome; +1 `token_ttl_renewal_keeps_the_pause_and_supersedes_the_capability`) |
| `p4-core`: `cargo test -p browse-relay --test flare_unified --locked` | **2 passed** (+1 `terminal_pause_reconciled_once_in_both_trails_with_closed_fields`) |
| `p4-core`: `cargo test -p browse-relay --test durable_reaper --locked` | **2 passed** |
| `p4-core`: `cargo test -p browse-relay --test rowse_e2e --locked` | **1 passed** (real Chrome) |
| `p4-acceptance`: `cargo fmt --all -- --check` | clean |
| `p4-acceptance`: `cargo clippy -p browse-relay --all-targets --locked -- -D warnings` | **0 warnings** |
| `p4-acceptance`: `cargo clippy -p rowser-stream -p rowser-flare --all-targets --locked -- -D warnings` | **0 warnings** |
| `p4-acceptance`: `cargo test -p browse-relay --test flare_acceptance --locked -- --test-threads=1` | **4 passed / 0 failed** (2.87 s) |
| `p4-acceptance`: `cargo test -p rowser-stream --lib --locked` | **20 passed / 0 failed** |
| `p4-acceptance`: `cargo test -p rowser-flare --locked` | **46 passed / 0 failed** |

`p4-acceptance` ran the suite 6× in total, all green in the final version. One intermediate run
failed on the `auth_failed` assert before the tamper fix and was not reproduced afterwards; the
tamper now changes the first char of the MAC (significant bits), eliminating the base64url
padding flake class.

**Final gate @ `bfc1628` (new target dir `/tmp/opencode/target-final4`; logs
`/tmp/opencode/final-gate-p4/logs/`, 2026-12-15):** F 0; G1 workspace clippy `-D warnings` 0;
G2 workspace `--test-threads=1` Chrome pinned **EXIT 0, 1228 passed / 0 failed / 2 ignored**
(91 binaries + 14 doc-tests; +10 vs Phase 3 `1218`); `cargo doc --workspace --no-deps --locked`
0 (11 pre-existing warnings); secret/PII scan of the diff 0 real hits; live relay `:19988` pid
558 intact. `flare_acceptance` 4/0, `nested_execute_gate` 1, `protocol_send_gate` 1,
`human_control` 4, `vault_wiring` 2, `rowse_e2e` 1 inside G2.

#### Pause gate in the driver and in nested `execute` [E]/[C]

- `TabPolicy` gained `check_paused(action)` (default `Ok`); `GuardedTabDriver::check_write`
  consults it before read-only/`check_input` and `GuardedTabDriver::protocol_send` consults it before
  delegating → raw CDP (`Runtime.evaluate`, `Page.navigate`, input domains) refused with
  `DriverError::Refused("paused_for_human: …")`.
- `RelayTabPolicy::check_paused` uses `human_control::agent_pause_refusal`; human allowlist
  (`human_control`, `tabs`, `status`, `lease`, `destroy_raptor`) preserved and siblings intact.
- `RelayBrowser::check_lease` (the exact seam of nested `execute`,
  `browse-script/src/host.rs:386`) applies the same gate after the session lease check:
  `nested_execute_gate` proves with real relay and Chrome that internal page tools are refused
  only on the paused Raptor.
- The human path (raw driver of `raptor_for_tab`, in-tab card, stream) never passes through the
  policy; normal read/AX outside the pause remain intact.

#### Token TTL × pause: single-use renewal [E]/[C]

- `TokenService` keeps the current `Auth` capability per challenge (`auth_current`): renewing
  supersedes the previous one, which never authenticates again even if not expired; `auth_expiry` exposes only
  the expiration (metadata) and `revoke_challenge` clears it.
- `HumanControl::renew_auth_at`: only on a `Paused` lease without controller and with an expired/absent
  capability (otherwise `busy`); issues a new single-use `Auth`, audits `auth_renewed` (closed
  fields) and does **not** change the pause `expires_unix`.
- `human_control` `take_over` on a `Paused` lease with an expired token returns `view:"renewed"` and
  `token_renewed:true`; delivery remains OOB (`take_pending_token`/webhook), never in the
  tool/error/log. `timeoutSeconds` (1..300) is the TTL of the renewed capability.

#### Reconciliation of the audit tracks [E]/[C]

- `FlareActor::reconcile`: a pause resolved outside the actor (release via WS, disconnect grace,
  deadline seen in `state()`) receives a single true terminal line and the journal is
  removed; `Runtime::reconcile_terminals` runs on reaper/status/begin. Without this the reaper
  could audit `timed_out` for a `resumed` pause and the tab would stay busy for a new takeover.
- `run_flare` records the true `resumed` before the card's `cancelled` bookkeeping.

#### §12-4 — criterion → formal test map [E]

| §12-4 criterion | Test (`flare_acceptance.rs`) | Real vs virtual |
|---|---|---|
| Hunt of 3: A in Flare, B/C complete, A resumes and completes | `hunt_of_three_a_flare_b_c_complete_a_resumes` | **real Chrome** (3 Raptors) |
| Token replay/expired/origin-swapped = 403/closes | `token_replay_expired_wrong_origin_rejected` | crate + **real WS loopback** |
| Tunnel destroyed on resolve/timeout/drop | `tunnel_destroyed_on_resolve_timeout_drop` | crate, no Chrome |
| Complete audit without secret/code | `audit_complete_without_secret_or_code` | crate, no Chrome |
| `clippy await_holding_lock` clean | gate G1 | 0 |

#### Reservations (do not declare Phase 4 closed)

- Real `execute` does not run in relay tests: `browse-script` is only linked by the `browse`
  binary and is not a dev-dependency of `browse-relay`; `nested_execute_gate` proves the
  `check_lease` seam with real relay/Chrome.
- `foreground`/`bringToFront` inside a script do not pass through `check_lease` (pre-existing; does not
  drive the page).
- HMAC key and replay cache in memory (restart invalidates resume); no external audit sink
  (in-memory tracks + local single-host `PauseJournal`).
- WebRTC/QUIC **not started** (ADR-2 trigger only).
- `FlareBegin` of a challenge that fails on the initial `take_over` does an internal `release` (audit
  `HumanControl` yes, `EventLog` no): the pause never existed for the human.
- The acceptance tunnel uses a short real deadline (50 ms) because `tokio/test-util` is not in
  `browse-relay` dev-deps; virtual coverage exists in `rowser-flare/tests/tunnel.rs`.
- The acceptance Hunt of 3 = 3 Raptors of the same relay; the `hunt` tool (scheduler) creates/destroys its
  own Raptors and does not expose a tab for pause. The in-tab card of `request_flare` is not
  exercised in headless (no operator clicking Continue).
- Full workspace G2 and final `cargo doc` did **not** run in these lanes: final gate in the
  orchestrator. Formal acceptance of the criteria = operator.
