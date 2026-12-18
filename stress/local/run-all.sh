#!/usr/bin/env bash
# Local isolated stress drill for Rowser relay /ui/ (Frente 2 execution lane).
# Never touches live relay :19988 / pid 558, never uses sudo/systemctl/iptables/browser/secrets.
# Usage: ROWSER_BIN=/path/to/rowser bash stress/local/run-all.sh [options]
set -euo pipefail
umask 077

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

usage() {
  cat <<'EOF'
Usage: ROWSER_BIN=<built rowser> bash stress/local/run-all.sh [options]

Options:
  --workdir <dir>          new/empty temp root under /tmp/opencode/ (default /tmp/opencode/f13-e6-results)
  --port <n>               isolated loopback port (default: free ephemeral; 19988 always refused)
  --steps <list>           ramp concurrency steps (default 1,4,8,16)
  --seconds <n>            seconds per ramp step (default 3)
  --warmup <n>             ramp warmup seconds (default 1)
  --cooldown <n>           ramp cooldown seconds (default 1)
  --soak-seconds <n>       soak duration seconds (default 30; supports 600/3600)
  --soak-rps <n>           soak target requests/second (default 100)
  --ws-burst <n>           ws-burst total operations (default 100)
  --ws-concurrency <n>     ws-burst concurrent sockets (default 16)
  --ui-dist <dir>          optional built ui-dist dir for byte-match smoke checks
  -h, --help               show this help

Isolation: env -i for relay, temp OPENCODE_BROWSER_HOME/HOME/XDG under --workdir,
relay stopped by SIGTERM only as its own process group, final checks assert
pid 558 alive, Chrome 0, zombies 0, relay gone, port closed, expected temp files only.
EOF
}

WORKDIR="/tmp/opencode/f13-e6-results"
PORT=""
STEPS="1,4,8,16"
STEP_SECONDS="3"
WARMUP="1"
COOLDOWN="1"
SOAK_SECONDS="30"
SOAK_RPS="100"
WS_BURST="100"
WS_CONCURRENCY="16"
UI_DIST=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --workdir) WORKDIR="${2:?--workdir requires a value}"; shift 2 ;;
    --port) PORT="${2:?--port requires a value}"; shift 2 ;;
    --steps) STEPS="${2:?--steps requires a value}"; shift 2 ;;
    --seconds) STEP_SECONDS="${2:?--seconds requires a value}"; shift 2 ;;
    --warmup) WARMUP="${2:?--warmup requires a value}"; shift 2 ;;
    --cooldown) COOLDOWN="${2:?--cooldown requires a value}"; shift 2 ;;
    --soak-seconds) SOAK_SECONDS="${2:?--soak-seconds requires a value}"; shift 2 ;;
    --soak-rps) SOAK_RPS="${2:?--soak-rps requires a value}"; shift 2 ;;
    --ws-burst) WS_BURST="${2:?--ws-burst requires a value}"; shift 2 ;;
    --ws-concurrency) WS_CONCURRENCY="${2:?--ws-concurrency requires a value}"; shift 2 ;;
    --ui-dist) UI_DIST="${2:?--ui-dist requires a value}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "ERROR: unknown argument: $1" >&2; usage >&2; exit 2 ;;
  esac
done

echo_refuse() { echo "REFUSE: $*" >&2; exit 2; }

# ---- Fail-closed isolation preflight ----
if [[ -z "${ROWSER_BIN:-}" ]]; then
  echo_refuse "ROWSER_BIN is required (path to an existing built rowser binary)"
fi
if [[ ! -f "$ROWSER_BIN" || ! -x "$ROWSER_BIN" ]]; then
  echo_refuse "ROWSER_BIN is not an executable file: $ROWSER_BIN"
fi
ROWSER_BIN="$(readlink -f "$ROWSER_BIN")"
if [[ -z "$ROWSER_BIN" || ! -x "$ROWSER_BIN" ]]; then
  echo_refuse "cannot resolve ROWSER_BIN"
fi

for tool in node python3 readlink setsid ps; do
  command -v "$tool" >/dev/null 2>&1 || { echo "ERROR: missing tool $tool" >&2; exit 2; }
