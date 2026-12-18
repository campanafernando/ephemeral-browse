# Stress testing browse

Scripts that stress browse end to end on a real, headed Chrome: a scenario suite, a soak with chaos, a fuzzer and a
smoke test. They run on a disposable Linux box (we use the exe.dev VM `browse-stress.exe.xyz`), never on a machine
whose browser or relay someone uses.

## Local isolated harness (`stress/local/`)

For local Frente 2 prep without a browser, live relay, or new dependencies, see
[`local/README.md`](local/README.md) and [`../docs/rowser/STRESS-PLAN.md`](../docs/rowser/STRESS-PLAN.md):
stdlib-only smoke/ramp/ws-burst/soak of the static `/ui/` shell against an isolated ephemeral-port relay
(refuses `:19988`/pid 558, temp `OPENCODE_BROWSER_HOME`, Chrome 0, clean SIGTERM). The box suite below is
unchanged and still needs `wssh` + headed Chrome.

## The box

`exe/provision.sh` sets up an Ubuntu 24.04 box and is safe to re-run:

- Node 24 (in `/usr/local`), Bun (the `packageManager` version), Xvfb + fluxbox, Noto fonts (CJK, emoji), ffmpeg,
  x11vnc + noVNC, and Chrome for Testing stable (`~/chrome-for-testing/current`).
- `~/browse`: a clone of this repo, built and paired with `bun run setup`.
- systemd units (`exe/units/`): `browse-xvfb` (display `:99`), `browse-wm`, `browse-chrome` (headed Chrome with the
  extension, restarted on crash), `browse-vnc` (localhost only) and `browse-novnc` (port 8000).
- The relay is not a service: like on a laptop, any CLI or MCP call starts it on `127.0.0.1:19988`.

Chrome's flags are in `exe/chrome.sh`. The profile is `~/stress-profile` with developer mode on (browse's
`install`/`update` reload the extension, and Chrome disables reloaded unpacked extensions while developer mode is
off). Chrome also listens on `127.0.0.1:9222` (`--remote-debugging-port`): **that port is for the harness only**, to
click handoff cards like a person, stop the extension's service worker and count tabs, groups and debugger
attachments. browse never uses it.

Watch the browser at <https://browse-stress.exe.xyz/vnc.html> (exe.dev's proxy, private to people with access to the
VM; keep it private). Click **Connect**; no VNC password, the proxy is the gate.

```sh
wssh browse-stress.exe.xyz                                 # shell (wssh: ssh with the work key)
wssh browse-stress.exe.xyz 'node ~/browse/cli/dist/cli.mjs status'
wssh browse-stress.exe.xyz 'sudo systemctl restart browse-chrome'
stress/exe/deploy.sh                                       # copy this working tree to the box, rebuild, restart the relay
```

`deploy.sh` rsyncs uncommitted work too (nothing is pushed), keeping the box's `.git`, `node_modules`, builds and
pairing code.

## Canary

`bash stress/exe/provision.sh --canary-only` adds the release lane to a provisioned box without rebuilding its checkout
or restarting `browse-chrome`. User `canary` installs the published dev binary via the real Bash installer. Its headed
Chrome for Testing uses the installer's checksum-verified dev zip, a private Xvfb and relay `:19770`; the kernel blocks
that user's access to `:19988`. Every ~5 min the daemon checks npm. It observes the live relay **and loaded extension**
switching, allows an idle update window, and flags and forces `browse update` after an hour. Each build gets core
scenarios and 30 min of chaos. At ~03:00 local time (or next idle slot) it runs 60 min of all chaos, 15 min of fuzz,
an npx MCP smoke, then 30 min of two-browser affinity checks if Brave installed. Network faults affect only `canary`;
the toolbar fault uses a real keyboard shortcut. Runs are serial. Between them it submits a fixture form, occasionally
visits example.com, samples RSS/fds/tabs and leaves quiet time before reconnecting. At 6 min down it tries a user relay
restart; at 30 min it restarts its own browser and forces the relay restart. Both actions are recorded.

```sh
sudo -Hu canary /usr/local/bin/node /opt/browse-canary/stress/canary/report.ts   # last 24 h + 7 d
sudo systemctl stop browse-canary     # pause (disable --now to keep paused after reboot); start to resume
```

