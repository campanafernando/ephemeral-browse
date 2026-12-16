# Rowser — Phase 6 (Engine): Wave 1 consolidation + p6-05b + §12-6 evaluation

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> Lane `p6-docs`, 2026-12-15 (final follow-up with `p6-05b-content-engine`).
> Consolidates the **measured** evidence of the Wave 1 lanes
> (`p6-01-tells`, `p6-02-engine-eval`, `p6-04-scaffold`, `p6-05-engine-trait`),
> integrated @ `b6398f3`, and of Wave 2 `p6-05b-content-engine` (commit `46f4406`,
> integrated into `rowser-integration` @ `2716885`). Primary sources:
> [`P6-01-CORPUS.md`](P6-01-CORPUS.md), [`ENGINE-EVAL.md`](ENGINE-EVAL.md) and the
> lane reports from the session history
> (`p6-01-tells-report.md`, `p6-02-engine-eval-report.md`,
> `p6-04-scaffold-report.md`, `p6-05-engine-trait-report.md`,
> `p6-05b-content-engine-report.md`).
>
> **State in one sentence:** Phase 6 is **active by a recorded operator directive**,
> Wave 1 delivered the corpus, the CEF evaluation, the `cxx` scaffold and the
> `trait Engine` boundary, and `p6-05b` connected `ContentEngine` to a
> host process over a closed JSONL protocol with **boundary-contract parity and rollback proved over an in-memory host double** (§6); the
> **§12-6 criterion remains not closed** (table in §7) — triggers without
> complete evidence, CEF recommended (not passed over) and no real
> CEF/Chromium host measured. No claim in this doc declares formal
> operator acceptance nor closes the phase.

## 1. P6-03 — recorded operator directive (not formal acceptance)

- **Directive 2026-12-15 ~21:25 UTC** (via the Phase 5 session): prepare and start
  a **new top-level session** (not a subagent), with the same orchestrator model
  `opencode-go/deepseek-v4.1-flash#max`, structured handoff and
  parallel fronts with subagents to **execute and conclude Phase 6**.
  Record in `PHASE-6-HANDOFF.md` §0/§2 and in the handoff's `phase6/README.md`.
