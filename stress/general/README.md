# General-use stress battery (`stress/general/`)

General-purpose battery for Rowser's browser-automation plane, based on the famous harnesses and
browsers actually reachable in this environment. It orchestrates the existing isolated local
harnesses, records explicit SKIP reasons, and adds paced read-only live checks for the deployed
`/ui/` edge and the authenticated `/api/mobile/*` bridge API.

**General use only.** No captcha/puzzle solving, no stealth or fingerprint evasion, no scraping
loops, no login automation, no load against third-party sites. Public pages are single-pass
read-only targets on the allowlist below; all real load goes to the isolated loopback relay.

## Inventory measured 2026-12-18 (honest)

| Family | Available now | Claim |
|---|---|---|
| Chrome / Chromium (local CfT 159) | `/tmp/opencode/chrome/chrome-linux64/chrome` | Headless perf lane only (`stress/perf`), one Chrome at a time |
| Chromium (remote, Railway `browser` service) | via live `browse` MCP | Agent-driven R1/R2 read-only checks; one own named tab per task |
| Firefox / Edge / Brave / Vivaldi / Opera / Safari | **no binary** | Not tested; `browse-bidi` is beta code, not a measured browser here |
| OpenCode CLI 2.5.1 + `browse` MCP 0.4.0 | yes | Harness checks (`check_local.py`, `check_adapters_local.py`) |
| Codex / Claude Code / Gemini CLI | **absent** | Adapter config shapes only (`check_adapters_local.py`) |
| Playwright / Puppeteer / Selenium / bun | **absent** (bun only when installed) | Browser perf phase SKIPs without bun |

Google integration facts (`read-google-integration`): Rowser has no Google OAuth or Google API
integration. The Google Drive backup is a separate legacy `backup-drive` + rclone pipeline. The
Gemini **model** path works through OpenCode; Gemini **web** is signed out and any login is an
operator handoff. Only Chrome/Chromium can be verified.

Public target allowlist (single pass, no load): `example.com`, `httpbin.org/html`,
`en.wikipedia.org`, `developer.mozilla.org`, `google.com` home only. Challenge pages are recorded
and stopped, never retried.

## Files

| File | Role |
|---|---|
| `battery.sh` | Orchestrator: preflight, phase selection, explicit SKIPs, `summary.json`/`summary.md`, final hygiene checks |
| `live_ui.mjs` | Paced read-only soak of `/ui/` + its own static assets: ≤10 rps hard cap, ETag/HEAD/304, p50/p95/p99 (p99 only when n ≥ 100) |
| `live_api.mjs` | Operator-only read-only pass over `/api/mobile/{status,browser,browser/tabs,browser/screenshot}`; cookie from env, never printed; records HTTP metadata + redacted JSON shape only |
| `README.md` | This file |

`scripts/deploy/smoke_ui_functional.py` (optional companion, in the deploy scripts dir) checks the
post-deploy `/ui/` for functional-app signals (strict CSP, same-origin assets, no inline script, no
legacy static-shell markers, `/api/rowser/*` referenced by the bundle, unauthenticated API 401s).
It is separate from and does not weaken the legacy static `scripts/deploy/smoke_ui.py`.

## Phases

`preflight` and `final-checks` always run. Everything else runs only when selected with
`--phases` (default `relay,mcp,adapters,timeouts`).

| Phase | Delegate | Status rule |
|---|---|---|
| preflight | cgroup memory/pids, loadavg, pid 558, Chrome, zombies, binary sha256, tool inventory | fail-closed on own Chrome, missing binary, missing pid 558 (unless `--allow-missing-live-relay`) |
| relay | `stress/local/run-all.sh` (isolated relay, smoke → ramp → ws-burst → soak → hygiene) | pass/fail; `--soak-seconds 600` for the full read-plan soak |
| mcp | `scripts/harness/check_local.py --binary` | pass/fail |
| adapters | `scripts/harness/check_adapters_local.py --binary` | pass/fail |
| timeouts | `stress/local/timeouts.mjs --binary --workdir --timeout-ms` | pass/fail |
| bridge | `bridge/.venv/bin/python -m pytest tests/test_mobile_browser.py tests/test_mobile.py -q` when `--bridge-dir` is given | pass/fail; SKIP without `--bridge-dir` (backend lane owns it) |
| browser | `stress/perf/run.ts` core/first/tabs/eval + scale 1,4,16 (no 32) | SKIP unless `--browser-perf` **and** bun + Chrome + ext dist + ≥1.5 GiB headroom |
| remote | agent-driven `tools.browse.*` R1/R2 | always SKIP in the shell battery (orchestrator browser lane runs it) |
| smoke | legacy `scripts/deploy/smoke_ui.py --url` (needs `--live-url`; `--railway-edge` for edge cache strings) | pass/fail/SKIP |
| functional | `scripts/deploy/smoke_ui_functional.py --url` | pass/fail/SKIP |
| live-ui | `live_ui.mjs --url --rps --seconds` | pass/fail/SKIP without `--live-url` |
| live-api | `live_api.mjs --url` | SKIP unless `--operator` + `ROWSER_PANEL_COOKIE`/`ROWSER_PANEL_SESSION` + `--live-url` |

