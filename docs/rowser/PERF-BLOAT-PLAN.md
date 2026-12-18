# Rowser — PERF-BLOAT-PLAN (lane e4-bloat-perf, 2026-12-17)

> State: worktree `f13-e4-bloat-perf`, branch `f13-e4-bloat-perf`, base
> `e14f51b` (integration code gate `a0ed51e`). Scope: low-risk manifest/dependency cleanups +
> same-host before/after size evidence + prioritized candidate plan. No new libraries, no allocator
> swap, no production source changes. **M3 remains OPEN**; no E2E perf claim is made here.

## 1. Changes kept (owned files only)

| # | File | Change | Trigger / verification | Verdict |
|---|---|---|---|---|
| 1 | `rust/crates/rowser-stream/Cargo.toml` | Removed unused direct dependency `anyhow.workspace = true` | 0 references to `anyhow` in `rust/crates/rowser-stream/` (src/tests) before edit; lock drops `anyhow` from `rowser-stream` deps; full suite + clippy pass | **KEPT** |
| 2 | `rust/crates/rowser-imprint/Cargo.toml` | `chacha20poly1305 = { version = "0.10", default-features = false, features = ["alloc"] }` (was `"0.10"`, default = `alloc + getrandom`) | `crypto.rs` only uses `ChaCha20Poly1305::new`, `encrypt`/`decrypt` with nonce from `browse_core::rand::random_bytes` (`rust/crates/rowser-imprint/src/crypto.rs:16-17,143-147,178-183`); 0 `generate_nonce`/`OsRng`/`os_rng` references in `rowser-imprint`; `crypto` 10/10 + full suite pass | **KEPT** |
| 3 | `rust/Cargo.toml` | `base64 = { version = "0.23", default-features = false, features = ["std"] }` (was `"0.22"`) | Removes duplicate `base64 0.22.1`; aligns with `ureq`/`ureq-proto` already using `base64 0.23.1` with `default-features = false, features = ["std"]`; does **not** activate `simd-unsafe` (`base64-0.23.1` default = `std + simd-unsafe`); API check: `Engine`, `general_purpose::{STANDARD, URL_SAFE_NO_PAD}`, `alphabet::STANDARD`, custom `GeneralPurposeConfig`/`DecodePaddingMode` all unchanged in 0.23; full suite + clippy pass | **KEPT** |

Reverted: **none**. `rust/crates/rowser-imprint/src/crypto.rs` needed no compatibility fix and was
not modified. No production `.rs` file changed (only 3 Cargo manifests + `rust/Cargo.lock`).

### Lock / dependency diff (`e14f51b` → worktree)

- `rust/Cargo.lock`: 13 insertions / 21 deletions; package count **253 → 252**.
- Removed package: `base64 0.22.1`. Remaining base64: `0.21.7` (dev-only `tiktoken-rs`),
  `0.23.1` (workspace + `ureq`/`ureq-proto`).
- Workspace crates `browse-{bidi,capture,cdp,conformance,core,page,relay,script}`,
  `rowser`, `rowser-flare`, `rowser-imprint`, `rowser-stream`, `rowser-vault` now depend on
  `base64 0.23.1` instead of `0.22.1`.
- `rowser-stream` no longer lists `anyhow`.
- `crypto-common` lost the `rand_core 0.6.4` edge (was activated via `aead/rand_core` from
  `chacha20poly1305` default `getrandom`). `rand_core 0.6.4` and `getrandom 0.2.17` remain in the
  lock via `p256`/`elliptic-curve`/`ring` etc. — not removed.
- `cargo tree --locked -p rowser --edges normal`: unique crate identities **182 → 181** (488 → 486
  tree lines); `base64 0.22.1` gone. `release/deps/*.rlib` directory count is not a valid
  before/after metric after an incremental rebuild in the same target dir (stale old rlibs stay).
- No `--offline` failure: `cargo metadata --offline` resolved the lock change from cached registry
  sources; all later commands ran with `--locked`.

## 2. Measured before/after (same host, same target dir)

Host: shared Linux x86_64 host, cgroup quota 8 CPU / 8 GB, toolchain `rustc 1.99.1` (`1.99.1`),
GNU `size`/`readelf`. Command both arms (from `rust/`):

```bash
CARGO_TARGET_DIR=<workdir>/f13-e4-target CARGO_BUILD_JOBS=2 \
  cargo build --release --locked -p rowser --bin rowser
```

