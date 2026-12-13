# Limits & stress — matrix, criteria, safe order

> Fork addendum (ephemeral-browse): describes modifications to upstream `anomalyco/browse` @ `8901003`. Upstream code and documentation remain under the MIT License in `LICENSE` (© 2025 opencode). This addendum © 2026 ephemeral-browse contributors, MIT License.

- Upstream pin: `anomalyco/browse` dev @ `890100386ccc4fd6de7d57cdfeebb604e16d7015` (`8901003`)
- Fork head: `bdd22a5` (`ephemeral-v1`)
- Date: 2026-12-10
- Sources: lane `limits-stress/report.md` (design-only @ pin; `[H]` =
  hypothesis, not executed there) + measured lanes `build-f4` (CP4 lab),
  `build-t3` (stress), `build-t5` (benchmark), `build-t7` (soak), summarized
  in §6 with their artifact names. Paths repo-relative to upstream pin.

Rule: fixture-local lab only. Never human profile, prod relay `:19988`,
prod CDP `:9223`, `/root/.local/share/browse`, or operator tabs.

## 1. Upstream stress inventory (already exists)

All runners write `JSONL + summary.md` under `~/stress-results/<stamp>-<kind>/`
and exit ≠0 on failure (`stress/README.md:62-63`); they run on a disposable
Linux box, never a machine with a person's browser/relay (`:3-5`).

| Runner | What it does | Isolation |
|---|---|---|
| `node stress/smoke.ts` | 1 MCP session: initialize, tools/list, status, navigate, snapshot, fill, click, screenshot, network, recording, session_delete | env-scoped `OPENCODE_BROWSER_*` (`stress/lib/env.ts:20-25`) |
| `node stress/run-scenarios.ts [--tag core\|soak] [--repeat N]` | 50 scenarios, 27 tagged `soak` (grep-measured), serial, new session/scenario | fixture `127.0.0.1:4510`; profile `~/stress-profile`; CDP 9222 harness-only |
| `node stress/soak.ts [--workers N] [--minutes M] [--chaos-every S] [--recovery-bound S] [--min-success r]` | N MCP agents loop + chaos on relay/ext/Chrome/network; metrics every 30 s | chaos box-only; `toolbar-stop` needs `OPENCODE_BROWSER_TEST_HOOKS=1` |
| `node stress/fuzz.ts` | HTTP API with/without token, foreign Host, raw socket, CDP WS, unpaired `/extension`, MCP tools; deterministic PRNG | lab relay only |
| `bash stress/run-all.sh` | smoke → scenarios → soak → fuzz (tmux) | provisioned box |
| `stress/multi-soak.ts` | **2 real Chromes** in named netns, 4 MCP clients, 30 min, 6 fixed chaos | chaos never leaves ns; `sudo ip netns` |
| `bun stress/perf/run.ts` | Isolated stack (random relay port, temp `OPENCODE_BROWSER_HOME`, headless CfT) vs loopback fixture; sections `core/first/tabs/eval/scale` | "never touches your own relay, browser or profile" (`stress/perf/README.md:3-4`) |
| `node stress/installed.ts` | Real installer in disposable `$HOME`, headed Chrome + store zip, 19 failure scenarios | store IDs only accepted upstream |
| `node stress/stealth/run.ts --probe-only` | Local probe + 0–100 scorecard, 5 groups; public sites only under explicit flag | own profile/relay recommended |
| `stress/canary/` | Continuous release lane: chaos 30 min/build, 60 min chaos + 15 min fuzz + 2 browsers | dedicated VM/user only |

Scenario groups (`stress/scenarios.ts`): core (navigate/snapshot/fill/click/
screenshot/data-url/set-content/cpu-loop/multi-page/heavy-page/large-result),
popups/frames, dialogs/files (incl. **file-download refused via
`chrome.debugger`**, pdf viewer drops debugger then re-attaches `:132-142`),
network (slow/timeout/redirect/404-500/unreachable/capture/cancel),
web (service-worker, websocket, history), security (file/chrome URL refused,
cookies-scoped, synthetic-click handoff ignored), sessions/chaos-lite
(sw-restart keeps 6 tabs <20 s), handoff-real-click.

