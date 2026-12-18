#!/usr/bin/env bash
# General-use stress battery orchestrator for Rowser.
#
# General use only: no captcha/puzzle solving, no stealth/fingerprint evasion,
# no scraping loops, no login automation, no load against third-party sites.
# Public pages are single-pass read-only targets on an explicit allowlist.
#
# Runs the existing isolated local harness checks (never edits stress/local/),
# records explicit SKIP reasons, and writes summary.json/summary.md under --workdir.
# Never touches live relay :19988 / pid 558 except liveness checks; own relay only.
#
# Usage: bash stress/general/battery.sh --workdir /tmp/opencode/rowser-general-stress-<stamp> [options]
#        bash stress/general/battery.sh --workdir ... --help
set -euo pipefail
umask 077

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

usage() {
  cat <<'EOF'
Usage: bash stress/general/battery.sh --workdir /tmp/opencode/rowser-general-stress-<stamp> [options]

Required:
  --workdir <dir>        new/empty evidence root under /tmp/opencode/

Core options:
  --binary <rowser>      rowser binary for harness/timeout phases (default: $ROWSER_BIN or first existing known build)
  --relay-binary <rowser>  binary used to start the isolated relay (default: --binary; must embed
                         the matching /ui/ shell or be paired with a byte-matching --ui-dist)
  --phases <list>        comma list; default: relay,mcp,adapters,timeouts
                         known: relay,mcp,adapters,bridge,timeouts,browser,remote,
                                smoke,functional,live-ui,live-api (preflight/final always run)
  --ui-dist <dir>        built ui-dist for relay smoke byte checks
  --bridge-dir <dir>     ephemeral-opencode/bridge checkout (enables bridge pytest phase)
  --steps <list>         relay ramp steps (default 1,4,8,16)
  --seconds <n>          relay ramp seconds per step (default 3)
  --soak-seconds <n>     relay soak seconds (default 60; --full-soak = 600)
  --soak-rps <n>         relay soak rps (default 100)
  --ws-burst <n>         relay ws burst ops (default 100)
  --ws-concurrency <n>   relay ws burst concurrency (default 16)
  --timeout-ms <n>       timeout drill client bound (default 800)

Optional browser lane (one Chrome at a time; SKIP when memory/bun/chrome missing):
  --browser-perf        enable the perf phase (bun + Chrome + ext dist required)
  --chrome <path>       Chrome binary (default $BROWSE_PERF_CHROME or CfT path)
  --ext-dist <dir>      built extension dist (default <repo>/dist)

Live read-only phases (follow-up after deploy; none mutate):
  --live-url <origin>   e.g. https://opencode-thin-api-production.up.railway.app
  --live-rps <n>        live_ui paced rps, hard-capped at 10 (default 10)
  --live-seconds <n>    live_ui duration, hard-capped at 300 (default 60)
  --railway-edge        pass Railway edge cache flags to legacy smoke_ui.py
  --operator            allow live-api (also needs operator cookie env, names only:
                        ROWSER_PANEL_COOKIE or ROWSER_PANEL_SESSION)

Guard:
  --allow-missing-live-relay  do not fail preflight when pid 558 is absent
  --full-soak                shorthand for --soak-seconds 600
  -h, --help

Evidence layout under --workdir:
  preflight.json  logs/  results.tsv  relay/  timeouts/  browser/  live-ui/
  final-checks.json  summary.json  summary.md
EOF
}

