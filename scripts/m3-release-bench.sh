#!/usr/bin/env bash
# M3 release-mode measurement harness (fail-closed idle-host protocol, Frente 2/3).
#
# Measures the existing 5k-node AX snapshot bench in release mode:
#   cargo test -p browse-relay --test ax_e2e ax_bench_p95_five_thousand_nodes \
#     --release --locked -- --test-threads=1 --nocapture
# from <repo>/rust, per attempt, sequentially, recording host/idle gates before and
# after each attempt and parsing the test's printed p50/p95/max.
#
# This script NEVER closes M3 and NEVER claims p99/CI. PASS is technical evidence
# only; M3 remains OPEN and operator-gated. Diagnostic overrides (--test-cmd,
# --binary) are labeled and are not evidence.
#
# Fail-closed: any hard gate failure aborts non-zero. Any soft (idle) gate failure
# aborts non-zero unless --force-non-idle is given, in which case the run proceeds
# for diagnostics only, labeled INVALID/NON-IDLE, and still exits non-zero.
# Never touches live relay pid 558 / :19988 (checked via /proc only), never reads
# secrets, never edits source/tests.

set -euo pipefail
export LC_ALL=C

SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
ROOT=$(cd -- "$SCRIPT_DIR/.." && pwd -P)
RUST_DIR="$ROOT/rust"

# Put the pinned toolchain on PATH (default env for builds/tests).
PATH="/root/.cargo/bin:$PATH"
export PATH

# ---------------------------------------------------------------------------
# Defaults and CLI
# ---------------------------------------------------------------------------
MODE="run"                 # run | preflight
ATTEMPTS=3
BUDGET_MS=500
OUT_DIR="${M3_OUT:-/tmp/opencode/f13-m3-results}"
FORCE_NON_IDLE=0
TEST_CMD=""
TEST_BIN=""
OUT_EXPLICIT=0

LOADAVG_MAX="${M3_LOADAVG_MAX:-2.0}"
PRESSURE_SOME_MAX="${M3_PRESSURE_SOME_MAX:-1.0}"
MEMORY_FRAC_MAX="${M3_MEMORY_FRAC_MAX:-0.5}"
PIDS_FRAC_MAX="${M3_PIDS_FRAC_MAX:-0.5}"
BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
TARGET_DIR="${CARGO_TARGET_DIR:-/tmp/opencode/f13-m3-target}"
M3_HOME="${M3_HOME:-/tmp/opencode/home-m3-idle}"
ATTEMPT_TIMEOUT="${M3_ATTEMPT_TIMEOUT:-600}"
EXPECT_HEAD="${M3_EXPECT_HEAD:-}"
CHROME_BIN="${M3_CHROME:-/tmp/opencode/chrome/chrome-linux64/chrome}"

PREFLIGHT_JSON=""

die_usage() {
  printf 'error: %s\n' "$*" >&2
  printf 'try: %s --help\n' "$0" >&2
  exit 2
}

usage() {
  cat <<'USAGE'
Usage: scripts/m3-release-bench.sh [--help] [--preflight] [--run] [options]

Fail-closed M3 release-mode measurement harness (5k AX snapshot, n=30, p95 < 500 ms).
M3 stays OPEN/operator-gated; this script never claims a pass from an invalid or
diagnostic run and never reports p99 (the current test emits p50/p95/max only).

Modes:
  --run                Default. Preflight, build test binary (--no-run), re-preflight,
                       then run N sequential release attempts with per-attempt gates.
  --preflight          Run the preflight/idle gates only and exit (0 READY, 3 INVALID).
  --help, -h           Show this help and exit 0.

Options:
  --attempts N         Sequential release attempts, default 3, validated 1..5.
  --budget-ms N        p95 budget in ms, default 500; PASS requires every valid
                       attempt's printed p95 strictly < budget.
  --out DIR            Artifacts dir (default /tmp/opencode/f13-m3-results).
  --force-non-idle     Explicit override of soft idle gates only; emits a warning,
                       labels attempts/result INVALID/NON-IDLE, never counts as PASS,
                       and still exits non-zero.
  --test-cmd CMD       DIAGNOSTIC/STUB ONLY: shell command run instead of cargo test,
                       parsed for ax_bench_p95 output lines. Never M3 evidence.
  --binary PATH        DIAGNOSTIC ONLY: prebuilt ax_e2e test binary run directly as
                       `PATH ax_bench_p95_five_thousand_nodes --exact --test-threads=1
                       --nocapture`. Never M3 evidence.

Environment (overrides):
  CARGO_TARGET_DIR    Isolated target dir (default /tmp/opencode/f13-m3-target;
                       must be absolute and outside the repo).
  CARGO_BUILD_JOBS    Build jobs (default 2).
  M3_LOADAVG_MAX      Idle loadavg 1m/5m threshold (default 2.0).
  M3_PRESSURE_SOME_MAX cgroup cpu.pressure some avg10 threshold (default 1.0).
  M3_MEMORY_FRAC_MAX  memory.current / memory.max max (default 0.5).
  M3_PIDS_FRAC_MAX    pids.current / pids.max max (default 0.5).
  M3_EXPECT_HEAD      Optional expected git HEAD sha (full or short prefix).
  M3_ATTEMPT_TIMEOUT  Per-attempt timeout seconds (default 600; needs `timeout`).
  M3_CHROME           Pinned Chrome binary (default
                      /tmp/opencode/chrome/chrome-linux64/chrome).
  M3_OUT              Default --out when --out is not passed.
  M3_COOLDOWN_SECS    Cooldown between attempts (default 30 cargo / 0 diagnostic).

Hard gates (never overridden): known worktree under /tmp/opencode or the workspace
mirror, expected repo files present, git toplevel matches script root, tracked tree
clean, optional M3_EXPECT_HEAD, safe absolute --out/target paths, chrome/chromium
processes = 0, live relay pid 558 present (via /proc; never contacted), required
tools present.
Soft (idle) gates: loadavg 1m/5m <= M3_LOADAVG_MAX, cpu.pressure some avg10 <
M3_PRESSURE_SOME_MAX, memory.current <= M3_MEMORY_FRAC_MAX * memory.max,
pids.current <= M3_PIDS_FRAC_MAX * pids.max, oom_kill = 0, no other cargo/rustc,
cgroup files readable; per attempt also nr_throttled/throttled_usec deltas = 0,
oom_kill delta = 0, post loadavg/pressure/chrome/relay checks.

Exit codes:
  0  PASS/READY: valid preflight and every requested attempt valid with p95 < budget
     (diagnostic modes report DIAGNOSTIC only, never PASS).
  1  FAIL/OPEN: valid-condition attempt at/above budget, command error, parse failure,
     or incomplete valid measurement after a valid preflight.
  2  Usage/config error.
  3  INVALID/NON-IDLE: hard/soft preflight gate failed, forced non-idle run, or an
     attempt invalidated by environment gates. Fail-closed; never a pass.
USAGE
}

while [ $# -gt 0 ]; do
  arg="$1"
  case "$arg" in
    --help|-h) usage; exit 0 ;;
    --preflight) MODE="preflight"; shift ;;
    --run) MODE="run"; shift ;;
    --force-non-idle) FORCE_NON_IDLE=1; shift ;;
    --attempts) [ $# -ge 2 ] || die_usage "--attempts requires a value"; ATTEMPTS="$2"; shift 2 ;;
    --attempts=*) ATTEMPTS="${arg#*=}"; shift ;;
    --budget-ms) [ $# -ge 2 ] || die_usage "--budget-ms requires a value"; BUDGET_MS="$2"; shift 2 ;;
    --budget-ms=*) BUDGET_MS="${arg#*=}"; shift ;;
    --out) [ $# -ge 2 ] || die_usage "--out requires a value"; OUT_DIR="$2"; OUT_EXPLICIT=1; shift 2 ;;
    --out=*) OUT_DIR="${arg#*=}"; OUT_EXPLICIT=1; shift ;;
    --test-cmd) [ $# -ge 2 ] || die_usage "--test-cmd requires a value"; TEST_CMD="$2"; shift 2 ;;
    --test-cmd=*) TEST_CMD="${arg#*=}"; shift ;;
    --binary) [ $# -ge 2 ] || die_usage "--binary requires a value"; TEST_BIN="$2"; shift 2 ;;
    --binary=*) TEST_BIN="${arg#*=}"; shift ;;
    -*) die_usage "unknown option: $arg" ;;
    *) die_usage "unexpected argument: $arg" ;;
  esac
