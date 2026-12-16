#!/usr/bin/env bash
# P6-04 CMake build of the C++ core check (engine/CMakeLists.txt).
# Requires cmake (apt candidate on Debian bookworm: 3.25.1) in PATH or
# via CMAKE_BIN; if cmake is absent this script fails loudly instead of
# pretending. The cxx bridge itself is exercised via build-standalone.sh
# (Cargo drives cxx-build with the same host compiler).
# Usage: bash engine/scripts/build-cmake.sh [build-dir] [log-dir]
set -euo pipefail
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
ENGINE=$(CDPATH= cd -- "$HERE/.." && pwd)
BUILD="${1:-/tmp/opencode/p6-04-cmake-build}"
LOGDIR="${2:-/tmp/opencode/p6-04-scaffold-logs}"
mkdir -p "$BUILD" "$LOGDIR"
CMAKE_BIN="${CMAKE_BIN:-cmake}"
if ! command -v "$CMAKE_BIN" >/dev/null 2>&1; then
  echo "ERROR: cmake not found (set CMAKE_BIN=/path/to/cmake). apt: cmake 3.25.1 candidate." | tee "$LOGDIR/cmake-build.log"
  exit 127
fi
"$CMAKE_BIN" -S "$ENGINE" -B "$BUILD" 2>&1 | tee "$LOGDIR/cmake-configure.log"
"$CMAKE_BIN" --build "$BUILD" 2>&1 | tee "$LOGDIR/cmake-build.log"
ctest --test-dir "$BUILD" --output-on-failure 2>&1 | tee -a "$LOGDIR/cmake-build.log"
echo "cmake: PASS"