A phase that is not selected is recorded as `skip` with a reason; a phase that runs and exits
non-zero is a `fail` and the battery exits 1. Skips never count as passes.

## Usage

Pre-deploy local baseline (no browser, no live URL):

```sh
bash stress/general/battery.sh \
  --workdir /tmp/opencode/rowser-general-stress-$(date -u +%Y%m%dT%H%M%SZ) \
  --binary /tmp/opencode/target-final-f13/debug/rowser \
  --phases relay,mcp,adapters,timeouts \
  --soak-seconds 30
```

The relay phase needs a binary that embeds the `/ui/` shell (or a byte-matching `--ui-dist`);
harness/adapter phases need the current F16 binary. When they differ, pass
`--relay-binary <ui-bearing-rowser>` and keep `--binary` for the harness checks (this is what
the 2026-12-18 baseline run did).

Full relay soak (read-plan S1, 600 s):

```sh
bash stress/general/battery.sh --workdir <root> --binary <rowser> --phases relay --full-soak
```

Live follow-up after deploy (read-only):

```sh
bash stress/general/battery.sh --workdir <root> --binary <rowser> \
  --phases smoke,functional,live-ui \
  --live-url https://opencode-thin-api-production.up.railway.app \
  --railway-edge --live-rps 10 --live-seconds 60
```

Operator-only API pass (cookie exported by the operator from the secret file; never echoed):

```sh
ROWSER_PANEL_COOKIE="$(...)" bash stress/general/battery.sh --workdir <root> --phases live-api \
  --live-url https://opencode-thin-api-production.up.railway.app --operator
```

## Evidence layout and summary contract

`--workdir` must be new/empty under `/tmp/opencode/` (same isolation contract as
`stress/local/`). Layout:

```
<root>/
├── preflight.json
├── logs/                  # relay.log, mcp-check-local.log, adapters-check.log, ...
├── results.tsv
├── relay/                 # stress/local evidence (summary.json, logs/, results/)
├── timeouts/
├── browser/               # only if --browser-perf actually ran
├── live-ui/               # soak.json, smoke-ui-public.json, smoke-functional.json
├── live-api/
├── final-checks.json
├── summary.json
└── summary.md
```

Every phase row is `{id, status: pass|fail|skip, reason, duration_s, evidence}`; `summary.json`
records the preflight host context (memory/pids/loadavg/Chrome/zombies/pid 558/binary hash) and the
final hygiene checks (own processes gone, Chrome 0, pid 558 alive, relay port closed).

## Guard rails

- Never touches live relay `:19988` / pid 558 (liveness check only); own relay on an ephemeral
  loopback port only.
- Memory guard: `memory.current` near `memory.max` is common here because page cache is counted;
  `preflight.json` records anon vs file cache and a headroom estimate. Browser phases require
  ≥1.5 GiB estimated headroom and are SKIPped otherwise. One Chrome lane at a time.
- Shared-host loadavg is recorded, not controlled: numbers from this battery are local drill
  evidence, not M3 or product-latency acceptance.
- No secrets: the operator cookie is read from env and never printed; API bodies are reduced to
  top-level keys/array lengths; no Authorization header is ever sent by `live_ui.mjs`.

## Non-claims

- Does not prove Firefox/Edge/Brave/Vivaldi/Safari support, headed/visual geometry, Google account
  integration, Android/PWA, >4 concurrent Raptors, or public-internet load capacity.
- `live_ui.mjs` measures Railway-edge round trips, not product p99; p99 is reported only when
  n ≥ 100.
- Browser perf is a shared-host measurement: loadavg and cgroup throttling are context, not
  controlled variables.