WORKDIR=""
BINARY="${ROWSER_BIN:-}"
RELAY_BINARY=""
PHASES="relay,mcp,adapters,timeouts"
UI_DIST=""
BRIDGE_DIR=""
RAMP_STEPS="1,4,8,16"
RAMP_SECONDS="3"
SOAK_SECONDS="60"
SOAK_RPS="100"
WS_BURST="100"
WS_CONCURRENCY="16"
TIMEOUT_MS="800"
BROWSER_PERF="0"
CHROME_BIN="${BROWSE_PERF_CHROME:-}"
EXT_DIST=""
LIVE_URL=""
LIVE_RPS="10"
LIVE_SECONDS="60"
RAILWAY_EDGE="0"
OPERATOR="0"
ALLOW_MISSING_LIVE_RELAY="0"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --workdir) WORKDIR="${2:?--workdir requires a value}"; shift 2 ;;
    --binary) BINARY="${2:?--binary requires a value}"; shift 2 ;;
    --relay-binary) RELAY_BINARY="${2:?--relay-binary requires a value}"; shift 2 ;;
    --phases) PHASES="${2:?--phases requires a value}"; shift 2 ;;
    --ui-dist) UI_DIST="${2:?--ui-dist requires a value}"; shift 2 ;;
    --bridge-dir) BRIDGE_DIR="${2:?--bridge-dir requires a value}"; shift 2 ;;
    --steps) RAMP_STEPS="${2:?--steps requires a value}"; shift 2 ;;
    --seconds) RAMP_SECONDS="${2:?--seconds requires a value}"; shift 2 ;;
    --soak-seconds) SOAK_SECONDS="${2:?--soak-seconds requires a value}"; shift 2 ;;
    --soak-rps) SOAK_RPS="${2:?--soak-rps requires a value}"; shift 2 ;;
    --ws-burst) WS_BURST="${2:?--ws-burst requires a value}"; shift 2 ;;
    --ws-concurrency) WS_CONCURRENCY="${2:?--ws-concurrency requires a value}"; shift 2 ;;
    --timeout-ms) TIMEOUT_MS="${2:?--timeout-ms requires a value}"; shift 2 ;;
    --browser-perf) BROWSER_PERF="1"; shift ;;
    --chrome) CHROME_BIN="${2:?--chrome requires a value}"; shift 2 ;;
    --ext-dist) EXT_DIST="${2:?--ext-dist requires a value}"; shift 2 ;;
    --live-url) LIVE_URL="${2:?--live-url requires a value}"; shift 2 ;;
    --live-rps) LIVE_RPS="${2:?--live-rps requires a value}"; shift 2 ;;
    --live-seconds) LIVE_SECONDS="${2:?--live-seconds requires a value}"; shift 2 ;;
    --railway-edge) RAILWAY_EDGE="1"; shift ;;
    --operator) OPERATOR="1"; shift ;;
    --allow-missing-live-relay) ALLOW_MISSING_LIVE_RELAY="1"; shift ;;
    --full-soak) SOAK_SECONDS="600"; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "ERROR: unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
done

die() { echo "REFUSE: $*" >&2; exit 2; }

[[ -n "$WORKDIR" ]] || die "--workdir is required"
for value in "$RAMP_SECONDS" "$SOAK_SECONDS" "$SOAK_RPS" "$WS_BURST" "$WS_CONCURRENCY" "$TIMEOUT_MS" "$LIVE_RPS" "$LIVE_SECONDS"; do
  [[ "$value" =~ ^[0-9]+$ ]] || die "numeric option expected, got: $value"
done

WORKDIR="$(readlink -fm "$WORKDIR")"
case "$WORKDIR" in
  /tmp/opencode/?*) ;;
  *) die "--workdir must resolve under /tmp/opencode/ (got $WORKDIR)" ;;
esac
if [[ "$WORKDIR" == "/tmp/opencode" ]]; then
  die "--workdir must be a subdirectory of /tmp/opencode"
fi
if [[ -e "$WORKDIR" ]]; then
  [[ -d "$WORKDIR" ]] || die "--workdir exists and is not a directory: $WORKDIR"
  [[ -z "$(ls -A "$WORKDIR" 2>/dev/null)" ]] || die "--workdir must be new or empty: $WORKDIR"
else
  mkdir -p "$WORKDIR"
fi
chmod 700 "$WORKDIR"

# Binary resolution: explicit wins; otherwise first existing known build.
if [[ -z "$BINARY" ]]; then
  for candidate in \
    /tmp/opencode/target-final-f13/debug/rowser \
    /tmp/opencode/f15-release/rowser \
    /tmp/opencode/target-f12-stress/release/rowser; do
    if [[ -x "$candidate" ]]; then BINARY="$candidate"; break; fi
  done
fi
[[ -n "$BINARY" ]] || die "no rowser binary: pass --binary or set ROWSER_BIN"
[[ -x "$BINARY" ]] || die "binary is not executable: $BINARY"
BINARY="$(readlink -f "$BINARY")"
RELAY_BINARY="${RELAY_BINARY:-$BINARY}"
[[ -x "$RELAY_BINARY" ]] || die "relay binary is not executable: $RELAY_BINARY"
RELAY_BINARY="$(readlink -f "$RELAY_BINARY")"

UI_DIST="${UI_DIST%/}"
if [[ -n "$UI_DIST" ]]; then
  [[ -f "$UI_DIST/index.html" ]] || die "--ui-dist missing index.html: $UI_DIST"
