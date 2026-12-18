# Stress plan — local isolated harness + Frente 2 gaps (2026-12-17)

Status: **local isolated `/ui/` harness implemented** in `stress/local/` (Node/Python stdlib only;
no `ws` dependency, no browser, no live relay contact) and first tested locally against the existing
F12 release binary. This is preparation for Frente 2; it is **not** a release, Railway, headed or
M3 measurement claim. Legacy headed box suite (`stress/*.ts`, `stress/exe/`) stays untouched.
**F16 status (2026-12-18):** integration @ `dc84157` clean; latest full gate F16 @ `dc84157`
(G2 1483 passed / 0 failed / 2 ignored, 139 result lines; F/G1/DOC/G2_fallback/`verify_docs`/
gscan 0). S4 `stress/local/timeouts.mjs` (F14, fake-helper-only) exists and is recorded in
the S4 row below; real Rust CDP/BiDi driver timeout tests remain open; no new stress run in F16.

References: `stress/local/README.md`, `docs/limits-stress.md`, r7 stress audit
(the r7-stress-plan report), F12 stress evidence
(the F12 stress report).

## Frente 2 gap table

Directive: `the Frente 2 directive (section 2/4)`.

| Frente 2 requirement | Previous state (F12 / r7) | Local prep now (this lane) | Remaining gap / gate |
|---|---|---|---|
| Ramp concurrency in steps with p50/p95/p99 + RAM (RSS/PSS) + CPU + fds + threads + PIDs | F12 two fixed points (c16/c32), no proc sampling; soak sampled RSS/PSS/HWM/fds/threads/CPU only at 1 Hz; perf stack p50/p95/p99+coarse CPU only | `stress/local/ramp.mjs` + `stress/local/proc.mjs`: configurable steps (default `1,4,8,16,32,64`), warmup/cooldown, closed-loop keep-alive mixed workload, per-step latency/RPS/errors/timeouts/mismatches + 1 Hz proc-tree sampler (RSS/PSS/HWM/CPU%/fds/threads/PIDs/children/zombies), loadavg/cgroup throttle delta | Static `/ui/` only; no token API/extension WS/Chrome E2E ramp; shared-host throttle recorded not controlled |
| WS reconnect/disconnect bursts | F12 no local WS burst; box soak has slow chaos; fuzz one-off malformed WS (needs `ws`); `/ui/` static shell has no WS client | `stress/local/ws-burst.mjs`: raw TCP/HTTP upgrade storm, unpaired `/extension` (101 then RST/FIN close), unauthenticated `/devtools/browser/*` (401), normal `/ui/` (200); bounded concurrency; status/error counts; relay alive + pid/fds/threads/RSS/PIDs/zombies checks | E2E extension reconnect storm (stop service worker/reload/kill own relay), stream/human-control WS, CDP/BiDi stalled-peer timeouts, live UI WS (blocked by data-bearing UI gates) deferred to Wave V/E2E lane |
| CDP/BiDi timeouts | Only page navigation timeout scenario; box freezes; no deterministic stalled-peer stress | `stress/local/timeouts.mjs` landed F14 (standalone isolated relay; stalled HTTP header/body + fake raw TCP/WS endpoints, client-bound 800 ms; PASS ~9.6 s); **fake-helper-only** — no Rust CDP/BiDi driver invocation, no own-pid SIGSTOP/SIGCONT | Real-driver Rust timeout tests still open (F16; no overclaim of typed `DriverError::Timeout`); no browser |
| Soak | F12 60 s static single point; box `soak.ts` needs headed Chrome + 10 min RSS window + unavailable sudo tools | `stress/local/soak.mjs`: paced mixed `/ui/` soak, default quick 30 s, supports 600/3600 s via `--duration/--soak-seconds`, 1 Hz proc sampling, slope/flatness summary, loadavg/cgroup delta, clean SIGTERM stop verifying pid gone/port refused/tree gone/zombies 0; `--no-stop` for external owner | Static short soak tested; 600/3600 s long run and E2E headless soak (workers/chaos without iptables/systemctl/xdotool) deferred to Wave V; box soak still `BLOCKED (no wssh)` |
| Zombie / process-tree checks | F12 scripts/`metrics.ts`/`soak.ts` lacked zombies/PIDs; Rust `rowse-pack soak.rs` compiled but 0 tests in gate (feature off) | `proc.mjs` counts own-tree + global zombies, PIDs/children each sample; `ramp`/`soak`/`ws-burst` fail on non-zero zombies; `run-all.sh` final check asserts zombies 0, Chrome 0, pid 558 alive, relay gone, port closed, expected temp files, no leftover run processes | Rust `rowse-pack --features fail` soak not run here (no Rust changes in this lane; candidate for Wave V gate lane) |
| Release-mode M3 methodology | **M3 OPEN**: release attempts 586.7/610.3/491.0 ms under loadavg 28–38; n=30 nearest-rank, no p99/raw; release profile differs | Not run, no claim. `stress/local` records loadavg/cgroup `cpu.stat`/throttle deltas and rejects using 19988/pid 558 but is not an M3 harness | Dedicated idle-window S7 protocol: preflight loadavg/pressure/throttle/oom/pids/Chrome=0, 3–5 sequential release attempts, require throttle delta 0, per-attempt p50/p95/max (+ test-only raw/p99 instrumentation, n≥100), PASS only if every valid attempt <500 ms. Current shared host loadavg ~29 → not idle |
| Headed stress blocked (no `wssh`) / Xvfb | Box needs `wssh`; Xvfb/xvfb-run absent (not installed, no apt cache); headless CfT 159 works for extension in perf stack/CI | Formal split documented: **headless local mandatory** vs **headed manual/staging**; this lane launched no browser. Headless Chrome for Testing 159.0.8154.59 exists at `<chrome-for-testing>/chrome` (not run here) | Headed S8 **BLOCKED** until operator-authorized Xvfb/box (`Xvfb :99 -screen 0 1880x1040x24 -nolisten tcp`, no VNC/external bind, own profile/port ≠19988, debug ≠9222, resolver block, `--no-sandbox` only for root); no installs by this swarm |

