#!/bin/sh
# P6-04 feasibility probe: tools, disk, network. Read-only; prints a table.
# Usage: sh engine/scripts/check-feasibility.sh [scratch-dir]
set -eu
SCRATCH="${1:-/tmp/opencode/p6-04-chromium}"
mkdir -p "$SCRATCH"
echo "date=$(date -u +%FT%TZ)"
echo "scratch=$SCRATCH"
df -h "$SCRATCH" /root 2>/dev/null || df -h "$SCRATCH"
free -h 2>/dev/null | head -3 || true
echo "nproc=$(nproc 2>/dev/null || echo unknown)"
uptime 2>/dev/null || true
for t in gn ninja clang clang++ cmake cargo rustc gclient fetch depot_tools g++ gcc make python3 git; do
  p=$(command -v "$t" 2>/dev/null || true)
  if [ -z "$p" ] && [ -x "/root/.cargo/bin/$t" ]; then p="/root/.cargo/bin/$t (not on PATH)"; fi
  [ -n "$p" ] || p=MISSING
  echo "tool $t=$p"
done
# Chromium reachability (refs only; this is NOT a fetch).
echo "--- chromium ls-remote HEAD (20s timebox)"
start=$(date +%s)
if timeout 20 git ls-remote https://chromium.googlesource.com/chromium/src HEAD >/dev/null 2>&1; then
  echo "chromium_ls_remote=ok elapsed_s=$(( $(date +%s) - start ))"
else
  echo "chromium_ls_remote=FAILED elapsed_s=$(( $(date +%s) - start ))"
fi
echo "NOTE: full Chromium fetch is >=100GB / 45-120min build (ROADMAP P6-04)."
echo "NOTE: run fetch-chromium.sh only on a host provisioned for that cost."
