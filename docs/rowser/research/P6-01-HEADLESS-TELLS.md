# Rowser — P6-01 baseline: headless/CDP tells on the current Raptor

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> Preparatory measurement of **P6-01** on 2026-12-15, worktree `/tmp/opencode/research-p6-tells`
> (branch `research-p6-tells` @ `0e3ce14`), Chrome for Testing `159.0.8154.59` headless via
> `launch_raptor`. This doc **does not open the P6-03 gate** and does not start an own engine: it is a baseline +
> spike plan.
>
> Markers: **[E]** measured in this run · **[C]** read in local code/docs · **[P]** reading,
> proposal or estimate (not a fact nor a measurement).

## 1. Goal and gate

P6-03 is the operator's go/no-go decision and only exists if the **3 triggers** in
[`ARCHITECTURE.md`](../ARCHITECTURE.md) §4 are satisfied and signed: (1) a production requirement
impossible via CDP/headless after ≥1 cycle attempted with evidence; (2) measured impact — **>30%
of sessions blocked by CDP/headless tells** or **>100 Raptors/host unreachable within budget**;
(3) ≥1 senior C++/Chromium + build/QA for ≥2 approved quarters. Without that, no
`//rowser`/`//content` [C].

P6-01 is **preparatory measurement**: it measures the tells an anti-bot site can read from the current Raptor
and the cost of Raptors/host, so trigger 2 is decided with a number, not an impression. The acceptance in
[`ROADMAP.md`](../ROADMAP.md) §9 asks for % of sessions blocked per tell and achievable Raptors/host;
with no corpus, a sample of ≥200 sessions. This doc delivers the reproducible probe, the baseline of
1 host/version and the corpus and spikes plan.

## 2. Methodology

- **Harness:** `rust/crates/browse-cdp/tests/headless_tells.rs` (new) starts its own headless Chrome
  with `launch_raptor` ([`browser.rs`](../../../rust/crates/browse-cdp/src/browser.rs) `:116`):
  `--headless=new` (`:131`), `--disable-gpu` (`:136`), `--window-size` (`:138`),
  `--no-sandbox` for euid 0 (`:148`), 0700 temporary profile and loopback endpoint [C]. It never uses the
  operator browser, extension or live relay.
- **Origin:** local HTTP fixture on `127.0.0.1` (static page), not `about:blank`, so that
  permissions, secure-context APIs and screen metrics answer as on a site [E].
- **Probe:** an async IIFE returned by `TabDriver::evaluate` (`awaitPromise`, `returnByValue`,
  `Main` world), with each Web API access inside `try/catch` — a missing API becomes `null`, never
  aborts the measurement [E].
- **Two configurations, same process/version:**
  1. `default`: `FlankConfig` with only the executable.
  2. `flank`: own UA, `pt-BR` locale, `America/Sao_Paulo` TZ, `1366×768` viewport and
     `geolocation` (-23.55, -46.63, 50 m) — the `FlankConfig` fields applied in `apply_flank`
     (`browser.rs:621-657`) [C].
- **Record, do not gate:** the test prints the JSON per configuration (`--nocapture`) and only checks
  the shape (every group measured, `webdriver` bool, `languages` array, `plugins.length` number…). A value
  changing with the Chrome version does not fail the baseline; Chrome absent + env unset = skip; env
  set and launch failing = panic [E].

Command (cwd `rust/`, gate env):

```bash
PATH=/root/.cargo/bin:$PATH CARGO_TARGET_DIR=/tmp/opencode/target-research-p6 CARGO_BUILD_JOBS=2 \
OPENCODE_BROWSER_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome \
BROWSE_TEST_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome \
cargo test -p browse-cdp --test headless_tells --locked -- --nocapture --test-threads=1
# test result: ok. 1 passed; 0 failed; ... finished in 0.79s
```

## 3. Signals measured on Rowser's headless Chrome 159

Real values of this run (Linux x86_64 host, 48 CPUs, 32 GB reported, root/`--no-sandbox`)
**[E]**. "Mitigation" is what **could** change the signal; only what is marked *applied* was
exercised here.

