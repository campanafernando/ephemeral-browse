# Local isolated stress harness (`stress/local/`)

Standalone Node/Python-stdlib scripts for the Frente 2 stress work: smoke/ramp/burst/soak of the
**static `/ui/` shell** on an **isolated release relay**. No npm/`ws` dependency, no browser launch,
no live relay contact, no secrets. The legacy headed box suite (`stress/*.ts`, `stress/exe/`) is
separate and untouched.

## Isolation contract (hard rules)

- **Own temp root only**: default `/tmp/opencode/f13-e6-results` (or `--workdir`), must be new/empty
  and resolve under `/tmp/opencode/`. `HOME`, `XDG_*`, `OPENCODE_BROWSER_HOME`, `TMPDIR`, logs and
  results all live under that root. Never `/root/.config/*`, never an operator browser profile.
- **Relay env**: `env -i` with explicit isolated `HOME`, `XDG_*`, `OPENCODE_BROWSER_HOME`,
  `OPENCODE_BROWSER_PORT`, `OPENCODE_BROWSER_AUTO_UPDATE=off`, `OPENCODE_BROWSER_UPDATE_CHECK=0`,
  `OPENCODE_BROWSER_AUTOSTART=0`, `OPENCODE_BROWSER_FIREFOX_DISCOVERY=0`. No inherited env, no
  `OPENCODE_BROWSER_CHROME`, no Chrome on `PATH`.
- **Only isolated loopback**: ephemeral `127.0.0.1` port; **hard refuse port `19988`**. Every script
  also refuses **pid `558`** and asserts `/version` pid equals the spawned relay pid.
- **Live relay untouched**: `run-all.sh` asserts live pid `558` is alive before and after, never
  connects to `:19988`, never sends it a request.
- **Own process group only**: relay starts under `setsid`; stop sends `SIGTERM` to this run's own
  pid/PGID (verified by `/proc/<pid>/stat` start time), waits, and only escalates to `SIGKILL` on
  the same own pid if needed. Never kills anything else.
- **No browser / no privileged ops**: never invokes Chrome, Xvfb, sudo, systemctl, iptables, or
  Railway; **run-owned Chrome must be 0** before and after (the scripts never spawn a browser).
  Global Chrome/Chromium processes from concurrent swarm lanes are recorded as host context
  (`chrome_global_count`, `chrome_global_zero`) without being treated as this run's browser.
- **No secrets printed**: scripts never read `relay-token`, `service.json`, `.env` or OpenVault
  values; only `/version` metadata (version/pid/runtime) and `/ui/` bytes/headers are inspected.
- **No data-bearing UI**: only asserts the P0 static shell (empty state, disabled controls, fictional
  `vault://browser/example/*` refs, `[hidden: N characters]`, no forms/storage/network APIs). It does
  not add or test live UI/WS/token flows.
- **Final checks**: `run-all.sh` re-verifies pid 558 alive, chrome_own 0 (global count recorded),
  zombies 0, relay pid gone, isolated port closed, no process carrying the run's
  `OPENCODE_BROWSER_HOME`/`HOME` markers, expected relay temp files only, fake HOME empty, token mode
  `600`, and `/config` presence unchanged; writes JSON + text summary under the workdir.

## Files

| File | Role |
|---|---|
| `proc.mjs` | Shared `/proc` sampler for the relay pid tree: RSS, PSS (`smaps_rollup`), `VmHWM`, CPU ticks→%, fds, threads, PIDs/children, own+global zombies, state/log bytes, loadavg, cgroup `cpu.stat`/pressure/memory/pids; exports `sample(config)` and `summarize(samples)` (first/last/min/max/delta/OLS slope-per-minute, CPU%, zombie maxima). Robust to missing fields/vanished pid. |
| `smoke_ui.py` | Parameterized `/ui/` smoke (`--port`, optional `--pid`, `--ui-dist`, `--out`). Refuses 19988/558; verifies `/version` pid; checks exact CSP/security headers/no cookies/no encoding, `/ui` 308, 200/ETag/304/HEAD, asset bytes/immutable/ETag/304 (built or fallback mode), JSON 404 misses without SPA fallback, 401 on non-GET/Bearer routes, `/version`/`/`, Host and Fetch-Site gates, empty-state markers and no data-bearing forms/network/storage code. Writes JSON + `SUMMARY total=/passed=/failed=`. |
| `ramp.mjs` | Progressive closed-loop mixed HTTP load (default steps `1,4,8,16,32,64`; args `--port --pid --steps --seconds --warmup --cooldown --out`). Node `http` keep-alive Agent, per-step p50/p95/p99/max/mean/RPS/errors/mismatches/timeouts, 1 Hz proc sampler + per-step proc summaries, baseline/final proc snapshots, loadavg/cgroup before/after + throttle delta. Fails on any error/mismatch/timeout, pid mismatch, forbidden port/pid, own-tree zombies, or global zombies at baseline/final (transient external global max is reported). |
| `ws-burst.mjs` | Raw TCP/HTTP WebSocket-upgrade burst, no `ws` package: unpaired `/extension` upgrades with allowed extension origin (expect 101, then RST/FIN close), unauthenticated `/devtools/browser/*` upgrades (expect 401), normal `/ui/` GETs (expect 200). Bounded concurrency, counts statuses/errors/timeouts/unexpected, checks relay alive + pid/fds/threads/RSS/PIDs/zombies baseline, refuses 19988/558. |
| `soak.mjs` | Static paced soak (`--duration` default 30 s, supports 600/3600; `--rps` default 100; `--state-dir`; `--no-stop` for external owner). 1 Hz proc sampling, slope/flatness summary with thresholds (RSS/PSS growth bounds allow reclaim drops; fds flatness compares idle baseline vs final after the client agent closes; load-tick fds max/slope reported), loadavg/cgroup delta, clean `SIGTERM` stop verifying pid gone/port refused/tree gone/zombies 0 (or skipped with `--no-stop`), JSON output. Fails on own-tree zombies, global zombies at baseline/final/stop, errors/mismatches/timeouts, flatness failure, or unclean stop; transient external global tick max is reported. |
| `timeouts.mjs` | Standalone S4 timeout drill (spawns its own isolated `env -i` relay under `--workdir`, own PGID, clean stop): stalled HTTP header/body bursts (`--stall-burst` each, bounded `--timeout-ms` client timeout, relay `/version`+`/ui/` alive, pid/fds/threads/RSS/PIDs/zombies baseline checks, cgroup delta); fake raw TCP/WebSocket-like endpoints (accept-then-silence, partial upgrade header, partial frame after 101, abrupt RST, closed-port refusal) exercised by raw client helpers in the file with bounded connect/header/frame timeouts; final checks (pid 558 alive, Chrome own 0, zombies 0, relay gone, port closed, expected temp files, token mode 600, no leftovers); JSON `results/timeouts.json` + `summary.txt`. Refuses 19988/558; `--binary --workdir [--port --timeout-ms --stall-burst --fake-ops --host --help]`; no browser. |
| `run-all.sh` | Fail-closed preflight → isolated `rowser serve` → `smoke_ui.py` → `ramp.mjs` → `ws-burst.mjs` → `soak.mjs` (clean stop) → cleanup trap → final checks + `summary.json`/`summary.txt`. `ROWSER_BIN` required; `--ui-dist` optional. |