done

WORKDIR="$(readlink -fm "$WORKDIR")"
case "$WORKDIR" in
  /tmp/opencode/?*) ;;
  *) echo_refuse "--workdir must resolve under /tmp/opencode/ (got $WORKDIR)" ;;
esac
if [[ "$WORKDIR" == "/tmp/opencode" ]]; then
  echo_refuse "--workdir must be a subdirectory of /tmp/opencode"
fi
if [[ -e "$WORKDIR" ]]; then
  if [[ ! -d "$WORKDIR" ]]; then
    echo_refuse "--workdir exists and is not a directory: $WORKDIR"
  fi
  if [[ -n "$(ls -A "$WORKDIR" 2>/dev/null)" ]]; then
    echo_refuse "--workdir must be new or empty: $WORKDIR"
  fi
fi

if [[ -n "$UI_DIST" ]]; then
  UI_DIST="$(readlink -fm "$UI_DIST")"
  [[ -f "$UI_DIST/index.html" ]] || echo_refuse "--ui-dist missing index.html: $UI_DIST"
else
  if [[ -f "$REPO_ROOT/rust/crates/browse-relay/ui-dist/index.html" ]]; then
    UI_DIST="$REPO_ROOT/rust/crates/browse-relay/ui-dist"
  fi
fi

if [[ -z "$PORT" ]]; then
  PORT="$(python3 - <<'PY'
import socket
s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
s.bind(("127.0.0.1", 0))
print(s.getsockname()[1])
s.close()
PY
)"
fi
[[ "$PORT" =~ ^[0-9]+$ ]] || echo_refuse "--port must be an integer: $PORT"
if [[ "$PORT" -eq 19988 ]]; then
  echo_refuse "port 19988 is the live relay; use an ephemeral loopback port"
fi
if [[ "$PORT" -lt 1 || "$PORT" -gt 65535 ]]; then
  echo_refuse "invalid port: $PORT"
fi

HOME_DIR="$WORKDIR/home"
FAKE_HOME="$WORKDIR/fakehome"
XDG_DIR="$WORKDIR/xdg"
LOGS="$WORKDIR/logs"
RESULTS="$WORKDIR/results"
TMP_DIR="$WORKDIR/tmp"
mkdir -p "$HOME_DIR" "$FAKE_HOME" "$XDG_DIR/config" "$XDG_DIR/data" "$XDG_DIR/state" "$XDG_DIR/cache" "$LOGS" "$RESULTS" "$TMP_DIR"
chmod 700 "$WORKDIR" "$HOME_DIR" "$FAKE_HOME"

START_EPOCH="$(date +%s)"

python3 - "$PORT" "$WORKDIR" "$LOGS/preflight.json" "$HOME_DIR" <<'PY'
import json, os, socket, sys, time

port = int(sys.argv[1])
workdir = sys.argv[2]
out = sys.argv[3]
home = sys.argv[4]
errors = []

if port == 19988:
    errors.append("forbidden port 19988")
if not (1 <= port <= 65535):
    errors.append(f"invalid port {port}")

sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
try:
    sock.bind(("127.0.0.1", port))
    port_free = True
except OSError as exc:
    port_free = False
    errors.append(f"port {port} is not free: {exc}")
finally:
    sock.close()

# Live relay pid 558 must be alive before the drill and is never touched.
try:
    os.kill(558, 0)
    pid_558_alive = True
except ProcessLookupError:
    pid_558_alive = False
except PermissionError:
    pid_558_alive = True
if not pid_558_alive:
    errors.append("live relay pid 558 is not alive")

def run_owned_markers(pid):
    fake_home = os.path.join(workdir, "fakehome")
    markers = {
        f"HOME={fake_home}".encode(),
        f"OPENCODE_BROWSER_HOME={home}".encode(),
    }
    try:
        entries = open(f"/proc/{pid}/environ", "rb").read().split(b"\0")
        if any(entry in entries for entry in markers):
            return True
    except OSError:
        pass
    try:
        cmdline = open(f"/proc/{pid}/cmdline", "rb").read()
        if workdir.encode() in cmdline:
            return True
    except OSError:
        pass
    return False

