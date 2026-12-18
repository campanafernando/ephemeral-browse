# Relay/Stream Hardening (Wave E, e7-relay-hardening)

Scope: low-risk boundedness/leak/hot-path fixes from `r6-perf-concurrency` (Frentes 2/3). No protocol/wire
change, no new dependency, no new production `unsafe`/`unwrap`/`expect`/`todo!`/`unimplemented!`/`#[allow]`.
Protocol stays v3; counts stay 35/36 OFF and 46/47 ON. **M3 remains OPEN**; this document claims no M3/E2E win.

## Changes

| Item | Files | Change |
|---|---|---|
| R6-03 stream WS inbound cap | `rust/crates/rowser-stream/src/server.rs` | Human-stream WS accepts with `tokio_tungstenite::accept_async_with_config` and explicit `WebSocketConfig::max_message_size = max_frame_size = MAX_CLIENT_MESSAGE_BYTES = 1 MiB` (was tungstenite defaults 64 MiB message / 16 MiB frame). Oversize/read error before auth sends the existing `auth_failed` error then closes; after auth sends the existing `bad_request` error then closes. Auth timeout, wire protocol, latest-only hub, ack window and input paths unchanged. |
| R6-04 AX ref cache leak | `rust/crates/browse-relay/src/rowse.rs`, `rust/crates/browse-relay/src/tabs.rs` | `Relay::remove_tab` calls the existing per-tab `clear_ax_refs(tab)` (now `pub(crate)`) after releasing the relay state lock, so refs of removed tabs do not stay in the process-global AX ref cache until restart. Stale-document clearing in `resolve_act_target` and `act` lookup behavior unchanged. |
| R6-08 in-memory imprint cap | `rust/crates/browse-relay/src/rowse.rs` | `IMPRINTS` now enforces the same `MAX_STORED_IMPRINTS = 256` cap as the on-disk store through `insert_memory_imprint`: a new id is refused at cap with `ResourceExhausted` (no eviction); replacing an existing key is still allowed. `imprint_save` also fails early via `ensure_memory_imprint_capacity` before capture/encryption, with the atomic re-check on insert. Normal save/load/clone semantics unchanged. |
| R6-08 HumanControl audit eviction | `rust/crates/rowser-stream/src/state.rs` | `Inner.audit` is `VecDeque<AuditRecord>`: cap eviction is `pop_front()` and append is `push_back()` instead of `Vec::remove(0)` shifting 10k records. Public `audit() -> Vec<AuditRecord>` still returns oldest-to-newest in the same order; metadata-only and secret-free behavior unchanged. |
| R6-01 items 1-2 CDP copies | `rust/crates/browse-cdp/src/browser.rs` | WS reader parses `Message::Text(Utf8Bytes)` via `text.as_str()` (no `to_string()` copy of the whole message) and `Message::Binary(Bytes)` via `serde_json::from_slice` (no lossy `String` allocation). `dispatch` consumes the owned `Value` with `get_mut` + `Value::take` for `result`/`params`/`method`/`sessionId` instead of cloning large trees. Error/reply/event semantics and `CdpEvent` type unchanged; `Arc` fan-out explicitly remains out of scope (needs its own ADR/bench). |

### Cap derivation: stream client messages

`ClientMsg` (`rowser-stream/src/protocol.rs`) is small text JSON: auth/resume token (tens of bytes), scope
ids (`raptor_id`/`tab_id`/`origin`/`challenge_id`), pointer/key/modifier fields, touch points and optional
typed `text`/IME `text` (paste). 1 MiB (`1024 * 1024` bytes) leaves room for a large paste or touch list
(covered by a 64 KiB paste test) while staying far below tungstenite's defaults (64 MiB message, 16 MiB
frame), so a local peer reaching loopback WS cannot force a multi-MiB allocation/JSON parse before auth.
The WebSocket cap applies to inbound messages/frames only; server-to-client JPEG frames are unaffected.
`protocol::contract_json()` is not edited (not an owned file; no protocol/wire change); the limit is documented
here and exposed as `rowser_stream::server::MAX_CLIENT_MESSAGE_BYTES`.

## Tests (all non-browser; no Chrome launched)

Run from `rust/` with `CARGO_TARGET_DIR=<workdir>/f13-e7-target CARGO_BUILD_JOBS=2 PATH=$HOME/.cargo/bin:$PATH`:

- `cargo fmt --all -- --check` -> exit 0.
- `cargo test -p rowser-stream --lib --locked` -> 35 passed, 0 failed, 0 ignored (includes new
  `state::tests::audit_ring_evicts_oldest_at_cap_and_preserves_order` and
  `server::tests::client_ws_inbound_cap_is_explicitly_bounded`).