Both arms built **without** `ui-dist` (build.rs warning, embeds committed `ui-fallback` 544 B
shell); this is a same-host, same-target **host-x64-local fallback build**, not the shipped
`linux-x64` zigbuild and not a seeded CI baseline. Target dir was clean for base, shared
incrementally for head (base 2m50s clean; head 1m48s incremental — times are build logs, not perf
claims). Base/head binaries preserved in `<workdir>/f13-e4-logs/{base,head}-rowser`.

| Metric | Base (`e14f51b`) | Head (edits above) | Delta |
|---|---:|---:|---:|
| `sha256sum` | `0b05d22771ab58d3c5c3b6095b115461bbdfb139ec9b8b605433d19d6d79a4a6` | `d8980085ea0f81ee4de4b399da7024eecf7fe4a4447e9a4a8ce2df1224ce005d` | changed |
| File bytes (`stat -c %s`) | 10,299,600 | 10,293,008 | **−6,592 B (−0.064%)** |
| `size` text | 9,989,796 | 9,987,180 | −2,616 B |
| `size` data | 302,505 | 302,121 | −384 B |
| `size` bss | 1,184 | 3,680 | +2,496 B |
| ELF | PIE, dynamically linked (libgcc_s/libm/libc), stripped | same | — |
| Lock packages | 253 | 252 | −1 |
| `cargo tree` unique crate identities | 182 | 181 | −1 |

`bun scripts/binary-size.ts` (ad hoc baseline file `<workdir>/f13-e4-logs/baseline.json`,
repo `scripts/binary-size-baseline.json` untouched): `host-x64-local` 10299600 → 10293008,
`-0.1%`, `--strict` exit 0. This is a local sanity check only; no `linux-x64` baseline is seeded
and the delta is small cleanup, not a performance claim.

### Checks (logs in `<workdir>/f13-e4-logs/`)

| Check | Command | Result |
|---|---|---|
| Workspace tests (gate convention) | `HOME=<workdir>/home-e4 BROWSE_TEST_CHROME=<chrome-for-testing>/chrome OPENCODE_BROWSER_CHROME=... CARGO_TARGET_DIR=<workdir>/f13-e4-target CARGO_BUILD_JOBS=2 cargo test --workspace --locked -- --test-threads=1` | **EXIT 0; 137 result lines; 1449 passed / 0 failed / 2 ignored** (matches baseline 1449/0/2); 22m50s shared host |
| Owned crates targeted | `cargo test -p rowser-imprint -p rowser-stream --locked -- --test-threads=1` | EXIT 0: imprint crypto 10/10, envelope 6, cookies 4, idb 5, p7_imprint_stress 3, profile_copy 9, store 10, web_storage 4; stream lib 33, cli 1, e2e_crop_smooth 1, e2e_slider 2, human_control 8, p0_auth_crop 5, stream_drop_metrics 1, stream_shutdown 1 |
| Clippy | `cargo clippy --workspace --all-targets --locked -- -D warnings` | EXIT 0 (1m02s); only non-fatal `build.rs` ui-fallback warning (`embedding ui-fallback`) |
| Formatting | `cargo fmt --all -- --check` | EXIT 0 |
| Counts invariant | `mcp_tools_list_counts_are_measured_per_surface_and_labs` inside workspace test | **ok** (legacy alias `ephemeral-browse` 35/36 OFF; `rowser` 46/47 ON) |
| Protocol v3 | MCP protocol tests inside workspace test (`protocolVersion` 3 in `rust/crates/browse/tests/mcp_protocol.rs`) | **ok** |

Honest note on the first test attempt: running plain `cargo test --workspace --locked` without
`--test-threads=1` failed one `browse-cdp` test
(`quit_kills_the_browser_and_removes_its_profile`, `tests/raptor.rs:263`): the test expects exactly
one new Chromium browser process, but the test binary runs its Chrome-launching tests in parallel,
so 7 browser processes were observed. This is a pre-existing test-parallelism race (the documented
gate convention is `--test-threads=1`, `docs/rowser/ROADMAP.md:61`; F12 gate `run.sh:51`), not
caused by the manifest/lock edits — the gate-style serial run above is green. No source file was
changed to mask it.

Invariants: no new `unsafe`/`unwrap`/`expect`/`todo!`/`unimplemented!`/`#[allow]` and no new
channels were added (no code changed); 35/36 OFF, 46/47 ON and protocol v3 preserved. No browser
or live relay `:19988` was touched; only the local Chrome used by tests (zero left after run).

## 3. Remaining prioritized candidates (trigger → bench → ADR)

No new dependency without trigger + bench + ADR (`docs/rowser/LIMITATIONS.md` §5). Anchors are at
`e14f51b`. None below was applied in this lane.

### Binary/dependency bloat (from r2-rust-bloat)

