# Rowser — PF-P0 baseline (PF-P0-01/PF-P0-02) + state of P6-01

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> Lane `research-pf`, 2026-12-15, worktree `/tmp/opencode/research-pf` (branch `research-pf`) @
> `07b2f3c` (`07b2f3cb6554ad0ee1e690bca7b0a26612ca457c`, merge `p3-core`). Measurement only: no PF-P1 cut
> applied, no production changed, **P6-02 not started and P6-03 untouched**. No external network,
> accounts, live relay, operator browser, secret or PII; Chrome (only for P6-01) was the own headless
> `/tmp/opencode/chrome/chrome-linux64/chrome`.
>
> Markers: **[E]** measured in this lane · **[C]** read in local code/docs · **[P]** proposal/reading
> (not a measurement). The PF-* numbers hold for **this** host/commit/profile; do not compare with another lane.

## 1. Scope

- **PF-P0-01**: baseline of the 5 hotspots (`frame_encode`, `base64_decode`, `jpeg_crop_encode`,
  `ax_prune`, `imprint_encrypt`) with p50/p95/p99/p999 distribution, N and reproducible fixture.
- **PF-P0-02**: feasibility of the `dhat` allocation profile (frame/drag/AX) and, since it is blocked,
  a clearly labeled estimate (bytes retained per op) + analytical allocation count [C].
- **P6-01**: record the state of the 1-host baseline and the requirement/plan of the ≥200-session corpus;
  local subsample (1 session × 2 configurations) re-measured at the current commit.
- Out of scope: applying PF-P1, starting P6-02, touching P6-03/CEF/`//content`/C++.

## 2. Method and environment

- **Harness (new, untracked, measurement only)**: `rust/crates/browse-relay/tests/pf_baseline.rs`
  (frame encode, base64 decode, AX prune 5k, imprint encrypt, drag interpolate, allocation proxies) and
  `rust/crates/browse-cdp/tests/pf_baseline.rs` (crop + JPEG encode mirroring
  `browse-cdp/src/raster.rs:60-70,72-83`). No production file, `Cargo.toml` or lock was edited.
- **Profile**: `cargo test --release` uses the workspace `[profile.release]` (`opt-level="z"`, fat LTO,
  `codegen-units=1`, `panic="abort"`; hot deps at `opt-level=3`). Test binaries use
  `panic=unwind` (Cargo ignores `panic=abort` for tests), which does not change the time measurement.
- **Sampling**: `Instant` before each op, warmup, percentile by rank
  (`sorted[len*p/100]`). N in `PF_SAMPLES` (default: 1000-2000 depending on the op; 100 for 8 MiB);
  in a debug build the harness runs 2-3 samples (not comparable and does not weigh into G2).
- **Fixtures**: synthetic JPEG of 100 KiB/1 MiB (frame), base64 of 15/100 KiB, AX tree of 5,000 nodes
  (varied roles, `StaticText` child of `textbox`, `ignored` 1/7, focused 1/20, backend id 2/3),
  plaintext of 1 MiB/8 MiB (imprint), drag (10,10)→(300,220) at 16 px, RGBA viewport 1280×720 with
  gradient (crop 320×120 and 1280×720, quality 80).
- **Environment [E]**: AMD EPYC 9655P, 48 visible vCPUs, cgroup 8 CPU / 8 GB, Linux 6.18.15, rustc/cargo
  1.99.1, 2026-12-15. `cpu.stat` before/after the runs: `nr_throttled` delta **0**,
  `throttled_usec` delta **0** (no cgroup throttling; there is still container noise in the p999).
- **Commands** (cwd `rust/`, env `CARGO_HOME=/root/.cargo RUSTUP_HOME=/root/.rustup
  PATH=/root/.cargo/bin:$PATH CARGO_TARGET_DIR=/tmp/opencode/target-research-pf CARGO_BUILD_JOBS=2
  HOME=/tmp/opencode/home-research-pf`):

```text
cargo test --release -p browse-relay --test pf_baseline --locked --offline -- --nocapture --test-threads=1
cargo test --release -p browse-cdp   --test pf_baseline --locked --offline -- --nocapture --test-threads=1
```

- **Logs**: `/tmp/opencode/research-pf-logs/pf-baseline-relay.log`,
  `pf-baseline-cdp.log`, `cpu-before/after-{relay,cdp}.txt`, `p6-01-headless-tells.log`.

## 3. PF-P0-01 — baseline of the 5 hotspots [E]

Times per op (N samples, release). `ax_prune` = 5,000 nodes; jpeg = crop+encode RGBA quality 80.

