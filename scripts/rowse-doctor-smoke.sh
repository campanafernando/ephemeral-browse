#!/usr/bin/env bash
# Isolated smoke test for `rowser doctor`.
#
# Starts a throwaway relay under a temporary OPENCODE_BROWSER_HOME on an alternate
# loopback port, runs `rowser doctor --json` against it, stops it, then proves doctor
# writes nothing in a fresh root. It never uses port 19988, the live relay or its pid,
# the operator's profile, opencode.json, or any secret.
#
# Usage: ROWSER_BIN=/path/to/rowser bash scripts/rowse-doctor-smoke.sh
set -euo pipefail

ROWSER_BIN=${ROWSER_BIN:-$(command -v rowser || true)}
if [ -z "$ROWSER_BIN" ] || [ ! -x "$ROWSER_BIN" ]; then
  echo "usage: ROWSER_BIN=/path/to/rowser bash $0" >&2
  exit 2
fi

# Never inherit a live relay's address, profile, browser or release service.
unset OPENCODE_BROWSER_CHROME OPENCODE_BROWSER_PROFILE OPENCODE_BROWSER_RELEASE_SERVICE
unset OPENCODE_BROWSER_ROWSER_TOOLS ROWSER_TOOLS OPENCODE_BROWSER_MANAGED_RELAY

# A free alternate port, explicitly never the live relay's 19988.
pick_port() {
  local port
  for port in {21000..21050}; do
    [ "$port" -ne 19988 ] || continue
    if ! (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null; then
      printf '%s\n' "$port"
      return 0
    fi
    exec 3>&- 2>/dev/null || true
  done
  return 1
}

root=$(mktemp -d "${TMPDIR:-/tmp}/rowse-doctor-smoke.XXXXXX")
relay_pid=
cleanup() {
  if [ -n "$relay_pid" ]; then
    kill "$relay_pid" 2>/dev/null || true
    wait "$relay_pid" 2>/dev/null || true
  fi
  rm -rf "$root"
}
trap cleanup EXIT

port=$(pick_port) || { echo "no free alternate port in 21000-21050" >&2; exit 2; }
[ "$port" -ne 19988 ] || { echo "refusing the live relay port 19988" >&2; exit 2; }
echo "isolated relay port: $port"

home="$root/home"
mkdir -p "$home"
run_env=(
  "HOME=$home" "USERPROFILE=$home"
  "XDG_CONFIG_HOME=$root/config" "XDG_DATA_HOME=$root/data"
  "XDG_STATE_HOME=$root/state" "XDG_CACHE_HOME=$root/cache"
  "OPENCODE_BROWSER_HOME=$root/browse"
  "OPENCODE_BROWSER_PORT=$port"
  "OPENCODE_BROWSER_AUTO_UPDATE=off" "OPENCODE_BROWSER_UPDATE_CHECK=0"
)

env "${run_env[@]}" "$ROWSER_BIN" serve >"$root/serve.log" 2>&1 &
relay_pid=$!
started=
for _ in {1..200}; do
  if grep -q "relay listening" "$root/serve.log" 2>/dev/null; then started=1; break; fi
  if ! kill -0 "$relay_pid" 2>/dev/null; then break; fi
  sleep 0.05
done
if [ -z "$started" ]; then
  echo "the isolated relay didn't start:" >&2
  cat "$root/serve.log" >&2
  exit 1
fi

env "${run_env[@]}" "$ROWSER_BIN" doctor --json >"$root/doctor.json"
cat "$root/doctor.json"
grep -q '"state": "running"' "$root/doctor.json" || { echo "doctor didn't see the isolated relay" >&2; exit 1; }
grep -q "\"port\": $port" "$root/doctor.json" || { echo "doctor reported another port than $port" >&2; exit 1; }
if grep -q '19988' "$root/doctor.json"; then
  echo "doctor output mentions the live relay port 19988" >&2
  exit 1
fi

kill "$relay_pid" 2>/dev/null || true
wait "$relay_pid" 2>/dev/null || true
relay_pid=

# Read-only proof: doctor in a root that doesn't exist yet creates nothing.
fresh="$root/fresh"
set +e
env "HOME=$fresh/home" "USERPROFILE=$fresh/home" \
  "XDG_CONFIG_HOME=$fresh/config" "XDG_DATA_HOME=$fresh/data" \
  "XDG_STATE_HOME=$fresh/state" "XDG_CACHE_HOME=$fresh/cache" \
  "OPENCODE_BROWSER_HOME=$fresh/browse" "OPENCODE_BROWSER_PORT=$port" \
  "OPENCODE_BROWSER_AUTO_UPDATE=off" "OPENCODE_BROWSER_UPDATE_CHECK=0" \
  "$ROWSER_BIN" doctor --json >"$root/fresh.json"
code=$?
set -e
if [ "$code" -ne 0 ]; then
  echo "doctor against an empty root exited $code:" >&2
  cat "$root/fresh.json" >&2
  exit 1
fi
if [ -e "$fresh" ]; then
  echo "doctor created files under $fresh" >&2
  exit 1
fi

echo "OK: doctor saw the isolated relay on $port and wrote nothing."