## Script inventory (`stress/local/`)

| File | Purpose | Stdlib / deps | Guards / outputs |
|---|---|---|---|
| `proc.mjs` | Shared `/proc` sampler + `summarize()`: RSS, PSS (`smaps_rollup`), `VmHWM`, CPU ticks→%, fds, threads, PIDs/children, own+global zombies, state/log bytes, loadavg, cgroup `cpu.stat`/pressure/memory/pids; OLS slope-per-minute | Node 22, `node:fs`/`path` | Missing fields → null; standalone `--pid [--state-dir]` JSON |
| `smoke_ui.py` | Parameterized `/ui/` smoke from F12 `smoke.py`/`fallback_smoke.py` | Python stdlib | Refuses port 19988 / pid 558; verifies `/version` pid; CSP/headers/ETag/304/HEAD/404/401/Host/Fetch-Site/empty-state/no-data-bearing; JSON + counts |
| `ramp.mjs` | Progressive closed-loop mixed HTTP load with per-step latency + proc summaries | Node 22 `node:http` Agent keep-alive | Refuses 19988/558; verifies `/version` pid before/after; fails on errors/mismatches/timeouts/zombies; `--port --pid --steps --seconds --warmup --cooldown --out` |
| `ws-burst.mjs` | Raw TCP/HTTP WebSocket-upgrade burst (unpaired `/extension`, unauthenticated `/devtools/*`, normal `/ui/`) | Node 22 `node:net` (no `ws`) | Refuses 19988/558; bounded concurrency; statuses/errors/timeouts; baseline/final relay proc checks; `--burst --concurrency --out` |
| `soak.mjs` | Paced `/ui/` soak with 1 Hz proc sampling, slope/flatness, clean SIGTERM stop or `--no-stop` | Node 22 | Refuses 19988/558; verifies pid gone/port closed/tree gone/zombies 0; `--duration` default 30 s, supports 600/3600; `--rps` default 100 |
| `timeouts.mjs` | Standalone S4 stalled HTTP header/body + fake raw TCP/WS endpoint timeout drill (F14) | Node 22 | Refuses 19988/558; isolated relay; fake-helper-only (no Rust CDP/BiDi driver); bounded client timeouts/leak/hygiene checks |
| `run-all.sh` | Fail-closed preflight → isolated `rowser serve` (`env -i`, own session/PGID) → smoke → ramp → ws-burst → soak → cleanup trap → final checks + `summary.json`/`summary.txt` | Bash + Node/Python | `ROWSER_BIN` required; workdir new/empty under `<workdir>/`; ephemeral port ≠19988; asserts pid 558 alive, Chrome 0, zombies 0 before/after; kills only own pid/PGID by start-time match |
| `README.md` | Isolation contract, usage, checks, non-claims | — | — |