| Hotspot | Fixture | N | p50 | p95 | p99 | p999 | max |
|---|---|---|---|---|---|---|---|
| `frame_encode` | JPEG 100 KiB | 2000 | 2.00 µs | 2.44 µs | 4.84 µs | 188.8 µs | 188.8 µs |
| `frame_encode` | JPEG 1 MiB | 2000 | 21.41 µs | 32.12 µs | 174.3 µs | 961.8 µs | 961.8 µs |
| `base64_decode` | payload 15 KiB | 2000 | 5.03 µs | 5.29 µs | 8.19 µs | 73.7 µs | 73.7 µs |
| `base64_decode` | payload 100 KiB | 2000 | 47.19 µs | 62.27 µs | 93.5 µs | 284.5 µs | 284.5 µs |
| `jpeg_crop_encode` | 320×120, q80 | 2000 | 577.7 µs | 902.1 µs | 1.147 ms | 2.362 ms | 2.362 ms |
| `jpeg_crop_encode` | 1280×720, q80 | 1000 | 12.28 ms | 17.08 ms | 19.16 ms | 28.08 ms | 28.08 ms |
| `ax_prune` | 5000 nodes (4440 kept) | 1000 | 3.037 ms | 5.968 ms | 7.665 ms | 10.89 ms | 10.89 ms |
| `imprint_encrypt` | 1 MiB | 300 | 8.97 ms | 10.60 ms | 12.55 ms | 13.68 ms | 13.68 ms |
| `imprint_encrypt` | 8 MiB (cap) | 100 | 70.37 ms | 81.19 ms | 88.42 ms | 88.42 ms | 88.42 ms |
| `drag_interpolate` | 23 points, 16 px | 2000 | 120 ns | 140 ns | 150 ns | 8.41 µs | 8.41 µs |

Reading:

- **`jpeg_crop_encode` 1280×720 is the most expensive op end to end** (p50 12.3 ms): JPEG encode dominates, and
  `jpeg-encoder` is **not** on the hot-deps list with `opt-level=3` (`rust/Cargo.toml:50-78`) —
  it is a direct PF-P1-05 candidate (measure before/after with this harness).
- **`ax_prune` 5k**: p50 ~3 ms per snapshot in the relay process. That is not the 500 ms p95 of §12-3
  (which is end-to-end with Chrome, `tests/ax_e2e.rs`), but it is the Rust cost left for PF-P2-01/06.
- **`imprint_encrypt` 8 MiB** (p50 ~70 ms) is the CPU cost of the clone/write at the maximum cap;
  ChaCha20-Poly1305 + base64: any future cut (e.g. base64 off the worker) needs measuring here.
- **`frame_encode`** p50 is cheap (2 µs/21 µs for 100 KiB/1 MiB), but the tail (p999 189 µs/962 µs) is
  allocation/page-fault of the full JPEG copy: it is exactly the copy that PF-P1-01/03 remove; the gate
  is dhat (blocked today, §4) and p99 with no regression.
- **`base64_decode` 100 KiB** p50 47 µs: above the 128 KiB threshold the real path still goes to
  `spawn_blocking` (`browse-cdp/src/screencast.rs:37-62`); I measured here only the pure decoding.
- **Input/frame p99 histogram gap**: the relay's frame side was measured (`frame_encode`); the
  input→CDP→paint side requires a live Chrome + relay and was **not** measured in this lane. Previous evidence [C]:
  `HUMAN-CONTROL.md` §12 measured p95 input→paint 54-71 ms against a 250 ms gate; the capture floor is
  ~46 ms from the compositor. Next step: histogram harness with own headless Chrome + local relay,
  own buckets (hdrhistogram is not in the offline cache).

## 4. PF-P0-02 — dhat frame/drag/AX: feasibility and proxy

**dhat BLOCKED in this lane [E]**:

- `dhat` (and `criterion`/`hdrhistogram`) are **not in the cargo offline cache**
  (`/root/.cargo/registry/cache/index.crates.io-*/`: 251 crates, none of those); adding a dependency
  would require network and `Cargo.toml`/lock, which the lane does not have (CONTRACT §Owned files).
- There is no `valgrind`/`heaptrack`/`perf` in the container for an external profile.
- Counting allocations with a `#[global_allocator]` would require `unsafe`, forbidden in the lane.

**Clearly labeled proxy (NOT dhat) [E]**: bytes **retained** by each op's output
(real capacity, not an estimate), without transient allocations:

| Scenario | Bytes retained/op | Composition |
|---|---|---|
| frame encode (JPEG 100 KiB) | 102,658 B | output `Vec` = 4 + header 254 + 102,400 (exact capacity) |
| base64 decode (100 KiB) | 102,402 B | decoded `Vec` (capacity 2 B above the len) |
| AX prune 5k | 474,500 B | 280,000 B of `AxPrune` slots (5000×56) + 194,500 B of `role`/`name` |
| imprint encrypt 1 MiB | 1,398,243 B | base64 ciphertext 1,398,124 + sha256 64 + aad 33 + id |
| drag 23 points | 368 B | `Vec<(f64,f64)>` 23×16 |

**Analytical allocation count [C]** (read in the code; not measured):