def proc_entries():
    for name in os.listdir("/proc"):
        if not name.isdigit():
            continue
        pid = int(name)
        comm = ""
        state = ""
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
chrome_own = []
zombies = []
for pid, comm, state in proc_entries():
    low = comm.lower()
    if "chrome" in low or "chromium" in low:
        entry = {"pid": pid, "comm": comm}
        chrome.append(entry)
        if run_owned_markers(pid):
            chrome_own.append(entry)
    if state == "Z":
        zombies.append({"pid": pid, "comm": comm})

# Own Chrome must be zero. External Chrome from concurrent swarm lanes is recorded as host
# context (not a failure of this no-browser lane), but never treated as ours.
if chrome_own:
    errors.append(f"run-owned Chrome/Chromium processes present before run: {len(chrome_own)}")
if zombies:
    errors.append(f"zombies present before run: {len(zombies)}")

if not home.startswith("/tmp/opencode/"):
    errors.append("temp home is not under /tmp/opencode/")

data = {
    "timestamp": time.time(),
    "iso": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    "port": port,
    "workdir": workdir,
    "port_free": port_free,
    "pid_558_alive": pid_558_alive,
    "chrome_count": len(chrome),
    "chrome_own_count": len(chrome_own),
    "chrome_global_count": len(chrome),
    "zombies_count": len(zombies),
    "config_dir_exists": os.path.isdir("/config"),
    "checks": {
        "port_not_live_19988": port != 19988,
        "port_free": port_free,
        "pid_558_alive": pid_558_alive,
        "chrome_own_zero": len(chrome_own) == 0,
        "zombies_zero": len(zombies) == 0,
    },
    "ok": not errors,
    "errors": errors,
}
with open(out, "w", encoding="utf-8") as fh:
    json.dump(data, fh, indent=2)
    fh.write("\n")
if errors:
    for err in errors:
        print(f"preflight: {err}", file=sys.stderr)
    sys.exit(1)
print(json.dumps({"ok": True, "port": port, "pid_558_alive": pid_558_alive, "chrome_own": 0, "chrome_global": len(chrome), "zombies": 0}))
PY

# ---- Relay lifecycle helpers (own pid/PGID only) ----
RELAY_PID=""
RELAY_STARTTIME=""

proc_starttime() {
  python3 - "$1" <<'PY'
import sys
try:
    raw = open(f"/proc/{sys.argv[1]}/stat", encoding="utf-8", errors="replace").read()
    close = raw.rfind(")")
    print(raw[close + 2:].split()[19])
except Exception:
    print("")
PY
}

cleanup() {
  local status=$?
  trap - EXIT INT TERM
  if [[ -n "${RELAY_PID:-}" && "$RELAY_PID" != "558" ]]; then
    local current=""
    current="$(proc_starttime "$RELAY_PID" || true)"
    if [[ -n "$current" && "$current" == "${RELAY_STARTTIME:-}" ]]; then
      local pgid=""
      pgid="$(ps -o pgid= -p "$RELAY_PID" 2>/dev/null | tr -d ' ' || true)"
      if [[ "$pgid" == "$RELAY_PID" ]]; then
        kill -TERM -- "-$RELAY_PID" 2>/dev/null || true
      else
        kill -TERM "$RELAY_PID" 2>/dev/null || true
      fi
      for _ in $(seq 1 100); do
        current="$(proc_starttime "$RELAY_PID" || true)"
        [[ "$current" != "${RELAY_STARTTIME:-}" ]] && break
        sleep 0.1
      done
      current="$(proc_starttime "$RELAY_PID" || true)"
      if [[ -n "$current" && "$current" == "${RELAY_STARTTIME:-}" ]]; then
        if [[ "$pgid" == "$RELAY_PID" ]]; then
          kill -KILL -- "-$RELAY_PID" 2>/dev/null || true
        else
          kill -KILL "$RELAY_PID" 2>/dev/null || true
        fi
      fi
    fi
  fi
  # Own relay is gone (or already was); verify the isolated port refuses connections.
  if [[ -n "${PORT:-}" && "$PORT" != "19988" ]]; then
    local port_ok=0
    for _ in $(seq 1 30); do
      if python3 - "$PORT" <<'PY'
import socket, sys
s = socket.socket()
s.settimeout(0.2)
try:
    rc = s.connect_ex(("127.0.0.1", int(sys.argv[1])))
finally:
    s.close()
sys.exit(0 if rc != 0 else 1)
PY
      then
        port_ok=1
        break
      fi
      sleep 0.1
    done
    if [[ "$port_ok" -ne 1 ]]; then
      echo "WARN: isolated port $PORT still open after cleanup" >&2
    fi
  fi
  exit "$status"
}
trap cleanup EXIT INT TERM

