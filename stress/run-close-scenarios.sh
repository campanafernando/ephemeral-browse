#!/usr/bin/env bash
# Federation-close stress phases ON THE BOX (stress-design report §8.3, STRESS-TESTS.md §4).
#
# Run this only on the private stress box, after stress/exe/deploy.sh and after building the Rust
# `browse` binary there. It is serial by design: one shared relay/env/tabs, never parallel runners.
# Each phase kills the relay, spawns a fresh one under that phase's env and asserts the pid changed --
# the relay is a singleton that reads lease/resolver env at spawn, so a silently reused relay is a
# false green. The trap always: removes the phase-3 cert-trust drop-in (and restarts Chrome without
# it), kills the relay, and deletes the sentinel/token/key files.
#
#   BROWSE_STRESS_BOX=1 bash stress/run-close-scenarios.sh
#
# The BROWSE_STRESS_BOX=1 guard refuses an accidental run anywhere else (this host has no wssh/box).
set -euo pipefail

if [ "${BROWSE_STRESS_BOX:-0}" != "1" ]; then
  echo "refusing to run: BROWSE_STRESS_BOX=1 must be set (this script is box-only; see stress/box-run.md)" >&2
  exit 1
fi

export PATH="$HOME/.bun/bin:/usr/local/bin:$PATH"
BIN="${BROWSE_STRESS_BINARY:-$HOME/browse-target-close/release/browse}"
export BROWSE_STRESS_BINARY="$BIN" OPENCODE_BROWSER_UPDATE_CHECK=0
cd "${BROWSE_REPO:-$HOME/browse}"

if [ ! -x "$BIN" ]; then
  echo "FAIL: Rust browse binary missing at $BIN -- build it on the box first (the TS CLI has no lease/fill_secret tools):" >&2
  echo "  export PATH=\$HOME/.cargo/bin:\$PATH CARGO_TARGET_DIR=\$HOME/browse-target-close && (cd rust && cargo build --release -p browse --locked)" >&2
  exit 1
fi
command -v node >/dev/null || { echo "FAIL: node not on PATH" >&2; exit 1; }
command -v openssl >/dev/null || { echo "FAIL: openssl not on PATH (phase 3 cert generation)" >&2; exit 1; }

umask 077
ARTIFACTS="$HOME/stress-close-artifacts/$(date +%Y%m%d%H%M%S)"
mkdir -p "$ARTIFACTS"
SENTINEL_FILE="$ARTIFACTS/sentinel"
TOKEN_FILE="$ARTIFACTS/resolver-token"
CERT_FILE="$ARTIFACTS/cert.pem"
KEY_FILE="$ARTIFACTS/key.pem"
openssl rand -hex 32 > "$SENTINEL_FILE"
openssl rand -hex 16 > "$TOKEN_FILE"
chmod 600 "$SENTINEL_FILE" "$TOKEN_FILE"
CERT_DROPIN="/etc/systemd/system/browse-chrome.service.d/stress-cert.conf"
CERT_FLAG_ON=0
PREV_PID=""

relay_pid() {
  node --input-type=module -e '
    const port = process.env.OPENCODE_BROWSER_PORT || 19988
    try {
      const r = await fetch(`http://127.0.0.1:${port}/version`, { signal: AbortSignal.timeout(3000) }).then((x) => x.json())
      console.log(r.pid ?? "")
    } catch { console.log("") }
  ' 2>/dev/null || echo ""
}

kill_relay() {
  local pid
  pid="$(relay_pid)"
  if [ -n "$pid" ]; then kill -9 "$pid" 2>/dev/null || true; fi
  for _ in $(seq 1 50); do
    if [ -z "$(relay_pid)" ]; then return 0; fi
    sleep 0.1
  done
  echo "FAIL: relay did not go away after SIGKILL" >&2
  return 1
}

# Kill the relay, spawn a fresh one under the caller's exported env (a status probe autostarts it),
# assert a live pid different from the previous phase, and record it.
fresh_relay() {
  local label="$1" pid
  kill_relay
  timeout 30 "$BIN" status >/dev/null 2>&1 || true
  pid="$(relay_pid)"
  if [ -z "$pid" ]; then echo "FAIL: phase $label: no relay pid after the status probe (did the binary start it?)" >&2; exit 1; fi
  if [ -n "$PREV_PID" ] && [ "$pid" = "$PREV_PID" ]; then
    echo "FAIL: phase $label: relay pid unchanged ($pid) -- env may be stale; this phase would be a false green" >&2
    exit 1
  fi
  PREV_PID="$pid"
  echo "phase $label: fresh relay pid $pid"
}