History and private run folders (`result.json`, `summary.md`, `run.log` and the harness artifacts) live under
`/home/canary/canary`. Optional: set `CANARY_SLACK_WEBHOOK` in root-only `/etc/browse-canary-alerts.env` and restart
`browse-canary`; unset means journal only. Alerts link to the host with the run path (or `CANARY_RESULTS_URL/<run>/`
if an existing private artifact viewer is configured). No success alerts. The canary doesn't publish results.

## Runners

All of them run on the box from `~/browse`, write JSONL plus a `summary.md` under `~/stress-results/<time>-<kind>/`
and exit non-zero when something failed.

| Command | What it does |
| --- | --- |
| `node stress/smoke.ts` | One MCP stdio session: initialize, tools/list, status, navigate, snapshot, fill, click, screenshot, network capture, recording, session_delete |
| `node stress/run-scenarios.ts [--only a,b] [--tag core] [--repeat N]` | The scenario suite (`scenarios.ts`) once, serially, a fresh session per scenario |
| `node stress/soak.ts [--workers 8] [--minutes 60] [--chaos-every 120] [--chaos a,b]` | N agents loop scenarios and real sites while chaos hits; metrics every 30 s |
| `node stress/fuzz.ts [--minutes 15] [--seed N]` | Malformed and hostile input at the HTTP API, CDP WebSocket, /extension and MCP tools |
| `bash stress/run-all.sh [soakMinutes] [fuzzMinutes]` | All of the above in order (run it in tmux) |

```sh
wssh browse-stress.exe.xyz "tmux new -d -s stress 'bash ~/browse/stress/run-all.sh 60 15 2>&1 | tee ~/stress-results/run-all.log'"
rsync -az -e wssh browse-stress.exe.xyz:stress-results/ /tmp/browse-stress-results/   # fetch results
```

Type-check the runners with `cli/node_modules/.bin/tsgo --noEmit -p stress/tsconfig.json` (they run with Node's type
stripping, no build step).

The scenarios serve a fixture site on `127.0.0.1:4510` (and `localhost:4510` as a second origin). Add a scenario by
appending to `scenarios` in `scenarios.ts`; tag it `soak` if it's safe to run beside other agents.

### Federation `lease-race` (fork addition)

`lease-race` (tag `lease`, not `soak`) exercises the fork's generic `lease`
tool: four owners race `acquire` on one numeric tab — exactly one wins, the
losers get errors naming the holder and its fencing number, the winner
renews and releases, and the next `acquire` gets fencing+1. `lease` is
advisory in v0 (no other tool checks it), with `ttlSeconds` 1–3600 (default
60), fencing monotonic per tab, state lost on relay restart, and `owner` as
an explicit label with no session identity. See `../docs/federation-v0.md`.

```sh
BROWSE_STRESS_BINARY=<built rust browse> node stress/run-scenarios.ts --only lease-race
```

The built Rust binary is mandatory: the default TS CLI (`cli/dist/cli.mjs`)
has no `lease` tool. This scenario needs a real browser on a stress box; the
local gate is the cargo unit tests plus the MCP protocol tests
(`cargo test -p browse-relay`, `cargo test -p browse --test mcp_protocol`).

### Distinct-session lease scenarios (code added; box run pending)

Three scenarios appended to `scenarios.ts` (tag `lease`, not `soak`; Rust binary mandatory as above)
drive the calling session through `call(name, args, timeoutMs, { sessionID })` / `{ meta }` and the
exported `metaForSession()` helper in `lib/mcp.ts` (injects `params._meta["ai.opencode/sessionID"]`;
with no opts the wire is unchanged — no `_meta` key):

| Scenario | Proves (over the real relay + extension on the box) |
| --- | --- |
| `lease-session-race` | 4 sessions race one numeric tab: exactly 1 winner (`fencing=1`, `owner=winner`); losers get `leased by <winner>` + `fencing 1`; loser renew/release refused (`only <winner> can …`); a loser sending `owner=<winner>` under its own session gets exactly `owner must match the calling session` naming neither session; winner renew/release ok, next grant `fencing=2`. Sub-case: a session seen only on `server/discover`/`tools/list` does not stick to a bare `tools/call` (`owner is required`), while the full-modern `metaForSession()` `_meta` on the call does carry it. |
| `lease-session-pooled` | One pooled `McpClient`, interleaved identities on 3 tabs: session A acquires tab1, a session-less explicit `owner=worker-1` acquires tab2 (must not inherit A), A renews tab1, session C acquires tab3 — `lease status` owners are exactly `A, worker-1, C`. |
| `lease-contention-nway` | 8 sessions × 5 waves on one tab: exactly 1 winner per wave, fencing exactly `1..5`, losers never bump it and never see a `busy` refusal; wave 3 fires 20 concurrent winner renews against 7 loser acquires — renews all ok, fencing unchanged, winner keeps the lease; whole scenario < 60 s. |