- `encode_frame` (`rowser-stream/src/protocol.rs:108-115`): ≥2 allocations (header `to_vec` + output
  `Vec`) and **1 full copy of the JPEG** (`extend_from_slice`) per frame.
- `base64_decode` (`browse-cdp/src/screencast.rs:41-62`): 1 output allocation (the input base64 string
  already arrives allocated from the CDP parse).
- `jpeg_crop_encode` (`browse-cdp/src/raster.rs:72-83,60-70`): 1 crop `Vec` (3.69 MB at 1280×720)
  + growth of the encoder's output `Vec` + internal `jpeg-encoder` buffers.
- `ax_prune` (`browse-relay/src/rowse.rs:733-787`): index `HashMap`, roles `Vec<String>`,
  hidden/seen `HashSet`, `stack`, and the output with 2 `String` per node.
- `imprint_encrypt` (`rowser-imprint/src/crypto.rs:78-134`): ciphertext buffer (1 MiB + tag),
  base64 `String` (1.4 MiB), sha256/aad; nonce via the system RNG per op.

**Gap**: blocks/op per site and transient allocations were not measured; without dhat there is no
per-call-site attribution. Next step: when the owning lane allows `Cargo.toml` + network, add `dhat 0.3.3` as a
dev-dependency in a harness crate and run the 3 scenarios (1 frame, 1 drag, 1 AX snapshot) with
`dhat::Profiler`; the proxies above give the reference number to compare against.

## 5. P6-01 — baseline state and ≥200-session corpus

- **1-host baseline (inherited)**: `docs/rowser/P6-01-HEADLESS-TELLS.md` @ `e87932d` (Raptor's Chrome 159
  headless). It remains **1 host, 1 version, 1 Raptor per configuration**, with no real
  anti-bot site: it **does not satisfy** the P6-01 corpus (ROADMAP §9; RA-ENG-07).
- **Local re-measurement in this lane [E]** (subsample): `cargo test --release -p browse-cdp --test
  headless_tells --locked --offline -- --nocapture --test-threads=1` with own `OPENCODE_BROWSER_CHROME`/
  `BROWSE_TEST_CHROME` → **1 passed, 0 failed in 0.92 s** @ `07b2f3c`. Values confirm the
  doc: `webdriver=true`; UA `HeadlessChrome/159…` in the default (the Flank swaps it to `Chrome/159…`);
  `screen 800×600` with a 1280×720 window (`innerHeight 577`); `webgl.available=false`; `webgpu=true`;
  `hardwareConcurrency 48`/`deviceMemory 32` (host); TZ `UTC` in the default and `America/Sao_Paulo` in the
  Flank; empty `ua_data.brands` in the Flank. Log: `p6-01-headless-tells.log`.
- **Formal corpus requirement**: ≥200 sessions per configuration, 1 Raptor per session, recording per
  session HTTP status/redirects/challenge headers/iframes/403/429, classifying `ok` × `blocked`,
  with the tell probe in the same session and IP-reputation separation (plan in
  `P6-01-HEADLESS-TELLS.md` §7). **Not measured here**: it requires real sites/network/accounts and Chrome at
  scale; the local 1-session subsample does not decide trigger 2 (>30% blocked or >100
  Raptors/host).
- **Trigger**: formal P6-01 only opens with the corpus; **P6-02 was not started** and **P6-03 remains
  untouched**.

## 6. Limitations and risks

- Shared container (8 CPU/8 GB): unstable tail (p999 above) even without throttling; the p99 of
  `ax_prune` and `jpeg` should be read as an order of magnitude, not as a promise.
- Synthetic fixtures: gradient JPEG/RGBA and generated 5,000-node AX; they do not replace a real screencast frame
  nor a real page's AX tree. The numbers serve to compare before/after on the same
  fixture, not to predict production.
- `cargo test --release` measures the test binary (panic unwind, libtest harness): a negligible difference
  for time, but the product binary has its own `panic=abort`/LTO.
- dhat blocked (§4): any PF-P1 cut that depends on allocation counting stays without a gate until the
  dependency is allowed; the retained-bytes proxy does not count transient allocations.
- P6-01: 1 host/1 version with no anti-bot site; no % blocked or Raptors/host number exists.

## 7. Next step

1. **PF-P1 only after this baseline**: PF-P1-01/03 (frame copies) comparing `frame_encode` p99 and the
   bytes proxy; PF-P1-05 (`opt-level=3` for `jpeg-encoder`) measuring `jpeg_crop_encode`; PF-P1-04
   (HITL base64) with the same harness. Doc acceptance: p99 no worse and ≥1 fewer copy/frame.
2. **Formal PF-P0-02** when `dhat` is allowed (dev-dep + network): 3 scenarios, top-10 sites.
3. **Input/frame p99 histogram** with own headless Chrome + local relay (own buckets).
4. **Formal P6-01** only when there is a ≥200-session corpus; P6-02 awaits trigger 2; P6-03 belongs to the
   operator.