wait_extension() {
  node --input-type=module -e '
    import fs from "node:fs"
    const home = process.env.HOME
    const data = `${process.env.XDG_DATA_HOME || `${home}/.local/share`}/browse`
    let token = ""
    try { token = fs.readFileSync(`${data}/relay-token`, "utf8").trim() } catch {}
    if (!token) { console.error("relay token file not found; is the box provisioned?"); process.exit(1) }
    const port = process.env.OPENCODE_BROWSER_PORT || 19988
    const deadline = Date.now() + 60_000
    while (Date.now() < deadline) {
      try {
        const r = await fetch(`http://127.0.0.1:${port}/extension/status`, { headers: { authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(3000) }).then((x) => x.json())
        if (r.connected === true) process.exit(0)
      } catch {}
      await new Promise((resolve) => setTimeout(resolve, 1000))
    }
    console.error("extension did not reconnect within 60 s")
    process.exit(1)
  '
}

enable_cert_errors() {
  sudo -n mkdir -p /etc/systemd/system/browse-chrome.service.d
  printf '[Service]\nEnvironment=BROWSE_STRESS_IGNORE_CERT_ERRORS=1\n' | sudo -n tee "$CERT_DROPIN" >/dev/null
  sudo -n systemctl daemon-reload
  sudo -n systemctl restart browse-chrome
  CERT_FLAG_ON=1
}

disable_cert_errors() {
  sudo -n rm -f "$CERT_DROPIN"
  sudo -n systemctl daemon-reload
  sudo -n systemctl restart browse-chrome
  CERT_FLAG_ON=0
}

# Count files containing the sentinel without ever printing matching lines (or the sentinel).
sentinel_gate() {
  SENTINEL_SCAN_ROOTS="$HOME/stress-results ${XDG_STATE_HOME:-$HOME/.local/state}/browse/logs/relay.log" node --input-type=module -e '
    import fs from "node:fs"
    import path from "node:path"
    const sentinel = fs.readFileSync(process.env.SENTINEL_FILE, "utf8").trim()
    let hits = 0
    let files = 0
    const walk = (p) => {
      let st
      try { st = fs.statSync(p) } catch { return }
      if (st.isDirectory()) for (const e of fs.readdirSync(p)) walk(path.join(p, e))
      else if (st.isFile() && st.size < 64 * 1024 * 1024) {
        files++
        try { if (fs.readFileSync(p).includes(sentinel)) hits++ } catch {}
      }
    }
    for (const root of (process.env.SENTINEL_SCAN_ROOTS ?? "").split(" ").filter(Boolean)) walk(root)
    console.log(`sentinel_gate: hits=${hits} files_scanned=${files}`)
    process.exit(hits === 0 ? 0 : 1)
  '
}
export SENTINEL_FILE

cleanup() {
  local rc=$?
  set +e
  if [ "$CERT_FLAG_ON" = "1" ] || [ -f "$CERT_DROPIN" ]; then
    sudo -n rm -f "$CERT_DROPIN"
    sudo -n systemctl daemon-reload
    sudo -n systemctl restart browse-chrome
    echo "cleanup: cert-trust drop-in removed, Chrome restarted without it"
  fi
  kill_relay >/dev/null 2>&1
  rm -f "$SENTINEL_FILE" "$TOKEN_FILE" "$KEY_FILE" "$CERT_FILE"
  echo "cleanup: relay killed, sentinel/token/key deleted (exit $rc)"
  exit "$rc"
}
trap cleanup EXIT

unset_secret_env() {
  unset BROWSE_STRESS_SECRET BROWSE_STRESS_RESOLVER_TOKEN BROWSE_STRESS_TLS_CERT BROWSE_STRESS_TLS_KEY
  unset OPENCODE_BROWSER_SECRET_RESOLVER_URL OPENCODE_BROWSER_SECRET_RESOLVER_TOKEN
}

echo "== phase 1: default env (enforce off in runner; lease-enforce-write runs its off branch) =="
unset OPENCODE_BROWSER_LEASE_ENFORCE
unset_secret_env
fresh_relay 1
wait_extension
node stress/run-scenarios.ts --only lease-race,lease-session-race,lease-session-pooled,lease-contention-nway,lease-enforce-write
echo "== phase 1 repeat leg (--repeat 3, flake detection on the session races) =="
node stress/run-scenarios.ts --only lease-session-race,lease-contention-nway --repeat 3

echo "== phase 2: lease enforcement OPENCODE_BROWSER_LEASE_ENFORCE=write =="
export OPENCODE_BROWSER_LEASE_ENFORCE=write
fresh_relay 2
wait_extension
node stress/run-scenarios.ts --only lease-enforce-write
unset OPENCODE_BROWSER_LEASE_ENFORCE

echo "== phase 3: HTTPS fixtures + fake resolver (fill-secret-*), sentinel grep gate =="
openssl req -x509 -newkey rsa:2048 -nodes -keyout "$KEY_FILE" -out "$CERT_FILE" -days 2 -subj "/CN=localhost" -addext "subjectAltName=IP:127.0.0.1,DNS:localhost" >/dev/null 2>&1
chmod 600 "$KEY_FILE"
export BROWSE_STRESS_TLS_CERT="$CERT_FILE" BROWSE_STRESS_TLS_KEY="$KEY_FILE"
export BROWSE_STRESS_SECRET="$(cat "$SENTINEL_FILE")"
export BROWSE_STRESS_RESOLVER_TOKEN="$(cat "$TOKEN_FILE")"
enable_cert_errors
fresh_relay 3
wait_extension
node stress/run-scenarios.ts --only fill-secret-fake-resolver,fill-secret-refusals,fill-secret-leak-sweep,fill-secret-concurrent,lease-enforce-write
sentinel_gate || { echo "FAIL: sentinel found in results/relay-log after phase 3" >&2; exit 1; }
disable_cert_errors

echo "== phase 4: relay restart, last (kills the relay by design; secret env kept for re-resolve) =="
fresh_relay 4
wait_extension
node stress/run-scenarios.ts --only relay-restart-state
sentinel_gate || { echo "FAIL: sentinel found in results/relay-log after phase 4" >&2; exit 1; }

echo "== phase 5: fuzz, resolver URL unset, relay pid must stay stable =="
unset_secret_env
fresh_relay 5
FUZZ_PID_BEFORE="$PREV_PID"
node stress/fuzz.ts --minutes 5 --seed 20261213
FUZZ_PID_AFTER="$(relay_pid)"
if [ -z "$FUZZ_PID_AFTER" ] || [ "$FUZZ_PID_AFTER" != "$FUZZ_PID_BEFORE" ]; then
  echo "FAIL: relay pid changed across the fuzz leg ($FUZZ_PID_BEFORE -> $FUZZ_PID_AFTER)" >&2
  exit 1
fi

echo "ALL PHASES PASS (results under ~/stress-results/; fetch them, then grep locally for canary patterns)"