fi
if [[ -n "$BRIDGE_DIR" ]]; then
  [[ -d "$BRIDGE_DIR" ]] || die "--bridge-dir is not a directory: $BRIDGE_DIR"
fi
if [[ -n "$CHROME_BIN" ]]; then
  CHROME_BIN="$(readlink -f "$CHROME_BIN")"
fi
EXT_DIST="${EXT_DIST:-$REPO_ROOT/dist}"
CHROME_BIN="${CHROME_BIN:-/tmp/opencode/chrome/chrome-linux64/chrome}"

PHASES="${PHASES// /}"
PHASES="${PHASES#,}"; PHASES="${PHASES%,}"
[[ -n "$PHASES" ]] || die "--phases is empty"
if [[ "$PHASES" == "all" ]]; then
  PHASES="relay,mcp,adapters,bridge,timeouts,browser,remote,smoke,functional,live-ui,live-api"
fi
for phase in ${PHASES//,/ }; do
  case "$phase" in
    relay|mcp|adapters|bridge|timeouts|browser|remote|smoke|functional|live-ui|live-api) ;;
    *) die "unknown phase: $phase" ;;
  esac
done
PHASES=",$PHASES,"
have_phase() { [[ "$PHASES" == *",$1,"* ]]; }

LOGS="$WORKDIR/logs"
RESULTS="$WORKDIR/results.tsv"
mkdir -p "$LOGS"
: > "$RESULTS"
FAILED=0

record() { # id status reason duration_s evidence
  printf '%s\t%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$4" "$5" >>"$RESULTS"
}
mark_pass() { record "$1" pass "" "$2" "$3"; }
mark_skip() { record "$1" skip "$2" 0 "$3"; }
mark_fail() { record "$1" fail "$2" "$3" "$4"; FAILED=1; }

run_logged() { # id log command...
  local id="$1" log="$2"
  shift 2
  local t0 t1 rc
  t0=$(date +%s)
  set +e
  "$@" >"$log" 2>&1
  rc=$?
  set -e
  t1=$(date +%s)
  if [[ $rc -eq 0 ]]; then
    mark_pass "$id" "$((t1 - t0))" "$log"
  else
    mark_fail "$id" "exit $rc" "$((t1 - t0))" "$log"
  fi
}