| Signal | default | Flank | Reading |
|---|---|---|---|
| `navigator.webdriver` | `true` | `true` | **Strong TELL.** Expected in automation; the Flank does not change it. Mitigable by a launch flag/CDP override (`AutomationControlled`) [P] — not applied. |
| `navigator.userAgent` | `… HeadlessChrome/159.0.0.0 …` | Flank UA (`Chrome/159…`) | **TELL.** `headless_user_agent=true` in the default; the Flank removes `HeadlessChrome` (mitigation applied). |
| `navigator.appVersion` | idem with `HeadlessChrome` | idem with the Flank UA | Derived from the UA; same tell/mitigation. |
| `navigator.userAgentData.brands` | `[Chromium 159, Not/A)Brand 8]` | `[]` | **TELL** already in the default (Chrome for Testing identifies as “Chromium”, not “Google Chrome”); in the Flank the UA override **without metadata empties** the brands and `platform` — worse. |
| `navigator.userAgentData.platform` | `Linux` | `""` | idem. |
| `navigator.platform` | `Linux x86_64` | idem | Expected on a Linux host; neutral. |
| `navigator.vendor` / `productSub` | `Google Inc.` / `20030107` | idem | Expected in Chrome; neutral. |
| `navigator.language` / `languages` | `en-US` / `["en-US","en"]` | `pt-BR` / `["pt-BR"]` | Plausible default; the Flank applies the locale (mitigation applied). Missing the typical second item (`pt`) of a real Chrome — minor tell [P]. |
| `hardwareConcurrency` / `deviceMemory` | `48` / `32` | idem | Host values, not headless ones; on a server they are atypical. No override API (launch/environment only) [P]. |
| `maxTouchPoints` / `ontouchstart` / `(pointer: coarse)` | `0` / `false` / `false` | idem | Desktop without touch: consistent; neutral. |
| `plugins.length` / `mimeTypes` / names | `5` / `2` / PDF viewers | idem | Equal to modern Chrome; **not** a tell in this build. |
| `window.chrome` / `chrome.runtime` | present (`app/csi/loadTimes=true`, `runtime=false`) | idem | Expected on a plain page with no extension; neutral. |
| `Notification.permission` | `default` | `denied` | In the Flank the geolocation grant **dropped** the other permissions (see §5). |
| `permissions.query` notifications/geolocation/camera/microphone | `prompt` ×4 | `denied`/`granted`/`denied`/`denied` | Fresh profile = prompt; a geolocation grant changes the set (tell introduced by the Flank). |
| `window.innerWidth × innerHeight` | `1280 × 577` | `1366 × 768` | **TELL** in the default: `innerHeight` 577 ≠ `outerHeight` 720 even with no browser UI. The Flank equalizes inner/outer (partial mitigation). |
| `window.outerWidth × outerHeight` | `1280 × 720` | `1366 × 768` | `--window-size` is the outer; a CDP viewport changes both in the Flank. |
| `screen.width × height` (avail) | `800 × 600` (`800 × 600`) | `800 × 600` | **Strong, persistent TELL:** default headless screen, smaller than the window. Mitigable via `Emulation.setDeviceMetricsOverride` with `screenWidth/screenHeight` [P] — not applied. |
| `screen.colorDepth` / `pixelDepth` / orientation | `24` / `24` / `landscape-primary` | idem | Plausible; neutral. |
| `window.screenX/Y`, `devicePixelRatio` | `10`, `10`, `1` | idem | Strange coordinates for a headless window; DPR 1 expected. |
| `WebGL` (`WEBGL_debug_renderer_info`) | **`available:false`** | idem | **Strong TELL:** `--disable-gpu` with no SwiftShader fallback denies a WebGL context. Mitigable by GPU/SwiftShader flags [P] — not applied. |
| `navigator.gpu` (WebGPU) | `true` | `true` | Inconsistent surface: WebGPU exposed with WebGL denied; extra tell [P]. |
| `speechSynthesis.getVoices().length` | `0` | `0` | **TELL:** no voices. Mitigable with fake audio flags [P]. |
| `mediaDevices.enumerateDevices()` | `count: 0`, `kinds: []` | idem | **TELL:** no camera/microphone/audio. Mitigable via `--use-fake-device-for-media-stream` [P]. |
| `Intl.DateTimeFormat().resolvedOptions().timeZone` | `UTC` | `America/Sao_Paulo` | A UTC default is atypical for a real user; the Flank mitigates (applied). |
| `navigator.connection` | `4g`, rtt `100`, downlink ~`1.4` | idem | Plausible synthesized values; neutral. |
| `prefers-color-scheme: dark` / `prefers-reduced-motion` | `false` / `false` | idem | Plausible default; neutral. |
| `document.visibilityState` / `hasFocus` | `visible` / `true` | idem | Expected in new headless; neutral. |
| `navigator.pdfViewerEnabled` / `cookieEnabled` / `onLine` / `doNotTrack` | `true` / `true` / `true` / `null` | idem | Expected; neutral. |
| `console.debug` descriptor is a getter (`Runtime.enable` tell) | `false` | `false` | Classic CDP tell **not** observed in this build. |

