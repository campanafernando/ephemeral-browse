# Rowser — P6-02: CEF vs `//content` (Engine eval)

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> Lane `p6-02-engine-eval`, 2026-12-15, worktree `/tmp/opencode/p6-02-engine-eval`
> (branch `p6-02-engine-eval` @ `c08f003`). Docs/research only: no production code,
> test or Cargo was touched; no push/merge/deploy; no live relay nor operator
> browser; network only for public docs/artifacts. The CEF download/measurement stayed in
> `/tmp/opencode/p6-02-cef/` (never in `/root`) **[E]**.
>
> Markers: **[M]** measured in this lane (command/size/hash in §10) · **[E]** dated external source
> read (URL/version in §9) · **[C]** local Rowser code/doc ·
> **[P]** proposal/judgment (not a fact nor a measurement). A number without a measured marker is
> a labeled estimate or it does not enter.
>
> **Update `p6-docs` (2026-12-15, Wave 1 integrated @ `b6398f3`):** this
> evaluation remains valid (CEF measured and **recommended**, not passed over; no
> CEF binary executed). Supersessions: (i) the P6-01 corpus that §1/§8 gave as
> pending was **measured** by the parallel lane — 216 sessions, 40.1%
> blocked, attribution to tells **not proved** ([`P6-01-CORPUS.md`](P6-01-CORPUS.md));
> (ii) the minimal bridge of §5/§7 (“not written here”) was delivered as a
> standalone `cxx` hello-world **5/5** by P6-04 (`engine/**`), still **without**
> a tree/Chromium build; (iii) P6-05 delivered `trait Engine`+`CdpEngine`+a fail-closed seam
> (17 tests). **Follow-up `p6-05b` (integrated @ `2716885`):**
> the `Content` backend = a JSONL v1 host process (`HostBackend`) with
> **contract parity ×`CdpEngine` and rollback proved over an in-memory host double**
> (crate 26 tests) — **without** a real CEF/Chromium host, with no
> measured CEF runtime; this evaluation's CEF-first recommendation remains
> unchanged. The current §12-6 table is that of [`P6-ENGINE.md`](P6-ENGINE.md) §7
> (item by item, with caveats); the §1/§7 tables below preserve the original reading
> of the P6-02 lane.

## 1. Decision in 5 lines

1. **CEF first — and, with the available evidence, CEF suffices as the next engine step.**
   A pinned precompiled distribution was downloaded, verified and measured
   in this lane (§10): the C++ host only needs to compile the thin `libcef_dll_wrapper`
   (179 sources, **19.0 s** measured at 8 workers, archive of 7,042,306 B **[M]**) instead of
   compiling Chromium. By the [`ROADMAP.md`](../ROADMAP.md) §9/P6-02 rule — “CEF solves
   80% → do not build Chromium” **[C]** — **do not build a Chromium `//content` fork
   now**.
