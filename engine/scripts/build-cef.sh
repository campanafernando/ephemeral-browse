#!/bin/sh
# P6-04 Path B (CEF alternative, decision owned by p6-02 ENGINE-EVAL):
# CEF ships prebuilt binaries per branch and stable C/C++ APIs with
# off-screen rendering, avoiding a from-source Chromium build. This
# script is a documented skeleton only: it requires a prebuilt CEF
# distribution unpacked at $CEF_ROOT (e.g. from the CEF builds page /
# cef-binary-<branch>-linux64.tar.bz2) and does not download anything.
# The rowser-ffi cxx bridge is engine-agnostic: point cpp/ at CEF's
# CefApp/CefBrowserHost instead of //content later (p6-05b), keeping
# the same Rust-facing surface. No CEF build was run in this lane.
# Usage: CEF_ROOT=/tmp/opencode/cef-binary-... sh engine/scripts/build-cef.sh
set -eu
if [ -z "${CEF_ROOT:-}" ]; then
  echo "ERROR: set CEF_ROOT to an unpacked prebuilt CEF distribution first." >&2
  echo "No download is attempted by this script (documented Path B only)." >&2
  exit 127
fi
test -d "$CEF_ROOT" || { echo "ERROR: CEF_ROOT=$CEF_ROOT not a directory" >&2; exit 127; }
ls "$CEF_ROOT" | head -20
echo "Path B prepared: adapt engine/rust/rowser-ffi/cpp/ against $CEF_ROOT headers in p6-05b."
echo "Decision between Path A (//content) and Path B (CEF) follows p6-02 ENGINE-EVAL; no conflict: both share engine/core + rowser-ffi surface."