Session is **correlation, not authentication**: a forged-but-valid session succeeds by design, so
these pin the per-call claim and refusal shapes — they are characterization, never a security pass.
Box execution was not run when these were added (no `wssh` in that lane); the local gates above
remain the executed evidence until the box phase below runs them.

```sh
BROWSE_STRESS_BINARY=<built rust browse> node stress/run-scenarios.ts --only lease-session-race,lease-session-pooled,lease-contention-nway
```

### Box phases: `fill_secret` harness implemented (scripts only; HITL scenarios still planned)

> Status: `lease-enforce-write` and the `fill-secret-*` scenarios **are** implemented
> (`scenarios.ts`, `lib/secure-fixtures.ts`, `lib/fake-resolver.ts`, sequenced by
> `run-close-scenarios.sh`; see `box-run.md`), but nothing has run on a box — `wssh` is absent on
> the build host, so box rows are `BLOCKED (no wssh)`, never passes. The `challenge-*` / `hitl-*`
> scenarios are still **not** implemented: `run-scenarios.ts --only <unknown>` selects 0 rows and
> prints `0/0`, which is not a pass. Do not add those names to a phase until they exist.

At this base the shapes are pinned (no guessing in the harness lane):
`hitl {action: start|frame|click|status|resume, tab, sessionId, fx, fy (fractions of the crop,
0–1), timeoutSeconds}` and `fill_secret {tab, secret_ref|ref (vault://…), selector|target…}`.
The primary HITL geometry gate is the local headless-Chrome cargo suite (challenge rect composed
through frames, frame crop = `rect_css × DSF`, click fraction landing, resume/idempotent,
skips = fail); the box adds only the headed/real-extension proof (CDP `getBoundingClientRect`
oracle ±2 CSS px, non-blank crop on the visible tab, fallback to `handoff`, two-tab isolation).

`fill_secret` box prerequisites (why HTTPS is mandatory):

- The real relay refuses **every** `http://` secret fill, loopback included, requires an explicit
  non-wildcard tab `allowedOrigins`, and requires the resolved `origins` to bind the element's
  frame origin. The stock fixture (`http://127.0.0.1:4510`) can therefore never fill positively:
  `lib/secure-fixtures.ts` adds a second, HTTPS fixture origin (self-signed cert generated by
  `run-close-scenarios.sh` under its mode-600 artifacts dir, never committed) and the wrapper
  launches the **box stress profile only** with `--ignore-certificate-errors` (a systemd drop-in,
  removed and Chrome restarted by the trap afterwards; certificate errors will not surface as
  challenges in this phase, by design — never in any other profile).
- The fake resolver (`lib/fake-resolver.ts`) is a loopback HTTP server (`POST {ref, frame_origin} ->
  {value, origins}`) started **in-process by the runner** when the wrapper exports
  `BROWSE_STRESS_SECRET` from a mode-600 file (never argv/log/printed; standalone mode logs only
  `{ref, frame_origin, status, valueLen}` plus per-ref counters the scenarios read directly). Modes,
  keyed by ref suffix: `good`/`good-pin`/`good-child` fill (`[hidden: N characters]`, exactly one
  dispense); `wrong-origin`/`http-origin` refused at pair binding; `err500`/`err403` fail closed
  with no resolver-error text or decoy canary forwarded; `hang` times out inside the bound;
  `malformed`/`empty-value`/`empty-origins` fail closed (and a sentinel in an empty-origins
  response must still never leak); oversize `big` pins the shipped 64 KiB client body cap
  (fail-closed). Parse-invalid refs must make **zero** resolver calls (a missing target likewise;
  a non-text target resolves once, then refuses at the kind check — the shipped guard order).
  Proof is without plaintext: the fixture page compares length/SHA-256 (`MATCH len=N`), `eval` of
  the field returns `[redacted]`, and the wrapper counts sentinel hits over the relay log + results
  dir (expect 0, counts only) before fetching — the value itself never leaves the box. The local
  OpenBao **lab token stays local** (`127.0.0.1:18200`) and is never copied to the box.
- Relay-singleton false-pass guard: the relay is started by the first MCP/CLI child and reads
  resolver/enforcement env at startup, so each phase kills the relay first and asserts the new pid
  differs from the previous phase's (a silently reused relay = false green). Runner env already
  spreads to the MCP child and the relay it spawns, so wrapper-exported env is the only wiring.
  Negative control first, resolver URL unset: `fill_secret` fails closed
  (`no secret resolver is configured`) and the field stays unchanged.