Summary: the Flank changes UA/`headless_ua`, locale, TZ and viewport; it does **not** change `webdriver`, screen,
WebGL, media/audio, hardware, plugins nor the `chrome` object; and it **introduces** new tells (empty brands,
unrelated `denied` permissions).

## 4. What is structural, what is mitigable

In this measurement **no tell proved structural to CDP/headless** [P]: every signal came from
launch/Flank configuration (UA, viewport, TZ, locale, GPU, media, automation), not from something only
an `//content` embedder would solve. Distribution:

- **Mitigated by the Flank today:** `HeadlessChrome` in the UA, `navigator.language/languages`, TZ,
  `inner/outerWidth/Height` [E].
- **Mitigable by launch flag/CDP, not exposed today:** `navigator.webdriver` (`AutomationControlled` flag),
  WebGL (GPU/SwiftShader), screen size (`screenWidth/screenHeight` of
  `setDeviceMetricsOverride`), audio voices and media devices (fake devices) [P].
- **Not mitigable by page/current Flank:** host `hardwareConcurrency`/`deviceMemory` (no override API) [P].
- **Introduced by the Flank:** empty `userAgentData` brands and unrelated permissions
  `denied` when there is a geolocation grant [E].

Honest conclusion: the baseline shows the Raptor is **detectable as headless** (`webdriver`,
UA, screen, WebGL), but it does not show a block requiring an own engine. That is exactly what
trigger 2 needs to be measured against on real sites (§6).

## 5. Measured Flank side effect

