# Stress-box runbook — federation phases (`run-close-scenarios.sh`)

Status of this lane: **scripts only**. Nothing here has run on the box — `wssh` is absent on the
build host and `browse-stress.exe.xyz` is unreachable from it, so every box row below is
`BLOCKED (no wssh)`, never a pass. This page is the copy-paste order for the day `wssh` exists.

## 0. Prerequisites on the box (once, after `stress/exe/deploy.sh`)

```sh
# Rust binary ON the box (canonical; the TS CLI has no lease/fill_secret tools):
wssh browse-stress.exe.xyz 'export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=$HOME/browse-target-close; cd ~/browse/rust && cargo build --release -p browse --locked && ls -l $CARGO_TARGET_DIR/release/browse'
# Smoke: relay + extension connected on a fresh build
wssh browse-stress.exe.xyz 'cd ~/browse && BROWSE_STRESS_BINARY=$HOME/browse-target-close/release/browse node cli/dist/cli.mjs status'
```

The lab OpenBao token never goes to the box. Box proof uses the in-process fake resolver
(`stress/lib/fake-resolver.ts`) with a per-run random sentinel.

## 1. The one command (all phases, serial — never parallel runners on one box)

From the host (deploys first), then on the box:

```sh
stress/exe/deploy.sh
wssh browse-stress.exe.xyz 'cd ~/browse && BROWSE_STRESS_BOX=1 bash stress/run-close-scenarios.sh'
```

`BROWSE_STRESS_BOX=1` is a deliberate guard: the script refuses to run anywhere else. Its `trap`
always removes the phase-3 cert-trust drop-in (restarting Chrome without
`--ignore-certificate-errors`), kills the relay, and deletes the sentinel/token/key files.

## 2. Phase order (what the script does, in order)

The relay is a singleton started by the first MCP/CLI child and reads lease/resolver env at spawn.
**Every phase kills the relay, spawns a fresh one under that phase's env, waits for the extension,
and asserts the relay pid differs from the previous phase.** A reused pid fails the phase loudly —
it would be a false green for enforcement/resolver rows.

| Phase | Env / setup | Runs | Pass evidence |
| --- | --- | --- | --- |
| 1. Default | enforce off, resolver unset (`BROWSE_STRESS_SECRET` unset → runner deletes resolver env), fresh relay | `lease-race,lease-session-race,lease-session-pooled,lease-contention-nway,lease-enforce-write` (off branch), then `--repeat 3` on `lease-session-race,lease-contention-nway` | each `summary.md` shows `N/N passed` |
| 2. Enforcement | `OPENCODE_BROWSER_LEASE_ENFORCE=write`, fresh relay | `lease-enforce-write` (write branch; field-unchanged proven via the CDP oracle) | `summary.md` N/N |
| 3. Secrets | cert generated (`openssl`, mode-600 key under `~/stress-close-artifacts/<stamp>/`), Chrome drop-in adds `--ignore-certificate-errors` to the **box stress profile only**, sentinel + resolver token exported from mode-600 files, fresh relay | `fill-secret-fake-resolver,fill-secret-refusals,fill-secret-leak-sweep,fill-secret-concurrent,lease-enforce-write` (secret sub-case: lease refusal before any resolver call) | N/N **and** sentinel grep gate = 0 hits over `~/stress-results` + relay log |
| 4. Restart (last secret phase) | secret env kept, fresh relay; cert flag already reverted | `relay-restart-state` (kills the relay mid-scenario: recovery < 20 s, new pid, lease gone, secret fill re-resolves — resolver count increments) | N/N **and** sentinel gate = 0 |
| 5. Fuzz | resolver env **unset**, fresh relay | `node stress/fuzz.ts --minutes 5 --seed 20261213` | anomalies = 0 and the wrapper asserts the relay pid is unchanged across the leg |

Not in this runner: `challenge-*`/`hitl-*` scenarios are not implemented (see `stress/README.md`);
do not add their names to an `--only` list — an unknown name selects 0 rows, which prints `0/0`
and is **not** a pass.

## 3. Expected artifacts

- `~/stress-results/<stamp>-scenarios/{scenarios.jsonl,summary.md,artifacts/}` per phase run
  (the runner starts the fake resolver and HTTPS fixtures in-process; their cert/key/sentinel live
  only under `~/stress-close-artifacts/<stamp>/`, mode 600/700, deleted by the trap).
- Fuzz run dir under `~/stress-results/` with anomalies = 0.
- Relay log at `~/.local/state/browse/logs/relay.log` (scrubbed; the sentinel gate counts hits
  without ever printing a matching line).

Fetch evidence (host side), then grep locally for canary **patterns** (never commit a results dir
that could contain the env files — the trap already deleted them):

```sh
rsync -az -e wssh browse-stress.exe.xyz:stress-results/ /tmp/browse-stress-results-close/
```

## 4. Fail conditions (any one fails the gate)

- Any phase exits non-zero, any `summary.md` shows a `FAIL` row, or fuzz anomalies ≠ 0.
- Relay pid missing after a phase probe, unchanged between phases, or changed across the fuzz leg.
- Extension does not reconnect within 60 s after a Chrome/relay restart.
- Sentinel gate hits > 0 in results or relay log (the gate prints only the count).
- `lease-enforce-write` in write mode: a refused fill/click that changed the page field (CDP oracle),
  or a holder/legacy fill that did not land.
- `fill-secret-*`: a refusal mode that filled, dispensed the wrong number of times, leaked the
  sentinel/decoy into any sink, or a `good` fill whose page-side result is not `MATCH len=<sentinel len>`.

## 5. Single-scenario debug (from host)

```sh
wssh browse-stress.exe.xyz 'cd ~/browse && BROWSE_STRESS_BINARY=$HOME/browse-target-close/release/browse node stress/run-scenarios.ts --only lease-session-race'
```

Remember the singleton rule even for debug runs: export the phase env, kill the relay, and confirm
the new pid before trusting the result.