wait_version() {
  python3 - "$PORT" "$RELAY_PID" "$RESULTS/version.json" <<'PY'
import http.client, json, os, sys, time
port = int(sys.argv[1])
pid = int(sys.argv[2])
out = sys.argv[3]
deadline = time.time() + 15.0
while time.time() < deadline:
    if not os.path.exists(f"/proc/{pid}"):
        print("isolated relay exited before becoming ready", file=sys.stderr)
        sys.exit(1)
    try:
        conn = http.client.HTTPConnection("127.0.0.1", port, timeout=0.5)
        conn.request("GET", "/version", headers={"Host": f"127.0.0.1:{port}"})
        resp = conn.getresponse()
        body = resp.read()
        conn.close()
        if resp.status == 200:
            data = json.loads(body)
            if data.get("pid") != pid:
                print(f"/version pid {data.get('pid')} != spawned pid {pid}", file=sys.stderr)
                sys.exit(2)
            if data.get("pid") == 558:
                print("refusing live pid 558", file=sys.stderr)
                sys.exit(2)
            with open(out, "w", encoding="utf-8") as fh:
                json.dump(data, fh, indent=2)
                fh.write("\n")
            print(json.dumps({"pid": data.get("pid"), "version": data.get("version"), "runtime": data.get("runtime")}))
            sys.exit(0)
    except Exception:
        pass
    time.sleep(0.1)
print("timeout waiting for isolated relay /version", file=sys.stderr)
sys.exit(1)
PY
}

echo "== preflight ok: workdir=$WORKDIR port=$PORT pid558=alive chrome_own=0 zombies=0 =="

# ---- Start isolated relay (env -i; own session/process group) ----
env -i \
  PATH=/usr/local/bin:/usr/bin:/bin \
  HOME="$FAKE_HOME" \
  TMPDIR="$TMP_DIR" \
  LANG=C \
  XDG_CONFIG_HOME="$XDG_DIR/config" \
  XDG_DATA_HOME="$XDG_DIR/data" \
  XDG_STATE_HOME="$XDG_DIR/state" \
  XDG_CACHE_HOME="$XDG_DIR/cache" \
  OPENCODE_BROWSER_HOME="$HOME_DIR" \
  OPENCODE_BROWSER_PORT="$PORT" \
  OPENCODE_BROWSER_AUTO_UPDATE=off \
  OPENCODE_BROWSER_UPDATE_CHECK=0 \
  OPENCODE_BROWSER_AUTOSTART=0 \
  OPENCODE_BROWSER_FIREFOX_DISCOVERY=0 \
  setsid "$ROWSER_BIN" serve \
  >"$LOGS/relay-stdout.log" 2>"$LOGS/relay-stderr.log" &
RELAY_PID=$!
if [[ "$RELAY_PID" -le 1 || "$RELAY_PID" -eq 558 ]]; then
  echo "ERROR: refusing relay pid $RELAY_PID" >&2
  exit 1
fi
RELAY_STARTTIME="$(proc_starttime "$RELAY_PID")"
if [[ -z "$RELAY_STARTTIME" ]]; then
  echo "ERROR: isolated relay exited immediately; see $LOGS/relay-stderr.log" >&2
  tail -n 20 "$LOGS/relay-stderr.log" >&2 || true
  exit 1