Planned box phase order (serial — one shared relay/env/tabs, never parallel runners;
full commands in the stress-design report §8.3):

| Phase | Env / setup | Runs |
| --- | --- | --- |
| 1. Default | enforce off, resolver unset, fresh relay (pid asserted) | `lease-race`, `lease-session-*`, `lease-contention-nway`, `lease-enforce-write` (off branch); repeat leg `--repeat 3` on the two session races |
| 2. Enforcement | `OPENCODE_BROWSER_LEASE_ENFORCE=write`, fresh relay | `lease-enforce-write` (write branch: refusals leave the field untouched per the CDP oracle; read-only surface unaffected) |
| 3. Secrets | HTTPS fixture + in-process fake resolver (sentinel env), cert-trust drop-in on the box profile only, fresh relay, then sentinel grep gate | `fill-secret-fake-resolver`, `fill-secret-refusals`, `fill-secret-leak-sweep`, `fill-secret-concurrent` (+ the `fill_secret` sub-case of `lease-enforce-write`) |
| 4. Restart (last secret phase — kills the relay by design) | secret env kept, fresh relay | `relay-restart-state` (lease state gone, fencing restarts at 1, secret fill re-resolves — counter increments) |
| 5. Fuzz | resolver URL **unset**, relay killed first | `node stress/fuzz.ts --minutes 5 --seed 20261213` — anomalies 0, relay pid stable across the run |

The fuzzer now carries the federation surfaces locally (no box needed to commit it): `lease`,
`fill_secret` and `hitl` in `TOOLS` with structured corpora, a session/`_meta` corpus injected
through `call()` opts, and a raw-socket `OpenCode-Browser-Session` header corpus (duplicate /
case-varied / oversize / unicode / CRLF-injection). `fill_secret` fuzzing is fail-closed by
construction — parse-invalid refs whenever a resolver URL is set, valid-shaped refs only while it
is unset, and never a tab id that names a live fixture tab — so there is no live-resolver positive
fuzz. Run it only in phase 5 above.