- `cargo test -p rowser-stream --test ws_inbound_cap --locked` -> 3 passed, 0 failed (new file):
  normal auth/ping/key/64 KiB paste under cap works; oversized auth frame with a valid token is refused
  before auth and a fresh connection still authenticates; oversized post-auth `text` is refused and never
  reaches the injector.
- `cargo test -p rowser-stream --locked --test cli --test human_control --test p0_auth_crop --test
  stream_drop_metrics --test stream_shutdown --test ws_inbound_cap` -> 19 passed total (1+8+5+1+1+3), 0 failed.
  The two `e2e_*` stream tests launch real Chrome and were not run (lane rule).
- `cargo test -p browse-cdp --lib --locked` -> 45 passed, 0 failed, 1 ignored (includes new
  `browser::tests::dispatch_consumes_owned_results_and_event_fields`; existing oversized-inbound and lagged
  event reader tests pass).
- `cargo test -p browse-relay --lib --locked` -> 228 passed, 0 failed, 1 ignored (includes new
  `rowse::hardening_tests::memory_imprint_map_enforces_the_store_cap_without_eviction` and
  `tabs::ax_cache_tests::removing_a_tab_clears_its_ax_ref_cache`).
- Non-browser relay integration tests: `cargo test -p browse-relay --test imprint_store --locked -- --skip
  idb_spike` -> 9 passed, 1 filtered (Chrome probe skipped); `--test imprint_clone_hardening --locked --
  --test-threads=1` -> 5 passed; `--test rowse_tools --locked` -> 23 passed; `--test p7_stream_handoff
  --locked` -> 4 passed. Chrome-launching integration tests were not run (lane rule).
- `cargo clippy -p rowser-stream -p browse-cdp -p browse-relay --all-targets --locked -- -D warnings` -> exit 0.

## Expected effect (no bench run in this lane)

- Stream pre-auth inbound worst case drops from 64 MiB message / 16 MiB frame to 1 MiB explicit cap.
- CDP reply/event path removes one full-message String copy per text frame and one lossy String allocation
  per binary frame, and avoids deep cloning `result`/`params` trees when dispatching. No allocation-profile
  numbers were measured here; follow-up bench trigger: allocation count/bytes per 1000 replies/events and
  p99 under screencast load (ENGINE §5.7 methodology).
- In-memory imprint cache is bounded to `MAX_STORED_IMPRINTS = 256` entries (no silent eviction); relay AX
  ref cache no longer retains entries for removed tabs.
- HumanControl audit push at cap becomes O(1) amortized in the deque instead of O(MAX_AUDIT) shifting.

## Remaining r6 candidates (not done here)

| ID | Candidate | Trigger / next gate |
|---|---|---|
| R6-01 item 3 | `Arc<Value>`/`Arc<CdpEvent>` broadcast fan-out | allocation profile + slow-subscriber bench; ADR because `CdpEvent` public type changes |
| R6-02 | `spawn_blocking` for Raptor profile teardown, imprint encrypt/decrypt/store fs, base64 threshold for crop/network/HITL | teardown p95/worker-park bench; imprint 8 MiB p50/p99; zeroization review |
| R6-04 rest | borrowed AX prune/filter pass, optional `spawn_blocking` for >=2k node trees | `rust/benches/ax.rs` + 5k fixture (`ax_e2e` needs idle-host M3 protocol) |
| R6-05 | relay `st()` holder bookkeeping / lock overhead instrumentation first | lock-wait histogram under 2-8 tabs concurrent CDP; ADR if watchdog holder semantics change |
| R6-06 | direct Raptor admission gaps, hunt permit lifetime, queue deadline/cancel | admission stress (4 safe vs 5) + S1/S5/S11 policy/ADR |
| R6-07 | stream frame header alloc; control/pong vs frame queue priority | allocation bench + slow-client saturation test; ADR if backpressure policy changes |
| R6-09 | align BiDi 1 GiB / extension 256 MiB / CDP 128 MiB caps; dead unbounded `Subscription::new` | max legitimate payload fixture per transport; cap lowering needs ADR; constructor removal with test update |
| R6-10 | telemetry sink discard / opt-in bounded metadata telemetry | contract/feature ADR; use to validate R6-04/05/06; no new dependency without trigger+bench+ADR |
| R6-11 | sync relay file log, worker-thread env upper clamp, `jpeg-encoder` opt-level, allocator tuning | profile/bench first; config/profile-only changes |

## Residual / gates

- **M3 remains OPEN** (idle-host protocol; no E2E latency claim here).
- No live relay contact (`:19988` untouched), no browser/Chrome run, no secret read/print, no live service
  mutation, no commit/push/deploy.
- `protocol::contract_json()` limits were not updated (file not owned; no wire/protocol change). If the
  orchestrator wants the JSON contract to expose the new cap, add `max_client_message_bytes` there in a
  follow-up integration change.
- Full package test suites include Chrome-launching tests; per lane safety rule only the targeted non-browser
  test set above was executed.