fi
if ! wait_version; then
  echo "ERROR: isolated relay did not become ready; see $LOGS/relay-stderr.log" >&2
  tail -n 20 "$LOGS/relay-stderr.log" >&2 || true
  exit 1
fi

# ---- Phases ----
echo "[1/4] smoke_ui.py"
SMOKE_ARGS=(--port "$PORT" --pid "$RELAY_PID" --out "$RESULTS/smoke.json")
if [[ -n "$UI_DIST" ]]; then
  SMOKE_ARGS+=(--ui-dist "$UI_DIST")
fi
if ! PYTHONDONTWRITEBYTECODE=1 python3 "$SCRIPT_DIR/smoke_ui.py" "${SMOKE_ARGS[@]}" >"$LOGS/smoke.log" 2>&1; then
  echo "ERROR: smoke_ui.py failed" >&2
  tail -n 40 "$LOGS/smoke.log" >&2 || true
  exit 1
fi
tail -n 1 "$LOGS/smoke.log"

echo "[2/4] ramp.mjs steps=$STEPS x ${STEP_SECONDS}s warmup=${WARMUP}s cooldown=${COOLDOWN}s"
if ! node "$SCRIPT_DIR/ramp.mjs" \
  --port "$PORT" --pid "$RELAY_PID" \
  --steps "$STEPS" --seconds "$STEP_SECONDS" --warmup "$WARMUP" --cooldown "$COOLDOWN" \
  --state-dir "$HOME_DIR" --out "$RESULTS/ramp.json" >"$LOGS/ramp.log" 2>&1; then
  echo "ERROR: ramp.mjs failed" >&2
  tail -n 40 "$LOGS/ramp.log" >&2 || true
  exit 1
fi
tail -n 1 "$LOGS/ramp.log"

echo "[3/4] ws-burst.mjs burst=$WS_BURST concurrency=$WS_CONCURRENCY"
if ! node "$SCRIPT_DIR/ws-burst.mjs" \
  --port "$PORT" --pid "$RELAY_PID" \
  --burst "$WS_BURST" --concurrency "$WS_CONCURRENCY" \
  --state-dir "$HOME_DIR" --out "$RESULTS/ws-burst.json" >"$LOGS/ws-burst.log" 2>&1; then
  echo "ERROR: ws-burst.mjs failed" >&2
  tail -n 40 "$LOGS/ws-burst.log" >&2 || true
  exit 1
fi
tail -n 1 "$LOGS/ws-burst.log"

echo "[4/4] soak.mjs duration=${SOAK_SECONDS}s rps=$SOAK_RPS (clean SIGTERM stop)"
if ! node "$SCRIPT_DIR/soak.mjs" \
  --port "$PORT" --pid "$RELAY_PID" \
  --duration "$SOAK_SECONDS" --rps "$SOAK_RPS" \
  --state-dir "$HOME_DIR" --out "$RESULTS/soak.json" >"$LOGS/soak.log" 2>&1; then
  echo "ERROR: soak.mjs failed" >&2
  tail -n 40 "$LOGS/soak.log" >&2 || true
  exit 1
fi
tail -n 1 "$LOGS/soak.log"
wait "$RELAY_PID" 2>/dev/null || true

END_EPOCH="$(date +%s)"
TOTAL_SECONDS="$((END_EPOCH - START_EPOCH))"

# ---- Final checks + summary (JSON + text) ----
if ! python3 - "$PORT" "$RELAY_PID" "$WORKDIR" "$LOGS/preflight.json" "$ROWSER_BIN" "$UI_DIST" "$TOTAL_SECONDS" <<'PY'
import fnmatch, json, os, socket, stat, sys, time

port = int(sys.argv[1])
relay_pid = int(sys.argv[2])
workdir = sys.argv[3]
preflight_path = sys.argv[4]
browser_bin = sys.argv[5]
ui_dist = sys.argv[6] or None
total_seconds = int(sys.argv[7])

errors = []

with open(preflight_path, encoding="utf-8") as fh:
    preflight = json.load(fh)