## 2. Formal criteria upstream (copy into our matrix)

| Suite | Pass criteria (source) |
|---|---|
| Soak (`stress/soak.ts:398-408`) | calm success rate ≥0.9; every chaos recovered ≤ `--recovery-bound` s; zero stuck workers; zero unexplained restarts; **relay RSS <50 MB/h; fds <50/h; tabs <10/h; max untracked tabs = 0; zero orphan tabs at end** |
| Multi-soak (`stress/multi-soak.ts:116-120`) | rate ≥0.995; `crossings==0`; `leaked==0`; `residual==0`; every chaos window recovered |
| Fuzz (`stress/README.md:99-101`) | relay never restarts, `/version` always answers; without token only `/` and `/version`; foreign Host / non-extension origin refused; unpaired `/extension` doesn't displace real extension; MCP never dies on bad input; exit 1 if anomalies >0 |
| Perf (`stress/perf/README.md:11`) | regression if p50 loop/first-snapshot >15% **and** >15 ms slower, or `scale.16.loopsPerSec` <0.85× base, or any error/timeout, or late content lost |
| Stealth (`stress/README.md:183-198`) | score 0–100 in 5 groups; P0 bot-oracle zeroes ≤49 |

## 3. Lab setup common to all rows

- Disposable profile `--user-data-dir=/tmp/opencode/labs/profile-<lane>`
  (clear `Singleton*`; pattern `stress/exe/chrome.sh:16-21`), dev mode on.
- Separate Chromium (headless/Xvfb), own CDP port `19333` (never 9222/9223).
- Extension unpacked from the already-built artifact (fixed ID
  `afeafocngkodbmaipcngoamamfmekgfo`, trusted at
  `rust/crates/browse-relay/src/protocol.rs:47` alongside store ID `:48`) —
  no bun needed to load it.
- Isolated relay: `OPENCODE_BROWSER_HOME=/tmp/opencode/labs/home-<lane>`,
  `OPENCODE_BROWSER_PORT=19999`. **Trap:** stress *runners* resolve
  token/data via XDG, not `OPENCODE_BROWSER_HOME`
  (`stress/lib/env.ts:11-14,28-30`) — set
  `XDG_DATA_HOME/XDG_STATE_HOME/XDG_CONFIG_HOME=/tmp/opencode/labs/xdg`,
  else harness reads the prod token. `OPENCODE_BROWSER_HOME` only governs
  whoever *starts* the relay (Rust), as in `stress/perf/stack.ts:91`.
- Fixture HTTP loopback only: `startFixtures(4510)`, routes
  `stress/lib/fixtures.ts:44-85,92`; second origin `localhost:4510` `:35,49`.
- Results `BROWSE_STRESS_RESULTS=/tmp/opencode/labs/results`; metrics
  `stress/lib/metrics.ts:72-135` (relay RSS/CPU/fds/threads, Chrome RSS per
  proc, tabs/groups/debuggerAttached, tracked/untracked/orphan tabs,
  journal/log bytes).
- Measured labs (F4/T3/T5/T7) additionally used an `LD_PRELOAD=noprod.so`
  guard refusing lab-Chrome `connect()` to prod `:19988`; pairing via
  `$BIN pair` code → `chrome.storage.local.set` (code never printed).

Toolchain pin: Rust `1.99.1` (`.github/workflows/ci.yml:21`),
bun `bun@1.4.4` (`package.json:8`). Install on the **dev host only**,
never inside the prod Chromium container (see scope CP0). `gh` already
exists at `~/.local/bin/gh` — PATH fix only (measured, limits-stress §0).

## 4. Matrix (fixture-local; condensed from §5 of source lane)