| Pri | Candidate | Anchor | Trigger / gate | Need |
|---|---|---|---|---|
| P2 | Dev-only dedupe `tokio-tungstenite 0.24 → 0.27` (removes `tungstenite 0.24`, `rand 0.8`, `rand_chacha 0.3`, `byteorder`, `thiserror 1.0` from lock; **zero release effect**) | `rust/crates/browse-page/Cargo.toml:24`, `rust/crates/browse-script/Cargo.toml:22` | Out of this lane's owned files; lock duplicate count + full tests | No perf bench (dev-only); separate lane/PR |
| P2 | `jpeg-encoder` `opt-level = 3` | `rust/Cargo.toml:44-78` (no override); used `browse-cdp/src/raster.rs:65`, `browse-capture/src/screenshot.rs:596`, `recording.rs:483`, `mkv.rs:245` | `jpeg_crop_encode` p50/p99 measured 12.28/19.16 ms; re-run crop/JPEG bench before/after + binary-size delta ≤10% | Trigger + bench (`RP-1`), no new lib |
| P2 | `tokio` `full` → explicit feature set (`fs,process,net,signal,sync,time,rt-multi-thread,macros,io-util`; `io-std` unused) | `rust/Cargo.toml:32` | Feature-unification audit; workspace test + `cargo tree`; expected small saving | Trigger + (optional) bench; no new lib |
| P2 | `regex` features `["std","perf"]` → narrower (`std` or `std,perf-literal`) | `rust/crates/browse-capture/Cargo.toml:17`; sole user `browse-capture/src/redaction.rs:8,21-29` | `regex`/`regex-automata`/`aho-corasick` rlibs ~5.9/3.0 MB pre-LTO; redaction tests + `stress/perf/run.ts --sections core`; behavior risk | Trigger + bench |
| P2 | `serde_json` `preserve_order` global unification | `rust/crates/browse-capture/Cargo.toml:14-15` | Documented capture key-order semantics; affects every crate's `Map`; needs key-order alternative + capture tests | Trigger + bench; behavior risk |
| P3 | Dual TLS root stores (`webpki-roots` + `rustls-platform-verifier`/native certs) | `rust/crates/browse/Cargo.toml:31`, `browse-relay/Cargo.toml:36`, `rowser-vault/Cargo.toml:21` | Security root behavior change; TLS/OTP/update e2e tests | ADR + e2e |
| P3 | URL/IDNA→ICU4X cluster (`icu_properties` 3.7 MB, `icu_locale_core` 2.1 MB, `icu_properties_data` 1.96 MB pre-LTO) | `url = "2"` in `browse-core/Cargo.toml`, `browse-relay/Cargo.toml:35` | Cannot prune via features without changing `url`/new lib | ADR required; leave |
| P3 | `miniz_oxide` 0.8.9/0.9.1 duplicate | `png 0.18.1` (direct) vs `flate2` (0.9) | Feature experiment (`png` `zlib-rs` already in lock) + PNG bench + size diff | Trigger + bench |
| P3 | Per-package `opt-level` re-bench (esp. `rquickjs-sys`; `"s"` vs `"z"`) | `rust/Cargo.toml:44-78` | Current hot-dep opt-3 tradeoff measured: labels screenshot 29.4→16.8 ms for +8% size; needs M3 idle-host protocol + binary ≤+10%, ≥1.1× named bench, p95 no worse | Trigger + bench + operator/M3 profile decision |
| P3 | Second binary `ephemeral-browse` duplicates `main.rs` | `rust/crates/browse/Cargo.toml:7-13`, `src/bin/ephemeral-browse.rs` | Build time/disk only, not shipped bytes; tests need `CARGO_BIN_EXE_ephemeral-browse` (`browse/tests/mcp_protocol.rs:1363-1378`) | Build/packaging change; no shipped-size effect |
| — | Tooling: `cargo-bloat`, `cargo-deny`, `cargo-auditable` absent; no `deny.toml` | r2 report §4 | Install needs operator approval; zero-install fallback = temp unstripped build (`CARGO_PROFILE_RELEASE_STRIP=false`) + `nm --size-sort --demangle` + `readelf -S` | Operator approval only |

### Runtime / concurrency (from r6-perf-concurrency)

