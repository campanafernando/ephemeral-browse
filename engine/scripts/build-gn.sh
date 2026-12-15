#!/bin/sh
# P6-04 Path A build (inside a Chromium checkout, after fetch-chromium.sh
# and overlaying engine/ as src/rowser/). NOT run in this lane: no
# Chromium checkout existed (see report). Fails loudly without gn/ninja.
# Usage: CHROMIUM_SRC=/path/to/src OUT=out/rowser sh engine/scripts/build-gn.sh
set -eu
SRC="${CHROMIUM_SRC:?set CHROMIUM_SRC to the Chromium src/ dir}"
OUT="${OUT:-out/rowser}"
for t in gn ninja; do
  command -v "$t" >/dev/null 2>&1 || { echo "ERROR: missing $t (inside Chromium tree: buildtools/linux64/gn, third_party/ninja)" >&2; exit 127; }
done
cd "$SRC"
gn gen "$OUT" --args='is_debug=false'
ninja -C "$OUT" rowser/core:hello_unittests
echo "Run the produced test binary under out/rowser/ (name per Chromium harness)."