def load_result(name):
    path = os.path.join(workdir, "results", name)
    if not os.path.isfile(path):
        errors.append(f"missing result {name}")
        return None
    with open(path, encoding="utf-8") as fh:
        return json.load(fh)

smoke = load_result("smoke.json")
ramp = load_result("ramp.json")
ws = load_result("ws-burst.json")
soak = load_result("soak.json")

def run_owned_markers(pid):
    fake_home = os.path.join(workdir, "fakehome")
    run_home = os.path.join(workdir, "home")
    markers = {
        f"HOME={fake_home}".encode(),
        f"OPENCODE_BROWSER_HOME={run_home}".encode(),
    }
    try:
        entries = open(f"/proc/{pid}/environ", "rb").read().split(b"\0")
        if any(entry in entries for entry in markers):
            return True
    except OSError:
        pass
    try:
        cmdline = open(f"/proc/{pid}/cmdline", "rb").read()
        if workdir.encode() in cmdline:
            return True
    except OSError:
        pass
    return False

def proc_scan():
    chrome = []
    chrome_own = []
    zombies = []
    for name in os.listdir("/proc"):
        if not name.isdigit():
            continue
        pid = int(name)
        comm = ""
        state = ""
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
        low = comm.lower()
        if "chrome" in low or "chromium" in low:
            entry = {"pid": pid, "comm": comm}
            chrome.append(entry)
            if run_owned_markers(pid):
                chrome_own.append(entry)
        if state == "Z":
            zombies.append({"pid": pid, "comm": comm})
    return chrome, chrome_own, zombies

# Live relay pid 558 must be alive before the drill and is never touched.
try:
    os.kill(558, 0)
    pid_558_alive = True
except ProcessLookupError:
    pid_558_alive = False
except PermissionError:
    pid_558_alive = True

chrome, chrome_own, zombies = proc_scan()

# No process left carrying this run's isolated HOME/OPENCODE_BROWSER_HOME markers.
marker_home = f"OPENCODE_BROWSER_HOME={os.path.join(workdir, 'home')}".encode()
marker_fake = f"HOME={os.path.join(workdir, 'fakehome')}".encode()
leftovers = []
for name in os.listdir("/proc"):
    if not name.isdigit():
        continue
    pid = int(name)
    if pid == os.getpid():
        continue
    try:
        raw = open(f"/proc/{name}/environ", "rb").read()
    except OSError:
        continue
    entries = raw.split(b"\0")
    if marker_home in entries or marker_fake in entries:
        leftovers.append(pid)

home = os.path.join(workdir, "home")
expected_dirs = {"logs", "relays", f"relays/{port}"}
expected_files = {
    "relay-token",
    "logs/relay.log",
    f"relays/{port}/last-port.json",
    f"relays/{port}/tabs.json",
}
found_dirs = set()
found_files = set()
for root, dirs, files in os.walk(home):
    rel_root = os.path.relpath(root, home)
    for d in dirs:
        rel = os.path.normpath(os.path.join(rel_root, d))
        found_dirs.add(rel)
    for f in files:
        rel = os.path.normpath(os.path.join(rel_root, f))
        found_files.add(rel)

fake_entries = []
for root, dirs, files in os.walk(os.path.join(workdir, "fakehome")):
    rel_root = os.path.relpath(root, os.path.join(workdir, "fakehome"))
    for d in dirs:
        fake_entries.append(os.path.normpath(os.path.join(rel_root, d)))
    for f in files:
        fake_entries.append(os.path.normpath(os.path.join(rel_root, f)))

expected_home_ok = (
    found_dirs <= expected_dirs
    and found_files <= expected_files
    and {"relay-token", "logs/relay.log"} <= found_files
)
unexpected_home = sorted((found_dirs - expected_dirs) | (found_files - expected_files))

relay_token_mode = None
token_path = os.path.join(home, "relay-token")
if os.path.isfile(token_path):
    relay_token_mode = oct(stat.S_IMODE(os.stat(token_path).st_mode))

port_closed = True
try:
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.settimeout(1.0)
    result = s.connect_ex(("127.0.0.1", port))
    s.close()
    if result == 0:
        port_closed = False
