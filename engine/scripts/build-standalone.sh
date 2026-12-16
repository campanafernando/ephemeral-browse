#!/usr/bin/env bash
# P6-04 standalone build/test (no Chromium checkout needed):
#   cargo fmt --check, clippy, and bidirectional cxx bridge tests for
#   engine/rust/rowser-ffi, plus the plain C++ core check via g++.
# Uses the host C++ compiler through cxx-build/cc (g++ present on the
# lane host; clang works the same way). All artifacts stay under the
# caller's CARGO_TARGET_DIR / a scratch dir under /tmp/opencode.
# Usage: bash engine/scripts/build-standalone.sh [log-dir]
set -euo pipefail
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
ENGINE=$(CDPATH= cd -- "$HERE/.." && pwd)
LOGDIR="${1:-/tmp/opencode/p6-04-scaffold-logs}"
mkdir -p "$LOGDIR"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/tmp/opencode/target-p6-04-scaffold}"
# Keep crate downloads out of /root (lane rule: builds only under /tmp/opencode).
export CARGO_HOME="${CARGO_HOME:-/tmp/opencode/home-p6-04-scaffold/.cargo}"
export PATH="/root/.cargo/bin:$PATH"

cd "$ENGINE/rust/rowser-ffi"
echo "== cargo fmt --all -- --check (engine crate, standalone workspace)"
cargo fmt --all -- --check 2>&1 | tee "$LOGDIR/standalone-fmt.log"
echo "== cargo clippy -D warnings"
cargo clippy --all-targets -- -D warnings 2>&1 | tee "$LOGDIR/standalone-clippy.log"
echo "== cargo test (bidirectional cxx bridge)"
cargo test 2>&1 | tee "$LOGDIR/standalone-cargo-test.log"

echo "== C++ core check (g++, no gtest/Chromium needed)"
CXX="${CXX:-g++}"
"$CXX" -std=c++17 -I"$ENGINE/core/include" \
  "$ENGINE/core/src/hello.cc" "$ENGINE/core/tests/hello_check.cc" \
  -o "$LOGDIR/hello_check" 2>&1 | tee "$LOGDIR/core-build.log"
"$LOGDIR/hello_check" 2>&1 | tee -a "$LOGDIR/core-build.log"
echo "standalone: PASS (see logs in $LOGDIR)"