## Quick drill

```sh
# Existing release binary, isolated workdir, no browser/live relay contact.
bash stress/local/run-all.sh \
  --workdir /tmp/opencode/f13-e6-results \
  --steps 1,4,8,16 --seconds 3 --warmup 1 --cooldown 1 \
  --soak-seconds 30 --soak-rps 100 \
  --ws-burst 100 --ws-concurrency 16 \
  --ui-dist /tmp/opencode/rowser-integration/rust/crates/browse-relay/ui-dist
# ROWSER_BIN=/tmp/opencode/target-f12-stress/release/rowser is required in the environment.
```

Other invocations:

```sh
# Long soak support (same harness, isolated relay started by run-all):
ROWSER_BIN=<binary> bash stress/local/run-all.sh --workdir /tmp/opencode/f13-e6-long --soak-seconds 600

# Standalone S4 timeout/stall drill (spawns and stops its own isolated relay; ~10 s default):
node stress/local/timeouts.mjs --binary <rowser> --workdir /tmp/opencode/f14-timeouts-results

# Standalone smoke against an isolated relay on a non-19988 port (pid optional but recommended):
python3 stress/local/smoke_ui.py --port 35241 --pid 3822925 --ui-dist <ui-dist> --out smoke.json

# Standalone proc sample:
node stress/local/proc.mjs --pid <relayPid> --state-dir <isolated-home>
```

Outputs under `<workdir>/`: `home/` (isolated `OPENCODE_BROWSER_HOME`), `fakehome/`, `xdg/`, `logs/`
(`preflight.json`, relay/smoke/ramp/ws-burst/soak logs), `results/` (`version.json`, `smoke.json`,
`ramp.json`, `ws-burst.json`, `soak.json`), `summary.json`, `summary.txt`. Exit `0` only when every
phase and every final check passes; failures print the failing phase log tail and leave the relay
stopped by the cleanup trap.

## Checks

```sh
node --check stress/local/proc.mjs stress/local/ramp.mjs stress/local/soak.mjs stress/local/ws-burst.mjs stress/local/timeouts.mjs
PYTHONDONTWRITEBYTECODE=1 python3 -m py_compile stress/local/smoke_ui.py  # remove stress/local/__pycache__ afterwards
bash -n stress/local/run-all.sh
```

## Non-claims / limits

- Does not launch Chrome/extension, does not exercise token-protected APIs, CDP/BiDi, stream/human
  control WS, MCP stdio, pairing, or the headed box suite; WS burst covers only unpaired `/extension`,
  unauthenticated `/devtools/*`, and `/ui/` normal traffic against the Rust relay.
- `timeouts.mjs` fake TCP/WebSocket-like endpoints test only its own raw client helpers (bounded
  connect/header/frame timeouts); **Rust CDP/BiDi drivers are not invoked** (no Chrome/Firefox), so it
  makes no claim about real driver timeouts. Stalled HTTP clients probe the isolated relay's survival
  and cleanup under slow headers/partial bodies (client-enforced bound; the relay has no configured
  hyper header-read timeout, while `DRAIN_TIMEOUT` 5 s bounds draining a turned-away request body).
- Does not touch Railway/public ingress, live relay `:19988` pid 558, operator profile, OpenBao,
  panel, or secrets.
- Shared-host loadavg/cgroup throttling is recorded, not controlled: results are local isolated
  drill evidence, not M3 release-latency acceptance. M3 stays **OPEN**.
- Headed stress remains blocked without `wssh`/Xvfb; headless local E2E belongs to the later
  dedicated Wave V lane with its own Chrome and relay.