| # | Scenario | Key hypothesis / setup | Metric | Pass |
|---|---|---|---|---|
| 5.1a | 2/4/8 agents × tabs, same Chromium | `soak --workers 2,4,8 --minutes 10 --chaos none --no-sites`; loop the 27 `soak` scenarios | loops/s, p50/95/99, CPU, RSS, `orphanTabs`, `crossings`, calm rate | rate ≥0.9; orphans=0; crossings=0; RSS <50 MB/h; fds <50/h |
| 5.1b | Concurrency curve (baseline) | `perf --sections scale --scale 1,2,4,8` | `scale.N.loopsPerSec/p95/CPU/errors` | no error/timeout; `loopsPerSec(8) ≥0.85×(1)` `[H]` extrapolated from N=16 rule |
| 5.2 | Same tab, mutual ops (lock/lease) | (a) chosen-id tab ×2 concurrent calls; (b) numeric tab ×2; (c) handoff mid-call; (d) timeout. Fixture `/form`, `/slow?ms=4000` | typed error? effect order, stuck workers | (a) 2nd = `busy` ≤1 s (relay `serve.rs:690-707`); (b) **record reality, don't assume** `[H]` interleave: only chosen-id/`execute` serialize, requests `tokio::spawn` (`:712`) |
| 5.3 | CDP vs `chrome.debugger` per target | direct CDP attach on extension's target; other extension popup; `chrome://`/`file://` nav | CDP error, `debuggerAttached`, session recovery | no Chrome crash; session recoverable; protected-UI error actionable, no deadlock |
| 5.4 | Relay reconnect/restart/orphans | soak chaos: `relay-kill9,sw-stop,chrome-restart,close-agent-tabs,close-windows,session-delete,mcp-kill,tabs-cleanup` | `chaos.jsonl` recovery ms, orphans, untracked, unexplained restarts | all recovered ≤ bound (120 s default in design); orphans=0; untracked=0 |
| 5.5 | Long jobs: paginate/scroll/429/500/retry/rate/downloads/HAR | fixture `/long`, `/status/<code>`, `/slow`, `/redirect`, `/download`, `/network`; **paginated-list route must be created** | per-step errors, attempts, latency/page, entry/failure counts, body truncation (1 MB/body, 25 MB total, 1000 entries) | no silent dead job; 429/500 with bounded backoff; capture self-closes at budget. Gaps `[H]` by grep: no paginate tool, no per-domain rate-limit, no `.har` export upstream, download refused by design |
| 5.6 | Browser on-demand stops mid-job | dry-run only: `BROWSER_ONDEMAND_DRY_RUN=1 scripts/browser-on-demand.sh` (local guard refuses stop with busy/lent/handoff tab or <30 min use); real stop needs human gate | recovery latency, interrupted vs resumed jobs | no real deployment affected; lab kill → relay reports unresponsive/reloading, not crash |
| 5.7a | Allowlist / SSRF | no allowlist; allowlist `example.com` → try `127.0.0.1`; allowlist resolving private; `file:///etc/passwd`, `chrome://settings`. Protections: `*` refused, private host must be named exact, DNS-to-private refused (`browse-relay/src/domain.rs:31,204-226`) | `allowlist.stopped/violation`, session still alive | zero privatecontent leak; session usable after refusal |
| 5.7b | Cookies/session between jobs + redaction | job A sets cookie on `127.0.0.1`, job B (other tab) reads; B writes cookie for A's host (blocked, `guardrails.rs:190-203`); reads scoped by tab host (`:258-266`); `Storage.clearCookies` blocked (`:10-12`) | visible cookies per job, block errors, `[redacted]` in exchanges | B never sees A's cookie cross-host; fake bearer never in HAR |
| 5.7c | CAPTCHA/2FA = human handoff only | `handoff-real-click` + `handoff-synthetic-click-ignored` scenarios; detection exists, no bypass (`browse-page/src/challenge.rs:1-28`) | recovery ms, click count | call continues only on real human click; synthetic page click never continues |
| 5.8 | Regression: 26 tools + extension | full suite ×2 + `bun test ./test` + `cargo test`; canonical `tools/list` diff per surface | pass rate, tool-list hash diff | 100% pass; list identical to baseline |

Coverage map: 2/4/8 agents = 5.1; lock/lease = 5.2; CDP-vs-debugger = 5.3;
restart/orphans = 5.4; long jobs = 5.5; on-demand stop = 5.6;
allowlist/SSRF/cookies/redaction = 5.7a–b; CAPTCHA handoff = 5.7c;
26-tool regression = 5.8; cross-tab leakage = metrics in 5.1a/5.7b.

## 5. Safe execution order + rollback