| Pri | ID | Candidate | Anchor | Trigger / bench / ADR |
|---|---|---|---|---|
| P1 | R6-01 | CDP WS read/dispatch copies + broadcast fan-out deep clones; smallest low-risk parts: borrow `text.as_str()` parse, consume owned `Value` with `take`; `Arc<Value>` fan-out is separate | `browse-cdp/src/browser.rs:462-469,481-499`; `wire.rs:26-32`; `browse-relay/src/observe.rs:19-22,124`; `extension.rs:13,26` | Allocation count/bytes per 1000 events + 1000 screencast frames, stage p50/p99, slow-subscriber test; ADR only if `Arc<Value>` changes public type |
| P1 | R6-02 | Sync blocking fs/AEAD/base64 on Tokio workers: Raptor teardown `remove_dir_all` + `thread::sleep`, imprint encrypt/save/load inline, crop/network/HITL base64 | `browse-cdp/src/browser.rs:733-753`; `browse-relay/src/rowse.rs:2705-2749,2824`; `rowser-stream/src/server.rs:317-320`; `browse-page/src/hitl.rs:373`; `browse-cdp/src/network.rs:590-604` | Teardown p95/worker-park in 4-concurrent-hunt soak; imprint 8 MiB p50/p99; crop stream fps/stall; then `spawn_blocking` with bounded impact; no protocol change |
| P1 | R6-03 | Stream WS accept has no inbound message/frame cap (default 64 MiB/16 MiB) before auth; pre-auth JSON parse | `rowser-stream/src/server.rs:1088-1095,1130-1155` | Static proof + oversize WS frame test + contract/maintenance note; no perf bench |
| P1 | R6-04 | AX prune/filter CPU/allocs on worker; AX ref cache never cleared on tab destroy/leak | `browse-relay/src/rowse.rs:1017-1097,881-976,1281-1321`; `tabs.rs:322-356` | Existing `benches/ax.rs` + `tests/ax_e2e.rs` 5k fixture p50/p95/p99 + alloc count; borrowed pass/cache clear low risk; `spawn_blocking` medium; M3 protocol |
| P1 | R6-05 | Relay `st()` global state mutex + holder bookkeeping lock/TLS overhead per command | `browse-relay/src/relay.rs:887-917,1097-1112`; call sites `relay.rs:1135…1231`, `rowse.rs:591,661,2698` | Concurrent CDP 2–8 tabs lock-wait histogram/p95 first; ADR if watchdog holder semantics change |
| P2 | R6-07 | Stream frame header `Vec` allocation per frame; shared control/frame queue can drop `pong`/status on slow socket | `rowser-stream/src/protocol.rs:157-164`; `server.rs:1100,626-639,1283,1296` | `frame_encode` bench (100 KiB/1 MiB p50/p99 given in r6) + alloc count; slow-client saturation test; ADR if backpressure policy changes |
| P2 | R6-08 | Capacity leaks: in-memory imprint map unbounded; AX cache leak; audit `Vec::remove(0)` O(n) | `browse-relay/src/rowse.rs:2485-2489,2749`; `rowser-stream/src/state.rs:950-963` | Unit tests + soak with repeated `imprint_save`/10k audit events; enforce `MAX_STORED_IMPRINTS`, clear cache, `VecDeque`; low-medium |
| P2 | R6-06 | Admission gaps: direct Raptor spawns bypass gate; hunt permit held through supervisor; defaults 8 vs measured-safe 4 | `browse-relay/src/rowse.rs:554-584,3831,3912,3099-3137`; `drivers.rs:25,145,848` | Wave/admission stress (4 safe); needs policy ADR/operator decision; medium-high |
| P2 | R6-09 | Inbound cap outliers (BiDi 1 GiB, CDP 128 MiB, relay 256 MiB) + dead public unbounded `Subscription::new` | `browse-bidi/src/transport.rs:25,140`; `browse-relay/src/serve.rs:187,793`; `browse-core/src/driver.rs:710-735` | Measure max legitimate payload per transport; ADR for lowering caps; constructor removal low risk |
| P2 | R6-10 | Telemetry sink discarded (`_sink`), no runtime stage/queue metrics | `browse-relay/src/rowse.rs:3697`; `rowser-pack/src/telemetry.rs:154-191` | Bounded opt-in metadata-only sink/doctor field; ADR + docs/test; no fake metrics |
| P3 | R6-11 | Sync file log writes on worker; `worker_threads` env has no upper clamp; allocator keep; `jpeg-encoder` opt-level | `browse-relay/src/log.rs:18-50`; `browse/src/serve.rs:40-46`; `browse-relay/src/host.rs:75-98` | Profile first; env clamp is config-only low risk + test; allocator/arena tuning only with RSS/CPU bench, no swap |
| — | — | Do not change (already bounded/latest-only/sound): stream `watch` hub, ack window 8, bounded out queue 32, pointer `MoveSlot`, CDP writer 64, screencast/screencast queues, extension 256/relay HTTP 16 MiB, bounded capture channels, `spawn_blocking` persistence/recording/PDF/HAR, admission semaphore, QuickJS dedicated thread | r6 report "What NOT to change" | Preserve invariants; no speculative churn |