done

case "$ATTEMPTS" in ''|*[!0-9]*) die_usage "--attempts must be an integer 1..5" ;; esac
[ "$ATTEMPTS" -ge 1 ] && [ "$ATTEMPTS" -le 5 ] || die_usage "--attempts must be 1..5"
case "$BUDGET_MS" in ''|*[!0-9]*) die_usage "--budget-ms must be a positive integer" ;; esac
[ "$BUDGET_MS" -gt 0 ] || die_usage "--budget-ms must be a positive integer"
for numvar in LOADAVG_MAX PRESSURE_SOME_MAX MEMORY_FRAC_MAX PIDS_FRAC_MAX; do
  val="${!numvar}"
  case "$val" in ''|*[!0-9.]*|*.*.*|.*|*.) die_usage "$numvar must be numeric" ;; esac
done
case "$BUILD_JOBS" in ''|*[!0-9]*) die_usage "CARGO_BUILD_JOBS must be a positive integer" ;; esac
[ "$BUILD_JOBS" -ge 1 ] || die_usage "CARGO_BUILD_JOBS must be a positive integer"
case "$ATTEMPT_TIMEOUT" in ''|*[!0-9]*) die_usage "M3_ATTEMPT_TIMEOUT must be a positive integer" ;; esac
[ "$ATTEMPT_TIMEOUT" -ge 1 ] || die_usage "M3_ATTEMPT_TIMEOUT must be a positive integer"
if [ -n "$TEST_CMD" ] && [ -n "$TEST_BIN" ]; then die_usage "--test-cmd and --binary are mutually exclusive"; fi