1. **Human gate 0**: authorize lab; confirm nothing touches `:19988`,
   `:9223`, prod data dir, Railway browser service, operator tabs.
2. **Smoke, zero load**: `node stress/smoke.ts`, isolated env (§3),
   lab Chrome CDP `:19333`. Pass = initialize/tools-list/status/navigate/
   snapshot/fill/click/screenshot/network/recording/session_delete.
3. **Fixture only**: `run-scenarios --tag core` → `--repeat 2`.
4. **2 tabs / 2 workers** calm soak → crossings/orphans/cookies check.
5. **Scale**: workers 4 → 8 → `perf --sections scale --scale 1,2,4,8`.
6. **Chaos** (only after step 4 green): relay/sw/mcp kills first, then
   chrome-restart, then network-drop (needs sudo/iptables on lab host).
7. **Security/fuzz**: `fuzz --minutes 5 --seed 1` on lab relay.
8. **Never in this order**: public-site stealth, `installed.ts`, canary,
   anything against prod ports, real `browser-on-demand stop`.
9. **Rollback**: kill lab processes, `rm -rf /tmp/opencode/labs`; writes
   confined to lab dir + results dir. If human profile touched: **stop
   and report**, never clean it.
10. **Human gates**: any real browser stop/start, network-drop outside
    netns, public-site test, commit/push.

## 6. Measured results through fork head `bdd22a5`

Design above was executed in lab lanes; results (session-descriptive —
hosts were heavily contended; no significance claimed):