# --------------------------------------------------------------------------- #
# Preflight (always runs): host envelope, cgroup memory/pids, pid 558, Chrome,
# zombies, binary identity, tool inventory, browser headroom decision.
# --------------------------------------------------------------------------- #
phase_preflight() {
  python3 - "$WORKDIR" "$BINARY" "$ALLOW_MISSING_LIVE_RELAY" "$RELAY_BINARY" <<'PY'
import hashlib
import json
import os
import shutil
import subprocess
import sys
import time

workdir, binary, allow_missing = sys.argv[1], sys.argv[2], sys.argv[3] == "1"
relay_binary = sys.argv[4]

def read(path, default=None):
    try:
        with open(path, encoding="utf-8", errors="replace") as fh:
            return fh.read().strip()
    except OSError:
        return default

def cgroup(name):
    return read(f"/sys/fs/cgroup/{name}")

def to_int(value):
    try:
        return int(value)
    except (TypeError, ValueError):
        return None

mem_max = to_int(cgroup("memory.max"))
mem_current = to_int(cgroup("memory.current"))
stat = {}
for line in (cgroup("memory.stat") or "").splitlines():
    key, _, val = line.partition(" ")
    stat[key] = to_int(val)
anon = stat.get("anon")
file_cache = stat.get("file")
pids_max = to_int(cgroup("pids.max"))
pids_current = to_int(cgroup("pids.current"))
cpu_max = cgroup("cpu.max")
load1, load5, load15 = (read("/proc/loadavg", "0 0 0").split() + ["0", "0", "0"])[:3]
psi = {}
for name in ("memory.pressure", "cpu.pressure", "io.pressure"):
    for line in (cgroup(name) or "").splitlines():
        kind, _, rest = line.partition(" ")
        fields = dict(item.split("=") for item in rest.split() if "=" in item)
        psi[name.split(".")[0]] = {"kind": kind, **fields}

def pid_alive(pid):
    try:
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False
    except PermissionError:
        return True

def proc_entries():
    for name in os.listdir("/proc"):
        if not name.isdigit():
            continue
        pid = int(name)
        comm = state = ""
        try:
            comm = open(f"/proc/{name}/comm", encoding="utf-8", errors="replace").read().strip()
        except OSError:
            pass
        try:
            raw = open(f"/proc/{name}/stat", encoding="utf-8", errors="replace").read()
            close = raw.rfind(")")
            if close >= 0:
                state = raw[close + 2:].split()[0]
        except OSError:
            pass
        yield pid, comm, state

chrome = []
zombies = []
for pid, comm, state in proc_entries():
    low = comm.lower()
    if "chrome" in low or "chromium" in low:
        own = False
        try:
            if workdir.encode() in open(f"/proc/{pid}/cmdline", "rb").read():
                own = True
        except OSError:
            pass
        chrome.append({"pid": pid, "comm": comm, "own": own})
    if state == "Z":
        zombies.append({"pid": pid, "comm": comm})
chrome_own = [c for c in chrome if c["own"]]

live_alive = pid_alive(558)
headroom = None
headroom_ok = False
if mem_max and mem_current is not None:
    reclaimable = file_cache or 0
    headroom = max(0, mem_max - mem_current) + reclaimable
    headroom_ok = headroom >= 1500 * 1024 * 1024

bin_info = {"path": binary, "exists": os.path.isfile(binary), "executable": os.access(binary, os.X_OK)}
if bin_info["exists"]:
    bin_info["size"] = os.path.getsize(binary)
    digest = hashlib.sha256()
    with open(binary, "rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            digest.update(chunk)
    bin_info["sha256"] = digest.hexdigest()
    try:
        proc = subprocess.run([binary, "--version"], capture_output=True, text=True, timeout=15)
        bin_info["version"] = (proc.stdout or proc.stderr).strip().splitlines()[0] if (proc.stdout or proc.stderr).strip() else None
    except (OSError, subprocess.SubprocessError) as exc:
        bin_info["version"] = f"error: {type(exc).__name__}"

def binary_info(path):
    info = {"path": path, "exists": os.path.isfile(path), "executable": os.access(path, os.X_OK)}
    if not info["exists"]:
        return info
    info["size"] = os.path.getsize(path)
    digest = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            digest.update(chunk)
    info["sha256"] = digest.hexdigest()
    try:
        proc = subprocess.run([path, "--version"], capture_output=True, text=True, timeout=15)
        text = (proc.stdout or proc.stderr).strip()
        info["version"] = text.splitlines()[0] if text else None
    except (OSError, subprocess.SubprocessError) as exc:
        info["version"] = f"error: {type(exc).__name__}"
    return info

def tool_version(cmd):
    path = shutil.which(cmd)
    if not path:
        return None
    try:
        proc = subprocess.run([cmd, "--version"], capture_output=True, text=True, timeout=10)
        return (proc.stdout or proc.stderr).strip().splitlines()[0]
    except (OSError, subprocess.SubprocessError):
        return path

tools = {
    "node": tool_version("node"),
    "python3": tool_version("python3"),
    "bun": shutil.which("bun"),
    "jq": shutil.which("jq"),
    "xvfb_run": shutil.which("xvfb-run"),
    "chrome": os.path.isfile("/tmp/opencode/chrome/chrome-linux64/chrome"),
}

errors = []
if not live_alive and not allow_missing:
    errors.append("live relay pid 558 is not alive (pass --allow-missing-live-relay to override)")
if chrome_own:
    errors.append(f"run-owned Chrome/Chromium processes present: {len(chrome_own)}")
if not bin_info["executable"]:
    errors.append(f"binary not executable: {binary}")

data = {
    "timestamp": time.time(),
    "iso": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    "workdir": workdir,
    "binary": bin_info,
    "relay_binary": binary_info(relay_binary),
    "live_relay": {"pid": 558, "alive": live_alive, "required": not allow_missing},
    "memory": {
        "cgroup_max_bytes": mem_max,
        "cgroup_current_bytes": mem_current,
        "anon_bytes": anon,
        "file_cache_bytes": file_cache,
        "headroom_estimate_bytes": headroom,
        "browser_headroom_ok": headroom_ok,
        "browser_headroom_threshold_bytes": 1500 * 1024 * 1024,
        "pressure": psi.get("memory"),
    },
    "cpu": {"cpu_max": cpu_max, "loadavg": [load1, load5, load15], "pressure": psi.get("cpu")},
    "pids": {"max": pids_max, "current": pids_current},
    "chrome": {"global_count": len(chrome), "own_count": len(chrome_own), "processes": chrome},
    "zombies": {"global_count": len(zombies), "processes": zombies},
    "tools": tools,
    "checks": {
        "live_relay_alive": live_alive or allow_missing,
        "chrome_own_zero": len(chrome_own) == 0,
        "binary_executable": bin_info["executable"],
        "browser_headroom_ok": headroom_ok,
    },
    "errors": errors,
    "ok": not errors,
}
with open(os.path.join(workdir, "preflight.json"), "w", encoding="utf-8") as fh:
    json.dump(data, fh, indent=2, sort_keys=True)
    fh.write("\n")
print(
    "preflight ok=%s mem_max=%s current=%s anon=%s file=%s headroom_est=%s browser_headroom_ok=%s "
    "pids=%s/%s loadavg=%s/%s/%s zombies=%s chrome_global=%s chrome_own=%s pid558=%s binary_sha256=%s"
    % (
        data["ok"], mem_max, mem_current, anon, file_cache, headroom, headroom_ok,
        pids_current, pids_max, load1, load5, load15, len(zombies), len(chrome), len(chrome_own),
        "alive" if live_alive else "dead", bin_info.get("sha256", "missing"),
    )
)
sys.exit(0 if data["ok"] else 1)
PY
}

run_logged preflight "$LOGS/preflight.log" phase_preflight
cat "$LOGS/preflight.log" 2>/dev/null || true
PREFLIGHT_OK="$(python3 -c 'import json,sys; print("1" if json.load(open(sys.argv[1]))["ok"] else "0")' "$WORKDIR/preflight.json" 2>/dev/null || echo 0)"
HEADROOM_OK="$(python3 -c 'import json,sys; print("1" if json.load(open(sys.argv[1]))["memory"]["browser_headroom_ok"] else "0")' "$WORKDIR/preflight.json" 2>/dev/null || echo 0)"
PID558_REQUIRED="$(python3 -c 'import json,sys; print("1" if json.load(open(sys.argv[1]))["live_relay"]["alive"] else "0")' "$WORKDIR/preflight.json" 2>/dev/null || echo 0)"

# --------------------------------------------------------------------------- #
# Phase implementations (delegate to the existing isolated harnesses).
# --------------------------------------------------------------------------- #
phase_relay() {
  local ui_args=()
  [[ -n "$UI_DIST" ]] && ui_args=(--ui-dist "$UI_DIST")
  ROWSER_BIN="$RELAY_BINARY" bash "$REPO_ROOT/stress/local/run-all.sh" \
    --workdir "$WORKDIR/relay" \
    --steps "$RAMP_STEPS" --seconds "$RAMP_SECONDS" --warmup 1 --cooldown 1 \
    --soak-seconds "$SOAK_SECONDS" --soak-rps "$SOAK_RPS" \
    --ws-burst "$WS_BURST" --ws-concurrency "$WS_CONCURRENCY" \
    "${ui_args[@]}"
}

phase_mcp() {
  PYTHONDONTWRITEBYTECODE=1 python3 "$REPO_ROOT/scripts/harness/check_local.py" --binary "$BINARY"
}

phase_adapters() {
  PYTHONDONTWRITEBYTECODE=1 python3 "$REPO_ROOT/scripts/harness/check_adapters_local.py" --binary "$BINARY"
}

phase_timeouts() {
  node "$REPO_ROOT/stress/local/timeouts.mjs" --binary "$BINARY" --workdir "$WORKDIR/timeouts" --timeout-ms "$TIMEOUT_MS"
}

phase_bridge() {
  ( cd "$BRIDGE_DIR" && .venv/bin/python -m pytest tests/test_mobile_browser.py tests/test_mobile.py -q )
}

phase_browser() {
  local chrome="${CHROME_BIN}"
  local ext="${EXT_DIST}"
  mkdir -p "$WORKDIR/browser"
  BROWSE_PERF_CHROME="$chrome" BROWSE_PERF_NO_SANDBOX=1 bun stress/perf/run.ts \
    --sections core,first,tabs,eval --n 5 \
    --bin "$BINARY" --ext "$ext" --chrome "$chrome" --out "$WORKDIR/browser/perf-core"
  BROWSE_PERF_CHROME="$chrome" BROWSE_PERF_NO_SANDBOX=1 bun stress/perf/run.ts \
    --sections scale --scale 1,4,16 --scale-ms 6000 \
    --bin "$BINARY" --ext "$ext" --chrome "$chrome" --out "$WORKDIR/browser/perf-scale"
}

phase_smoke() {
  local edge_args=()
  [[ "$RAILWAY_EDGE" == "1" ]] && edge_args=(--edge-no-transform --allow-panel-root-303)
  python3 "$REPO_ROOT/scripts/deploy/smoke_ui.py" --url "$LIVE_URL" "${edge_args[@]}" \
    --out "$WORKDIR/live-ui/smoke-ui-public.json"
}

phase_functional() {
  python3 "$REPO_ROOT/scripts/deploy/smoke_ui_functional.py" --url "$LIVE_URL" \
    --out "$WORKDIR/live-ui/smoke-functional.json"
}

phase_live_ui() {
  node "$SCRIPT_DIR/live_ui.mjs" --url "$LIVE_URL" --rps "$LIVE_RPS" --seconds "$LIVE_SECONDS" \
    --out "$WORKDIR/live-ui/soak.json"
}

phase_live_api() {
  node "$SCRIPT_DIR/live_api.mjs" --url "$LIVE_URL" --out "$WORKDIR/live-api/live-api.json"
}

# --------------------------------------------------------------------------- #
# Phase selection. If preflight failed, everything after is skipped, not passed.
# --------------------------------------------------------------------------- #
if [[ "$PREFLIGHT_OK" != "1" ]]; then
  for phase in relay mcp adapters bridge timeouts browser remote smoke functional live-ui live-api; do
    have_phase "$phase" && mark_skip "$phase" "preflight failed; see logs/preflight.log" ""
  done
else
  if have_phase relay; then run_logged relay "$LOGS/relay.log" phase_relay; fi
  if have_phase mcp; then run_logged mcp "$LOGS/mcp-check-local.log" phase_mcp; fi
  if have_phase adapters; then run_logged adapters "$LOGS/adapters-check.log" phase_adapters; fi
  if have_phase timeouts; then run_logged timeouts "$LOGS/timeouts.log" phase_timeouts; fi

  if have_phase bridge; then
    if [[ -z "$BRIDGE_DIR" ]]; then
      mark_skip bridge "--bridge-dir not provided (backend lane owns bridge pytest)" ""
    elif [[ ! -x "$BRIDGE_DIR/.venv/bin/python" ]]; then
      mark_fail bridge "missing $BRIDGE_DIR/.venv/bin/python" 0 ""
    else
      run_logged bridge "$LOGS/bridge-pytest.log" phase_bridge
    fi
  fi

  if have_phase browser; then
    if [[ "$BROWSER_PERF" != "1" ]]; then
      mark_skip browser "browser perf not enabled (--browser-perf)" ""
    elif ! command -v bun >/dev/null 2>&1; then
      mark_skip browser "bun absent; node TS fallback unverified (read-browser §4.2 Option B)" ""
    elif [[ ! -x "$CHROME_BIN" ]]; then
      mark_skip browser "no Chrome binary at $CHROME_BIN" ""
    elif [[ ! -f "$EXT_DIST/manifest.json" ]]; then
      mark_skip browser "extension dist missing manifest.json: $EXT_DIST" ""
    elif [[ "$HEADROOM_OK" != "1" ]]; then
      mark_skip browser "browser headroom below 1.5 GiB threshold (see preflight.json memory)" ""
    else
      run_logged browser "$LOGS/browser-perf.log" phase_browser
    fi
  fi

  if have_phase remote; then
    mark_skip remote "agent-driven via tools.browse (R1/R2); run by the orchestrator browser lane, not from this shell" ""
  fi

  if have_phase smoke; then
    if [[ -z "$LIVE_URL" ]]; then mark_skip smoke "no --live-url" ""; else run_logged smoke "$LOGS/smoke.log" phase_smoke; fi
  fi
  if have_phase functional; then
    if [[ -z "$LIVE_URL" ]]; then mark_skip functional "no --live-url" ""; else run_logged functional "$LOGS/smoke-functional.log" phase_functional; fi
  fi
  if have_phase live-ui; then
    if [[ -z "$LIVE_URL" ]]; then mark_skip live-ui "no --live-url" ""; else run_logged live-ui "$LOGS/live-ui.log" phase_live_ui; fi
  fi
  if have_phase live-api; then
    if [[ "$OPERATOR" != "1" ]]; then
      mark_skip live-api "requires --operator" ""
    elif [[ -z "$LIVE_URL" ]]; then
      mark_skip live-api "no --live-url" ""
    elif [[ -z "${ROWSER_PANEL_COOKIE:-}${ROWSER_PANEL_SESSION:-}" ]]; then
      mark_skip live-api "operator cookie env not set (ROWSER_PANEL_COOKIE/ROWSER_PANEL_SESSION; names only)" ""
    else
      run_logged live-api "$LOGS/live-api.log" phase_live_api
    fi
  fi
fi

# --------------------------------------------------------------------------- #
# Final hygiene checks: own processes gone, own Chrome 0, pid 558 still alive,
# relay port from the relay evidence closed, zombies recorded.
# --------------------------------------------------------------------------- #
phase_final() {
  python3 - "$WORKDIR" "$PID558_REQUIRED" <<'PY'
import json
import os
import socket
import sys

workdir, pid558_required = sys.argv[1], sys.argv[2] == "1"
errors = []

def proc_entries():
    for name in os.listdir("/proc"):
        if not name.isdigit():
            continue
        pid = int(name)
        comm = state = ""
        try:
            comm = open(f"/proc/{name}/comm", encoding="utf-8", errors="replace").read().strip()
        except OSError:
            pass
        try:
            raw = open(f"/proc/{name}/stat", encoding="utf-8", errors="replace").read()
            close = raw.rfind(")")
            if close >= 0:
                state = raw[close + 2:].split()[0]
        except OSError:
            pass
        yield pid, comm, state

def ancestors(pid):
    out = set()
    while pid and pid != 1:
        out.add(pid)
        try:
            raw = open(f"/proc/{pid}/stat", encoding="utf-8", errors="replace").read()
            close = raw.rfind(")")
            pid = int(raw[close + 2:].split()[1])
        except (OSError, IndexError, ValueError):
            break
    return out

mine = ancestors(os.getpid())
own_procs = []
chrome = []
zombies = []
marker = workdir.encode()
for pid, comm, state in proc_entries():
    if pid in mine:
        continue
    referenced = False
    try:
        if marker in open(f"/proc/{pid}/cmdline", "rb").read():
            referenced = True
    except OSError:
        pass
    try:
        if marker in open(f"/proc/{pid}/environ", "rb").read():
            referenced = True
    except OSError:
        pass
    if referenced:
        own_procs.append({"pid": pid, "comm": comm})
    if "chrome" in comm.lower() or "chromium" in comm.lower():
        chrome.append({"pid": pid, "comm": comm})
    if state == "Z":
        zombies.append({"pid": pid, "comm": comm})

try:
    os.kill(558, 0)
    pid558_alive = True
except ProcessLookupError:
    pid558_alive = False
except PermissionError:
    pid558_alive = True

relay_port = None
relay_port_closed = None
version_path = os.path.join(workdir, "relay", "results", "version.json")
if os.path.isfile(version_path):
    try:
        relay_port = json.load(open(version_path)).get("port")
    except (OSError, ValueError):
        relay_port = None
if relay_port:
    sock = socket.socket()
    sock.settimeout(0.3)
    try:
        relay_port_closed = sock.connect_ex(("127.0.0.1", int(relay_port))) != 0
    finally:
        sock.close()

if own_procs:
    errors.append(f"processes still referencing workdir: {len(own_procs)}")
if chrome:
    errors.append(f"Chrome/Chromium processes present at final check: {len(chrome)}")
if pid558_required and not pid558_alive:
    errors.append("live relay pid 558 died during the run")
if relay_port and not relay_port_closed:
    errors.append(f"relay port {relay_port} still open")

data = {
    "workdir": workdir,
    "own_processes": own_procs,
    "chrome_count": len(chrome),
    "chrome_processes": chrome,
    "zombies_count": len(zombies),
    "zombies": zombies,
    "pid_558_alive": pid558_alive,
    "pid_558_required": pid558_required,
    "relay_port": relay_port,
    "relay_port_closed": relay_port_closed,
    "checks": {
        "own_processes_zero": not own_procs,
        "chrome_zero": not chrome,
        "pid_558_alive": pid558_alive or not pid558_required,
        "relay_port_closed_if_started": relay_port_closed if relay_port else True,
    },
    "errors": errors,
    "ok": not errors,
}
with open(os.path.join(workdir, "final-checks.json"), "w", encoding="utf-8") as fh:
    json.dump(data, fh, indent=2, sort_keys=True)
    fh.write("\n")
print("final-checks ok=%s own_processes=%s chrome=%s zombies=%s pid558=%s relay_port=%s closed=%s"
      % (data["ok"], len(own_procs), len(chrome), len(zombies), pid558_alive, relay_port, relay_port_closed))
sys.exit(0 if data["ok"] else 1)
PY
}

run_logged final-checks "$LOGS/final-checks.log" phase_final
cat "$LOGS/final-checks.log" 2>/dev/null || true

# --------------------------------------------------------------------------- #
# Summary (summary.json + summary.md) and exit code.
# --------------------------------------------------------------------------- #
python3 - "$WORKDIR" "$RESULTS" <<'PY'
import json
import os
import sys
import time

workdir, results_path = sys.argv[1], sys.argv[2]
rows = []
with open(results_path, encoding="utf-8") as fh:
    for line in fh:
        parts = line.rstrip("\n").split("\t")
        if len(parts) != 5:
            continue
        rows.append({"id": parts[0], "status": parts[1], "reason": parts[2], "duration_s": int(parts[3] or 0), "evidence": parts[4]})

preflight = {}
if os.path.isfile(os.path.join(workdir, "preflight.json")):
    preflight = json.load(open(os.path.join(workdir, "preflight.json")))
final = {}
if os.path.isfile(os.path.join(workdir, "final-checks.json")):
    final = json.load(open(os.path.join(workdir, "final-checks.json")))

counts = {"pass": 0, "fail": 0, "skip": 0}
for row in rows:
    counts[row["status"]] = counts.get(row["status"], 0) + 1
ok = counts["fail"] == 0 and final.get("ok", True)
summary = {
    "generated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    "workdir": workdir,
    "ok": ok,
    "counts": counts,
    "phases": rows,
    "preflight": {
        "memory": preflight.get("memory"),
        "pids": preflight.get("pids"),
        "loadavg": (preflight.get("cpu") or {}).get("loadavg"),
        "chrome": preflight.get("chrome"),
        "zombies": preflight.get("zombies"),
        "live_relay": preflight.get("live_relay"),
        "binary": preflight.get("binary"),
    },
    "final_checks": final,
}
with open(os.path.join(workdir, "summary.json"), "w", encoding="utf-8") as fh:
    json.dump(summary, fh, indent=2, sort_keys=True)
    fh.write("\n")

lines = [
    "# General stress battery summary",
    "",
    f"- generated: {summary['generated_at']}",
    f"- workdir: `{workdir}`",
    f"- verdict: **{'PASS' if ok else 'FAIL'}** (pass {counts['pass']} · fail {counts['fail']} · skip {counts['skip']})",
    "",
    "| phase | status | duration_s | reason / evidence |",
    "|---|---|---|---|",
]
for row in rows:
    detail = row["reason"] or row["evidence"] or ""
    lines.append(f"| {row['id']} | {row['status']} | {row['duration_s']} | {detail} |")
mem = preflight.get("memory") or {}
lines += [
    "",
    "## Host context (preflight)",
    f"- cgroup memory: max {mem.get('cgroup_max_bytes')} B · current {mem.get('cgroup_current_bytes')} B · anon {mem.get('anon_bytes')} B · file cache {mem.get('file_cache_bytes')} B",
    f"- headroom estimate: {mem.get('headroom_estimate_bytes')} B · browser_headroom_ok: {mem.get('browser_headroom_ok')}",
    f"- pids: {(preflight.get('pids') or {}).get('current')}/{(preflight.get('pids') or {}).get('max')} · loadavg: {(preflight.get('cpu') or {}).get('loadavg')}",
    f"- chrome global/own: {(preflight.get('chrome') or {}).get('global_count')}/{(preflight.get('chrome') or {}).get('own_count')} · zombies: {(preflight.get('zombies') or {}).get('global_count')}",
    f"- live relay pid 558: {(preflight.get('live_relay') or {}).get('alive')}",
    "",
    "Shared-host memory/load is recorded as context, not controlled: this is local drill evidence, not M3 or a product-latency claim.",
]
with open(os.path.join(workdir, "summary.md"), "w", encoding="utf-8") as fh:
    fh.write("\n".join(lines) + "\n")
print("\n".join(lines))
sys.exit(0 if ok else 1)
PY

echo "battery: evidence at $WORKDIR (summary.json, summary.md)"
exit "$FAILED"