if [ "$OUT_EXPLICIT" -eq 0 ] && [ -n "${M3_OUT:-}" ]; then :; fi
case "$OUT_DIR" in
  /*) ;;
  *) die_usage "--out must be an absolute path" ;;
esac
case "$OUT_DIR" in
  *[!A-Za-z0-9._/-]*|*..*) die_usage "--out path has unsupported characters or '..'" ;;
esac

DIAGNOSTIC=0
COMMAND_MODE="cargo-test"
if [ -n "$TEST_CMD" ]; then DIAGNOSTIC=1; COMMAND_MODE="test-cmd"; fi
if [ -n "$TEST_BIN" ]; then DIAGNOSTIC=1; COMMAND_MODE="binary"; fi

TARGET_DIR_SAFE=1
case "$TARGET_DIR" in
  /*) ;;
  *) TARGET_DIR_SAFE=0 ;;
esac
case "$TARGET_DIR" in
  *..*|"$ROOT"|"$ROOT"/*) TARGET_DIR_SAFE=0 ;;
esac
M3_HOME_SAFE=1
case "$M3_HOME" in
  /*) ;;
  *) M3_HOME_SAFE=0 ;;
esac
PREFLIGHT_JSON="$OUT_DIR/preflight.json"

# ---------------------------------------------------------------------------
# Small helpers (external tools guarded)
# ---------------------------------------------------------------------------
have() { command -v "$1" >/dev/null 2>&1; }

read_first_line() {
  local f="$1" line=""
  if [ -r "$f" ]; then IFS= read -r line < "$f" || true; fi
  printf '%s' "$line"
}

sanitize_text() {
  local s="${1:-}"
  s=${s//$'\n'/ }
  s=${s//$'\r'/ }
  s=${s//\"/}
  s=${s//\\/}
  printf '%s' "$s"
}

float_or_zero() {
  local v="${1:-}"
  case "$v" in
    ''|*[!0-9.]*|*.*.*|.*|*.) printf '0.0' ;;
    *) printf '%s' "$v" ;;
  esac
}

int_or_minus1() {
  local v="${1:-}"
  case "$v" in ''|*[!0-9-]*) printf '%s' "-1" ;; *) printf '%s' "$v" ;; esac
}

now_utc() { date -u +%Y-%m-%dT%H:%M:%SZ 2>/dev/null || printf 'unknown'; }

num_lt() { awk -v a="$1" -v b="$2" 'BEGIN{exit !((a+0) < (b+0))}'; }
num_le() { awk -v a="$1" -v b="$2" 'BEGIN{exit !((a+0) <= (b+0))}'; }

json_bool() { if [ "$1" -eq 1 ]; then printf 'true'; else printf 'false'; fi; }
json_str() { local s; s=$(sanitize_text "$1"); printf '"%s"' "$s"; }

REQUIRED_MISSING=()
require_tool() {
  have "$1" || REQUIRED_MISSING+=("$1")
}

require_tool awk
require_tool grep
require_tool git
require_tool mkdir
require_tool rm
require_tool cat
require_tool date
require_tool bash
if ! have pgrep && ! have ps; then REQUIRED_MISSING+=("pgrep|ps"); fi
if [ "$DIAGNOSTIC" -eq 0 ]; then require_tool cargo; fi
if [ -n "$TEST_BIN" ]; then
  if [ ! -x "$TEST_BIN" ]; then REQUIRED_MISSING+=("binary-not-executable"); fi
fi

# Cgroup dir (container root; fallback to /proc/self/cgroup path if nested).
CGROUP_DIR="/sys/fs/cgroup"
if [ ! -r "$CGROUP_DIR/cpu.stat" ] && [ -r /proc/self/cgroup ]; then
  rel=$(awk -F: '$1=="0"{print $3; exit}' /proc/self/cgroup 2>/dev/null || true)
  if [ -n "$rel" ] && [ -r "/sys/fs/cgroup${rel}/cpu.stat" ]; then CGROUP_DIR="/sys/fs/cgroup${rel}"; fi
fi

cstat_get() {
  local key="$1" f="$CGROUP_DIR/cpu.stat" k v
  [ -r "$f" ] || { printf '%s' ""; return; }
  while read -r k v; do
    if [ "$k" = "$key" ]; then printf '%s' "$v"; return; fi
  done < "$f"
  printf '%s' ""
}

memevents_get() {
  local key="$1" f="$CGROUP_DIR/memory.events" k v
  [ -r "$f" ] || { printf '%s' ""; return; }
  while read -r k v; do
    if [ "$k" = "$key" ]; then printf '%s' "$v"; return; fi
  done < "$f"
  printf '%s' ""
}

pressure_avg10() {
  local kind="$1" f="$2" k rest tok
  [ -r "$f" ] || { printf '%s' ""; return; }
  while read -r k rest; do
    if [ "$k" = "$kind" ]; then
      for tok in $rest; do
        case "$tok" in avg10=*) printf '%s' "${tok#avg10=}"; return ;; esac
      done
    fi
  done < "$f"
  printf '%s' ""
}

count_proc_name() {
  local name="$1" c=""
  if have pgrep; then
    c=$(pgrep -c -x "$name" 2>/dev/null || true)
    case "$c" in ''|*[!0-9]*) c=0 ;; esac
    printf '%s' "$c"
    return
  fi
  if have ps; then
    local comm total=0
    while read -r comm; do
      if [ "$comm" = "$name" ]; then total=$((total + 1)); fi
    done < <(ps -eo comm= 2>/dev/null || true)
    printf '%s' "$total"
    return
  fi
  printf '%s' "-1"
}

chrome_count() {
  local a b
  a=$(count_proc_name chrome)
  b=$(count_proc_name chromium)
  if [ "$a" -lt 0 ] || [ "$b" -lt 0 ]; then printf '%s' "-1"; else printf '%s' $((a + b)); fi
}

# ---------------------------------------------------------------------------
# Host/cgroup/process snapshot
# ---------------------------------------------------------------------------
collect_snapshot() {
  local prefix="$1" a="" b="" c="" rest=""
  local missing=""
  if [ -r /proc/loadavg ]; then read -r a b c rest < /proc/loadavg || true; fi
  local la1 la5 la15
  la1=$(float_or_zero "$a"); la5=$(float_or_zero "$b"); la15=$(float_or_zero "$c")
  printf -v "${prefix}_UTC" '%s' "$(now_utc)"
  printf -v "${prefix}_LOAD1" '%s' "$la1"
  printf -v "${prefix}_LOAD5" '%s' "$la5"
  printf -v "${prefix}_LOAD15" '%s' "$la15"
  printf -v "${prefix}_CPU_MAX" '%s' "$(read_first_line "$CGROUP_DIR/cpu.max")"
  printf -v "${prefix}_NR_THROTTLED" '%s' "$(int_or_minus1 "$(cstat_get nr_throttled)")"
  printf -v "${prefix}_THROTTLED_USEC" '%s' "$(int_or_minus1 "$(cstat_get throttled_usec)")"
  printf -v "${prefix}_CPU_PRESSURE_SOME" '%s' "$(float_or_zero "$(pressure_avg10 some "$CGROUP_DIR/cpu.pressure")")"
  printf -v "${prefix}_CPU_PRESSURE_FULL" '%s' "$(float_or_zero "$(pressure_avg10 full "$CGROUP_DIR/cpu.pressure")")"
  printf -v "${prefix}_IO_PRESSURE_SOME" '%s' "$(float_or_zero "$(pressure_avg10 some "$CGROUP_DIR/io.pressure")")"
  printf -v "${prefix}_MEM_CURRENT" '%s' "$(int_or_minus1 "$(read_first_line "$CGROUP_DIR/memory.current")")"
  printf -v "${prefix}_MEM_MAX" '%s' "$(int_or_minus1 "$(read_first_line "$CGROUP_DIR/memory.max")")"
  printf -v "${prefix}_OOM_KILL" '%s' "$(int_or_minus1 "$(memevents_get oom_kill)")"
  printf -v "${prefix}_PIDS_CURRENT" '%s' "$(int_or_minus1 "$(read_first_line "$CGROUP_DIR/pids.current")")"
  printf -v "${prefix}_PIDS_MAX" '%s' "$(int_or_minus1 "$(read_first_line "$CGROUP_DIR/pids.max")")"
  printf -v "${prefix}_CHROME_COUNT" '%s' "$(chrome_count)"
  if [ -d /proc/558 ]; then
    printf -v "${prefix}_RELAY_558_ALIVE" '%s' "1"
    printf -v "${prefix}_RELAY_558_COMM" '%s' "$(sanitize_text "$(read_first_line /proc/558/comm)")"
  else
    printf -v "${prefix}_RELAY_558_ALIVE" '%s' "0"
    printf -v "${prefix}_RELAY_558_COMM" '%s' "missing"
  fi
  printf -v "${prefix}_OTHER_CARGO" '%s' "$(count_proc_name cargo)"
  printf -v "${prefix}_OTHER_RUSTC" '%s' "$(count_proc_name rustc)"
  local f
  for f in cpu.max cpu.stat cpu.pressure memory.current memory.max memory.events pids.current pids.max; do
    [ -r "$CGROUP_DIR/$f" ] || missing="${missing:+$missing,}$f"
  done
  if [ -n "$missing" ]; then
    printf -v "${prefix}_CGROUP_OK" '%s' "0"
  else
    printf -v "${prefix}_CGROUP_OK" '%s' "1"
  fi
  printf -v "${prefix}_CGROUP_MISSING" '%s' "$missing"
}

# Worktree metadata.
collect_worktree() {
  WT_OK=1
  local f
  for f in rust/Cargo.toml rust/crates/browse-relay/tests/ax_e2e.rs docs/rowser/CONSOLIDATION.md; do
    [ -f "$ROOT/$f" ] || WT_OK=0
  done
  WT_KNOWN=0
  case "$ROOT" in
    /tmp/opencode/*|/root/home/fefo/personal/rowser|/root/home/fefo/personal/rowser/*) WT_KNOWN=1 ;;
  esac
  WT_HEAD=""
  WT_BRANCH=""
  WT_TOPLEVEL=""
  WT_TRACKED_DIRTY=0
  WT_UNTRACKED=0
  if have git; then
    WT_HEAD=$(git -C "$ROOT" rev-parse HEAD 2>/dev/null || true)
    WT_BRANCH=$(git -C "$ROOT" rev-parse --abbrev-ref HEAD 2>/dev/null || true)
    WT_TOPLEVEL=$(git -C "$ROOT" rev-parse --show-toplevel 2>/dev/null || true)
    local status line
    status=$(git -C "$ROOT" status --porcelain 2>/dev/null || true)
    while IFS= read -r line; do
      [ -n "$line" ] || continue
      case "$line" in
        '?? '*) WT_UNTRACKED=$((WT_UNTRACKED + 1)) ;;
        *) WT_TRACKED_DIRTY=1 ;;
      esac
    done <<< "$status"
  fi
  WT_TOPLVL_OK=0
  if [ -n "$WT_TOPLEVEL" ] && [ "$WT_TOPLEVEL" = "$ROOT" ]; then WT_TOPLVL_OK=1; fi
  WT_EXPECT_OK=1
  if [ -n "$EXPECT_HEAD" ]; then
    case "$WT_HEAD" in "$EXPECT_HEAD"*) ;; *) WT_EXPECT_OK=0 ;; esac
  fi
  CARGO_TOML_SHA="unavailable"
  if have sha256sum && [ -r "$RUST_DIR/Cargo.toml" ]; then
    CARGO_TOML_SHA=$(sha256sum "$RUST_DIR/Cargo.toml" | awk '{print $1}')
  fi
  NPROC=0
  if have nproc; then
    NPROC=$(nproc 2>/dev/null || printf '0')
    case "$NPROC" in ''|*[!0-9]*) NPROC=0 ;; esac
  fi
  RUSTC_VERSION="unavailable"
  if have rustc; then RUSTC_VERSION=$(sanitize_text "$(rustc --version 2>/dev/null || true)"); fi
  CARGO_VERSION="unavailable"
  if have cargo; then CARGO_VERSION=$(sanitize_text "$(cargo --version 2>/dev/null || true)"); fi
  CHROME_VERSION="unavailable"
  if [ -x "$CHROME_BIN" ] && have timeout; then
    CHROME_VERSION=$(sanitize_text "$(timeout 5 "$CHROME_BIN" --version 2>/dev/null || true)")
  fi
}

# Gate evaluation from a snapshot prefix. Sets GATE_* arrays and *_REASONS.
GATE_NAMES=()
GATE_OKS=()
GATE_SOFT=()
GATE_DETAILS=()
SOFT_REASONS=""
HARD_REASONS=""

gate_add() {
  GATE_NAMES+=("$1")
  GATE_OKS+=("$2")
  GATE_SOFT+=("$3")
  GATE_DETAILS+=("$4")
  if [ "$2" -eq 0 ]; then
    if [ "$3" -eq 1 ]; then
      SOFT_REASONS="${SOFT_REASONS:+$SOFT_REASONS,}$1"
    else
      HARD_REASONS="${HARD_REASONS:+$HARD_REASONS,}$1"
    fi
  fi
}

# evaluate_gates PREFIX [skip_worktree_checks]
evaluate_gates() {
  local p="$1"
  local skip_wt="${2:-0}"
  GATE_NAMES=(); GATE_OKS=(); GATE_SOFT=(); GATE_DETAILS=()
  SOFT_REASONS=""; HARD_REASONS=""
  local nv ok v1 v5 cc rc
  local v_names=""

  if [ "$skip_wt" -eq 0 ]; then
    ok=1; [ "$WT_OK" -eq 1 ] || ok=0
    gate_add "expected_files" "$ok" 0 "worktree files present"
    gate_add "worktree_known" "$WT_KNOWN" 0 "root=$ROOT"
    gate_add "git_toplevel_matches" "$WT_TOPLVL_OK" 0 "toplevel=${WT_TOPLEVEL:-none} head=${WT_HEAD:-none} branch=${WT_BRANCH:-none}"
    ok=1; [ "$WT_TRACKED_DIRTY" -eq 0 ] || ok=0
    gate_add "tracked_tree_clean" "$ok" 0 "tracked_dirty=$WT_TRACKED_DIRTY untracked=$WT_UNTRACKED"
    gate_add "expect_head" "$WT_EXPECT_OK" 0 "expected=${EXPECT_HEAD:-unset} actual=${WT_HEAD:-none}"
    ok=1; [ "$TARGET_DIR_SAFE" -eq 1 ] && [ "$M3_HOME_SAFE" -eq 1 ] || ok=0
    gate_add "paths_safe" "$ok" 0 "target=$TARGET_DIR home=$M3_HOME"
    ok=1; [ "${#REQUIRED_MISSING[@]}" -eq 0 ] || ok=0
    gate_add "tools_available" "$ok" 0 "missing=${REQUIRED_MISSING[*]:-none}"
  fi

  local c_chrome="${p}_CHROME_COUNT"
  local c_relay="${p}_RELAY_558_ALIVE"
  local c_oom="${p}_OOM_KILL"
  local c_cgok="${p}_CGROUP_OK"
  local c_cgmiss="${p}_CGROUP_MISSING"
  local c_la1="${p}_LOAD1"
  local c_la5="${p}_LOAD5"
  local c_pr="${p}_CPU_PRESSURE_SOME"
  local c_mc="${p}_MEM_CURRENT"
  local c_mm="${p}_MEM_MAX"
  local c_pc="${p}_PIDS_CURRENT"
  local c_pm="${p}_PIDS_MAX"
  local c_oc="${p}_OTHER_CARGO"
  local c_or="${p}_OTHER_RUSTC"

  ok=1; [ "${!c_chrome}" = "0" ] || ok=0
  gate_add "chrome_processes" "$ok" 0 "count=${!c_chrome} (must be 0)"

  ok="${!c_relay}"
  gate_add "relay_558_alive" "$ok" 0 "pid 558 present via /proc (never contacted)"

  ok=1; [ "${!c_oom}" = "0" ] || ok=0
  gate_add "oom_kill_zero" "$ok" 1 "oom_kill=${!c_oom}"

  ok="${!c_cgok}"
  gate_add "cgroup_available" "$ok" 1 "cgroup=$CGROUP_DIR missing=${!c_cgmiss:-none}"

  v1="${!c_la1}"; v5="${!c_la5}"
  ok=0; num_le "$v1" "$LOADAVG_MAX" && ok=1
  gate_add "loadavg_1m" "$ok" 1 "1m=$v1 max=$LOADAVG_MAX"
  ok=0; num_le "$v5" "$LOADAVG_MAX" && ok=1
  gate_add "loadavg_5m" "$ok" 1 "5m=$v5 max=$LOADAVG_MAX"

  v1="${!c_pr}"
  ok=0; num_lt "$v1" "$PRESSURE_SOME_MAX" && ok=1
  gate_add "cpu_pressure_some_avg10" "$ok" 1 "some.avg10=$v1 limit<$PRESSURE_SOME_MAX"

  ok=0
  if [ "${!c_mc}" != "-1" ] && [ "${!c_mm}" != "-1" ] && [ "${!c_mm}" -gt 0 ] 2>/dev/null; then
    local mem_limit
    mem_limit=$(awk -v m="${!c_mm}" -v f="$MEMORY_FRAC_MAX" 'BEGIN{printf "%.0f", (m+0)*(f+0)}')
    num_le "${!c_mc}" "$mem_limit" && ok=1
  fi
  gate_add "memory_current_under_limit" "$ok" 1 "current=${!c_mc} max=${!c_mm} frac_max=$MEMORY_FRAC_MAX"

  ok=0
  if [ "${!c_pc}" != "-1" ] && [ "${!c_pm}" != "-1" ] && [ "${!c_pm}" -gt 0 ] 2>/dev/null; then
    local pids_limit
    pids_limit=$(awk -v m="${!c_pm}" -v f="$PIDS_FRAC_MAX" 'BEGIN{printf "%.0f", (m+0)*(f+0)}')
    num_le "${!c_pc}" "$pids_limit" && ok=1
  fi
  gate_add "pids_current_under_limit" "$ok" 1 "current=${!c_pc} max=${!c_pm} frac_max=$PIDS_FRAC_MAX"

  cc="${!c_oc}"; rc="${!c_or}"
  ok=1; [ "$cc" = "0" ] && [ "$rc" = "0" ] || ok=0
  gate_add "other_build_processes_zero" "$ok" 1 "cargo=$cc rustc=$rc"
}

write_preflight_txt() {
  local utc="$1" p="$2" verdict="$3"
  local f="$OUT_DIR/preflight.txt"
  local c_la1="${p}_LOAD1" c_la5="${p}_LOAD5" c_la15="${p}_LOAD15"
  local c_nr="${p}_NR_THROTTLED" c_tu="${p}_THROTTLED_USEC"
  local c_ch="${p}_CHROME_COUNT" c_ra="${p}_RELAY_558_ALIVE" c_rc="${p}_RELAY_558_COMM"
  local i
  {
    printf 'M3 preflight (fail-closed)\n'
    printf 'utc=%s verdict=%s\n' "$utc" "$verdict"
    printf 'mode=%s command_mode=%s diagnostic=%s forced_non_idle=%s\n' \
      "$MODE" "$COMMAND_MODE" "$(json_bool "$DIAGNOSTIC")" "$(json_bool "$FORCE_NON_IDLE")"
    printf 'worktree root=%s head=%s branch=%s tracked_dirty=%s untracked=%s known=%s\n' \
      "$ROOT" "${WT_HEAD:-none}" "${WT_BRANCH:-none}" "$WT_TRACKED_DIRTY" "$WT_UNTRACKED" "$WT_KNOWN"
    printf 'nproc=%s loadavg=%s/%s/%s cgroup=%s cpu.max=%s nr_throttled=%s throttled_usec=%s\n' \
      "$NPROC" "${!c_la1}" "${!c_la5}" "${!c_la15}" "$CGROUP_DIR" \
      "$(sanitize_text "$(read_first_line "$CGROUP_DIR/cpu.max")")" "${!c_nr}" "${!c_tu}"
    printf 'chrome_processes=%s relay_558_alive=%s relay_558_comm=%s\n' "${!c_ch}" "${!c_ra}" "${!c_rc}"
    printf 'thresholds loadavg_max=%s pressure_some_avg10_max=%s memory_frac_max=%s pids_frac_max=%s budget_ms=%s\n' \
      "$LOADAVG_MAX" "$PRESSURE_SOME_MAX" "$MEMORY_FRAC_MAX" "$PIDS_FRAC_MAX" "$BUDGET_MS"
    printf 'gates:\n'
    for i in "${!GATE_NAMES[@]}"; do
      if [ "${GATE_SOFT[$i]}" -eq 1 ]; then
        if [ "${GATE_OKS[$i]}" -eq 1 ]; then
          printf '  PASS soft %s: %s\n' "${GATE_NAMES[$i]}" "${GATE_DETAILS[$i]}"
        else
          printf '  FAIL soft %s: %s\n' "${GATE_NAMES[$i]}" "${GATE_DETAILS[$i]}"
        fi
      else
        if [ "${GATE_OKS[$i]}" -eq 1 ]; then
          printf '  PASS hard %s: %s\n' "${GATE_NAMES[$i]}" "${GATE_DETAILS[$i]}"
        else
          printf '  FAIL hard %s: %s\n' "${GATE_NAMES[$i]}" "${GATE_DETAILS[$i]}"
        fi
      fi
    done
    printf 'soft_fail=%s\n' "${SOFT_REASONS:-none}"
    printf 'hard_fail=%s\n' "${HARD_REASONS:-none}"
  } > "$f"
}

write_preflight_json() {
  local utc="$1" p="$2" verdict="$3"
  local i sep="" gates_json=""
  for i in "${!GATE_NAMES[@]}"; do
    gates_json+="${sep}{\"name\":$(json_str "${GATE_NAMES[$i]}"),\"ok\":$(json_bool "${GATE_OKS[$i]}"),\"soft\":$(json_bool "${GATE_SOFT[$i]}"),\"detail\":$(json_str "${GATE_DETAILS[$i]}")}"
    sep=","
  done
  local hard_ok=1; [ -n "$HARD_REASONS" ] && hard_ok=0
  local all_ok=1; [ -n "$HARD_REASONS$SOFT_REASONS" ] && all_ok=0
  local c_utc="${p}_UTC" c_la1="${p}_LOAD1" c_la5="${p}_LOAD5" c_la15="${p}_LOAD15"
  local c_nr="${p}_NR_THROTTLED" c_tu="${p}_THROTTLED_USEC"
  local c_ps="${p}_CPU_PRESSURE_SOME" c_pf="${p}_CPU_PRESSURE_FULL" c_io="${p}_IO_PRESSURE_SOME"
  local c_mc="${p}_MEM_CURRENT" c_mm="${p}_MEM_MAX" c_oom="${p}_OOM_KILL"
  local c_pc="${p}_PIDS_CURRENT" c_pm="${p}_PIDS_MAX"
  local c_ch="${p}_CHROME_COUNT" c_ra="${p}_RELAY_558_ALIVE" c_rc="${p}_RELAY_558_COMM"
  local c_oc="${p}_OTHER_CARGO" c_or="${p}_OTHER_RUSTC"
  cat > "$PREFLIGHT_JSON" <<EOF
{
  "kind": "m3_preflight",
  "utc": $(json_str "${!c_utc}"),
  "mode": $(json_str "$MODE"),
  "command_mode": $(json_str "$COMMAND_MODE"),
  "diagnostic": $(json_bool "$DIAGNOSTIC"),
  "forced_non_idle": $(json_bool "$FORCE_NON_IDLE"),
  "verdict": $(json_str "$verdict"),
  "all_ok": $(json_bool "$all_ok"),
  "hard_ok": $(json_bool "$hard_ok"),
  "soft_fail": $(json_str "${SOFT_REASONS:-none}"),
  "hard_fail": $(json_str "${HARD_REASONS:-none}"),
  "worktree": {
    "root": $(json_str "$ROOT"),
    "head": $(json_str "${WT_HEAD:-}"),
    "branch": $(json_str "${WT_BRANCH:-}"),
    "tracked_dirty": $(json_bool "$WT_TRACKED_DIRTY"),
    "untracked_count": ${WT_UNTRACKED:-0},
    "known_prefix": $(json_bool "$WT_KNOWN"),
    "cargo_toml_sha256": $(json_str "$CARGO_TOML_SHA")
  },
  "host": {
    "nproc": ${NPROC:-0},
    "loadavg_1m": ${!c_la1},
    "loadavg_5m": ${!c_la5},
    "loadavg_15m": ${!c_la15},
    "cgroup_dir": $(json_str "$CGROUP_DIR"),
    "cgroup_cpu_max": $(json_str "$(sanitize_text "$(read_first_line "$CGROUP_DIR/cpu.max")")"),
    "nr_throttled": ${!c_nr},
    "throttled_usec": ${!c_tu},
    "cpu_pressure_some_avg10": ${!c_ps},
    "cpu_pressure_full_avg10": ${!c_pf},
    "io_pressure_some_avg10": ${!c_io},
    "memory_current": ${!c_mc},
    "memory_max": ${!c_mm},
    "oom_kill": ${!c_oom},
    "pids_current": ${!c_pc},
    "pids_max": ${!c_pm},
    "chrome_processes": ${!c_ch},
    "relay_558_alive": $(json_bool "${!c_ra}"),
    "relay_558_comm": $(json_str "${!c_rc}"),
    "other_cargo": ${!c_oc},
    "other_rustc": ${!c_or},
    "rustc": $(json_str "$RUSTC_VERSION"),
    "cargo": $(json_str "$CARGO_VERSION"),
    "chrome_bin": $(json_str "$CHROME_BIN"),
    "chrome_version": $(json_str "$CHROME_VERSION")
  },
  "thresholds": {
    "loadavg_max": ${LOADAVG_MAX},
    "pressure_some_avg10_max": ${PRESSURE_SOME_MAX},
    "memory_frac_max": ${MEMORY_FRAC_MAX},
    "pids_frac_max": ${PIDS_FRAC_MAX},
    "budget_ms": ${BUDGET_MS}
  },
  "gates": [${gates_json}],
  "m3_status": "OPEN (operator-gated)",
  "non_claim": "M3 remains OPEN and operator-gated; preflight is not a measurement and never closes M3."
}
EOF
}

# ---------------------------------------------------------------------------
# Metric parsing from raw test log
# ---------------------------------------------------------------------------
parse_log() {
  local log="$1" line
  P50=""; P95=""; P_MAX=""; N_SAMPLES=""
  NO_BOUNDS_N=""; NO_BOUNDS_P50=""; NO_BOUNDS_P95=""
  NODES_SHOWN=""; BYTES=""
  P95_EXACT=""; P50_EXACT=""; MAX_EXACT=""; HAS_PANIC=0
  SKIP_DETECTED=0; TEST_RESULT="absent"
  local re_bench='ax_bench_p95: n=([0-9]+) p50=([0-9]+)ms p95=([0-9]+)ms max=([0-9]+)ms nodes_shown=([0-9]+) bytes=([0-9]+)'
  local re_nb='ax_bench_p95_no_bounds: n=([0-9]+) p50=([0-9]+)ms p95=([0-9]+)ms'
  local re_panic='p95 ([0-9.]+)ms must stay under [0-9]+ms \(p50 ([0-9.]+)ms, max ([0-9.]+)ms\)'
  while IFS= read -r line || [ -n "$line" ]; do
    case "$line" in
      *"skipping: no Chromium/Chrome found"*) SKIP_DETECTED=1 ;;
      *"test result: ok."*) TEST_RESULT="ok" ;;
      *"test result: FAILED."*) TEST_RESULT="failed" ;;
    esac
    if [[ "$line" =~ $re_nb ]]; then
      NO_BOUNDS_N="${BASH_REMATCH[1]}"
      NO_BOUNDS_P50="${BASH_REMATCH[2]}"
      NO_BOUNDS_P95="${BASH_REMATCH[3]}"
    fi
    if [[ "$line" =~ $re_bench ]]; then
      N_SAMPLES="${BASH_REMATCH[1]}"
      P50="${BASH_REMATCH[2]}"
      P95="${BASH_REMATCH[3]}"
      P_MAX="${BASH_REMATCH[4]}"
      NODES_SHOWN="${BASH_REMATCH[5]}"
      BYTES="${BASH_REMATCH[6]}"
    fi
    if [[ "$line" =~ $re_panic ]]; then
      P95_EXACT="${BASH_REMATCH[1]}"
      P50_EXACT="${BASH_REMATCH[2]}"
      MAX_EXACT="${BASH_REMATCH[3]}"
      HAS_PANIC=1
    fi
  done < "$log"
  PARSE_OK=1
  PARSE_REASON="none"
  if [ "$SKIP_DETECTED" -eq 1 ]; then
    PARSE_OK=0; PARSE_REASON="NO_CHROME_SKIP"
  elif [ -z "$P95" ]; then
    if [ "$HAS_PANIC" -eq 1 ] && [ -n "$P95_EXACT" ]; then
      P95=$(awk -v v="$P95_EXACT" 'BEGIN{printf "%.0f", v+0}')
      PARSE_REASON="panic_only_metric"
    else
      PARSE_OK=0; PARSE_REASON="NO_METRIC_LINE"
    fi
  fi
  UNDER_BUDGET=0
  if [ "$PARSE_OK" -eq 1 ] && [ -n "$P95" ]; then
    if num_lt "$P95" "$BUDGET_MS"; then
      if [ "$HAS_PANIC" -eq 1 ] && [ -n "$P95_EXACT" ]; then
        if num_lt "$P95_EXACT" "$BUDGET_MS"; then UNDER_BUDGET=1; fi
      else
        UNDER_BUDGET=1
      fi
    fi
  fi
}

snapshot_json() {
  local p="$1"
  local c_utc="${p}_UTC" c_la1="${p}_LOAD1" c_la5="${p}_LOAD5" c_la15="${p}_LOAD15"
  local c_nr="${p}_NR_THROTTLED" c_tu="${p}_THROTTLED_USEC"
  local c_ps="${p}_CPU_PRESSURE_SOME" c_pf="${p}_CPU_PRESSURE_FULL" c_io="${p}_IO_PRESSURE_SOME"
  local c_mc="${p}_MEM_CURRENT" c_mm="${p}_MEM_MAX" c_oom="${p}_OOM_KILL"
  local c_pc="${p}_PIDS_CURRENT" c_pm="${p}_PIDS_MAX"
  local c_ch="${p}_CHROME_COUNT" c_ra="${p}_RELAY_558_ALIVE" c_rc="${p}_RELAY_558_COMM"
  local c_oc="${p}_OTHER_CARGO" c_or="${p}_OTHER_RUSTC"
  printf '{"utc":%s,"loadavg_1m":%s,"loadavg_5m":%s,"loadavg_15m":%s,"nr_throttled":%s,"throttled_usec":%s,"cpu_pressure_some_avg10":%s,"cpu_pressure_full_avg10":%s,"io_pressure_some_avg10":%s,"memory_current":%s,"memory_max":%s,"oom_kill":%s,"pids_current":%s,"pids_max":%s,"chrome_processes":%s,"relay_558_alive":%s,"relay_558_comm":%s,"other_cargo":%s,"other_rustc":%s}' \
    "$(json_str "${!c_utc:-unknown}")" "${!c_la1}" "${!c_la5}" "${!c_la15}" \
    "${!c_nr}" "${!c_tu}" "${!c_ps}" "${!c_pf}" "${!c_io}" \
    "${!c_mc}" "${!c_mm}" "${!c_oom}" "${!c_pc}" "${!c_pm}" \
    "${!c_ch}" "$(json_bool "${!c_ra}")" "$(json_str "${!c_rc}")" "${!c_oc}" "${!c_or}"
}

# ---------------------------------------------------------------------------
# Constants and setup
# ---------------------------------------------------------------------------
NON_CLAIM="Methodology: release arm R (shipped --release, opt-level z + hot deps 3); cargo test -p browse-relay --test ax_e2e ax_bench_p95_five_thousand_nodes --release --locked -- --test-threads=1 --nocapture; n=30 samples, nearest-rank p95 (29th of 30); budget p95 strictly < ${BUDGET_MS} ms; p99/raw samples/CI are not emitted by the current harness. M3 remains OPEN and operator-gated; this script never closes M3, never claims p99, and a PASS is technical evidence only (formal acceptance is the operator's)."

print_methodology() {
  printf 'M3 release bench — %s\n' "$1"
  printf '%s\n' "$NON_CLAIM"
  if [ "$DIAGNOSTIC" -eq 1 ]; then
    printf 'DIAGNOSTIC MODE (%s): parsed stub/custom output only; NOT M3 evidence.\n' "$COMMAND_MODE"
  fi
  if [ "$FORCE_NON_IDLE" -eq 1 ]; then
    printf 'WARNING: --force-non-idle set; soft idle gates may be bypassed for diagnostics only; forced run is labeled INVALID/NON-IDLE and never PASS.\n'
  fi
}

mkdir -p "$OUT_DIR" || die_usage "cannot create --out dir: $OUT_DIR"
collect_worktree

# ---------------------------------------------------------------------------
# Preflight-only mode
# ---------------------------------------------------------------------------
if [ "$MODE" = "preflight" ]; then
  collect_snapshot PF
  evaluate_gates PF 0
  if [ -z "$HARD_REASONS$SOFT_REASONS" ]; then
    PF_VERDICT="READY"
  else
    PF_VERDICT="INVALID/NON-IDLE"
  fi
  write_preflight_json "$PF_UTC" PF "$PF_VERDICT"
  write_preflight_txt "$PF_UTC" PF "$PF_VERDICT"
  print_methodology "preflight-only verdict=$PF_VERDICT"
  printf 'soft_fail=%s hard_fail=%s\n' "${SOFT_REASONS:-none}" "${HARD_REASONS:-none}"
  for i in "${!GATE_NAMES[@]}"; do
    if [ "${GATE_SOFT[$i]}" -eq 1 ]; then
      if [ "${GATE_OKS[$i]}" -eq 1 ]; then
        printf '  PASS soft %s: %s\n' "${GATE_NAMES[$i]}" "${GATE_DETAILS[$i]}"
      else
        printf '  FAIL soft %s: %s\n' "${GATE_NAMES[$i]}" "${GATE_DETAILS[$i]}"
      fi
    else
      if [ "${GATE_OKS[$i]}" -eq 1 ]; then
        printf '  PASS hard %s: %s\n' "${GATE_NAMES[$i]}" "${GATE_DETAILS[$i]}"
      else
        printf '  FAIL hard %s: %s\n' "${GATE_NAMES[$i]}" "${GATE_DETAILS[$i]}"
      fi
    fi
  done
  printf 'artifacts: %s/preflight.json %s/preflight.txt\n' "$OUT_DIR" "$OUT_DIR"
  printf 'M3 remains operator-gated (OPEN).\n'
  if [ "$PF_VERDICT" = "READY" ]; then exit 0; else exit 3; fi
fi

# ---------------------------------------------------------------------------
# Run mode
# ---------------------------------------------------------------------------
printf 'M3 release bench start utc=%s mode=%s diagnostic=%s out=%s\n' \
  "$(now_utc)" "$COMMAND_MODE" "$(json_bool "$DIAGNOSTIC")" "$OUT_DIR" >&2
if [ "$FORCE_NON_IDLE" -eq 1 ]; then
  printf 'WARNING: --force-non-idle set: soft idle gate failures will not abort; results labeled INVALID/NON-IDLE; exit stays fail-closed.\n' >&2
fi

: > "$OUT_DIR/attempts.jsonl"
rm -f "$OUT_DIR"/attempt-*.json "$OUT_DIR"/attempt-*.log "$OUT_DIR"/attempt-*.cmd.txt 2>/dev/null || true

ATTEMPT_JSONS=()
VALID_ATTEMPTS=0
VALID_UNDER_BUDGET=0
VALID_FAILED=0
INVALID_COUNT=0
ATTEMPTS_RUN=0
NONIDLE_INVALID=0
COMMAND_ERROR=0
STOPPED_EARLY=0

write_summary() {
  local verdict="$1" exit_code="$2" reason="$3"
  local attempts_json="[" sep="" aj
  for aj in "${ATTEMPT_JSONS[@]:-}"; do
    [ -n "$aj" ] || continue
    attempts_json+="${sep}${aj}"
    sep=","
  done
  attempts_json+="]"
  local summary="$OUT_DIR/summary.json"
  cat > "$summary" <<EOF
{
  "kind": "m3_release_bench_summary",
  "utc_finished": $(json_str "$(now_utc)"),
  "verdict": $(json_str "$verdict"),
  "exit_code": ${exit_code},
  "reason": $(json_str "$reason"),
  "m3_status": "OPEN (operator-gated; harness never closes M3)",
  "diagnostic": $(json_bool "$DIAGNOSTIC"),
  "command_mode": $(json_str "$COMMAND_MODE"),
  "forced_non_idle": $(json_bool "$FORCE_NON_IDLE"),
  "requested_attempts": ${ATTEMPTS},
  "attempts_run": ${ATTEMPTS_RUN},
  "valid_attempts": ${VALID_ATTEMPTS},
  "valid_under_budget": ${VALID_UNDER_BUDGET},
  "valid_failed": ${VALID_FAILED},
  "invalid_attempts": ${INVALID_COUNT},
  "budget_ms": ${BUDGET_MS},
  "worktree": {
    "root": $(json_str "$ROOT"),
    "head": $(json_str "${WT_HEAD:-}"),
    "branch": $(json_str "${WT_BRANCH:-}"),
    "tracked_dirty": $(json_bool "$WT_TRACKED_DIRTY"),
    "cargo_toml_sha256": $(json_str "$CARGO_TOML_SHA")
  },
  "thresholds": {
    "loadavg_max": ${LOADAVG_MAX},
    "pressure_some_avg10_max": ${PRESSURE_SOME_MAX},
    "memory_frac_max": ${MEMORY_FRAC_MAX},
    "pids_frac_max": ${PIDS_FRAC_MAX},
    "budget_ms": ${BUDGET_MS}
  },
  "non_claim": $(json_str "$NON_CLAIM"),
  "attempts": ${attempts_json}
}
EOF
  print_methodology "verdict=$verdict exit=$exit_code reason=$reason"
  printf 'summary: %s\n' "$summary"
  printf 'M3 remains operator-gated (OPEN).\n'
}

# Initial preflight.
collect_snapshot PF0
evaluate_gates PF0 0
INITIAL_HARD="$HARD_REASONS"
INITIAL_SOFT="$SOFT_REASONS"
INITIAL_UTC="$PF0_UTC"
if [ -z "$INITIAL_HARD$INITIAL_SOFT" ]; then PF_VERDICT="READY"; else PF_VERDICT="INVALID/NON-IDLE"; fi
write_preflight_json "$INITIAL_UTC" PF0 "$PF_VERDICT"
write_preflight_txt "$INITIAL_UTC" PF0 "$PF_VERDICT"
printf 'preflight: verdict=%s soft_fail=%s hard_fail=%s\n' "$PF_VERDICT" "${INITIAL_SOFT:-none}" "${INITIAL_HARD:-none}" >&2

if [ -n "$INITIAL_HARD" ]; then
  write_summary "INVALID/NON-IDLE" 3 "preflight_hard_fail=$INITIAL_HARD"
  exit 3
fi
if [ -n "$INITIAL_SOFT" ] && [ "$FORCE_NON_IDLE" -eq 0 ]; then
  write_summary "INVALID/NON-IDLE" 3 "preflight_soft_fail=$INITIAL_SOFT"
  exit 3
fi
if [ -n "$INITIAL_SOFT" ]; then NONIDLE_INVALID=1; fi

SAFE_PATH="/root/.cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"
ENV_BASE=(env -i "PATH=$SAFE_PATH" "HOME=$M3_HOME" "CARGO_HOME=/root/.cargo" "RUSTUP_HOME=/root/.rustup" "TMPDIR=/tmp/opencode" "LC_ALL=C" "LANG=C" "CARGO_BUILD_JOBS=$BUILD_JOBS" "CARGO_TARGET_DIR=$TARGET_DIR" "OPENCODE_BROWSER_CHROME=$CHROME_BIN" "BROWSE_TEST_CHROME=$CHROME_BIN")
TIMEOUT_PREFIX=()
if have timeout; then TIMEOUT_PREFIX=(timeout "$ATTEMPT_TIMEOUT"); fi

# Build test binary before the measurement window (cargo mode only).
if [ "$DIAGNOSTIC" -eq 0 ]; then
  mkdir -p "$M3_HOME" "$TARGET_DIR" 2>/dev/null || true
  BUILD_LOG="$OUT_DIR/build.log"
  BUILD_CMD="cargo test -p browse-relay --test ax_e2e ax_bench_p95_five_thousand_nodes --release --locked --no-run"
  {
    printf 'cmd: %s\n' "$BUILD_CMD"
    printf 'cwd: %s\n' "$RUST_DIR"
    printf 'target_dir: %s\n' "$TARGET_DIR"
    printf 'build_jobs: %s\n' "$BUILD_JOBS"
  } > "$BUILD_LOG"
  set +e
  ( cd "$RUST_DIR" && "${ENV_BASE[@]}" "${TIMEOUT_PREFIX[@]}" cargo test -p browse-relay --test ax_e2e ax_bench_p95_five_thousand_nodes --release --locked --no-run ) >> "$BUILD_LOG" 2>&1
  BUILD_RC=$?
  set -e
  printf 'build_exit=%s\n' "$BUILD_RC" >> "$BUILD_LOG"
  if [ "$BUILD_RC" -ne 0 ]; then
    write_summary "FAIL/OPEN" 1 "build_failed_exit=$BUILD_RC"
    exit 1
  fi
  collect_worktree
  collect_snapshot PFR
  evaluate_gates PFR 0
  RECHECK_HARD="$HARD_REASONS"
  RECHECK_SOFT="$SOFT_REASONS"
  if [ -z "$RECHECK_HARD$RECHECK_SOFT" ]; then PF_VERDICT="READY"; else PF_VERDICT="INVALID/NON-IDLE"; fi
  write_preflight_json "$PFR_UTC" PFR "$PF_VERDICT"
  write_preflight_txt "$PFR_UTC" PFR "$PF_VERDICT"
  printf 'preflight-after-build: verdict=%s soft_fail=%s hard_fail=%s\n' "$PF_VERDICT" "${RECHECK_SOFT:-none}" "${RECHECK_HARD:-none}" >&2
  if [ -n "$RECHECK_HARD" ]; then
    write_summary "INVALID/NON-IDLE" 3 "recheck_hard_fail=$RECHECK_HARD"
    exit 3
  fi
  if [ -n "$RECHECK_SOFT" ] && [ "$FORCE_NON_IDLE" -eq 0 ]; then
    write_summary "INVALID/NON-IDLE" 3 "recheck_soft_fail=$RECHECK_SOFT"
    exit 3
  fi
  if [ -n "$RECHECK_SOFT" ]; then NONIDLE_INVALID=1; fi
fi

if [ "$DIAGNOSTIC" -eq 0 ]; then
  COOLDOWN_SECS="${M3_COOLDOWN_SECS:-30}"
else
  COOLDOWN_SECS="${M3_COOLDOWN_SECS:-0}"
fi
case "$COOLDOWN_SECS" in ''|*[!0-9]*) COOLDOWN_SECS=0 ;; esac

# ---------------------------------------------------------------------------
# Attempt loop
# ---------------------------------------------------------------------------
n=1
while [ "$n" -le "$ATTEMPTS" ]; do
  ATTEMPTS_RUN=$((ATTEMPTS_RUN + 1))
  collect_snapshot PRE
  evaluate_gates PRE 1
  PRE_SOFT="$SOFT_REASONS"
  PRE_HARD="$HARD_REASONS"
  if [ -n "$PRE_HARD" ]; then
    write_summary "INVALID/NON-IDLE" 3 "attempt_${n}_pre_hard_fail=$PRE_HARD"
    exit 3
  fi

  LOG="$OUT_DIR/attempt-$n.log"
  CMD_TXT="$OUT_DIR/attempt-$n.cmd.txt"

  if [ -n "$PRE_SOFT" ] && [ "$FORCE_NON_IDLE" -eq 0 ]; then
    printf 'attempt %s: pre-gate soft fail (%s); fail-closed abort before running.\n' "$n" "$PRE_SOFT" >&2
    INVALID_COUNT=$((INVALID_COUNT + 1))
    NONIDLE_INVALID=1
    STOPPED_EARLY=1
    : > "$LOG"
    printf 'attempt %s skipped: pre-gate soft fail %s\n' "$n" "$PRE_SOFT" > "$LOG"
    PRE_JSON=$(snapshot_json PRE)
    AT_JSON="{\"attempt\":${n},\"started_utc\":$(json_str "$PRE_UTC"),\"finished_utc\":$(json_str "$PRE_UTC"),\"duration_ms\":0,\"command_mode\":$(json_str "$COMMAND_MODE"),\"diagnostic\":$(json_bool "$DIAGNOSTIC"),\"exit_code\":-1,\"parse_ok\":false,\"parse_reason\":\"SKIPPED_PRE_GATE\",\"skip_detected\":false,\"test_result\":\"absent\",\"p50_ms\":-1,\"p95_ms\":-1,\"max_ms\":-1,\"p95_exact_ms\":\"\",\"p50_exact_ms\":\"\",\"max_exact_ms\":\"\",\"no_bounds_n\":-1,\"no_bounds_p50_ms\":-1,\"no_bounds_p95_ms\":-1,\"nodes_shown\":-1,\"bytes\":-1,\"budget_ms\":${BUDGET_MS},\"under_budget\":false,\"validity\":\"INVALID\",\"invalid_reasons\":$(json_str "skipped_pre_gate_fail:$PRE_SOFT"),\"throttle_delta\":0,\"throttled_usec_delta\":0,\"oom_kill_delta\":0,\"chrome_after\":${PRE_CHROME_COUNT},\"pre\":${PRE_JSON},\"post\":${PRE_JSON}}"
    ATTEMPT_JSONS+=("$AT_JSON")
    printf '%s\n' "$AT_JSON" >> "$OUT_DIR/attempts.jsonl"
    printf '%s\n' "$AT_JSON" > "$OUT_DIR/attempt-$n.json"
    break
  fi

  START_UTC=$(now_utc)
  START_MS=$(date +%s%3N 2>/dev/null || printf '0')
  if [ "$COMMAND_MODE" = "test-cmd" ]; then
    printf 'mode: test-cmd (DIAGNOSTIC/STUB, not M3 evidence)\ncmd: %s\ncwd: %s\n' "$TEST_CMD" "$RUST_DIR" > "$CMD_TXT"
    set +e
    ( cd "$RUST_DIR" && "${ENV_BASE[@]}" "${TIMEOUT_PREFIX[@]}" bash -c "$TEST_CMD" ) > "$LOG" 2>&1
    ATTEMPT_RC=$?
    set -e
  elif [ "$COMMAND_MODE" = "binary" ]; then
    printf 'mode: binary (DIAGNOSTIC, not M3 evidence)\nbin: %s\n' "$TEST_BIN" > "$CMD_TXT"
    set +e
    ( cd "$RUST_DIR" && "${ENV_BASE[@]}" "${TIMEOUT_PREFIX[@]}" "$TEST_BIN" ax_bench_p95_five_thousand_nodes --exact --test-threads=1 --nocapture ) > "$LOG" 2>&1
    ATTEMPT_RC=$?
    set -e
  else
    printf 'mode: cargo-test release arm R\ncmd: cargo test -p browse-relay --test ax_e2e ax_bench_p95_five_thousand_nodes --release --locked -- --test-threads=1 --nocapture\ncwd: %s\ntarget_dir: %s\n' "$RUST_DIR" "$TARGET_DIR" > "$CMD_TXT"
    set +e
    ( cd "$RUST_DIR" && "${ENV_BASE[@]}" "${TIMEOUT_PREFIX[@]}" cargo test -p browse-relay --test ax_e2e ax_bench_p95_five_thousand_nodes --release --locked -- --test-threads=1 --nocapture ) > "$LOG" 2>&1
    ATTEMPT_RC=$?
    set -e
  fi
  END_UTC=$(now_utc)
  END_MS=$(date +%s%3N 2>/dev/null || printf '0')
  DURATION_MS=$((END_MS - START_MS))
  if [ "$DURATION_MS" -lt 0 ] 2>/dev/null; then DURATION_MS=0; fi

  parse_log "$LOG"
  collect_snapshot POST

  THROTTLE_DELTA=0
  THROTTLED_USEC_DELTA=0
  OOM_DELTA=0
  if [ "$PRE_NR_THROTTLED" != "-1" ] && [ "$POST_NR_THROTTLED" != "-1" ]; then
    THROTTLE_DELTA=$((POST_NR_THROTTLED - PRE_NR_THROTTLED))
  fi
  if [ "$PRE_THROTTLED_USEC" != "-1" ] && [ "$POST_THROTTLED_USEC" != "-1" ]; then
    THROTTLED_USEC_DELTA=$((POST_THROTTLED_USEC - PRE_THROTTLED_USEC))
  fi
  if [ "$PRE_OOM_KILL" != "-1" ] && [ "$POST_OOM_KILL" != "-1" ]; then
    OOM_DELTA=$((POST_OOM_KILL - PRE_OOM_KILL))
  fi

  REASONS="$PRE_SOFT"
  add_reason() {
    local r="$1"
    case ",$REASONS," in *",$r,"*) ;; *) REASONS="${REASONS:+$REASONS,}$r" ;; esac
  }
  if [ -n "$INITIAL_SOFT" ]; then add_reason "preflight_soft_fail"; fi
  if [ "$FORCE_NON_IDLE" -ne 0 ]; then add_reason "forced_non_idle"; fi
  [ "$THROTTLE_DELTA" -ne 0 ] && add_reason "throttle_delta"
  [ "$THROTTLED_USEC_DELTA" -ne 0 ] && add_reason "throttled_usec_delta"
  [ "$OOM_DELTA" -ne 0 ] && add_reason "oom_kill_delta"
  if [ "$POST_CHROME_COUNT" != "0" ]; then add_reason "chrome_processes_after"; fi
  if [ "$POST_RELAY_558_ALIVE" -ne 1 ]; then add_reason "relay_558_missing_after"; fi
  if ! num_le "$POST_LOAD1" "$LOADAVG_MAX"; then add_reason "post_loadavg_1m"; fi
  if ! num_le "$POST_LOAD5" "$LOADAVG_MAX"; then add_reason "post_loadavg_5m"; fi
  if ! num_lt "$POST_CPU_PRESSURE_SOME" "$PRESSURE_SOME_MAX"; then add_reason "post_cpu_pressure"; fi

  VALIDITY="VALID"
  if [ -n "$REASONS" ]; then
    VALIDITY="INVALID"
    INVALID_COUNT=$((INVALID_COUNT + 1))
    NONIDLE_INVALID=1
  fi

  if [ "$VALIDITY" = "VALID" ]; then
    VALID_ATTEMPTS=$((VALID_ATTEMPTS + 1))
    if [ "$PARSE_OK" -ne 1 ] || [ "$ATTEMPT_RC" -ne 0 ] || [ "$UNDER_BUDGET" -ne 1 ]; then
      VALID_FAILED=$((VALID_FAILED + 1))
      COMMAND_ERROR=1
    else
      VALID_UNDER_BUDGET=$((VALID_UNDER_BUDGET + 1))
    fi
  else
    if [ "$PARSE_OK" -ne 1 ] || [ "$ATTEMPT_RC" -ne 0 ]; then COMMAND_ERROR=1; fi
  fi

  PRE_JSON=$(snapshot_json PRE)
  POST_JSON=$(snapshot_json POST)
  AT_JSON="{\"attempt\":${n},\"started_utc\":$(json_str "$START_UTC"),\"finished_utc\":$(json_str "$END_UTC"),\"duration_ms\":${DURATION_MS},\"command_mode\":$(json_str "$COMMAND_MODE"),\"diagnostic\":$(json_bool "$DIAGNOSTIC"),\"exit_code\":${ATTEMPT_RC},\"parse_ok\":$(json_bool "$PARSE_OK"),\"parse_reason\":$(json_str "$PARSE_REASON"),\"skip_detected\":$(json_bool "$SKIP_DETECTED"),\"test_result\":$(json_str "$TEST_RESULT"),\"p50_ms\":${P50:--1},\"p95_ms\":${P95:--1},\"max_ms\":${P_MAX:--1},\"p95_exact_ms\":$(json_str "$P95_EXACT"),\"p50_exact_ms\":$(json_str "$P50_EXACT"),\"max_exact_ms\":$(json_str "$MAX_EXACT"),\"no_bounds_n\":${NO_BOUNDS_N:--1},\"no_bounds_p50_ms\":${NO_BOUNDS_P50:--1},\"no_bounds_p95_ms\":${NO_BOUNDS_P95:--1},\"nodes_shown\":${NODES_SHOWN:--1},\"bytes\":${BYTES:--1},\"budget_ms\":${BUDGET_MS},\"under_budget\":$(json_bool "$UNDER_BUDGET"),\"validity\":$(json_str "$VALIDITY"),\"invalid_reasons\":$(json_str "${REASONS:-none}"),\"throttle_delta\":${THROTTLE_DELTA},\"throttled_usec_delta\":${THROTTLED_USEC_DELTA},\"oom_kill_delta\":${OOM_DELTA},\"chrome_after\":${POST_CHROME_COUNT},\"pre\":${PRE_JSON},\"post\":${POST_JSON}}"
  ATTEMPT_JSONS+=("$AT_JSON")
  printf '%s\n' "$AT_JSON" >> "$OUT_DIR/attempts.jsonl"
  printf '%s\n' "$AT_JSON" > "$OUT_DIR/attempt-$n.json"
  printf 'attempt %s: validity=%s p50=%sms p95=%sms max=%sms under_budget=%s exit=%s reasons=%s\n' \
    "$n" "$VALIDITY" "${P50:--1}" "${P95:--1}" "${P_MAX:--1}" "$(json_bool "$UNDER_BUDGET")" "$ATTEMPT_RC" "${REASONS:-none}" >&2

  n=$((n + 1))
  if [ "$n" -le "$ATTEMPTS" ] && [ "$COOLDOWN_SECS" -gt 0 ]; then
    sleep "$COOLDOWN_SECS" 2>/dev/null || true
  fi
done

# ---------------------------------------------------------------------------
# Final verdict (fail-closed)
# ---------------------------------------------------------------------------
EXIT_CODE=0
VERDICT=""
REASON=""
if [ "$STOPPED_EARLY" -eq 1 ]; then
  VERDICT="INVALID/NON-IDLE"; EXIT_CODE=3; REASON="stopped_early_pre_gate_fail"
elif [ "$FORCE_NON_IDLE" -ne 0 ] || [ "$NONIDLE_INVALID" -ne 0 ] || [ -n "$INITIAL_HARD$INITIAL_SOFT" ]; then
  VERDICT="INVALID/NON-IDLE"; EXIT_CODE=3
  if [ "$FORCE_NON_IDLE" -ne 0 ]; then REASON="forced_non_idle_or_idle_gate_invalid"; else REASON="preflight_or_attempt_idle_gate_invalid"; fi
else
  if [ "$VALID_ATTEMPTS" -eq "$ATTEMPTS" ] && [ "$VALID_FAILED" -eq 0 ] && [ "$VALID_UNDER_BUDGET" -eq "$ATTEMPTS" ]; then
    if [ "$DIAGNOSTIC" -eq 1 ]; then
      VERDICT="DIAGNOSTIC"; REASON="all_valid_under_budget_diagnostic_not_evidence"
    else
      VERDICT="PASS"; REASON="all_valid_attempts_under_budget"
    fi
    EXIT_CODE=0
  else
    VERDICT="FAIL/OPEN"; EXIT_CODE=1; REASON="valid_attempt_failed_or_incomplete"
  fi
fi

write_summary "$VERDICT" "$EXIT_CODE" "$REASON"
exit "$EXIT_CODE"