## Isolation contract (summary; full text in `stress/local/README.md`)

- Own temp root under `<workdir>/` (default `<workdir>/f13-e6-results`), new/empty;
  `HOME`, `XDG_*`, `OPENCODE_BROWSER_HOME`, `TMPDIR`, logs/results all inside it.
- `env -i` relay start with update/autostart/Firefox-discovery off and no Chrome env/PATH;
  ephemeral loopback port; hard refuse **port 19988** and **pid 558** in every script.
- Assert live pid 558 alive before/after; never connect to `:19988`; never touch operator profile
  `$HOME/.config/*`, `/config`, OpenBao, panel, Railway, backups or secrets.
- Own process group (`setsid`), SIGTERM only to own pid/PGID verified by `/proc/<pid>/stat` start
  time; cleanup trap; final check pid gone/port refused/no leftover markers/temp files expected only.
- Run-owned Chrome 0 before/after (scripts never launch a browser; concurrent-lane global
  Chrome/Chromium count is recorded as host context); no sudo/systemctl/iptables; no token
  read/print; no data-bearing UI.

## Planned phases S0–S8

| Phase | Test | Status in this lane | Pass criteria / notes |
|---|---|---|---|
| S0 | Isolation preflight | Implemented in `run-all.sh` (`preflight.json`) | Workdir under `<workdir>/` new/empty; port free and ≠19988; pid 558 alive; Chrome 0; zombies 0; `ROWSER_BIN` executable; optional `--ui-dist` present if given |
| S1 | Static `/ui/` HTTP smoke | Implemented (`smoke_ui.py`), tested built mode; fallback mode supported when binary embeds `ui-fallback` | Exact CSP/security headers/cache/ETag/304/HEAD/404/401/Host/Fetch-Site; bytes match `ui-dist` when supplied; empty-state/no-data-bearing checks; JSON counts |
| S2 | Progressive ramp `/ui/` | Implemented (`ramp.mjs`), tested at `1,4,8,16` × 3 s; default full steps `1,4,8,16,32,64` | 0 errors/mismatches/timeouts; per-step p50/p95/p99/max/mean/RPS + RSS/PSS/fds/threads/PIDs; loadavg/cgroup throttle delta; relay pid unchanged |
| S3 | WS/disconnect bursts | Static relay burst implemented (`ws-burst.mjs`), tested ~100 ops; E2E reconnect storm deferred | 0 errors/unexpected statuses; relay alive, pid stable, fds/threads/RSS bounded, zombies 0; E2E extension reconnect (service-worker stop/reload/own relay kill+restart) later lane |
| S4 | CDP/BiDi + HTTP timeouts | **Partially implemented F14 (`stress/local/timeouts.mjs`), fake-helper-only:** isolated relay stalled HTTP header/body + fake silent/partial-upgrade/partial-frame/RST/refused endpoints bounded at ~800 ms client side (PASS ~9.6 s); **no Rust CDP/BiDi driver invocation and no own-pid SIGSTOP/SIGCONT**; real driver Rust timeout tests still open (F16); no typed `DriverError::Timeout` claim | Fake stalled/partial/RST CDP/BiDi endpoints; stalled HTTP header/body bursts; own-pid SIGSTOP/SIGCONT; bounded typed errors, no leaks/zombies |
| S5 | Soak (static + E2E) | Static implemented/tested short; `--duration 600`/`3600` supported; E2E soak deferred | Static: 0 errors/timeouts, RSS/PSS/fds/threads/PIDs/state flat within thresholds, zombies 0, clean SIGTERM → pid gone/port closed/expected files. E2E later: headless isolated stack, workers 2→4, `--no-sites`, local-safe chaos subset with explicit unavailable-chaos reporting |
| S6 | E2E headless scenarios | Deferred to later dedicated E2E/prep lane | Reuse `stress/perf/stack.ts` pattern (temp home/profile, headless CfT + extension, resolver blocked), `McpClient` with built `rowser`; core/soak/lease subset; no `ws` dep unless replaced; fuzz only if module availability resolved |
| S7 | Release M3 measurement | **OPEN** — methodology only, not run, no claim | Separate idle-window protocol (see gap table); current host not idle; require throttle delta 0, own-Chrome 0, 3–5 attempts, p50/p95/max (+ test-only raw/p99 instrumentation); no pass unless every valid attempt <500 ms |
| S8 | Headed battery (Xvfb/box) | **BLOCKED** — `wssh` absent, Xvfb/xvfb-run absent; headless CfT 159 exists at `<chrome-for-testing>/chrome` (not launched here) | Only after operator-authorized Xvfb/box; private display/profile/port/debug port ≠19988/9222; no VNC/external exposure; never operator profile/live relay |

