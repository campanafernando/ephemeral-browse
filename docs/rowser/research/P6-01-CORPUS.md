# Rowser — P6-01: detection matrix over a Raptor session corpus + Raptors/host capacity

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> Measured on 2026-12-15 in lane `p6-01-tells` (worktree `/tmp/opencode/p6-01-tells`, branch
> `p6-01-tells` @ `c08f003`, Chrome for Testing `159.0.8154.59` headless pinned via
> `launch_raptor`). Complements [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) (1-page baseline of
> the tell surfaces): this doc measures **real sessions** over a corpus and the **cost per
> Raptor**. It does not open P6-03 nor declare acceptance; the go/no-go belongs to the operator.
>
> Markers: **[E]** measured in this run · **[C]** read in local code/docs · **[P]** reading,
> proposal or estimate (not a fact nor a measurement).
>
> **Update `p6-docs` (2026-12-15):** **P6-03 was recorded** by the operator directive
> of ~21:25 UTC (go to execute Phase 6), without changing the reading
> of §7 — attribution of the block to tells **not proved** (single egress) and
> >100 Raptors/host not demonstrated (pid cgroup) ⇒ trigger 2 **undefined**,
> not satisfied; formal acceptance still belongs to the operator. Consolidation in
> [`P6-ENGINE.md`](P6-ENGINE.md) §2/§7.

## 1. Goal and gate

Trigger 2 of [`ARCHITECTURE.md`](../ARCHITECTURE.md) §4 ([`ROADMAP.md`](../ROADMAP.md) §9, P6-01) has
two terms: **>30% of sessions blocked by CDP/headless tells** or **>100 Raptors/host
unreachable within budget** [C]. This doc measures both with reproducible numbers and separates what was
measured from what cannot be attributed.

## 2. Methodology

- **Session** = 1 new Raptor (`launch_raptor_typed`: own headless process, 0700 temporary profile,
  loopback DevTools) + 1 tab + 1 navigation to 1 URL + 1 probe. No live relay, extension
  or operator browser [C].
- **Probe** (`PROBE` in `rust/crates/browse-cdp/tests/detection_matrix.rs`): an async IIFE via
  `TabDriver::evaluate`, with each Web API access in `try/catch`. Returns: `href`, `title`,
  `status` (Navigation Timing `responseStatus`), `redirects` (`redirectCount`), visible text
  (4 KB, lowercase), `scripts[].src`, `iframes[].src`, element ids and the tells
  (`webdriver`, UA, `languages`, hardware, `userAgentData`, plugins, `window.chrome`,
  permissions, window/screen, WebGL, timezone, `console.debug` descriptor) [E].
- **Classification in Rust** (not on the page): `blocked` = HTTP status 403/429/503 **or** visible challenge
  marker (title/text/script/iframe/id from the `TITLE_MARKERS`, `TEXT_MARKERS`, `RESOURCE_MARKERS` lists);
  `ok` = 2xx/3xx status with no marker; `inconclusive` =
  no status and no marker (error/timeout). `% blocked` = `blocked / (blocked + ok)`,
  `inconclusive` reported separately and never counted as a block [C].
- **Fixed corpus** (Chrome/version/Flank fixed): local fixtures on `127.0.0.1` with deterministic expectation
  + 31 public pages without login (`PUBLIC_CORPUS`), 6 default repetitions each,
  plus 8 URLs on a `timezone`/`locale`/`viewport`-only Flank (no UA override, which introduces
  its own tells) × 2 repetitions [E].
- **Capacity**: waves of simultaneous Raptors `1,2,4` (env `BROWSE_TEST_CAPACITY_LEVELS`), PSS
  (`smaps_rollup`) summed over each Raptor's process tree, startup per launch, and shutdown
  with an assertion that each pid vanished. A `pids.current` guard avoids bursting the container's shared pid cgroup [E].
- **Reproducibility** (gate env):

```bash
cd rust
export PATH=/root/.cargo/bin:$PATH CARGO_HOME=/root/.cargo RUSTUP_HOME=/root/.rustup \
       CARGO_TARGET_DIR=/tmp/opencode/target-p6-01-tells CARGO_BUILD_JOBS=2 \
       HOME=/tmp/opencode/home-p6-01-tells TMPDIR=/tmp/opencode \
       OPENCODE_BROWSER_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome \
       BROWSE_TEST_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome \
       BROWSE_TEST_CORPUS_JSONL=/tmp/opencode/p6-01-tells-logs/corpus.jsonl
cargo test -p browse-cdp --test detection_matrix --locked -- --test-threads=1
```

## 3. Corpus

Fixtures (`serve_fixtures`, real loopback, default and Flank; 14 sessions) and the expectation the
classifier must meet [E]:

| Route | Response | Expected classification | Measured |
|---|---|---|---|
| `/ok` | 200 simple page | `ok` | `ok` ×2 |
| `/challenge` | 200 title “Just a moment…”, script `/cdn-cgi/challenge-platform/…`, `#challenge-form` | `blocked` | `blocked` ×2 |
| `/iframe-challenge` | 200 title “Human verification” + iframe | `blocked` | `blocked` ×2 |
| `/status/403` | 403 | `blocked` | `blocked` ×2 |
| `/status/429` | 429 + `retry-after` | `blocked` | `blocked` ×2 |
| `/redirect` | 302 → `/ok` | `ok` | `ok` ×2 |
| `/redirect-challenge` | 302 → `/challenge` | `blocked` | `blocked` ×2 |

Public (no login, no interaction, no captcha solving): `example.com`, `example.org`,
`httpbin.org/html`, `httpbin.org/status/403`, `httpbin.org/status/429`, `wikipedia.org`,
`developer.mozilla.org`, `rust-lang.org`, `crates.io`, `github.com`, `cloudflare.com`,
`bot.sannysoft.com`, `browserleaks.com`, `nowsecure.nl`, `google.com`, `duckduckgo.com`,
`bing.com`, `stackoverflow.com`, `news.ycombinator.com`, `reddit.com`, `amazon.com`,
`zillow.com`, `ticketmaster.com`, `datadome.co`, `akamai.com`, `imperva.com`, `hcaptcha.com`,
`paypal.com`, `ebay.com`, `walmart.com`, `target.com` [E].

**Total: 216 sessions** (14 fixtures + 202 public: 186 default + 16 Flank) [E]. Total corpus suite time: 264.5 s (~1.22 s/session) [E].

## 4. Corpus results

### 4.1 Totals

| Metric | Value |
|---|---|
| Public sessions | 202 (186 default, 16 Flank) |
| `ok` | 121 |
| `blocked` | 81 |
| `inconclusive` | 0 |
| **% blocked (public)** | **40.1%** |
| % blocked default | 40.9% (76/186) |
| % blocked Flank | 31.2% (5/16) |
| Public HTTP status | 200: 141 · 202: 1 · 403: 54 · 429: 6 |

[E] The 21 blocks with status 200/202 are challenges/captchas served as a normal page
(markers §4.2), not an HTTP error.

### 4.2 Observed challenge families (markers that fired)

| Marker | Sessions |
|---|---|
| `resource:px-captcha` (PerimeterX/HUMAN) | 14 |
| `resource:challenges.cloudflare.com` | 8 |
| `title:just a moment` + `resource:cdn-cgi/challenge-platform` (Cloudflare) | 6 |
| `resource:captcha-delivery.com` (DataDome) | 6 |
| `title:captcha` / `resource:hcaptcha.com/captcha` (hCaptcha) | 6 / 6 |
| `title/text:access denied` | 6 |
| `resource:awswaf.com` (AWS WAF) | 1 |
| captcha iframes | `newassets.hcaptcha.com` 12 · `geo.captcha-delivery.com` 6 |

[E] These are real anti-bot vendors reacting to the Raptor; no captcha was solved.

### 4.3 Per site (n = sessions; % = blocked/(ok+blocked))

| 100% blocked (n) | Partial | 0% blocked |
|---|---|---|
| nowsecure.nl (8), zillow.com (8), httpbin 403 (6), httpbin 429 (6), stackoverflow.com (6), ticketmaster.com (6), datadome.co (6), akamai.com (6), hcaptcha.com (6), paypal.com (6), ebay.com (6), target.com (6) | reddit.com 66.7% (4/6), amazon.com 12.5% (1/8) | example.com (8), example.org (6), httpbin/html (6), wikipedia.org (6), developer.mozilla.org (6), rust-lang.org (6), crates.io (6), github.com (8), cloudflare.com (8), bot.sannysoft.com (8), browserleaks.com (6), google.com (8), duckduckgo.com (6), bing.com (6), news.ycombinator.com (6), imperva.com (6), walmart.com (6) |

[E] Important contrast: `cloudflare.com`, `google.com`, `github.com` and `imperva.com` serve the
headless Raptor normally, while `nowsecure.nl` (Cloudflare challenge) and `zillow.com`
(PerimeterX) block 100% — the block is site policy/reputation, not a uniform
property of headless.

### 4.4 Measured tells (202 public sessions)

| Tell | Measured value | Sessions |
|---|---|---|
| `navigator.webdriver` | `true` | 202/202 |
| UA contains `HeadlessChrome` | `true` | 202/202 |
| `screen.width×height` | 800×600 | 202/202 |
| WebGL available | `false` (`--disable-gpu`) | 202/202 |
| `plugins.length` | 5 | 202/202 |
| `hardwareConcurrency` / `deviceMemory` | 48 / 32 GB (host) · 48 / `null` | 190 · 12 |
| `languages` | `["en-US","en"]` default · `["pt-BR"]` Flank | 186 · 16 |
| `Intl` timezone | `UTC` default · `America/Sao_Paulo` Flank | 186 · 16 |
| `console.debug` getter (`Runtime.enable` tell) | `false` | 202/202 |

[E] Block × tell correlation: **no tell discriminates** — `webdriver`, headless UA, screen
800×600 and unavailable WebGL appear in 100% of sessions, in both the 81 blocked and the
121 ok. `single_language` (Flank only) 16 sessions/5 blocked, `timezone_utc` 186/76,
`ua_data_brands_empty` 28/17. With no egress variation, the corpus **does not attribute** the block to a tell.