except OSError:
    port_closed = True

relay_gone = not os.path.exists(f"/proc/{relay_pid}")

final_checks = {
    "pid_558_alive": bool(pid_558_alive),
    "chrome_own_zero": len(chrome_own) == 0,
    "chrome_global_zero": len(chrome) == 0,
    "zombies_zero": len(zombies) == 0,
    "relay_gone": bool(relay_gone),
    "port_closed": bool(port_closed),
    "no_leftover_run_processes": len(leftovers) == 0,
    "home_expected_files_only": bool(expected_home_ok),
    "fakehome_empty": len(fake_entries) == 0,
    "relay_token_mode_600": relay_token_mode == "0o600",
    "config_dir_unchanged": os.path.isdir("/config") == bool(preflight.get("config_dir_exists")),
}
if errors:
    final_checks["results_present"] = False
# chrome_global_zero is reported for context; a concurrent swarm lane's headless Chrome
# must not fail this lane. Own-run/run-owned Chrome 0 is mandatory.
mandatory_final = {k: v for k, v in final_checks.items() if k != "chrome_global_zero"}
ok = bool(smoke and smoke.get("ok") and ramp and ramp.get("ok") and ws and ws.get("ok") and soak and soak.get("ok") and all(mandatory_final.values()))

def pick_phase(result, keys):
    if not isinstance(result, dict):
        return None
    out = {}
    for key in keys:
        cur = result
        found = True
        for part in key.split("."):
            if isinstance(cur, dict) and part in cur:
                cur = cur[part]
            else:
                found = False
                break
        if found:
            out[key] = cur
    return out

ramp_steps = []
if isinstance(ramp, dict):
    for step in ramp.get("steps", []):
        metrics = (step.get("proc") or {}).get("metrics") or {}
        ramp_steps.append({
            "concurrency": step.get("concurrency"),
            "requests": step.get("requests"),
            "rps": step.get("rps"),
            "p50_ms": step.get("p50_ms"),
            "p95_ms": step.get("p95_ms"),
            "p99_ms": step.get("p99_ms"),
            "max_ms": step.get("max_ms"),
            "mean_ms": step.get("mean_ms"),
            "errors": step.get("errors"),
            "mismatches": step.get("mismatches"),
            "timeouts": step.get("timeouts"),
            "proc": {
                "rss_kb": metrics.get("rss_kb"),
                "pss_kb": metrics.get("pss_kb"),
                "fds": metrics.get("fds"),
                "threads": metrics.get("threads"),
                "pids_count": metrics.get("pids_count"),
            },
        })