2. **Keep CDP/headless as the production of phases 1–5.** The P6-01 1-host baseline
   ([`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) §4) **did not** prove a structural
   tell: the signals came from launch/Flank and are mitigable by flag/CDP **[C]**.
   The ≥200-session corpus of trigger 2 **was not measured** in this lane nor inherited closed
   **[C]** ([`PF-P0-BASELINE.md`](PF-P0-BASELINE.md) §5: 1 host/1 version, no anti-bot
   site) **[C]**.
3. **P6-03 is recorded as an operator directive (2026-12-15), but that alone does not satisfy
   §12-6.** The 3 triggers of [`ARCHITECTURE.md`](../ARCHITECTURE.md) §4 remain
   without complete evidence in this lane: (1) impossible-via-CDP requirement not proved;
   (2) impact >30% blocked or >100 Raptors/host **not measured**; (3) staffing
   ≥1 senior C++/Chromium + build/QA for ≥2 quarters not evidenced here **[C][P]**.
   Formal acceptance remains the operator's **[C]**.
4. **Recommended path for P6-04/P6-05:** `trait Engine` with the current `CdpEngine` behind it
   (parity + rollback), `CefEngine` as the second backend **in a separate host C++ process**
   speaking IPC/stdio with Rust (without coupling phases 1–5 to cxx), and
   `ContentEngine` only as a stub/future trigger — it only becomes a real path if CEF is
   **passed over with numbers** from a runtime spike (§8) **[P]**.
5. **§12-6 does not close with this lane** (§7): CEF was evaluated and **not** passed over (it was
   recommended), a minimal `//rowser` bridge was not written here, with no `ContentEngine` parity
   and no rollback proved in code. Whoever closes (or writes
   `PHASE-6-CONTINUE.md`) is the `p6-docs`/orchestrator consolidation **[P]**.

## 2. Gate and criteria (what P6-02 needs to decide)

- **§12-6 criteria** ([`ROADMAP.md`](../ROADMAP.md) §12, phase 6) **[C]**: “the 3 triggers of
  `ARCHITECTURE.md` §4 satisfied and signed; CEF evaluated and passed over with numbers;
  the minimal bridge compiles; `ContentEngine` with conformance parity; rollback to
  `CdpEngine` proved”.
- **Triggers** ([`ARCHITECTURE.md`](../ARCHITECTURE.md) §4, phase 6) **[C]**: (1) a production
  requirement impossible via CDP/headless after ≥1 cycle attempted with evidence; (2) measured
  impact — >30% of sessions blocked by CDP/headless tells **or** >100 Raptors/host
  unreachable within budget; (3) ≥1 senior C++/Chromium + build/QA for ≥2 approved
  quarters. The operator's decision (P6-03).
- **Inherited measured state** **[C]**: phases 1–5 on CDP/extension, Raptor =
  1 headless Chromium process per Raptor via `launch_raptor`, because the extension session
  (`chrome.debugger`) measured `Not allowed` for browser-level commands such as
  `Target.createBrowserContext` (P1-11, [`CDP-LIMITS.md`](CDP-LIMITS.md)) **[C]**.
  The default surface of 35 tools/protocol v3 intact **[C]**.
- **P6-01 baseline** (1 host, Chrome 159) **[C]**: strong tells observed
  (`navigator.webdriver=true`, `HeadlessChrome` UA in the default, `800×600` screen,
  WebGL unavailable with `--disable-gpu`, no voices/devices), the Flank fixes UA/locale/TZ/
  viewport and introduces new tells (empty brands, `denied` permissions with a geolocation
  grant) — detail and the “no tell proved structural” verdict in
  [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) §3–§5 **[C]**.
- **CEF-first rule** **[C]**: [`ROADMAP.md`](../ROADMAP.md) P6-02, risk/trigger “CEF
  solves 80% → do not build Chromium”; [`RUST-ENGINES.md`](RUST-ENGINES.md) §2.2/§4-P1.2
  mandates CEF in the P6-02 comparison (binaries, off-screen, request
  contexts, CDP/DevTools, build/CI cost) **[C]**.

## 3. What was measured in this lane (CEF first)

Pin **[M][E]**: **standard** Linux x86_64 distribution
`cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_linux64.tar.xz`, CEF
156.0.35+gee5e2fa / Chromium 156.0.8078.149, CEF branch **8078 (Extended, supported)**,
last modification in the index on **2026-12-14** — one day before this evaluation **[E]**
(the Spotify CDN `index.json`, §10). Branch 8127/Chromium 158 exists in the index
(2026-12-03) but the branches page lists it as **legacy/unsupported**; 156 Extended
receives fixes for ~8 weeks total (stable ~2 weeks; LTS ~9 months), with a new branch
every ~4 weeks **[E]** (branches_and_building, accessed 2026-12-15, §9).

| Measurement **[M]** | Measured value | How |
|---|---|---|
| `.tar.xz` tarball (standard) | 537,910,176 B (≈513.0 MiB) | `stat`/`sha1sum` = `e37e9315…4983`, **equal to the index SHA1** |
| Download | 7.5 s (~68 MB/s observed) | timed `curl` |
| Extracted (full standard) | 3,425,251,001 B, 1,326 files (~3.2 GiB) | `du -sb`/`find` |
| `Release/libcef.so` | 1,480,954,232 B, ELF x86_64, `not stripped`, `with debug_info` | `stat`/`file` |
| `Debug/libcef.so` | 1,800,251,200 B | idem |
| Release+Resources runtime | 1,586,704,588 B (Release 1,498,374,691 + Resources 88,329,897) | `os.path.getsize` sum |
| Resources without `locales/` | 1,535,423,148 B (locales = 50 MiB of the 84.2 MiB of Resources) | idem |
| `chrome-sandbox` (Release) | 31,952 B present | `ls`/`stat` |
| Wrapper build (no Chromium) | **179/179 `.cc` sources of `libcef_dll` (excl. `test/`) compiled in 19.0 s** (g++ 12.2, `-O1 -std=c++20 -DWRAPPING_CEF_SHARED`, 8 workers); archive `libcef_dll_wrapper.a` = 7,042,306 B | manual per-file compilation (host **without cmake/ninja/gtk-3-dev** — see limits §8) |
| Declared requirements in the distro | CMake ≥3.21, C++20 compiler, GCC 10+ (Ubuntu 22.04/Debian 12 recommended), `build-essential`; `libgtk3.0-dev` **only for the `cefclient` target** | the pinned distribution's `CMakeLists.txt`, header read **[M]** |
| `ldd` of the Release `libcef.so` | resolves on the Debian 12 host (glib, NSS/NSPR, X11, cairo/pango, cups, dbus, gbm, asound etc. present) | `ldd` **[M]** — does **not** prove runtime (no CEF binary was executed) |

Estimated, **not** measured: the index lists the `minimal` distribution of the same pin at
262,448,892 B compressed and the `client` one at 262,205,736 B **[E]** (not downloaded). The minimum extracted runtime
expected is ≈Release+Resources (§3) because `minimal` swaps Debug/tests
for Release only — estimate **[P]** from the standard's measured sizes, not a
direct measurement.

**Honest reading of the size**: the tarball is small to download, but the precompiled `libcef.so`
comes **not-stripped with debug_info (1.48 GB)** **[M]**. Distributing that
artifact as-is costs ~1.6 GB on disk per installation/host (shared among Raptors
of the same host, not per Raptor **[P]**); `strip` is a packaging decision to measure in a
future spike — no “stripped” number is claimed here **[P]**.

## 4. CEF vs `//content` comparison

Markers per cell. “CEF” = the pinned precompiled distribution (§3/§10) unless a
branch/source is indicated.

| Axis | CEF (pinned precompiled) | `//content` (own Chromium fork) |
|---|---|---|
| **Build/CI — what compiles** | Only the thin wrapper + host app: 210 `.cc` in `libcef_dll/` in the distro, 179 compiled here in 19.0 s / archive 7.0 MB **[M]**. Chromium arrives ready (`libcef.so`) **[E]**. | Full Chromium checkout via `depot_tools`/`gclient` + GN/Ninja/Siso: **≥100 GB of free disk** declared, fetch “30 minutes on even a fast connection, and many hours on slower ones”, git-cache mirror ~30 GB shared, RAM ≥8 GB (>16 GB “highly recommended”) **[E]** (Linux build_instructions, HEAD accessed 2026-12-15). The `45–120 min` build of [`ROADMAP.md`](../ROADMAP.md) P6-04 is a local estimate **[C]**, not a measurement of this lane. |
| **Recurring CI disk/time** | Per branch upgrade: download the tarball (measured 7.5 s / 538 MB **[M]**), extract, recompile wrapper+app. Future wrapper builds are incremental; added time not measured **[M][P]**. | Repay checkout+build per Chromium branch: tens of GB of `out/`; the official doc mandates allocating **~50–80 GB on the HDD for the build** beyond the ≥100 GB free **[E]**. Heads with a remote cache (Siso/REAPI) accelerate, but require an own backend — “prepare its own backend” **[E]**. |
| **Toolchain** | CMake ≥3.21 + C++20 + GCC 10+/Ninja or Makefiles in the pinned distro **[M]**; `libgtk3.0-dev` only for `cefclient` **[M]**. This host has no cmake/ninja/gtk-dev: a full `cefsimple/cefclient` build was **not measured** (§8) **[M]**. | `depot_tools` (git+Python 3.11), `install-build-deps.sh`, GN + Siso/Ninja, **clang as the only officially supported compiler** on Linux **[E]** (build_instructions, HEAD 2026-12-15); `gclient runhooks` hooks download additional binaries **[E]**. |
| **FTE/maintenance** | No new Chromium shock: maintenance = pin a supported branch + upgrade/test per branch (~4 weeks/new-branch cadence **[E]**) + own wrapper/app. **No FTE claimed** — not measured; effort concentrates on CEF↔Rust integration and the conformance suite **[P]**. | The gate requires **≥1 senior C++/Chromium + build/QA for ≥2 approved quarters** **[C]** ([`ARCHITECTURE.md`](../ARCHITECTURE.md) §4); [`RUST-ENGINES.md`](RUST-ENGINES.md) §1.1 summarizes own-engine cost as **1.5–2 C++ FTE** **[C]**. Continuous rebase onto Chromium master is permanent work **[P]**. |
| **Binary/distribution** | 1 `libcef.so` + `icudtl.dat` + `v8_context_snapshot.bin` (mandatory) + optional paks/locales, layout beside the executable **[E]** (distro's README.txt) and measured in §3 **[M]**. Binaries are standalone: “do not require the download of CEF or Chromium source code” **[E]** (CEF repo). | You package the resulting Chromium/`//rowser` binary + resources; the release size was **not measured** in this lane. The known cost is the build's (50–80 GB of `out/` **[E]**), not the final artifact's **[P]**. |
| **License/notices** | CEF **BSD-3-Clause**: the distro's `LICENSE.txt` (Copyright 2008–2020 Marshall Greenblatt, portions Google) read **[M]**; redistribution conditions in README.txt: include `LICENSE.txt` and credits (`CREDITS.html`, 5,299,626 B measured **[M]**, or `about:credits`/`about:license`) **[E]**. Third parties under mixed licenses — a notices audit is mandatory before distributing **[C]** ([`RUST-ENGINES.md`](RUST-ENGINES.md) §1.3 note). | Chromium BSD-3 in the project with mixed-license `third_party/` **[C]**; the same notices/NOTICE audit, plus your patches **[P]**. No legal conclusion is claimed here **[P]**. |
| **Off-screen/HumanControl** | Supported out of the box: `CefWindowInfo::SetAsWindowless` + `CefRenderHandler::OnPaint` delivers invalidated regions + pixel buffer; input via the host's `SendMouse/Key/Touch…` **[E]** (general_usage). **Official caveat**: off-screen “does not currently support accelerated compositing so performance may suffer” **[E]**. Windowless a11y = TreeOnly (`kAccessibilityModeWebContentsOnly`) via `CefAccessibilityHandler` **[E]** (pinned header). | Total: the embedder draws/presents as it wishes via `//content` (`WebContentsView`/`RenderWidgetHostView` are the embedder's public boundary **[E]**, content/public README). The cost is implementing the whole surface CEF already delivers **[P]**. |
| **Request contexts / profile** | `CefRequestContext::CreateContext(settings, handler)`; **browsers with different contexts never share a render process**; the same context may share **[E]** (pinned header, `cef_request_context.h:94-107` read **[M]**). Empty `cache_path` ⇒ in-memory incognito mode; otherwise it must be a child of `root_cache_path` **[E]** (header). **Gotcha**: in single-process all share the 1st context and the rest are ignored **[E]**. | `content::BrowserContext` is “the context needed for a browsing session” (UI thread), with `GetStoragePartition(SiteInstance/config/url)`, `GetPath()`, off-the-record and per-context `PermissionController` **[E]** (browser_context.h HEAD, read 2026-12-15). Finer isolation (per-site/config partitions), at the cost of implementing the whole embedder **[P]**. |
| **DevTools/CDP** | **In-process, with no port**: `SendDevToolsMessage`/`ExecuteDevToolsMethod`/`AddDevToolsMessageObserver` — “does not require an active DevTools front-end or remote-debugging session” **[E]** (pinned header §10). Optional remote via `CefSettings.remote_debugging_port` (1024–65535) **[E]**. That is: the current CDP's AX/Storage/Input/Emulation/Screencast remain reachable **over the same protocol**, with no loopback websocket **[P]**. | CDP remains available (it is Chrome), but the advantage would be circumventing limits of the extension/relay path — which the browser-level Raptor already circumvents by launching its own process **[C]** ([`CDP-LIMITS.md`](CDP-LIMITS.md) §4). No current requirement demands CDP “from inside” the process **[P]**. |
| **Sandbox** | `chrome-sandbox` present in the distro (31,952 B **[M]**); `CefSettings.no_sandbox` exists and is configurable via `--no-sandbox` **[E]** (header) — **keeping it off in production** is our rule **[P]**, aligned with the “no `--no-sandbox` outside a harness” gate **[C]**. Sandbox in a container/userns was not exercised here **[M]** (AppArmor/userns breaks the sandbox also in a dev Chromium build **[E]**). | The same Chromium sandbox; the embedder/fork is responsible for enabling it and packaging the helper **[P]**. |
| **Process** | Standard Chromium multi-process (browser + render per origin/site, GPU etc. per model) **[E]** (general_usage, “Processes”); the host decides single executable vs `browser_subprocess_path` **[E]**. 1 CEF host may serve several Raptors if each Raptor = 1 `CefRequestContext` — **but per-context proxy/egress is the limit** (below) **[P]**. | Multi-process idem, with full control of the model; it is exactly the cost of implementing `ContentBrowserClient`/`ContentRendererClient` etc. in `//rowser` **[P]**. |
| **Geolocation/Flank** | Via DevTools `Emulation.setGeolocationOverride` (the same CDP as today) and/or `CefPermissionHandler` for prompts **[E]** (pinned headers: `OnRequestMediaAccessPermission`/`OnDismissPermissionPrompt`; generic prompt via `CefPermissionPromptCallback`). Not exercised at runtime **[M]**. Caveat: the Rowser baseline measured that a geolocation grant via `Browser.grantPermissions` drops other permissions to `denied` **[C]** (P6-01 §5) — any backend must re-measure this. | `BrowserContext::GetPermissionController()` + the embedder's `GetPermissionControllerDelegate()` per context **[E]** (browser_context.h); fine per-session control without going through CDP, at the fork's cost **[P]**. |
| **Proxy/egress** | **Per process/app, not per discovered request context**: “Proxy settings are configured in CEF3 using the same command-line flags as Google Chrome” (`--proxy-server[=scheme://host:port]`, `--no-proxy-server`…) **[E]** (general_usage §Proxy Resolution). 407 auth via `CefRequestHandler::GetAuthCredentials` → `CefAuthCallback::Continue(user,pass)` **[E]** (pinned headers). ⇒ distinct egress per Raptor requires **1 CEF process per Raptor** (as today) or an own routing layer; several contexts on one host only share the same proxy **[P]**. | `StoragePartition::GetNetworkContext()` (`network::mojom::NetworkContext`) per partition **[E]** (storage_partition_impl via search, 2026-12-15): a per-NetworkContext proxy is designable in the embedder — a theoretical fork advantage, not a proved need **[P]**. |
| **Security / supply-chain** | Third-party artifact (Spotify/CEF CDN): the index SHA1 matches **[M]**, but **no signature was verified** in this lane — treat the download as an unsigned artifact until a local pin+hash **[P]**. Chromium CVEs affect CEF at the same version; “there may be a delay between Chromium release announcements and CEF builds” **[E]** (repo README); no separate security list — follow Chrome Releases **[E]**. Supported branches with a dated refresh (156 Extended until 2027-01-04) **[E]**. | You recompile and distribute the fixes: upstream publishes, but rebase+build+QA are yours; supply chain = `depot_tools`/`gclient` hooks, a hermetic toolchain and your patches **[E][P]**. More control, more operational obligation **[P]**. |
| **Maturity** | A **2008** project, “over 100 million installed instances” declared **[E]** (README/general_usage, accessed 2026-12-15); stable APIs isolate the host from Blink **[E]**; per-Chromium-branch releases with binaries **[E]**. GitHub ~4.9k stars in the access snapshot **[E]** — a showcase number, not quality evidence **[P]**. | `//content/public` is the content module's documented boundary for embedders (interfaces/enums, no concrete classes outside `test`) **[E]** (content/public README, HEAD 2026-12-15) — a mature API, but building the embedder/fork is the whole project **[P]**. |
| **Rust/FFI** | C++ host app + wrapper (`libcef_dll_wrapper`, what compiled in 19 s **[M]**). Rust enters **outside** the Chromium process (IPC/stdio/UDS with the C++ host) or via host↔wrapper FFI confined to the host crate — phases 1–5 do **not** link cxx **[P]** (contract/Wave 1 rule **[C]**). | In-tree Rust is “just another tool”, the standard bridge **cxx**, Crubit for C++→Rust (with limitations), Mojo as an alternative with no direct interop, gtest via `rust_gtest_interop` (no `#[cfg(test)]` in the common model), opt-in `unsafe` per GN target, unstable features require team approval **[E]** (docs/rust/README.md, HEAD 2026-12-15). That is: Rust inside Chromium does **not** waive the C++ `//content` fork **[C]** (`RUST-ENGINES.md` §2.2). |

## 5. Fit with Rowser phases 1–5 and with `trait Engine`

Current base **[C]**: browser-level CDP (`browse-cdp`), process-per-Raptor, v3 extension
(35 default tools), engine-independent `rowser-raptor`/`rowser-pack`/`rowser-stream`/`rowser-vault`.
No phase 1–5 requires `//content` on current evidence **[C]**.

| Phase | Requires today | Does CEF fit? | What would `//content` add |
|---|---|---|---|
| **1 Raptor+Flank** | Isolated process/context, per-Raptor proxy+407, per-session TZ/locale/UA/viewport/geo **[C]** | Isolated contexts via `CefRequestContext` **[E]**; **proxy is process-global** **[E]** ⇒ keep **1 CEF process per Raptor** for distinct egress, or prove per-context routing in a spike. TZ/locale/geo via in-process DevTools (to revalidate) **[P]** | Per-`NetworkContext`/partition proxy designable **[E]**; no current acceptance proves needing it **[P]** |
| **2 Imprint/IDB** | `Storage.*` CHIPS cookies, per-origin storage; real IDB = honest `PartialCapture` **[C]** | A per-context `cache_path` persists the profile on disk **[E]**; a stopped-profile copy remains the IDB path — do **not** promise a transactional IDB snapshot via CEF **[P]** | Native `StoragePartition` idem: a clean boundary, the same snapshot problem **[P]** |
| **3 Perception** | `ax_snapshot` AXTree+bounds with no `value`, `act` by `backendNodeId` **[C]** | The same CDP via in-process `SendDevToolsMessage` **[E]**; TreeOnly windowless a11y delivers the tree to the handler **[E]**. Node action remains CDP DOM **[P]** | In-process `ui::AXTreeUpdate` cited as a future gap **[C]** (ARCH §2) — a gain only if CDP becomes a measured bottleneck **[P]** |
| **4 Flare/HumanControl** | Native actor in the same render/input pipeline; per-Raptor lease/pause **[C]** | Off-screen `OnPaint` + host `SendMouse/Key/Touch` **[E]** sustains HITL; **no accelerated compositing** ⇒ latency/fps to measure **[E][P]**. Lease/gating stay in Rust **[P]** | Native E2E framebuffer/input **[C]** — the same design, the fork's cost **[P]** |
| **5 Vault** | `vault://`, capability/lease, blind fill, `rowser-vault` **[C]** | **Engine-independent**: no CEF callback touches secrets; care with `CefSettings`' `log_file`/`log_severity` **[E]** (never log values) **[P]** | Idem **[P]** |

**`trait Engine` (P6-05)** **[P]** — the design this evaluation recommends designing/implementing
in the owning lanes (outside this lane's scope):
`CdpEngine` (current, remains the default) · `CefEngine` (a pinned CEF C++ host behind
IPC; request context = Raptor; process-global proxy ⇒ 1 process/Raptor, like today's
1a fallback) · `ContentEngine` (a stub behind the trait; it only leaves the stub if CEF is
passed over with runtime numbers). Rollback = a flag/config returns to `CdpEngine` without touching
phases 1–5 — it is exactly §12-6's “rollback to `CdpEngine` proved” acceptance, to be proved
in lane `p6-05b`, **not** proved here **[P]**.

## 6. Reused S1–S6 spikes (no repeated research) **[C]**

From [`RUST-ENGINES.md`](RUST-ENGINES.md) §5 and [`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md)
§8 — **none executed in this lane** (lane: docs + CEF artifact measurement only):

| ID | Candidate | Measures / go-no-go (summary) | State |
|---|---|---|---|
| S1 | Obscura (Rust V8 + CDP) | RSS/startup/fidelity vs pinned Chromium; `getFullAXTree`/`getPartialAXTree` with `backendDOMNodeId`; `createBrowserContext`. Go = reading parity with no error | Future, only with trigger/corpus **[C]** |
| S2 | OxiBrowser (Boa/Blitz + CDP, Ghost) | Idem S1 + `native_observe/act`, Ghost ownership (block, fresh snapshot, invalidated refs); no-go if input/screencast does not sustain a drag | Future **[C]** |
| S3 | Obscura/Oxi proxy/egress | HTTP/HTTPS/SOCKS fixture: distinct egress per context, bypass, 407; WebRTC/DNS = declared limitation | Future; for CEF it becomes the analogous spike §8 **[P]** |
| S4 | Minimal Servo embedder | AX via AccessKit (today no iframe/`ActionRequest`); explicit Cloudflare challenge; MPL-2.0 | Future, RUST-ENGINES §4-P1.3 criteria **[C]** |
| S5 | Ladybird alpha headless/BiDi | Stability on the corpus (a recurring crash = no-go until out of alpha), switchable process-per-origin | Future **[C]** |
| S6 | chromiumoxide vs chromey (CDP clients) | Generated-types build, rate, backpressure; decision only for a fallback behind the trait | Future **[C]** |

Inherited standardized harness **[C]** (P6-01 §8–§9): same versioned corpus, RSS p50/p95,
cold startup, `networkidle`, AX nodes, P3-09 tokens, action round-trip, fps/CPU, kill test.
Promoting any alternative backend requires the infrastructure already written in
RUST-ENGINES §4/P6-01 §9: action parity ≥95%, egress+407, AX with no `value`, no
HumanControl regression, **and** RSS −50% or >100 Raptors/host **[C]**.

The **CEF runtime spike** (the equivalent of S1/S3 for this backend) is **not** in
S1–S6 — it is P6-02's natural continuation and is specified in §8 **[P]**.

## 7. Recommendation for P6-03/P6-04/P6-05 and state of §12-6

- **P6-03**: the operator's go **recorded** in the 2026-12-15 directive **[C]**
  (PHASE-6-HANDOFF §2). Recording it in docs does not turn triggers 1–3 into facts:
  trigger 2 remains without a ≥200 corpus, trigger 1 without a proved impossible requirement, trigger 3
  without staffing evidence in this lane **[P]**. Do not declare formal operator acceptance.
- **P6-04**: if the `//rowser`+cxx scaffold is the artifact, let it be **disposable/
  isolated** and not the production path. The recommended production path is the
  minimal CEF host (C++ app + pinned `libcef_dll_wrapper` §3) behind the trait —
  it is what compiles in measured seconds **[M]**, against ≥100 GB/30 min of fetch just to
  start a fork **[E]**. The “CEF solves 80% → do not build Chromium”
  criterion **[C]** is met on paper (off-screen, contexts, in-process DevTools, sandbox,
  global proxy with 407 — §4); runtime proof is missing (§8) **[P]**.
- **P6-05**: `trait Engine` + `CdpEngine` + conformance suite first;
  `CefEngine` second (separate process, IPC boundary); `ContentEngine` stub.
  Rollback by flag/config to `CdpEngine` is the acceptance test — without coupling phases
  1–5 to cxx **[C][P]**.
- **Keeping CDP/headless** remains the production recommendation until the P6-01 corpus
  measures trigger 2 and the CEF runtime spike measures RSS/contexts/proxy (§8) **[P]**.

**§12-6 item by item, honestly** **[P]**:

| Criterion §12 phase 6 **[C]** | State at the end of this lane |
|---|---|
| 3 triggers §4 satisfied and signed | **No**: P6-03 recorded **[C]**, triggers 1–3 without complete evidence (§1.3) |
| CEF evaluated and passed over with numbers | **Not by the letter**: CEF **evaluated with numbers and recommended**, not passed over. If the `p6-docs` consolidation adopts CEF, record the interpretation (intent met) or amend the criterion — do not pretend “passed over” **[P]** |
| Minimal bridge compiles | **No** (`//rowser`/cxx not written here). What compiled measured is the CEF wrapper (179/179, 19.0 s) **[M]** — it does not count as a Rowser bridge |
| `ContentEngine` with parity | **No** (future stub behind the trait) |
| Rollback to `CdpEngine` proved | **No** (design in §5; proof belongs to lane p6-05b) |

Therefore: **Phase 6 is not closed by this lane.** If Waves 1/2 do not close the items
above, the honest outcome is `PHASE-6-CONTINUE.md` with gaps, per the handoff **[C]**.

## 8. Limitations, gaps and concrete next step

**Not measured in this lane** (do not invent):
- No CEF/Chromium `//content` binary was executed: no RSS per context/Raptor,
  no proof of cookie/storage isolation between `CefRequestContext`s, no end-to-end 407,
  no CEF-DevTools `Emulation` TZ/locale/geo, no `OnPaint`/HITL, no
  windowless-CEF vs headless-Chrome-159 tells **[M]** (what exists is a pinned header/doc **[E]**).
- A full CEF build (`cefsimple`/`cefclient` via CMake) is **infeasible on the host**:
  no `cmake`, `ninja`, `pkg-config` nor `libgtk-3-dev` **[M]** (`which`/`pkg-config`
  empty, gcc 12.2 present). What compiled was the manual wrapper with the CMake define
  (`-DWRAPPING_CEF_SHARED`) — the real CEF app's time/disk via CMake await the
  spike, with the toolchain installed **[M][P]**.
- No Chromium checkout/build was attempted (out of scope/time; official requirements
  in §4 **[E]**). No stripped `libcef.so` number, no CEF FTE, no
  off-screen latency.
- P6-01 corpus ≥200 sessions and % by-host blocking/tells: **pending** (lane
  `p6-01-tells`), without which trigger 2 cannot be decided **[C]**.

**Proposed CEF runtime spike (next step, own lane)** **[P]**: install the
distro toolchain (CMake ≥3.21, C++20, Ninja, `libgtk-3-dev` only if `cefclient`),
pinning the same §3 version with a checked SHA1; build 1 minimal off-screen host;
measure with a local fixture (no live relay, no secret): (a) 2 isolated request contexts
(cookie/localStorage do not leak; different contexts ⇒ different renderers);
(b) per-process proxy with distinct egress + 407 via `GetAuthCredentials`;
(c) `SendDevToolsMessage`: actionable `Accessibility.getFullAXTree`, `Emulation` geo/TZ;
(d) RSS p50/p95 per context and `OnPaint` fps; (e) the P6-01 tell probe on the same
binary. Go/no-go by §6's promotion criteria **[P]**.

## 9. Sources (all accessed on 2026-12-15, unless the artifact's date)

| Source | Version/date | URL |
|---|---|---|
| CEF builds index (pin, sizes, SHA1, dates) | branch 8078, 2026-12-14 | https://cef-builds.spotifycdn.com/index.json (via https://cef-builds.spotifycdn.com/index.html) |
| CEF repo (introduction, standalone binaries, post-Chromium security/delay) | master accessed 2026-12-15 | https://github.com/chromiumembedded/cef |
| CEF Branches and Building (156 Extended/150 LTS/160 Beta support, ~4-week cadence, Linux requirements) | accessed 2026-12-15 | https://chromiumembedded.github.io/cef/branches_and_building |
| CEF General Usage (off-screen, processes, command-line proxy) | accessed 2026-12-15 | https://chromiumembedded.github.io/cef/general_usage |
| CEF headers pinned in the distro (§10): `cef_request_context.h`, `cef_browser.h`, `cef_permission_handler.h`, `cef_auth_callback.h`, `cef_types.h` (in the local artifact) | CEF 156.0.35+gee5e2fa, Chromium 156.0.8078.149 | headers inside the tarball; API docs: https://cef-builds.spotifycdn.com/docs/stable.html |
| Chromium Linux build_instructions (≥100 GB, ~50–80 GB build, fetch ~30 min, RAM, git-cache ~30 GB, clang) | HEAD accessed 2026-12-15 | https://chromium.googlesource.com/chromium/src/+/HEAD/docs/linux/build_instructions.md |
| Chromium Rust README (cxx/Crubit/Mojo, gtest, opt-in unsafe, unstable features) | HEAD accessed 2026-12-15 | https://chromium.googlesource.com/chromium/src/+/HEAD/docs/rust/README.md |
| Chromium content/public README (embedder boundary) + browser_context.h (BrowserContext/StoragePartition/PermissionController) | HEAD accessed 2026-12-15 | https://chromium.googlesource.com/chromium/src/+/HEAD/content/public/README.md · https://chromium.googlesource.com/chromium/src/+/HEAD/content/public/browser/browser_context.h |

Local sources **[C]**: [`ARCHITECTURE.md`](../ARCHITECTURE.md) §4 ·
[`ROADMAP.md`](../ROADMAP.md) §9/P6-02/§12-6 · [`RUST-ENGINES.md`](RUST-ENGINES.md) ·
[`P6-01-HEADLESS-TELLS.md`](P6-01-HEADLESS-TELLS.md) ·
[`CDP-LIMITS.md`](CDP-LIMITS.md) · [`PF-P0-BASELINE.md`](PF-P0-BASELINE.md) ·
handoff `PHASE-6-HANDOFF.md` (records P6-03 and the waves).

## 10. Measurement appendix (reproducible, only in `/tmp/opencode/p6-02-cef/`)

```bash
mkdir -p /tmp/opencode/p6-02-cef
curl -fsSL -o /tmp/opencode/p6-02-cef/index.json https://cef-builds.spotifycdn.com/index.json
cd /tmp/opencode/p6-02-cef
time curl -fSL -o cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_linux64.tar.xz \
  "https://cef-builds.spotifycdn.com/cef_binary_156.0.35%2Bgee5e2fa%2Bchromium-156.0.8078.149_linux64.tar.xz"
sha1sum cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_linux64.tar.xz
# e37e931597d23c1229b7fcd75708234075c54983  (= the index.json SHA1 for this file)
tar -xJf cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_linux64.tar.xz   # ~37.7 s
du -sb cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_linux64            # 3425251001
find cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_linux64 -type f | wc -l  # 1326
stat -c '%s %n' cef_binary_*/Release/libcef.so cef_binary_*/Debug/libcef.so   # 1480954232 / 1800251200
file cef_binary_*/Release/libcef.so   # ELF 64-bit, not stripped, with debug_info
ldd  cef_binary_*/Release/libcef.so   # resolves on the host (libs listed in §3)
head -120 cef_binary_*/CMakeLists.txt # requirements: CMake>=3.21, C++20, GCC10+, gtk3 cefclient only
cat cef_binary_*/LICENSE.txt cef_binary_*/README.txt  # BSD-3 + redistribution/notices
```

Wrapper build (manual, no CMake — host without cmake/ninja/gtk-dev):
179 `.cc` sources of `libcef_dll/` excluding `test/`, compiled with
`g++ -std=c++20 -O1 -DWRAPPING_CEF_SHARED -I<distro>` at 8 workers in **19.0 s**,
objects ≈6.6 MiB, `ar rcs libcef_dll_wrapper.a` = **7,042,306 B** **[M]**.
Without the define, the headers stop with “This file can be included wrapper-side only” —
that is how the CMake define was confirmed in the distro **[M]**. No CEF binary
was linked/executed; `cefsimple`/`cefclient` await the §8 spike **[M]**.