**Soak chaos events:** `relay-kill9` (kill -9; the next call restarts it), `sw-stop` (terminates the extension's
service worker), `close-agent-tabs`, `close-windows`, `chrome-restart`, `network-drop` (iptables drops ports 80, 443
and 53 for 10 to 25 s), `session-delete` (mid-task), `mcp-kill` (an agent's MCP server dies), `tabs-cleanup`,
`toolbar-stop` (the user clicks the toolbar button on an agent's tab, the kill switch). After each one a probe session
must run an execute within `--recovery-bound` seconds. Tasks overlapping a chaos window are left out of the success
rate. Pass criteria: calm success rate, every event recovered, no stuck workers, no relay restarts that chaos didn't
cause, bounded growth (relay RSS on the longest single-PID span after 2 minutes of uptime, insufficient below 10 minutes
of measurements; fds and tabs after a 5-minute run warm-up), every tab a session holds
tracked for idle cleanup throughout, and no leaked tabs after the run (neither held by a session nor a window's active
tab).

`toolbar-stop` clicks through a test hook the extension has only when built with `OPENCODE_BROWSER_TEST_HOOKS=1`
(`exe/deploy.sh` builds it that way; release builds compile the hook out). It lives in the service worker's globals,
which the harness reaches over the debugging port; pages can't.

**Fuzz checks:** the relay never restarts or stops answering `/version`, nothing but `/` and `/version` answers without
the token, foreign `Host` headers and non-extension origins are refused, an unpaired `/extension` client never
displaces the real extension, and the MCP server never exits on bad input.

## Installed artifacts (what users run)

`installed.ts` drives browse the way a user has it, not the checkout: the binary the curl installer put in a throwaway
`$HOME` (or the npm shim), a headed Chrome for Testing with the **release zip** as the store extension, paired through
install's link or by typing the code into the settings page. Each scenario injects one fault a user meets and records how
long browse took to work again and whether the user had to do anything:

```sh
stress/exe/installed-setup.sh curl            # curl installer into ~/u/home-curl
stress/exe/installed-setup.sh curl 0.0.6 old  # a pinned version into ~/u/home-curl-old
stress/exe/installed-setup.sh npm             # npm installer into ~/u/home-npm
node stress/installed.ts [--user curl] [--port 19988] [--debug-port 9222] [--extension ~/u/ext-0.0.8-store] [--only a,b]
```

The extension folders under `~/u/ext-*` are the release zips with the store's public key added to `manifest.json`, so
loaded unpacked they get the store id (`mfnicocicmmlkpjnaffgihfjhdgjkdjg`), which is the only store origin the relay
accepts. Get the key from the store's CRX header (`clients2.google.com/service/update2/crx?…x=id%3D<id>%26uc`,
CRX3 `sha256_with_rsa.public_key`). Several users can run side by side on different relay ports and debugging ports.

Scenarios: `first-pairing`, `repair-after-revoke`, `relay-kill9`, `relay-restart`, `chrome-restart`, `chrome-crash`,
`sw-stop`, `extension-reload`, `extension-update` (old build in, reload, new build in, reload), `sleep` (relay and
browser SIGSTOPped), `sleep-chrome-only`, `sleep-relay-only`, `network-drop` (the relay port), `two-browsers`,
`remote-pairing` (`install --remote`, a second profile pairs at the box's network address), `npm-to-binary` (the curl
installer over an npm install), `many-agents`, `agents-die`, `idle`. The long ones (`sleep-*`, `idle`, `remote-pairing`,
`npm-to-binary`, `repair-after-revoke`) run only with `--only`.

**Soak chaos events added for connection stress:** `relay-freeze` and `chrome-freeze` (SIGSTOP for 25 to 45 s, the
machine sleeping), `relay-port-drop` (iptables drops the relay's port, a VPN flap) and `extension-reload`. Run these
on a disposable Linux stress VM; the canary retains its original chaos set and restricted network helper.

## Driving the box from a Mac

The MCP server can run on the box over SSH, so an agent on a Mac drives the box's browser:

```sh
node stress/smoke.ts --remote browse-stress.exe.xyz   # initialize, tools/list, status through wssh
```

An opencode MCP server entry for it (add it yourself; nothing here edits your config):

```json
{
  "mcp": {
    "servers": {
      "browse-stress": {
        "type": "local",
        "command": ["wssh", "browse-stress.exe.xyz", "/usr/local/bin/node", "/home/exedev/browse/cli/dist/cli.mjs", "mcp"]
      }
    }
  }
}
```

Use the full `/usr/local/bin/node` path: exe.dev's SSH `PATH` lists `/usr/local/bin` last.

## Stealth benchmark (local probe + detector sites)

The box above measures robustness, not stealth: Linux, Xvfb and Chrome for Testing look nothing like a user's
browser. `stress/stealth/run.ts` measures what sites can tell about browse on a real browser (Chrome-family via the
extension, Firefox via WebDriver BiDi, or both side by side). Public detector sites never run in CI (`--probe-only`
is completely local on `127.0.0.1` and safe to run anytime).

```sh
node stress/stealth/run.ts --probe-only                           # local probe + 0-100 scorecard (no public sites)
node stress/stealth/run.ts --probe-only --browsers chrome,firefox # compare Chrome and Firefox side by side
node stress/stealth/run.ts --probe-only --strict --min-score 85 --baseline baseline.json
node stress/stealth/run.ts --sites sannysoft,rebrowser,brotector  # specific public detector sites
node stress/stealth/run.ts --list-sites                           # list all built-in public detector ids
node stress/stealth/run.ts --sites-file my-sites.json --out /tmp/stealth-run
```

The runner spawns the Rust `browse` binary (`$BROWSE_STRESS_BINARY`, `~/.local/bin/browse`, or
`rust/target/{release,debug}/browse`) with `OPENCODE_BROWSER_TOOLS=execute` and `OPENCODE_BROWSER_HUMAN_INPUT=on`,
discovers connected browsers from `status`, opens a tab via `tabs { action: "new", browser, group, keepOpen: true }`,
and drives `execute` with `{ tab, code, timeoutMs }` (closing the tab on exit unless `--keep-tab`). Prefer a separate
browser profile paired to its own relay (`OPENCODE_BROWSER_HOME` / `OPENCODE_BROWSER_PORT`), and report clean-profile
and warm-profile runs separately.

- **Local probe** (`stress/stealth/probe.html` v2 + `snapshot.js`, scored by `score.ts`): exercises mouse trajectories,
  hover, click, `keyboard.type`, `fill`, `selectOption`, `dragAndDrop`, wheel, and pre-gesture/main-world `evaluate`,
  then scores 5 weighted groups (0–100, with P0 bot oracles capping the score at ≤49):
  1. **Automation & browser flags (25):** `navigator.webdriver`, Firefox `window.dump` (`remote.prefs.recommended`),
     BiDi `window.__browseDocument` prototype trap, `evictForeignFrames` DOM-decoy deletion canary, `<browse-handoff>` /
     `[popover="manual"]` nodes, automation globals, and Chromium main-world `chrome.runtime` / extension resources.
  2. **Input & form provenance (30):** `isTrusted` across pointer/key/input/change/drop, key-backed `InputEvent` checks,
     visibility/focus coherence (`inputWhileHidden`, `hidden && hasFocus()`, silent state flips), `UIEvent.detail`,
     pressed pointer `pressure`, 0.1-px coordinate lattice detection, `screenX/Y` vs `clientX/Y`, `pointerrawupdate` and
     `getCoalescedEvents()`.
  3. **Kinematics & timing realism (15):** key dwell median, inter-key CV, mouse path efficiency, click scatter &
     down/up coordinate drift, and programmatic pre-click center-scroll detection.
  4. **Runtime & execution integrity (15):** `Function.prototype.toString`, 2026 `Runtime.enable` canaries (`Error.stack`
     getter, `Error.prepareStackTrace`, `error.name` reads, prototype `Proxy` `ownKeys` on `console.debug/dir/table`),
     pre-gesture `navigator.userActivation`, trapped main-world calls, and `sourceURL` leaks.
  5. **Environment & network parity (15):** Window vs Dedicated/Shared/Service Workers (`navigator`, UA-CH, full `Intl`,
     `OffscreenCanvas` 2D, WebGL, WebGPU), `document.nextHopProtocol` vs subresources, same-origin & sandboxed `srcdoc`
     iframe parity, and outer vs inner window geometry.
- **Detector sites** (`stress/stealth/sites.ts`): `sannysoft`, `browserscan`, `creepjs`, `rebrowser`, `brotector`,
  `botd`, `deviceandbrowserinfo`, `incolumitas`, `pixelscan`, `pixelscan-bot`, `fingerprint-demo`, `recaptcha-v3`,
  `browserleaks-tls`, `browserleaks-js`, and `cloudcruise-turnstile`. Each gets a screenshot (ground truth), a
  best-effort verdict, and any `Challenge:` line from `execute`.

Results go to `~/stress-results/<time>-stealth/` (or `--out`): top-level `results.json` + `summary.md` plus per-browser
`<browser>/{probe.json,scorecard.json,summary.md,probe.png,<site>.png}`. Exit codes: `0` pass, `1` fail / below
`--min-score` / baseline regression, `2` infrastructure error. Keep live-site results private.

## Fork addendum — `lease` scenario (ephemeral-browse)

> Describes modifications to upstream `anomalyco/browse` @ `8901003`. MIT
> License (see `LICENSE`).

The fork adds a `lease-race` scenario (`stress/scenarios.ts`, tag `lease`):
four explicit owners race `acquire` on one numeric tab; exactly one wins,
losers get holder/fencing errors, the winner renews/releases, next acquire
gets fencing+1. It runs only against the built Rust binary (the default TS
CLI has no `lease`):

```sh
BROWSE_STRESS_BINARY=<built rust browse> node stress/run-scenarios.ts --only lease-race
```

A later branch build binds `lease` owner to the MCP session when present
(correlation, not authentication), adds opt-in lease enforcement
(`OPENCODE_BROWSER_LEASE_ENFORCE=write|all`, including `eval`/`execute`/`hitl`),
Plain-surface `fill_secret` (generic HTTP resolver client configured by
`OPENCODE_BROWSER_SECRET_RESOLVER_URL`/`_TOKEN`), challenge rects and the
`hitl` tool (S4b–S4d). Verified counts there (`pdf` off): linked 36 /
Plain 34 / Execute 6 / all_mcp 35. Distinct-session racing
(`lease-session-race`, `lease-session-pooled`, `lease-contention-nway`) and
`lease`/`fill_secret`/`hitl` fuzz corpora now exist as stress code (box
execution pending); `fill_secret`/HITL positive box phases are documented but
not implemented, and local cargo/MCP gates are their evidence. A box wrapper
must restart the relay per phase (singleton started by the first MCP/CLI child;
env changes do nothing until then) and assert a new relay pid, or a phase
silently reuses the old relay and is a false pass. The frozen ephemeral-v1
binary includes none of `lease`/`fill_secret`/session/rect/`hitl`.
