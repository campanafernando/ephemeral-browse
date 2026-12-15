# Rowser engine scaffold (`engine/`, P6-04)

Minimal, reproducible scaffold for the Phase-6 engine bridge. It proves
the `cxx::bridge` hello-world in both directions **without** a Chromium
checkout, and documents the two real engine paths without conflating them.

## Tree

```
engine/
  BUILD.gn                  # //rowser group (Chromium overlay)
  CMakeLists.txt            # standalone C++ core check
  core/
    BUILD.gn                # source_set("core") + test("hello_unittests")
    include/rowser/core/hello.h
    src/hello.cc            # Greeting(), Add()
    tests/hello_unittest.cc # gtest (Chromium GN path)
    tests/hello_check.cc    # standalone main (CMake/g++ path)
  rust/rowser-ffi/          # standalone crate (NOT in rust/ workspace)
    Cargo.toml              # own [workspace]; does not touch rust/Cargo.lock
    build.rs                # cxx-build: lib.rs + cpp/hello_bridge.cc + core/hello.cc
    src/lib.rs              # #[cxx::bridge] ffi { cpp_* <-> rust_* }
    cpp/hello_bridge.{h,cc} # C++ impl; calls core + calls back into Rust
    tests/bridge.rs         # 5 named tests, both directions
  scripts/
    check-feasibility.sh    # tools/disk/network probe (read-only)
    build-standalone.sh     # fmt+clippy+cargo test + g++ core check
    build-cmake.sh          # CMake core check (needs cmake)
    fetch-chromium.sh       # Path A fetch (depot_tools; >=100GB, not run here)
    build-gn.sh             # Path A gn/ninja build (inside Chromium tree)
    build-cef.sh            # Path B skeleton (needs unpacked CEF_ROOT)
```

## Bridge directions (hello-world)

- **Rust → C++**: `ffi::cpp_greeting(name)`, `ffi::cpp_add(a, b)` — implemented
  in `cpp/hello_bridge.cc` on top of `core/`.
- **C++ → Rust**: `ffi::cpp_call_rust_echo(msg)`, `ffi::cpp_call_rust_sum(a, b)` —
  implemented in C++ and calling `rust_echo` / `rust_sum` (Rust, exposed via
  `extern "Rust"`). Tests: `cpp_calls_rust_echo`, `cpp_calls_rust_sum`.

Rules kept: `unsafe` only as the `unsafe extern "C++"` block in
`rowser-ffi/src/lib.rs` with a safety comment (local header/impl, exact
signatures, no raw pointers); no `unwrap`/`expect`/`todo!`/`unimplemented!`/
`#[allow]` in production code; `unsafe_op_in_unsafe_fn = "deny"`.

## Paths (no conflict)

- **Path A — Chromium `//content` overlay**: copy `engine/` to
  `<chromium>/src/rowser/`, `gn gen` + `ninja rowser/core:hello_unittests`.
  Cost: fetch ≥100 GB, build 45–120 min (ROADMAP P6-04), needs
  depot_tools/gn/ninja/clang + ≥1 senior C++/Chromium (ARCHITECTURE §4).
  This lane's host had none of gn/ninja/clang/cmake/depot_tools installed
  and load ≈25/48 cores, so **no Chromium fetch/build was run**; scripts
  encode the reproducible procedure instead.
- **Path B — CEF**: prebuilt CEF binaries (BSD-3 project terms, mixed
  `third_party/` licenses — audit at adoption), stable APIs, off-screen
  rendering; avoids a from-source Chromium build. Evaluated first by
  p6-02 (`ENGINE-EVAL.md`). If CEF is chosen, `engine/core` and the
  Rust-facing `rowser-ffi` surface stay; only `cpp/` is adapted to CEF
  (`CefApp`/`CefBrowserHost`) in p6-05b. No CEF build was run in this lane.

Decision ownership: p6-02 measures/recommends; p6-05b wires
`ContentEngine` behind `trait Engine` (p6-05) with conformance parity and
`CdpEngine` rollback. This scaffold deliberately does **not** touch
`rust/crates/*` (phases 1–5 must not be coupled to cxx).

## Run (standalone, what this lane verified)

```sh
bash engine/scripts/build-standalone.sh            # fmt/clippy/cargo test + g++ check
bash engine/scripts/build-cmake.sh                 # if cmake available
sh engine/scripts/check-feasibility.sh           # host probe
```

Env used by the lane: `CARGO_TARGET_DIR=/tmp/opencode/target-p6-04-scaffold`,
`CARGO_HOME` under `/tmp/opencode/home-p6-04-scaffold` (keeps `/root` free),
`PATH=/root/.cargo/bin:$PATH`, host `g++` 12.2 via cxx-build/cc.