summary = {
    "schema": "rowser-stress-local-run-v1",
    "ok": ok,
    "generated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    "workdir": workdir,
    "port": port,
    "relay_pid": relay_pid,
    "browser_bin": browser_bin,
    "ui_dist": ui_dist,
    "total_runtime_s": total_seconds,
    "preflight": preflight,
    "phases": {
        "smoke": pick_phase(smoke, ["ok", "mode", "total", "passed", "failed", "port", "pid", "ui_dist"]),
        "ramp": {
            "ok": ramp.get("ok") if isinstance(ramp, dict) else None,
            "config": ramp.get("config") if isinstance(ramp, dict) else None,
            "totals": ramp.get("totals") if isinstance(ramp, dict) else None,
            "warmup": ramp.get("warmup") if isinstance(ramp, dict) else None,
            "steps": ramp_steps,
            "proc": {
                "baseline": (ramp.get("proc") or {}).get("baseline") if isinstance(ramp, dict) else None,
                "final": (ramp.get("proc") or {}).get("final") if isinstance(ramp, dict) else None,
                "summary": (ramp.get("proc") or {}).get("summary") if isinstance(ramp, dict) else None,
            },
            "host": ramp.get("host") if isinstance(ramp, dict) else None,
            "checks": ramp.get("checks") if isinstance(ramp, dict) else None,
        },
        "ws_burst": pick_phase(
            ws,
            [
                "ok",
                "config",
                "kinds",
                "totals",
                "error_samples",
                "proc",
                "checks",
            ],
        ),
        "soak": {
            "ok": soak.get("ok") if isinstance(soak, dict) else None,
            "config": soak.get("config") if isinstance(soak, dict) else None,
            "workload": soak.get("workload") if isinstance(soak, dict) else None,
            "proc": {
                "baseline": (soak.get("proc") or {}).get("baseline") if isinstance(soak, dict) else None,
                "final": (soak.get("proc") or {}).get("final") if isinstance(soak, dict) else None,
                "summary": (soak.get("proc") or {}).get("summary") if isinstance(soak, dict) else None,
            },
            "flatness": soak.get("flatness") if isinstance(soak, dict) else None,
            "host": soak.get("host") if isinstance(soak, dict) else None,
            "stop": soak.get("stop") if isinstance(soak, dict) else None,
            "checks": soak.get("checks") if isinstance(soak, dict) else None,
        },
    },
    "final_checks": final_checks,
    "final_details": {
        "chrome": chrome,
        "chrome_own": chrome_own,
        "chrome_global_count": len(chrome),
        "chrome_own_count": len(chrome_own),
        "zombies": zombies,
        "leftovers": leftovers,
        "home_dirs": sorted(found_dirs),
        "home_files": sorted(found_files),
        "unexpected_home": unexpected_home,
        "fakehome_entries": sorted(fake_entries),
        "relay_token_mode": relay_token_mode,
        "relay_gone": relay_gone,
        "port_closed": port_closed,
        "loadavg": open("/proc/loadavg").read().strip(),
    },
    "errors": errors,
}

out_json = os.path.join(workdir, "summary.json")
with open(out_json, "w", encoding="utf-8") as fh:
    json.dump(summary, fh, indent=2)
    fh.write("\n")

lines = []
lines.append(f"Rowser local isolated stress drill: {'PASS' if ok else 'FAIL'}")
lines.append(f"workdir={workdir} port={port} relay_pid={relay_pid} runtime={total_seconds}s")
lines.append(f"browser_bin={browser_bin}")
lines.append(f"ui_dist={ui_dist or '(none)'}")
if isinstance(smoke, dict):
    lines.append(
        f"smoke: ok={smoke.get('ok')} mode={smoke.get('mode')} total={smoke.get('total')} "
        f"passed={smoke.get('passed')} failed={smoke.get('failed')}"
    )
if isinstance(ramp, dict):
    lines.append(f"ramp: ok={ramp.get('ok')} steps={ramp_steps}")
if isinstance(ws, dict):
    kinds = ws.get("kinds") or {}
    lines.append(
        "ws-burst: ok=%s totals=%s kinds=%s"
        % (
            ws.get("ok"),
            ws.get("totals"),
            {k: {"ops": v.get("operations"), "statuses": v.get("statuses"), "errors": v.get("errors"), "unexpected": v.get("unexpected")} for k, v in kinds.items()},
        )
    )
if isinstance(soak, dict):
    wk = soak.get("workload") or {}
    stop = soak.get("stop") or {}
    lines.append(
        "soak: ok=%s issued=%s completed=%s rps=%s lat_ms=%s errors=%s flatness=%s stop=%s"
        % (
            soak.get("ok"),
            wk.get("issued"),
            wk.get("completed"),
            wk.get("achieved_rps"),
            wk.get("latencies_ms"),
            wk.get("errors"),
            (soak.get("flatness") or {}).get("ok"),
            {k: stop.get(k) for k in ("exited", "forced_kill", "port_closed", "tree_gone", "zombies_after", "ok")},
        )
    )
lines.append(f"final_checks={final_checks} chrome_own={len(chrome_own)} chrome_global={len(chrome)}")
if errors:
    lines.append(f"errors={errors}")
out_txt = os.path.join(workdir, "summary.txt")
with open(out_txt, "w", encoding="utf-8") as fh:
    fh.write("\n".join(lines) + "\n")
print("\n".join(lines))
sys.exit(0 if ok else 1)
PY
then
  echo "ERROR: final checks or summary failed" >&2
  exit 1
fi