## 5. Raptors/host capacity

Waves `1,2,4` (7 Raptors measured), PSS of the process tree [E]:

| Metric | Value |
|---|---|
| RSS/PSS per Raptor p50 | 236,205 KB (~231 MB) |
| RSS/PSS per Raptor p95 | 381,160 KB (~372 MB) |
| Total PSS of wave 4 | 912 MB |
| Startup p50 / p95 | 158 ms / 181 ms |
| Tasks (threads+procs) per Raptor | ~153 |
| Host: MemAvailable | 121,624 MB (48 CPUs, 322 GB total) |
| Capacity under an 8 GB budget | **22 Raptors** |
| Capacity at 25% of available memory (~30 GB) | **81 Raptors** |
| Capacity by the pid cgroup (`max 1000`, shared) | **6 Raptors** |
| Maximum safely measured concurrently | **4** |

[E] The practical limit in this container is **not memory**: it is the shared `pids.max=1000` cgroup
(~153 tasks/Raptor ⇒ ~6 simultaneous, fewer if other lanes run Chrome). An attempted wave 8
burst the cgroup (`fork: Resource temporarily unavailable` in Chrome's crashpad), so
the measured ceiling is 4 and the test guard stops before that. On a host without that cap, memory
would allow ~22 Raptors under an 8 GB budget and ~81 at 25% of available.

## 6. Limitations

- **Reputation/IP confounder**: the corpus runs from a single egress. Without a clean egress proxy and
  fresh profile, tell and IP reputation cannot be separated [P]. In the site pre-selection (outside the corpus)
  `curl` from the same host already received 403 from stackoverflow.com, zillow.com, datadome.co, akamai.com,
  paypal.com and ebay.com [E] — evidence that part of the blocks is edge/IP, not CDP.
- **1 version/1 host**: Chrome for Testing 159.0.8154.59, Linux x86_64, root `--no-sandbox`,
  `--disable-gpu`; tells change with the version and with the launch configuration.
- **No readable challenge headers**: `cf-mitigated` and similar are response headers, not
  accessible via JS on the page; classification uses status + visible markers/resources.
- **No network/TLS fingerprint** (JA3/JA4, HTTP/2, WebRTC/DNS leak) nor canvas/audio/fonts;
  no logged-in pages; no simulated human interaction; captcha never solved.
- **Capacity**: p95 with 7 samples; PSS apportions shared memory; the pid cgroup is
  shared with other host sessions; no test up to the memory limit (deliberately).
- **Flank**: 16-session subset, no UA override (to avoid its own tell); not a
  statistical test of the Flank.

## 7. Reading of trigger 2

| Term | Measured | Attributable to CDP/headless tells? |
|---|---|---|
| **>30% of sessions blocked** | **40.1%** public [E] | **Not proved**: the same tells are present in 100% of sessions, including 121 ok; without a clean egress control, tell and reputation cannot be separated [P] |
| **>100 Raptors/host unreachable within budget** | Not reached: 4 measured, 6 by the pid cgroup, 22 (8 GB) / 81 (25% available) by memory [E] | Not demonstrated; the practical limit is the pid cgroup, not memory |

[P] Honest reading: the 30% term was **exceeded numerically**, but the trigger is only satisfied
with attribution to CDP/headless tells, which this corpus does not establish. The 100 Raptors/host term
was not reached by memory, and the container's pid cap prevents measuring it here. No own engine
is justified by these numbers alone.

## 8. Next step

1. Re-run the same corpus with **controlled egress** (clean proxy + fresh vs current profile) to
   separate reputation from tell; without that, trigger 2-A stays undefined.
2. Measure capacity on a host/session **without the 1000-pid cgroup** if the operator wants the
   >100 Raptors/host number; with the current cap the ceiling is ~6.
3. P6-02 (CEF vs `//content`) remains a separate front; do not build an engine without formal P6-03/P6-01
   and an operator decision.

## 9. Evidence

- Test: `rust/crates/browse-cdp/tests/detection_matrix.rs`
  (`detection_matrix_over_a_raptor_corpus`, `raptor_footprint_is_measured_on_this_host`).
- Logs: `/tmp/opencode/p6-01-tells-logs/{corpus-full.log,capacity.log}`; per-session JSONL:
  `/tmp/opencode/p6-01-tells-logs/corpus.jsonl` (216 lines, `BROWSE_TEST_CORPUS_JSONL`).
- Gates: `cargo fmt --all -- --check` (0); `cargo clippy -p browse-cdp --all-targets --locked -- -D warnings`
  (0); `cargo test -p browse-cdp --test detection_matrix --locked -- --test-threads=1` (2 passed,
  real Chrome). Orphans: 0 lane Chrome processes at the end; 8 temporary profiles from failed runs
  were removed.
- Related: [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) (tell baseline),
  [`RUST-ENGINES.md`](RUST-ENGINES.md), [`CDP-LIMITS.md`](CDP-LIMITS.md), [`ROADMAP.md`](../ROADMAP.md) §9.