- This records **P6-03 (the operator's go)** to open/execute Phase 6. It does
  **not** declare, by itself, that the 3 triggers of
  [`ARCHITECTURE.md`](../ARCHITECTURE.md) §4 are satisfied/signed as
  technical evidence, nor is it the **formal acceptance** of phases 0–6 (which remains
  the operator's). The triggers are measured item by item in §7 of this doc,
  without inventing numbers.

## 2. P6-01 — detection corpus and capacity (measured, with a central caveat)

Full detail in [`P6-01-CORPUS.md`](P6-01-CORPUS.md) (lane `p6-01-tells`,
commit `229ff04`, merge `b6398f3`; test
`browse-cdp/tests/detection_matrix.rs`, 2 tests, own headless Chrome for Testing
159.0.8154.59).

- **216 sessions** = 14 loopback fixtures (7 routes × default/Flank) + 202
  public without login (31 URLs × 6 default + 8 URLs × 2 Flank with no UA
  override). Session = 1 new Raptor + 1 tab + 1 URL + 1 probe; ~264.5 s
  (~1.22 s/session).
- Fixtures: **14/14** classifications match the deterministic expectation.
- Public: **121 ok · 81 blocked · 0 inconclusive ⇒ 40.1% blocked**
  (`blocked/(blocked+ok)`); default 40.9% (76/186), Flank 31.2% (5/16).
  HTTP status: 200:141 · 202:1 · 403:54 · 429:6.
- Tells: `webdriver=true`, `HeadlessChrome` UA, 800×600 screen and unavailable WebGL
  in **202/202** public sessions; plugins 5; hardware 48/32 GB
  (190) or `deviceMemory` null (12). **No tell discriminates blocking** —
  the 81 blocked and the 121 ok have the same tells.
- Capacity (waves 1/2/4, 7 Raptors): PSS per Raptor **p50 236,205 KB
  (~231 MB) / p95 381,160 KB (~372 MB)**; startup p50 158 ms / p95 181 ms;
  total PSS of wave 4 = 912 MB; ~153 tasks per Raptor. Host: 48 CPUs,
  322 GB total, 121,624 MB `MemAvailable`; pinned 8 GB budget ⇒
  **22 Raptors by memory (8 GB), 81 at 25% of available, ~6 by the shared `pids.max=1000` cgroup; maximum safely measured concurrently = 4**.

**Caveats that prevent reading the number as a satisfied trigger:**

- The **attribution of the block to tells was not proved**: single egress, no
  clean proxy/fresh profile to separate IP reputation from tell. In the
  pre-selection, `curl` from the same host already received 403 from
  stackoverflow/zillow/datadome/akamai/paypal/ebay. The >30% term was
  exceeded numerically (40.1%), but trigger 2-A (“sessions blocked **by
  CDP/headless tells**”) remains **undefined**, not satisfied.
- **>100 Raptors/host was not demonstrated**: memory would allow 81 at 25%
  of available; the practical limit here is the pid cgroup (1000 shared tasks
  ⇒ ~6, safely measured ceiling 4; a wave 8 burst the cgroup
  with `fork: Resource temporarily unavailable`, recorded with no skip).
- 1 Chrome version/1 host; capacity p95 with 7 samples; Flank only
  16 sessions; no logged-in pages, no network/TLS fingerprint and no
  captcha solving. Lane next step: repeat with **controlled egress**
  (clean proxy + fresh × current profile) and, for the >100 number,
  a host without that pid cap.

## 3. P6-02 — CEF vs `//content`: CEF measured and **recommended** (not passed over)

Full detail in [`ENGINE-EVAL.md`](ENGINE-EVAL.md) (lane
`p6-02-engine-eval`, commit `fa6a375`, merge `f277605`).

- **CEF first, measured**: pin **CEF
  `156.0.35+gee5e2fa+chromium-156.0.8078.149` linux64** (supported 8078 Extended branch;
  index of 2026-12-14). Standard tarball of
  537,910,176 B downloaded in 7.5 s, **SHA1 matches the index**; extracted
  3,425,251,001 B / 1,326 files (~3.2 GiB); `Release/libcef.so` of
  1,480,954,232 B **not-stripped with debug_info**; Release+Resources
  1,586,704,588 B.
- The thin `libcef_dll_wrapper` wrapper compiled **179/179 sources in 19.0 s**
  (manual, `g++ -O1 -std=c++20 -DWRAPPING_CEF_SHARED`, 8 workers; archive
  7,042,306 B) — the C++ host need not compile Chromium.
- **Not measured**: no CEF binary was executed (no RSS/contexts/
  proxy-407/DevTools-AX/`OnPaint`/windowless runtime tells — only
  pinned headers/docs); the `cefsimple`/`cefclient` CMake build was **not measured**
  (host without cmake/ninja/pkg-config/libgtk-3-dev); no Chromium checkout/build
  attempted; no stripped `libcef.so` number and no CEF FTE.
  The download was checked only by the index SHA1, **with no verified signature**
  (supply chain to handle at the production pin).
- The CEF proxy is **global per process** (command line): distinct egress
  per Raptor would require 1 CEF process/Raptor or own routing — to
  be proved in the runtime spike specified in ENGINE-EVAL §8.
- **Lane recommendation**: do not build a Chromium `//content` fork now
  (ROADMAP P6-02 rule: “CEF solves 80% → do not build”); keep
  CDP/headless in production (Phases 1–5); `CefEngine` (separate C++ process,
  IPC) as the second backend behind `trait Engine` and `ContentEngine`
  only as a stub/future trigger. (Updated by `p6-05b`, §6: `ContentEngine`
  left the stub for a host over a JSONL protocol proved
  against a **double** — a real CEF/Chromium backend remains unmeasured.)

> **Attention to the letter of §12-6:** the criterion says “CEF evaluated and
> **passed over** with numbers”. What was measured is “CEF evaluated with numbers
> and **recommended**”. By the letter, the item is **not** met; pretending
> “passed over” would be dishonest. It falls to the operator/orchestrator to record the
> interpretation (intent met by adopting CEF) or amend the criterion —
> see §7.

## 4. P6-04 — `engine/**` scaffold + `cxx` hello-world bridge (no Chromium)

Lane `p6-04-scaffold`, commit `f0bcc4a`, merge `d79c0e4`; only `engine/**`
(21 files), without touching the Phases 1–5 crates nor the root Cargo workspace.

- **The bidirectional hello-world bridge compiled and passed 5/5 tests**
  (`cargo test` of the standalone `engine/rust/rowser-ffi` crate:
  `rust_calls_cpp_greeting`, `rust_calls_cpp_add`, `cpp_calls_rust_echo`,
  `cpp_calls_rust_sum`, `rust_direct_echo_and_sum`): Rust→C++
  (`ffi::cpp_greeting`/`cpp_add` over `rowser::core`) and C++→Rust
  (`extern "Rust"` `rust_echo`/`rust_sum`), with `#[namespace="ffi"]`.
  `unsafe` only in the `unsafe extern "C++"` block of `lib.rs` with a safety
  comment; `cargo fmt` and `cargo clippy -D warnings` of the standalone crate = 0;
  scan for `unwrap()/expect(/todo!/unimplemented!/#[allow]` in
  `src|tests|build.rs` = 0 hits. The C++ core (`engine/core`) passed the
  standalone g++ check
  (`hello_check: PASS`) and via CMake extracted in `/tmp`
  (`ctest 1/1 Passed`).
- **No Chromium checkout/build was executed — infeasible on this
  host/session**: no `depot_tools`/`gn`/`clang`/`cmake`/`ninja` on the host
  (only `g++ 12.2`), under **load 25–31** in a shared container and a lane timebox;
  the real cost cited in ROADMAP P6-04 is a **≥100 GB** checkout
  (≥200 GB free recommended in the script) and a 45–120 min build. The scratch
  `/tmp/opencode/p6-04-chromium/` was left empty on purpose; no
  Chromium build number was fabricated. The `fetch-chromium.sh`,
  `build-gn.sh`, `build-cef.sh`, `build-cmake.sh` and `check-feasibility.sh` scripts
  fail loudly without prerequisites (127/2/127 on the negatives), nothing invented.
- **Prepared paths, without pre-deciding**: Path A `//content`
  (`BUILD.gn`/`core/BUILD.gn` ready for `gn gen` on a provisioned tree — **never**
  went through `gn gen`; real gtest not run,
  the validation was the g++/CMake `hello_check` with the same assertions) and
  **Path B CEF** (the `build-cef.sh` skeleton requiring a precompiled `CEF_ROOT`;
  it is the path recommended by P6-02/ENGINE-EVAL). The
  `engine/core` + `rust/rowser-ffi` surface is shared; only the
  `cpp/` would change for CEF. The bridge is deliberately minimal
  (`&str`/`String`/`i32`): real `//content` types, ownership/threads and the
  connection to the trait are `p6-05b` scope.

## 5. P6-05 — `trait Engine` + `CdpEngine` + `ContentEngine` seam (17 tests)

Lane `p6-05-engine-trait`, commit `e3f16ad`, merge `8b14bf0`; new crate
`rust/crates/rowser-engine/**` (+13 lines in `rust/Cargo.lock`, only the new
package; no new external library). F/G1 of the crate and `cargo check --workspace`
EXIT 0; **17 passed / 0 failed / 0 ignored** (lane gate, pinned Chrome,
`--test-threads=1`).

- **`Engine` = one Raptor** (isolated context) and its tabs: `kind`,
  `availability`, `open_tab`, `attach_tab`, `tabs`, `close_tab`,
  `shutdown`. **`TabSession`**: `navigate` (commit + `readyState complete`,
  typed 30 s timeout), `act` (closed `Fill`/`Click`), `read`
  (`Url`/`Title`/`Text`), `ax_snapshot`, `capture` via `CaptureSeam`
  (console/network + native screencast when the driver has it). Semantic policy
  (read-only/allowlist/lease) stays in the control plane's `GuardedTabDriver`
  — the engine drives the raw session it receives.
- **`CdpEngine`**: a pure adapter over `browse-cdp`/`browse-core`
  (`launch_raptor(FlankConfig)`, `attach(Arc<dyn BrowserDriver>)`, target cleanup
  if the attach fails, idempotent `quit()`). It is the current path
  behind the trait, without changing Phases 1–5 behavior.
- **`ContentEngine` = a fail-closed seam in this Wave 1** (superseded by
  `p6-05b`, §6): it implements `Engine` delegating to `ContentBackend`, but
  `linked_backend()` returns `None` (no linked `cxx`/FFI), so
  `ContentEngine::launch` fails closed with
  `EngineError::Unavailable { kind: Content, .. }` citing
  `p6-05b-content-engine`. `with_backend(...)` allows an installed backend
  (Wave 2 or test double; the suite uses `MemoryBackend`). Wave 2
  replaced that `linked_backend()` with a `HostBackend` over a separate host process
  (§6) — `launch()` with no host remains fail-closed.
- **Measured conformance**: the same suite (`conformance::run_*`) runs against
  `MemoryEngine` (2 tests) and against real `CdpEngine` on Chrome (4 tests:
  essential operations, per-Raptor storage isolation 1×1, **rollback**
  and the capture seam). Selection/rollback: 5 named tests, among them
  `rollback_from_content_selection_restores_the_cdp_path`,
  `rollback_selects_cdp_and_runs_without_content_residue`,
  `content_selection_fails_closed_without_a_bridge` and
  `the_default_selection_is_the_current_cdp_path`. Boundary AX: own parser
  with fail-closed `MAX_AX_NODES=20_000`/`MAX_AX_BYTES=2_000_000` caps
  and **never reads the `value` field** (named test) — but it is the
  honest minimum (role/name/state/backend id), not the relay's full formatter
  (`compact`/`aria`/`ax`, bounds, tokens), which remains in
  `browse-relay/src/rowse.rs`.
- **Preserved restrictions**: `#![deny(unsafe_code)]`, no linked `cxx`/FFI,
  no new `unwrap`/`expect`/`todo!`/`unimplemented!`/`#[allow]` in production, untouched
  protocol v3 and MCP surface (no tool/relay file edited in this lane; the 35/36 OFF and 46/47 ON counts **were not**
  re-measured here — the phase's final gate re-measures them). Default
  `EngineConfig` = `Cdp`; `rollback()` returns to `Cdp` keeping
  `RaptorSettings`.

## 6. P6-05b — ContentEngine over a host process (contract parity, no real browser)

Lane `p6-05b-content-engine`, commit `46f4406`, merge `2716885` into
`rowser-integration`; only `rust/crates/rowser-engine/**` (+ no diff in
`rust/Cargo.lock`). Lane gates: F 0; G1 crate clippy `-D warnings` 0 and
`cargo check --workspace` 0; **T 26 passed / 0 failed / 0 ignored**
(`rowser-engine`: lib 6, `conformance_cdp` 4 — real Chrome, no skip with the
pinned Chrome —, `conformance_memory` 2, **`content_host` 9**, `selection`
5; `host_double` harness=false with no tests; doc-tests 0). The P6-04 `cxx` bridge was
**re-measured standalone 5/5** in this worktree (`ffi-bridge-test.log`)
and **not** linked to the workspace: `grep cxx rust/Cargo.lock` = 0, no
new dependency, phases 1–5 untouched, `#![deny(unsafe_code)]` kept.

- **Separate host backend, closed JSONL protocol (new
  `src/content_host.rs`):** `ContentEngine` now drives a **host process**
  via stdin/stdout (`HostBackend`/`HostConfig { program, args,
  request_timeout }`, default timeout 30 s; spawn + handshake
  `Hello{protocol}` with `HOST_PROTOCOL_VERSION = 1`, `kill_on_drop`).
  Closed `HostOp`: `Hello/OpenTab/AttachTab/Tabs/CloseTab/Navigate/Act/
  Read/AxSnapshot/Shutdown`, with typed `HostFrame`/`HostResult`/`HostError`
  mapped to the closed `EngineError` set (no raw payload,
  no page value). `EngineConfig { kind, raptor, content_host }` +
  `content_with_host(host)`; `ContentEngine::launch_with_host(settings,
  host)`; `launch()` with no host = fail-closed (`CONTENT_HOST_NOT_CONFIGURED`,
  `Unavailable { kind: Content, .. }`) — never a silent fallback to CDP.
- **Proved parity = boundary contract against a host double**, and
  it must be read exactly that way: the same suite
  (`conformance::run_essential_operations`/`run_raptor_isolation`) passes on
  both backends with an **identical ordered list of checks** (named test
  `content_host_and_cdp_engines_pass_the_same_essential_operations` —
  real Chrome on the CDP side, real process+protocol on the content side).
  On the double's side (`tests/host_double.rs`, a page model **in
  memory, not a browser**): `navigate`/`read`/`act`/`ax_snapshot` are
  the double's semantics (AX with checked invariants, trivial canary);
  `open_tab`/`tabs`/`attach_tab`/close/shutdown and Raptor isolation
  (2 host processes, storage 1×1) are real at the process level.
  **`CaptureSeam` absent** on the host (`capture() = None`): no console/
  network/screencast, no per-tab screenshot and no protocol policy
  (policy stays in the `GuardedTabDriver`, as in P6-05).
- **Rollback proved with a tripwire + real Chrome:**
  `rollback_from_content_selection_restores_the_cdp_path` (rollback keeps
  `raptor`, `kind: Cdp` and **zeroes `content_host: None`** —
  `EngineConfig::rollback()` in `src/engine.rs:106-108`) and
  `rollback_selects_cdp_and_runs_without_content_residue`
  (`conformance_cdp`, real Chrome): the tripwire host
  (`/bin/sh -c 'touch <marker>'`) runs and fails closed on content selection
  (marker exists, positive control) and does **not** run after rollback
  (full CDP conformance passes, marker absent, no residue). Named fail-closed cases:
  `a_content_selection_without_a_host_fails_closed`,
  `a_missing_host_binary_fails_closed`,
  `a_host_that_breaks_the_protocol_fails_the_handshake` (→ `Malformed`),
  `a_host_that_exits_is_a_typed_error`, `shutdown_reaps_the_host_and_is_idempotent`.
- **What was explicitly NOT measured (do not claim):** no real
  CEF/Chromium/`//content` host was built or executed, and the `cxx` hello-world
  bridge is **not** linked to `ContentEngine` (exact boundary:
  `ContentEngine → HostBackend → host process` over stdio JSONL; the
  future C++ host is the one that may use the bridge internally). No
  CEF runtime, no real-browser rendering/JS/AX on the content side, no
  host tells/RSS, no browser-behavior parity — the
  parity is of **boundary contract** (the same typed operations
  complete the same scenario), not of browser.
- **Lane gaps:** `availability()` is the last known state (a dead host
  still shows `Ready` until the next op fails); the host is a trusted local executable
  (the boundary authenticates nothing — it is not a sandbox between
  processes); `RaptorSettings` (executable/viewport) have no equivalent on the
  host (the host decides its own context); 30 s/request timeouts may
  be short for slow pages on a real host; the parity test uses the
  documented skip without Chrome (in the gate it ran with the pinned Chrome).
  Lane next step: implement `HostOp` on a real C++ host
  (CEF/bridge per process, ENGINE-EVAL §4–§8) and run this same suite
  against it measuring RSS/tells/off-screen.

## 7. Honest evaluation of §12-6 (item by item)

Criterion ([`ROADMAP.md`](../ROADMAP.md) §12, phase 6): “the 3 triggers of
`ARCHITECTURE.md` §4 satisfied and signed; CEF evaluated and passed over with
numbers; the minimal bridge compiles; `ContentEngine` with conformance parity;
rollback to `CdpEngine` proved”.

| Item §12-6 | Measured state (2026-12-15) |
|---|---|
| **3 triggers §4 satisfied and signed** | **Not closed.** (1) A production requirement impossible via CDP/headless after ≥1 cycle attempted with evidence: **not proved** — no lane measured an impossible requirement on the current CDP path. (2) Measured impact: **40.1% blocked** measured on the corpus (§2), but the attribution “by CDP/headless tells” is **not proved** (same tells in 100% of sessions, single egress); **>100 Raptors/host not demonstrated** (practical pid ceiling ~6/safe ceiling 4; by memory 22–81). (3) ≥1 senior C++/Chromium + build/QA for ≥2 approved quarters: **no evidence** in the lanes (the P6-03 directive is the go to execute the phase, not staffing evidence). A recorded P6-03 ≠ satisfied/signed triggers; formal acceptance = operator. |
| **CEF evaluated and passed over with numbers** | **Evaluated with numbers: yes. Passed over: no** — CEF was **recommended** (§3). By the criterion's letter, the item is not met; the interpretation must be recorded (adopting CEF meets the intent) or the criterion amended. Do not declare “passed over” with no runtime evidence. |
| **Minimal bridge compiles** | **Partial, honest:** P6-04's bidirectional `cxx` hello-world bridge compiled and passed 5/5 standalone (§4, `engine/rust/rowser-ffi`; re-measured 5/5 by `p6-05b`, **without** linking to the workspace — `cargo.lock` with no `cxx`, phases 1–5 untouched). It did **not** compile inside a Chromium tree nor on a real CEF host: no checkout/`gn gen`/real gtest (infeasible on the host) and no C++ host binary built/run (§6). The CEF wrapper measured by P6-02 (179/179, 19.0 s) also does not count as a Rowser bridge. |
| **`ContentEngine` with conformance parity** | **Partial — contract parity, not browser parity.** With `p6-05b` (§6): the same conformance suite passes on `CdpEngine` (real Chrome) and on `ContentEngine` over `HostBackend`, with identical checks (26 tests in the crate) — but the content side is an **in-memory host double** (the double's page semantics; `capture() = None`). There is **no** measured parity with a real CEF/Chromium host (real rendering/JS/AX, unmeasured RSS/tells). Do not declare the item closed as real-backend parity. |
| **Rollback to `CdpEngine` proved** | **Proved within the measured scope:** default `Cdp`; `EngineConfig::rollback()` zeroes `content_host` and keeps `raptor` (`engine.rs:106-108`); a process tripwire + real Chrome prove content selection → rollback → full CDP conformance with no residue (§6). Caveat: the exercised host is the double/tripwire — rollback from a real CEF/Chromium host remains unmeasured, together with the item above. |

**Conclusion:** with Wave 1 (`b6398f3`) and `p6-05b` (`46f4406`, integrated
@ `2716885`) measured, **§12-6 remains not closed** and Phase 6 is **not**
declared closed: the 3 triggers remain without complete evidence
(trigger 2 undefined with no attribution to tells), CEF was recommended and not
passed over, the bridge is standalone hello-world with no real host, and parity/
rollback hold for the contract over the double — not for a real
CEF/Chromium backend. The honest outcome is `PHASE-6-CONTINUE.md` with all
the gaps above (the orchestrator writes it); `PHASE-7-HANDOFF.md` only fits if
all technical criteria are measured (formal acceptance remains the
operator's). Phase 7/UI do not start without a decision. No promise of
`//content`/CEF without evidence (rule C9): today `//content` was not
built, CEF did not run and no C++ host was built — what
exists is a hello-world scaffold, a prebuilt CEF measured with no runtime, the
trait boundary with real `CdpEngine` and `ContentEngine` over the
host protocol with a test double.

## 8. Surface, security and counts (what P6 did not change)

- **No new MCP tool** in the Wave 1/`p6-05b` lanes and no edit to
  relay/page/capture/script: counts **35/36 OFF and 46/47 ON intact**
  by construction (re-measurement belongs to the phase's final gate; the P6-05/
  `p6-05b` lanes explicitly declare they did not re-measure them). Protocol v3
  intact.
- Phases 1–5 **not coupled to `cxx`**: `rowser-engine` does not link FFI
  (Wave 1 and `p6-05b`; `Cargo.lock` with no `cxx`, the bridge remains standalone in
  `engine/rust/rowser-ffi`); the new `unsafe` lives only in P6-04's
  `rowser-ffi` scaffold, with a safety comment. `ContentEngine::launch` with no
  host fails closed and content selection never silently falls to CDP —
  rollback only via the explicit config (§6).
- No secret/PII in the lanes: a public corpus with no login and no
  captcha solving; CEF downloaded from a public CDN with only its SHA1 checked (no
  signature); no live relay, operator browser or OpenBao touched.

## 9. Evidence and SHAs

| Lane | Local commit | Merge into integration | Main artifact |
|---|---|---|---|
| `p6-01-tells` | `229ff04` | `b6398f3` | `browse-cdp/tests/detection_matrix.rs` + [`P6-01-CORPUS.md`](P6-01-CORPUS.md) |
| `p6-02-engine-eval` | `fa6a375` | `f277605` | [`ENGINE-EVAL.md`](ENGINE-EVAL.md) (+ CEF measurements in `/tmp/opencode/p6-02-cef/`) |
| `p6-04-scaffold` | `f0bcc4a` | `d79c0e4` | `engine/**` (scaffold + hello-world bridge 5/5) |
| `p6-05-engine-trait` | `e3f16ad` | `8b14bf0` | `rust/crates/rowser-engine/**` (trait + `CdpEngine` + seam, 17 tests) |
| `p6-05b-content-engine` | `46f4406` | `2716885` | `rust/crates/rowser-engine/src/content_host.rs` + `tests/content_host.rs` (9) + `host_double` — JSONL host, contract parity ×`CdpEngine`, rollback with a tripwire (crate 26 tests; §6) |

Post-Wave-1 integration in `rowser-integration`: `53662fb` (merge of this
Wave 1 consolidation, `113c1f8`) → `2716885` (merge `p6-05b`). Wave 1 base:
`c08f003` (final Phase 5 docs; Phase 5 code/gate @
`071aa87`). Lane logs in `/tmp/opencode/<lane>-logs/` (described in the
lane reports). Related: [`ARCHITECTURE.md`](../ARCHITECTURE.md) §4,
[`ROADMAP.md`](../ROADMAP.md) §9/§12, [`RUST-ENGINES.md`](RUST-ENGINES.md),
[`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) (1-host baseline),
[`CDP-LIMITS.md`](CDP-LIMITS.md), [`PF-P0-BASELINE.md`](PF-P0-BASELINE.md).