| Lane | Measured | Verdict / finding |
|---|---|---|
| F4 (`build-f4`, binary `71d2a55`) | New tools E2E via relay+ext `chrome.debugger` **34/34** (extract css/xpath/json_ld, HAR redaction incl. active + post-stop, 1 MiB download sha match, busy/cancel/`idempotent_hit`, caps, traversal, cross-origin refused); 2 workers crossings=0, orphans=0; 26-tool hashes identical all surfaces; `package_update` 10/10 with real target dir (F3's 3 failures = symlink artifact). Upstream core harness **blocked**: `session_new` is TS-CLI-only (`cli/src/mcp/session.ts:25`), Rust binary has no session tools → 0/15 core scenarios; manual plain equivalents passed | CP4 **CONDITIONAL** (execute-surface unproven in that lane). Two spec divergences sent to fixes: HAR `omissions` dropped, invalid `json_ld` silent-empty |
| T3 (`build-t3`, pre-fix2 binary) | 2/4/8 workers ×10 iters ×7 ops: attempted ops/s monotonic but **sublinear** (run3 34.6→39.5→73.0); crossings 0/140, downloads 140/140 sha, cancel mid-mix PASS, restart reconnect 0.51 s same 14 tab ids, orphans 0. **HAR race**: silent `entries=0` completions 22/140 under load (async finalize vs export snapshot; sequential probe 0/6) | PARTIAL PASS; race = product bug → fix2 drain-before-export |
| T5 (`build-t5`, fix2 binary `ddf68e50`) | Step-0 gate on T3 protocol: **40/40** `entries=1, pending=0, omissions=0`. Extract medians fork 9/10/19 ms @10/100/1000 rows vs upstream-eval 14/28/33 (descriptive). HAR 1000 entries fork export 156 ms vs upstream stop-equiv 261 ms (different deliverables). Download file 1 MiB 347 ms / 5 MiB 1598 ms, sha 7/7 (upstream equiv is in-page hash only, no file). Scaling fork-only 1/2/4/8 = 20.4→38.6→72.8→93.2 ops/s monotonic sublinear, 0 errors/orphans. **Leveza ≤ upstream NOT demonstrated**: fork +132,544 B (+1.5%), cold median 13 vs 10 ms, idle relay RSS ranges overlap | Gate PASS; lightness claim rejected as measured; upstream scaling omitted (no claim) |
| T7 (`build-t7`, pre-fix3b binary, 30-min soak) | **15,137/15,137** iterations ok, 0 op errors, HAR violations 0 (every export entries=1/pending=0), midpoint restart reconnect 0.51 s same 4 ids, window 2.63 s, orphans 0 at end. Step-0 fix3 check **FAIL on that binary**: unbalanced-quote field selector silently nulls (`CSS.supports('selector(…)')=true`, `querySelector` no-throw on CfT 148) → fixed by fix3b @`bdd22a5`, recheck E2E 7/7 (orchestrator README). Relay RSS steady segments **~10–21 MB/h** growth (below upstream <50 MB/h criterion, not flat; 30 min cannot prove/disprove slow leak); Chrome RSS-sum flat after warmup (sum method double-counts shared pages) | Soak PASS as measured; RSS trend disclosed, no leak verdict beyond 30 min |

Row mapping: 5.1 ✓ (T3/T5, sublinear); 5.2 partial (busy on chosen/scrape
lease proven F4/T3; numeric-tab interleave remains `[H]`, not asserted);
5.3 ✓ by construction (all lab runs are ext-debugger; CDP-direct same-tab
conflict stands as documented limit); 5.4 ✓ (T3/T7 restart); 5.5 partial
(paginate/rate-limit/HAR-replay still absent by design; download+HAR now
exist in fork); 5.6 dry-run only; 5.7 ✓ lab-level (caps/traversal/origin/
redaction in F4; cookie cross-host from upstream scenarios); 5.7c not
exercised in fork lab (blocked with core harness in F4 — handoff path
declared unproven there); 5.8 ✓ hashes (F3/F4/T5 probe).

## 7. F5 / CP5

Executed: **CP5 = KILL on timing** — frozen checklist 69 items / 19 critical,
agreement 100%, wall 13,145 ms (upstream) vs 13,526 ms (fork) = −2.9%;
structured slice ~22% faster on <1 s = preliminary diagnostic, not a claim;
lightness not demonstrated (binary +1.5%, cold/RSS noise-equal, T5+F5). No
speed/lightness claim; R1/R2 not started. Detail: `docs/scope-v1.md` §2.1/§10.

## 8. Hypotheses still open (`[H]` carried from source lane)

Numeric-tab interleave (5.2b) read not executed; 0.85× scaling threshold
for N=8 extrapolated; on-demand mid-stop lab-only; rate-limit/HAR-export
absence by grep (export now exists in fork); tool-count surfaces confirmed
by execution since (26/31/32 hashes). Toolchain install costs were
estimates in the design lane; CP0 later measured the real build
(see `docs/scope-v1.md`).

## 9. Post-v1 addendum — federation `lease` + `lease-race` (branch `federation-mcp`)

Superseded numbers: the counts in §1 (50 scenarios), §4 row 5.8 (26-tool
regression) and §8 (26/31/32 hashes) are the v1 record. With the generic
`lease` tool the fork counts are linked 34, Plain 32, Execute 6, all_mcp 33
(`pdf` off; was 33/31/5/32), frequently quoted as "26 tools" only for the
upstream baseline — the 26 upstream tools remain intact and `lease` is the
6th fork addition. One MCP only (same `browse mcp` binary/config).

New scenario `lease-race` (`stress/scenarios.ts`, tag `lease`, not `soak`):
four owners race `acquire` on one numeric tab; exactly one wins, losers get
holder/fencing errors, the winner renews/releases and the next acquire gets
fencing+1. It proves lease contention only — `lease` is advisory in v0 (no
other tool checks it), TTL 1–3600 s default 60, fencing monotonic per tab,
in-memory (lost on relay restart), `owner` with no session identity. Row
5.2's numeric-tab interleave hypothesis is unchanged by an advisory lease.

```sh
BROWSE_STRESS_BINARY=<built rust browse> node stress/run-scenarios.ts --only lease-race
```

The built Rust binary is mandatory — the default TS CLI
(`cli/dist/cli.mjs`) has no `lease`. `lease-race` needs a real browser on a
stress box; the local gate is cargo unit + MCP tests. Detail:
`docs/federation-v0.md`.

## 10. Post-v1 addendum — session / `fill_secret` / HITL rect gates (2026-12-13)

Superseded counts: §9's linked 34 / Plain 32 / Execute 6 / all_mcp 33 become
linked 35 / Plain 33 / Execute 6 / all_mcp 34 (`pdf` off, verified from
`surface.rs`/`tools()`; `lease` Plain+Execute, `fill_secret` Plain/All only).
One MCP only; the frozen ephemeral-v1 binary (`bdd22a5`) includes none of
`lease`/session/`fill_secret`/rect. `lease` remains advisory and in-memory;
session binding is correlation, not authentication/enforcement (see
`docs/federation-v1.md` §2).

Local gates (runbook in `docs/federation-v1.md` §5):
`cargo test -p browse-core`, `-p browse-relay`,
`cargo test -p browse --test mcp_protocol`, `-p browse-page`, `-p browse-capture`.
Honest gaps carried forward: resolver lane used fake-driver tests (no
real-Chromium OOPIF e2e); HITL Chromium e2e compiled but skipped without a
browser — a skip is not a pass, run the `BROWSE_TEST_CHROME` gate; one
pre-existing `browse-capture` recording failure reproduced on the clean base.

Stress: `lease-race` (legacy explicit-owner path) is unchanged and still
needs the built Rust binary on a stress box. There is **no stress scenario
yet** for distinct-session racing, `fill_secret` leakage, or challenge
rects — those are covered locally (MCP/lease tests, fake-driver page tests,
unit redaction tests) until scenarios are added. Do not cite `lease-race`
as session/`fill_secret` stress evidence.

## 11. Post-v1 addendum — federation close-out gates (2026-12-13)

Superseded counts: §10's linked 35 / Plain 33 / Execute 6 / all_mcp 34 become
linked 36 / Plain 34 / Execute 6 / all_mcp 35 (`pdf` off, verified from
`surface.rs`/`tools()`; page tools 17 → 18 with `hitl`, relay 6 + page 18 +
capture 11 + `execute` 1). `browse tools` lists 35 on the All surface. The
8th fork addition is `hitl` (Plain/All; not in `EXECUTE_SURFACE`).

What the close-out slice adds (detail in `docs/federation-close.md`):

- **`hitl` S4b–S4d:** per-tab challenge session (`start`/`frame`/`click`/
  `status`/`resume`), cropped frame from a clip-less viewport capture (never
  a CDP clip on a visible tab), fraction click through the normal click path,
  structured `fallback:"handoff"`. In-memory, default deadline 600 s, no
  cancel, phone UI not in this repo.
- **Opt-in lease enforcement:** `OPENCODE_BROWSER_LEASE_ENFORCE=write|all`
  (default off) gates write tools at dispatch on the caller's live lease;
  read-only/bookkeeping tools, lent tabs and tab-less calls are exempt.
  Still no mid-call re-check, `hitl` is not in the gated sets, and session
  identity remains correlation, not authentication.
- **Generic HTTP resolver:** `OPENCODE_BROWSER_SECRET_RESOLVER_URL` (+
  `_TOKEN`) installs `HttpSecretResolver` at relay startup; POST
  `{ref, frame_origin}` → `{value, origins}`, fail closed on every non-answer.
  No provider-specific client ships; the sidecar/adapter is private.
- **Local OpenBao 5/3 drill:** config-mode Raft, real 5 shares/threshold 3,
  seal/unseal, declarative audit, AppRole matrix, snapshot/RPO,
  restart-sealed, rotation, fresh-node restore with original shares, audit
  canary zero hits — 110/110 checks. Local only; production remains separate.

Verified gates (per lane, not re-summed as one integrated run): page lib 88 +
chromium 41 (real Chrome, skips=0); relay lib 193 (lease lane) / 197
(resolver lane), +1 ignored; `mcp_protocol` 5; HTTP-resolver units 7;
`openbao_it` 8 with the private adapter; workspace crates passed;
`cargo check --workspace --all-targets` clean.

Honest gaps: the integrated tree's final workspace/clippy/no-skip gate is the
main session's step; the pre-existing `browse-capture` recording failure
(ffmpeg ≤6 drops the final CFR slot; fix `finalize_output` with tpad + frame
cap) still reproduces; OOPIF `fill_secret` has no real-Chromium e2e; stress
box scenarios for enforcement/resolver/HITL are designed but not implemented;
nothing here is deployed, and production OpenBao, the phone UI and tab policy
remain out of scope.