## 4. M3 reproducible release-mode methodology — **OPEN, not closed**

M3 (5k-node AX e2e p95 < 500 ms) stays **OPEN**. Shipped release is `opt-level="z"` + LTO +
`codegen-units=1` (`rust/Cargo.toml:44-49`), while historical passes used a different profile;
never compare across profile arms, hosts, SHAs, Chrome or fixtures. Formal acceptance is the
operator's.

Protocol (from `docs/rowser/research/ENGINE-PERFORMANCE-PARALLELISM.md` §5.7, §7.1–§7.2):

1. **Preconditions**: clean tree at an agreed recorded SHA, `--locked`, pinned Chrome
   (`159.0.8154.59`), same fixture (5k nodes), same host; record `nproc`, `cpu.max`,
   `memory.max`, `pids.max`, host loadavg. Profiles: Arm R = committed release profile;
   Arm O2 = explicit `opt-level=2` release arm documented separately (env override or scratch
   profile, never committed just to win the bench).
2. **Idle eligibility window** (sample 1 Hz, ≥60 s before and throughout; optional 10 min
   quiescent pre-window): cgroup `cpu.stat` `nr_throttled`/`throttled_usec` delta **0**;
   `cpu.pressure some avg10 < 1.0`; `memory.events oom_kill` delta 0 and `memory.current < 4 GB`
   (50% of 8 GB max); `pids.current ≤ 500`; `pgrep -x chrome` = 0 before/after; no
   cargo/rustc/pytest/chrome/firefox build processes from this deployment; relay live `:19988`
   untouched. Any breach marks the attempt **INVALID** (record reason, rerun); a failed assertion
   under valid conditions is kept, never discarded. No valid window after ~60 min ⇒ **NOT
   MEASURED (host not idle)**, M3 stays open.
3. **Command** (isolated target dir, serial tests):

```bash
CARGO_TARGET_DIR=<workdir>/f13-m3-target CARGO_BUILD_JOBS=2 \
BROWSE_TEST_CHROME=<chrome-for-testing>/chrome \
OPENCODE_BROWSER_CHROME=<chrome-for-testing>/chrome \
  cargo test -p browse-relay --test ax_e2e --locked --release -- \
    --test-threads=1 --nocapture ax_bench_p95_five_thousand_nodes
```

   and the prune microbench `cargo bench -p browse-relay --bench ax --locked`
   (`rust/crates/browse-relay/benches/ax.rs`, 5k-node AX prune p50/p95/p99, asserts p95 < 500 ms).
4. **Acceptance**: ≥5 valid pre-registered attempts per arm; Arm R PASS requires every attempt
   p95 < 500 ms (strict) with valid gates, expected nodes/bytes, and no code change vs the
   recorded SHA; if an attempt is 450–500 ms label "pass at threshold, narrow margin" with no
   headroom claim. Report p50/p95/p99/max and N (nearest-rank caveat for n=30). Any valid FAIL
   keeps M3 open; both arms reported side by side; neither arm substitutes for the other.
5. **Release-size methodology**: `linux-x64` baseline must be seeded only by a real CI run
   (`.github/workflows/ci.yml:155-161` via `scripts/binary-size.ts --target linux-x64 --binary
   <artifact> --summary <file> --update`); local comparisons use `--strict` against that baseline
   and never mix `host-x64-local` with `linux-x64`. `zig`/`cargo-zigbuild` are absent locally.
   `scripts/binary-size-baseline.json` remains `targets: {}` (not edited by this lane).

## 5. Explicit non-claims

- No `cargo-bloat`, `cargo-deny`, `cargo-auditable`, `cargo-audit` installed; no per-crate
  post-LTO attribution measured (r2 §4 zero-install fallback not run).
- No new library, no allocator swap (glibc `mallopt` in `browse-relay/src/host.rs:75-98`
  unchanged), no tokio feature/profile change applied, no new `unsafe`, no channel changes.
- No E2E/browser/relay performance claim; no M3 closure; host load was shared (8 CPU/8 GB cgroup).
- `linux-x64` binary baseline remains unseeded; host-x64-local numbers are fallback-UI host
  builds, comparable only to each other in this target dir.
- The measured −0.064% host binary delta and lock dedupe are dependency-hygiene evidence, not a
  performance improvement claim; build timings varied with host load and are not benchmarks.
