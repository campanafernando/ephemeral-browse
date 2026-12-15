#!/bin/sh
# P6-04 Path A (Chromium //content overlay): fetch a Chromium checkout.
# WARNING (measured/cited, ROADMAP P6-04): >=100 GB download/checkout,
# 45-120 min build, needs depot_tools (fetch/gclient), gn, ninja, clang.
# This lane host lacked gn/ninja/clang/cmake/depot_tools and was under
# load ~25/48 cores, so the full fetch was NOT run here (see lane
# report). Run this only on a provisioned host/CI with >=200 GB free
# scratch and a multi-hour window. Default target is under /tmp/opencode.
# Usage: FETCH_DIR=/tmp/opencode/p6-04-chromium sh engine/scripts/fetch-chromium.sh
set -eu
FETCH_DIR="${FETCH_DIR:-/tmp/opencode/p6-04-chromium}"
mkdir -p "$FETCH_DIR"
for t in git python3; do
  command -v "$t" >/dev/null 2>&1 || { echo "ERROR: missing $t" >&2; exit 127; }
done
if ! command -v fetch >/dev/null 2>&1; then
  echo "ERROR: depot_tools 'fetch' not in PATH. Clone https://chromium.googlesource.com/chromium/tools/depot_tools.git and add it to PATH." >&2
  echo "Refusing to invent a Chromium build without depot_tools." >&2
  exit 127
fi
df -h "$FETCH_DIR"
echo "Fetching chromium into $FETCH_DIR (expect >=100GB, tens of minutes)..."
cd "$FETCH_DIR"
fetch --nohooks chromium
gclient sync
echo "Done. Overlay: cp -a engine/ -> \$FETCH_DIR/src/rowser (see engine/BUILD.gn)."