With `geolocation` in the Flank, `Browser.grantPermissions {["geolocation"]}` makes
`permissions.query` for notifications/camera/microphone and `Notification.permission` answer
`denied` instead of `prompt` [E]. Isolation run in this lane: the same configuration **without**
geolocation returns to `prompt` ×4 [E]. No current doc describes this; it is a free tell for whoever
uses geolocation in the Flank. A candidate product note/issue (changing code is out of this lane's scope)
[P].

## 6. Limitations

- **1 host, 1 version:** Chrome for Testing `159.0.8154.59`, Linux x86_64, root/`--no-sandbox`,
  `--disable-gpu`. Values such as 48 cores/32 GB are from this run's host, not the product.
- **No real anti-bot site:** no Cloudflare/DataDome/Akamai/hCaptcha; no % blocked.
- **No network/TLS fingerprint:** no JA3/JA4, headers, HTTP/2 fingerprint, WebRTC/DNS leak,
  proxy/egress; no canvas/audio/font fingerprint (only surface presence).
- **No behavior:** no mouse/keyboard/timing signal.
- **1 Raptor per configuration**, with no memory pressure nor concurrency; no Raptors/host.
- **Page surface only:** does not measure side channels of browser-level CDP (the classic `Runtime.enable`
  did not appear, but others may exist).

## 7. What to measure on a real corpus (trigger 2) and how

Goal: decide >30% of sessions blocked by tells or >100 Raptors/host unreachable [C].

1. **Versioned corpus:** local fixtures + public pages without login (including those using a
   challenge), then logged-in pages only in fixtures. Pin Chrome/version and Flank.
2. **≥200 sessions** (ROADMAP acceptance) per configuration, 1 Raptor per session, recording per
   session: HTTP status, redirects, challenge headers (`cf-mitigated`,
   `/cdn-cgi/challenge-platform/`), captcha iframes, “Verifying…” interstitial, 403/429.
3. **Classify** `ok` vs `blocked` and run the §3 probe in the same session: keep the tells JSON
   alongside the verdict, to correlate block × signal.
4. **Separate tell from reputation:** the same corpus/IP with a clean egress proxy and with a fresh profile;
   without that, a block cannot be attributed to a CDP tell [P].
5. **Capacity:** measure RSS p50/p95 per Raptor, CPU and the maximum number of simultaneous Raptors before
   the host/budget memory limit → achievable Raptors/host.
6. **Only open formal P6-01** if one of trigger 2's terms appears measured; otherwise record “below
   the trigger” and do not start an engine [C].

## 8. S1–S6 spike plan (ready to run)

Isolated in `/tmp/opencode` or a disposable VM, no secret and no live browser; artifact = short table
+ decision. Consolidated from the engine research in [`RUST-ENGINES.md`](RUST-ENGINES.md) [C][P].

| ID | Candidate | How to run | Measures / go-no-go |
|---|---|---|---|
| S1 | **Obscura** | Download a pinned release to `/tmp`, run it on a local fixture + small public corpus; CDP over a local socket | Peak RSS (`/proc`), startup, load; fidelity vs pinned Chrome (visible DOM, screenshot); `getFullAXTree`/`getPartialAXTree` with `backendDOMNodeId`; `createBrowserContext`; go = reading parity with no deserialization error |
| S2 | **OxiBrowser** | Idem S1 + Ghost mode (`serve --mcp --ghost`) | Same numbers + `native_observe`/`act`; Ghost ownership (agent blocked on possession, fresh snapshot on resume, invalidated refs); no-go if input/screencast does not sustain a fixture drag |
| S3 | **Proxy/egress** Obscura/Oxi | Local fixture HTTP/HTTPS/SOCKS (reuse the [`flank_hardening`](../../../rust/crates/browse-cdp/tests/flank_hardening.rs) harness) | Distinct egress per context/session, bypass, 407; WebRTC/DNS = declared limitation; go = same criterion as the current Raptor |
| S4 | **Minimal Servo embedder** (servoshell/WebView) | Disposable worktree; load corpus + explicit Cloudflare challenge test | AX via AccessKit (today no iframe/`ActionRequest`); only advances if criterion §4-P1.3 (AX iframe+action, corpus w/ Cloudflare, MPL license accepted) is met |
| S5 | **Ladybird** alpha | Disposable VM/worktree, `--headless`, basic BiDi | Stability on the corpus (any recurring crash = no-go until out of alpha), switchable process-per-origin, memory |
| S6 | **CDP clients** (chromiumoxide vs minimal chromey) | Against the pinned Chrome and against S1's parser | Build time of the generated types, command rate, handler/backpressure; decision only for a fallback behind a trait, not to replace `browse-cdp` |

Standardized harness for all: same versioned corpus, RSS p50/p95 per session, cold startup, time
to `networkidle`, AX nodes kept and tokens by the same method as P3-09, action round-trip, screencast fps/CPU
and a kill test (one worker's crash does not bring down its siblings) [P].

## 9. Criteria for promoting an alternative backend

All, measured on the same pinned corpus [P] (bound to trigger 2 [C]):

1. **Action parity ≥95%** of actionable nodes (same goal as P3-10).
2. **Distinct egress + 407** proved (HTTP and HTTPS `CONNECT`).
3. **AX with no `value` exposure** (password/secret never in clear).
4. **No HumanControl regression** (drag/input/latency vs baseline).
5. **And** RSS reduction ≥50% at equal parity **or** unlocking >100 Raptors/host within budget.

Without all five, the spike does not become a dependency. License/security enter as their own gate (Servo's MPL
requires legal review; CEF requires a notices audit) [P].

## 10. Costs and risks

- **Keep headless Chromium:** zero new cost, deep web fidelity and CDP, known limits
  ([`CDP-LIMITS.md`](CDP-LIMITS.md) covers the extension side). Risks: headless/automation tells
  (§3) and RSS per Raptor.
- **Alternative backend:** immature engine (Obscura/Oxi), AX/Flank/input/IDB gaps, new dependency,
  supply chain, license and maintenance; Servo/Ladybird with no equivalent CDP [C][P].
- **`//content`/CEF:** 1.5–2 FTE C++, heavy build/CI, ≥100 GB checkout and 45–120 min build
  (ROADMAP P6-04); CEF lowers the cost but is not a decision without P6-02 [C].
- **Method risk:** corpus confounded by IP reputation; tells change between Chrome versions;
  do not start an engine out of enthusiasm before P6-03 [C].

## 11. Recommended decision

**Keep headless Chromium + process-per-Raptor now.** P6-01 remains measurement: only open
formal P6-01/P6-02 if the real corpus shows trigger 2; if opened, **CEF first** in the P6-02 comparison.
No engine starts without the operator's P6-03 [C][P].

Flank improvements the baseline suggests (outside this lane; each with a test):
`screenWidth/screenHeight` in `setDeviceMetricsOverride`, review the geolocation grant (§5),
evaluate an `AutomationControlled` flag/override, enable a GPU/SwiftShader fallback and fake audio
devices [P].

## 12. Evidence and links

- Test: `rust/crates/browse-cdp/tests/headless_tells.rs` (new; 1 test, real Chrome).
- Gates run: `cargo test -p browse-cdp --test headless_tells --locked -- --nocapture
  --test-threads=1` (1 passed); `cargo clippy -p browse-cdp --all-targets --locked -- -D warnings`
  (0); `cargo fmt --all -- --check` (0).
- Related: [`RUST-ENGINES.md`](RUST-ENGINES.md) (engine research/plan),
  [`CDP-LIMITS.md`](CDP-LIMITS.md) (what the extension/relay exposes), [`INTEGRATION.md`](../INTEGRATION.md)
  §3 (Raptor = process) and [`ROADMAP.md`](../ROADMAP.md) §9 (P6-01..P6-05).