## Later E2E lane criteria (Wave V)

- Only after Wave E integration + isolated code gate (≥1449 passed/0 failed/2 ignored if code
  changed; counts 35/36 OFF, 46/47 ON, protocol v3 preserved).
- Dedicated E2E lane owns the single Chrome/tab via `tools.browse.*`; opens own tab only when
  directed and closes it; logins/2FA/captcha/payment via `handoff`; never asks password/code in chat;
  never captures while password is visible.
- Isolated relay on ephemeral port with own temp `OPENCODE_BROWSER_HOME`/profile; never `:19988`
  pid 558; one Chrome globally; no parallel Chrome; no Railway load without OP-11; no secrets.
- Use headless CfT 159 (`--headless=new`, private `--user-data-dir`, `--load-extension=<dist>`,
  resolver block, own debug port ≠9222/9223, `--no-sandbox` only for root) for extension+relay E2E;
  extend `stress/local/` with local-safe chaos/timeout coverage (no iptables/systemctl/xdotool);
  fail/report unavailable chaos explicitly instead of silent pass.
- Evidence: all scenarios/timeout/WS/soak assertions, no leaked Chrome/relay/zombies, logs under
  `<workdir>/`, report + vault update; stop at every operator gate.

## M3 status (OPEN — no claim)

M3 remains **OPEN** (105). F12/f10/f8/f11 release attempts were 586.7/610.3/491.0 ms under loadavg
28–38; the test emits p50/p95/max for n=30 nearest-rank without p99/raw samples; the release profile
differs from the historical O2 baseline. This lane does not run or claim M3; `stress/local` only
records loadavg/cgroup throttle context. Current shared host loadavg is ~29 (not idle). A valid M3
run requires a dedicated idle window with clean preflight gates, throttle delta 0, own-Chrome 0,
3–5 sequential release attempts and per-attempt p50/p95/max (+ test-only raw/p99 instrumentation,
n≥100); PASS only if every valid attempt p95 <500 ms. M3 decision stays with the operator.

## Non-claims

- No browser/Chrome launch in this lane, no headed/visual/extension E2E, no box (`wssh`) stress, no
  Xvfb install, no Railway/public ingress smoke/soak, no token rotation, no workflow publish.
- No live relay `:19988` contact; live pid 558 only asserted alive/read from `/proc`; no operator
  profile/cookies/config/token read; no secrets/PII printed; no data-bearing UI added.
- Scripts cover only the static `/ui/` P0 shell on an isolated Rust relay plus raw unpaired
  `/extension` and unauthenticated `/devtools/*` bursts; they do not test token APIs, MCP stdio,
  pairing, CDP/BiDi drivers, stream/human-control WS, or Chrome behavior.
- No M3/acceptance/GA claim; 35/36 OFF, 46/47 ON, protocol v3 and `//content` invariants untouched
  (no Rust/UI code changes in this lane).
- Shared-host loadavg/cgroup throttle are recorded as context, not controlled.

## First tested run (local, isolated)

Date 2026-12-17, lane `e6-stress-tools`, F12 release binary
`<browser-binary>` (10,316,240 B, SHA-256
`7c7d2db8ee356ee2df318541383997272b5047de88da826ea80f14003575de17`, version `0.4.0`), workdir
`<workdir>/f13-e6-results`, ephemeral loopback port `33691`, `ui-dist` from
`<worktree>/rust/crates/browse-relay/ui-dist` (`index.html` SHA-256
`a9c1ec78c971bf85e5520ea10dc30d6a2a31a9b121247c58421514753aab8562`). Parameters: ramp
`1,4,8,16` × 3 s (warmup 1 s, cooldown 1 s), ws-burst 100 ops @ concurrency 16, soak 30 s @
100 rps. Total runtime **49 s**; host loadavg ~35/32/31, cgroup 8 CPU, **0** throttled periods
delta, `oom_kill` 0. Verdict: **PASS** (all phases + mandatory final checks; live pid 558 alive
before/after, chrome_own 0, zombies 0, relay gone, port closed). Global Chrome was 6/14 processes
at preflight/final from a concurrent `e4` cargo-test lane on the shared host; run-owned Chrome was
**0** (never launched by this lane).

| Phase | Result | Key metrics |
|---|---|---|
| S1 smoke | **PASS** 344/344 | built mode; byte-match `ui-dist`; CSP/headers/ETag/304/HEAD/404/401/Host/Fetch-Site/empty-state/no-data-bearing |
| S2 ramp | **PASS** 255,264 req, 0 errors/mismatches/timeouts | c1 13,858.2 rps p50 0.040 / p95 0.186 / p99 0.393 / max 7.741 ms; c4 22,651.2 rps p50 0.116 / p95 0.461 / p99 0.919 / max 4.655 ms; c8 23,039.1 rps p50 0.242 / p95 0.835 / p99 1.620 / max 9.037 ms; c16 25,545.6 rps p50 0.484 / p95 1.329 / p99 2.678 / max 13.024 ms. RSS 8,916→10,168 kB / PSS 6,814→8,065 kB across ramp (per-step +4/+256/+328/+600 kB allocations settling); fds 10 at every step boundary (peak 11/14/18/26 during c1/c4/c8/c16 keep-alive load), threads 10, PIDs 1, zombies 0 |
| S3 ws-burst | **PASS** 100 ops | `/extension` 40×101, `/devtools/browser/*` 30×401, `/ui/` 30×200; 0 errors/timeouts/unexpected; RSS 10,168→13,496 kB after upgrades (delta +3,328 kB), PSS +3,428 kB, fds 10→10, threads 10→10, PIDs 1, zombies 0; relay alive pid unchanged |
| S5 static soak | **PASS** 3,000/3,000, 100.03 rps, 0 errors | p50 0.924 / p95 3.647 / p99 7.718 / max 21.306 / mean 1.384 ms; CPU 0.45 s = 1.54% of one core; RSS 13,496→13,560 kB (growth 64 kB ≤ 2,048 kB bound, slope +47.69 kB/min), PSS 11,417→11,450 kB (slope +94.18 kB/min), fds idle delta 0 (load-tick max 13, client keep-alive sockets), threads 10→10, PIDs 1, state bytes delta 0, zombies own 0/global 0; flatness all checks true; clean SIGTERM exit in 201 ms, no forced kill, port closed, tree gone, zombies after 0 |
| Final | **PASS** all mandatory checks | pid 558 alive; chrome_own 0 (global 14 external e4); zombies 0; relay pid gone; port closed; no leftover run processes; home only `logs/relay.log`, `relay-token`, `relays/33691/{last-port.json,tabs.json}`; fake HOME empty; token mode `600`; `/config` presence unchanged |

Attempt notes (shared-host concurrency): earlier preflight refused while a concurrent lane had
Chrome open; another attempt failed only on a transient external global zombie tick (own tree 0,
boundary 0), leading to the phase rule (own-tree zombies always 0; global zombies 0 at
baseline/final/stop; transient external tick max reported); another attempt failed only on the
global-Chrome final instant (6 external e4 Chrome processes), leading to the final-check split
(`chrome_own_zero` mandatory, `chrome_global_zero`/`chrome_global_count` recorded as context,
own run proves no browser via env/cmdline markers). Soak flatness was tightened during testing to
check RSS/PSS growth bounds (reclaim/drop allowed) and idle fds delta (load-tick fds max reported).
Evidence: `<workdir>/f13-e6-results/{summary.json,summary.txt,logs/,results/}`; earlier
attempts archived under `<workdir>/f13-e6-results-*`. These are local isolated drill numbers,
**not** M3/release acceptance; host was not idle.
