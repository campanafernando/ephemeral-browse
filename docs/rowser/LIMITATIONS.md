# Rowser — known limitations and risks

> **Pilot 0.0.1**, in evolution and to be tested; pilot ≠ GA, formal acceptance =
> operator. This doc gathers measured limits — do not promise beyond this in copy/UI/release.
> Backlog with severity/owner/plan in [`V1-BACKLOG.md`](V1-BACKLOG.md); guarantees in
> [`SECURITY.md`](SECURITY.md); capacity and trust numbers in
> [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md). §12-6 remains **open**.

## 1. Engine and platform

- **No `//content`:** the product uses headless Chromium process-per-Raptor via
  CDP/extension (protocol v3) and Firefox via BiDi (beta). `//content`/CEF is gated phase 6
  (§12-6 **not closed**: a CEF runtime spike was executed on 2026-12-16 (prebuilt CEF
  `156.0.35+gee5e2fa` / Chromium `156.0.8078.149`, headless without X11, AX unsupported) but
  there is **no production CEF engine**, no `//content` runtime and no **browser** parity of
  `ContentEngine`; the operator decision/amendment on "CEF evaluated and passed over" is
  pending; `cxx` bridge only standalone hello-world; `ContentEngine` with **contract** parity
  over a host double). Evidence: [`research/CEF-RUNTIME-SPIKE.md`](research/CEF-RUNTIME-SPIKE.md),
  [`research/P6-ENGINE.md`](research/P6-ENGINE.md),
  [`research/ENGINE-EVAL.md`](research/ENGINE-EVAL.md). See C9 in
  [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) §8.4.
- **Limited capacity per host:** the shared pid cgroup binds first: 4 concurrent Raptors are
  the measured safe ceiling; wave 6 failed (2/6, `pids.current` 957/1000, transient zombies
  reaped, 0 leftovers) in the 2026-12-16 real-Chrome bench, so ~6 is arithmetic that does not
  hold at a ~150 pid baseline. PSS/Raptor ~231–245 MB p50. By memory 22–81 would fit depending
  on budget; **>100 Raptors/host not demonstrated**. The relay `hunt` now has weighted
  admission control with a bounded queue (`OPENCODE_BROWSER_HUNT_MAX_RAPTORS` /
  `_MAX_INFLIGHT` / `_MAX_QUEUE`, clamped 1–8 / 1–8 / 0–8; typed refusal before any spawn) —
  [`research/CAPACITY-ADMISSION.md`](research/CAPACITY-ADMISSION.md). No idle-slots endpoint
  (C12: "64 slots" is illustrative).
- **UI:** a **P0 static preview shell** exists at `/ui/` (served by the relay):
  Handoff/Hunts/Vault/Settings hash routes with static-only previews, fictional
  `vault://browser/example/*` refs, `[hidden: N characters]` placeholder, no live data, no
  wired actions, no bearer/token in page, no cookies/storage/service worker, no fake
  metrics, no remote/mobile UI. In the **local F15 tree** the shell has a product-style
  static overhaul (desktop tabs, mobile bottom nav, static intent tile, progressive
  `<details>` disclosures) and builds to **23,138 B** (index **8,126 B**, 66 B headroom
  under 8,192 B; CSS 12,189; JS 533; icons 2,290); it is **not deployed**. Railway's
  temporary operator-authorized **Mode B** web link (`opencode-thin-api` existing service,
  deployment `54bac4f9-e7b1-484d-9669-3636c76dd783` SUCCESS, 0 new services/volumes) still
  serves the previous P0 shell (F13 baseline **18,348 B** raw / index **8,051 B**, 141 B
  headroom — historical), with `Cache-Control: no-transform` required at the Railway edge
  (documented deviation from the local exact `no-cache`/`immutable` strings); no new
  deploy/push. PWA manifest/SW are not enabled and the APK is deferred to an isolated
  research session. The **product/data UI is not implemented**;
  [`V1-UI-UX.md`](V1-UI-UX.md)/prototype remain spec/wireframe over real primitives, and
  hostname/auth/tenancy (C13), data access without Bearer in page (Q2/OP-5), out-of-band
  token delivery (OP-6), Vault/Metrics on desktop, C3 banner, UX-03 high-impact policy,
  OP-3 stack/budget sign-off, OP-4 brand vector and OP-10 copy/nav/i18n/screenshot policy
  are open operator decisions. C11/C12/C15 counters (Flares, slots, progress/time) have
  **no** telemetry today — do not draw them as real metrics. Evidence:
  [`PRODUCT-UI-CONSOLIDATION.md`](PRODUCT-UI-CONSOLIDATION.md),
  [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md),
  [`RAILWAY-PREP.md`](RAILWAY-PREP.md). F15 local headless E2E is **24 PASS / 3 FAIL**,
  where the 3 failures are solely pre-existing external zombie assertions (functional
  Part 1 14/14 + Part 2 10/10 PASS; cleanup ok); historical `v-e2e-real` (2026-12-17) is
  **PASS 27/27** (UI 15 + real automations 12) on container loopback; remote-browser access
  to container loopback remains **BLOCKED** (the public Railway link loads remotely). F16
  local headless visual QA ([`UI-VISUAL-QA-F15.md`](UI-VISUAL-QA-F15.md)) is **PASS 0
  failures** (sampled contrast min 6.62 light / 6.64 dark, zero external network/storage/
  forms, layout/focus/JS-off/console checks); axe/pa11y absent (no WCAG claim) and 320 px
  layout/full Tab walk/real-device safe-area/closed-details contrast remain unproven.
- **Profile:** the `rowser` binary selects the Rowser profile by default (46/47 tools); the
  legacy `browse`/`ephemeral-browse` aliases select the legacy profile (35/36). The profile can
  be overridden with `--profile rowser|legacy`, `ROWSER_PROFILE` (fallback
  `OPENCODE_BROWSER_PROFILE`) or the boolean `OPENCODE_BROWSER_ROWSER_TOOLS`/`ROWSER_TOOLS`.
  Counts are per profile and do not change with a switch.

## 2. Perception, network and data

- **OOPIF:** main session outside the main AX tree (measured limitation); same-origin iframe
  reachable via snapshot/aria, not covered in AX.
- **P95 under contention:** M3 is still open. A dedicated isolated run on the merged tree
  `9f14af6` (2026-12-16; shared host loadavg 21–32, cgroup 8 CPU/8 GB, `chrome_processes` 0
  before/after) measured **debug-build p95 741 / 674 / 868 ms** (p50 600 / 583 / 619): all
  three pass the debug budget (<1000 ms) but **none is below the 500 ms §12 budget**, which is
  defined for an optimized (O2) build and was not re-measured. Historical release attempts
  remain 518.75 ms FAIL / 481 ms PASS (loadavg ~30; O2 baseline 375 ms, debug 613 ms). A perf
  number is only valid with the environment named; no 500 ms pass is claimed pending an O2
  run on an idle host ([`V1-BACKLOG.md`](V1-BACKLOG.md) §1).
- **Egress:** local evidence via tool (loopback/127.0.0.2, local STUN); public egress,
  public STUN and formal DNS leak **not measured**. WebRTC does not follow the HTTP proxy.
  A TLS page via authenticated CONNECT does not load without an insecure flag (stub cert).
  Evidence: [`research/EGRESS-MEASUREMENTS.md`](research/EGRESS-MEASUREMENTS.md).
- **Imprint:** IndexedDB only explicit `PartialCapture` (real IDB not captured);
  profile-copy crate-only not wired ([`research/IMPRINT-PROFILE-COPY.md`](research/IMPRINT-PROFILE-COPY.md));
  key only via env (no KMS/rotation). The plaintext × ciphertext cap (A1) and the envelope
  metadata authentication (B1) are fixed (2026-12-16); the limits above remain.
- **Tokenizer:** tokens median measured with provisional target `o200k`; `chars/4` errs
  42.88% on AX — LA-P1-03 (real tokenizer of the target model) open
  ([`research/PERCEPTION-TOKENS.md`](research/PERCEPTION-TOKENS.md)). A 2026-12-16 release-profile re-measure (`--release`, `opt-level="z"`, loadavg 28–38, budget 500 ms) gave **FAIL 586.7 ms / FAIL 610.3 ms / PASS 491.0 ms** — only 1/3 under the budget, so no repeatable pass is claimed; an idle-host O2 run is still due.

## 3. Secrets, auth and humans in the loop

- **Replay durability:** TOTP/OTP/recovery single-use is durable only when the opt-in replay
  envs are configured (`OPENCODE_BROWSER_TOTP_REPLAY_PATH` / `OPENCODE_BROWSER_OTP_REPLAY_PATH`);
  without them it is in-process (B3), and a code evicted from a full cache can be accepted
  again. Do not promise single-use across restarts by default. FIFO eviction and the lack of a
  cross-process lock are documented limits.
- **Auth P1 residues:** real `FactorBackend` (relay tool invocation + driver evidence) and
  `human_control` action `apply` are delivered, and the automatic P1 path is now **exercised
  end to end with the Rowser profile ON** (2026-12-16, `factor_p1_e2e.rs`: real registry,
  `vault_totp`/`fill_secret`/`apply`, closed boolean evidence ≥2, replay rejected, no
  ref/seed/code in output/audit/journal); the flag-OFF child remains `handoff`. OTP IMAP
  **TLS 993 transport is delivered** (`TlsImapTransport`, verification always on, no insecure
  flag, no plaintext fallback); the **real mailbox is still a human `handoff`**, the OTP relay
  wiring is not done and the webhook has no provider signature; client UI for coalesced
  events/cursor is spec. See backlog §2 and [`OTP.md`](OTP.md).
- **OpenBao:** opt-in resolver proved in fake loopback; no real OpenBao/TLS measured;
  no env/plaintext fallback (fail-closed).
- **B10:** a revealed password (`type=text`) is never captured until masked; pixels are not
  redacted — the protection is **not capturing**. Applies to snapshot/eval/SoM/stream/HAR.
- **`execute`:** P0-R3 guard with documented qualification; `evaluate` refused on a tab
  with a secret registry, but it is not a general sandbox.
- **Captcha/2FA:** the agent never solves; passkey/security-key/SMS/push are `HumanRelay`
  on the human device (passkey on remote Chromium has recorded partial support).
  No bypass, solver or resolution service; challenge frames only in memory.

## 4. Release, CI and operation

- **CI/release:** A2 is fixed (workflows `-p rowser`, `release.yml` dispatch dry run,
  `@ephemeral/rowser`, per-target size script) and locally validated; F12 also added
  `build:ui` in order to `ci.yml`/`release.yml`/`perf.yml` in tree. The workflows are **not
  published to GitHub** because the current `gh` token lacks the `workflow` scope
  (`gist, read:org, repo`), so no GitHub Actions run was executed and the binary-size baseline
  is empty until a real CI run seeds it (B5). `release:check` asserts the UI shell budget
  (F15 local build **23,138 B** raw measured vs proposed ≤256 KiB ceiling, OP-3 unsigned;
  index **8,126 B** with **66 B** headroom; F13 gate baseline **18,348 B** / index
  **8,051 B** / 141 B headroom is historical; F12 was 18,400 B / 8,163 B / 29 B), version,
  no source maps/pairing and referenced assets. The last measured full gate is **F16 @
  `dc84157` (2026-12-18)**: F 0 / G1 0 / DOC 0 / G2 fallback 0 / `verify_docs` 0 / gscan 0;
  G2 **1483 passed / 0 failed / 2 ignored** (139 result lines); debug build 0; isolated
  `check_adapters_local.py` 0; fallback relay UI tests 13/13; counts 35/36 OFF and 46/47 ON;
  protocol v3. F16 TS: typecheck/build/build:ui/release:check/release:prep/mobile-validate/
  folder-shape/node/bash-n/python-syntax/smoke self-test (35/35)/security-docs 0; manifest
  tests 13/13; full `bun test ./test` **262 pass / 8 fail** pre-existing (7 `publish-cws`
  need missing `jq`; 1 `file-size` ceiling test reflects 10 existing Rust errors);
  `file-size.sh` 10 pre-existing errors / 22 warnings; `bun install` not rerun (lock/deps
  unchanged). Previous gates (historical): F13 @ `83fea04` (2026-12-17) 1460/0/2 (138
  result lines); @ `a0ed51e` (2026-12-17) 1449/0/2; @ `9f14af6` (2026-12-16) 1439/0/2,
  DOC 0 (14 real warnings). **F15 local verification (historical, 2026-12-18, @ `0ed147d`,
  not a full isolated F/G1/DOC gate and not operator acceptance):** G2 full **1460 passed /
  0 failed / 2 ignored** (138 result lines); `typecheck`/`build:ui`/`release:check`/
  `folder-shape` ok and UI tests **44/44**; local stress PASS (smoke 344/344; ramp 303,380
  req 0 errors; ws-burst 100/100; soak 3,000/3,000, 0 errors, p99 2.044 ms, RSS flat,
  zombies_after 0); local E2E 24 PASS / 3 FAIL with only pre-existing external zombie
  assertions failing (functional Part 1 14/14 + Part 2 10/10 PASS).
- **Public Railway static link (2026-12-17, Mode B; still old shell):** temporary
  operator-authorized `/ui/` link on the existing `opencode-thin-api` service (deployment
  `54bac4f9-e7b1-484d-9669-3636c76dd783` SUCCESS, 0 new services/volumes); it still serves
  the previous P0 shell (index 8,051 B) — the F15 local UI overhaul (index 8,126 B / total
  23,138 B) is **not deployed** and no new deploy/push occurred; **not** PWA (no
  manifest/SW/icons) and not data-bearing UI. The edge requires `Cache-Control:
  no-transform` because Railway Hikari otherwise gzips, weakens the ETag and adds `Vary` —
  a documented deviation from the local exact `no-cache`/`immutable` strings (public
  `smoke_ui.py --url` reports 438/469 for that suffix plus the existing `/` panel route).
  Controlled public stress (cap ≤16 workers): 7,548 req, 0 errors, RPS 142.8/467/652/625,
  p99 25.92/28.62/58.30/94.63 ms, CPU ≤0.006, mem ~0.065 GB, `/health` 200, service
  SUCCESS. APK deferred to an isolated research session.
- **Daemon/doctor:** `rowser doctor [--json]` is implemented read-only (it never starts,
  stops or switches the relay) and the deploy artifacts exist under `deploy/`. Switching the
  live relay `:19988` to Rowser, installing the unit and pairing/2FA remain operator gates.
  Pinned managed runtime and signing are still plan.
- **Operation of this host (measured 2026-12-16/17, may change):** `/root` was relieved from
  95% (271 MB free) to 55–56% (~2.0–2.1 GB free) by moving preserved caches/artifacts off
  `/root` (sha256 manifests + symlinks; nothing deleted); 40 backup tarballs (36 hourly + 4
  predeploy) are preserved outside the repo. Railway read-only: `opencode-data` volume API
  4689.3/5000 MB = **93.8%** vs local `df /root` **56%** (platform metric lagging/high-water;
  local df is current truth), `opencode` service 1 h memory max **8.00/8 GB**, cost
  **$16.38 current / $40.43 estimated > hard 30** (soft 15 exceeded) = operator financial
  decision; Railway is kept for now. OpenCode DB has ~165–167 MB recoverable by `VACUUM`
  (operator window with a backup+restore round first); receiver backup retention not
  converged. Detail and plan in backlog §4 — these are operational risks of the development
  environment, **not** claims about the product on another host.
- **Supply chain:** prebuilt CEF without verified signature; `Cargo.lock` without `cxx`
  (standalone bridge outside the workspace); new dependencies require trigger+bench/ADR.

## 5. What NOT to trust (anti-claim summary)

`//content` at runtime · a CEF production engine or browser parity of `ContentEngine` (the
2026-12-16 CEF runtime spike is a spike; AX unsupported) ·
>100 Raptors/host · 64 slots / 0 Flares / 65% as metrics · product/data UI (only a static
preview shell at `/ui/` exists: no live data, wired actions or token; the F15 local visual
overhaul is static-only and not deployed, and Railway still serves the old 8,051 B shell) ·
browser-context pool via extension · WebRTC in Flare · single-use across restarts without the
replay envs · binary size from another target · shared-host perf numbers as a production
promise · the green final gate as formal acceptance or GA (it is measured @ `dc84157`, F16; F13 @ `83fea04` and F15 local @ `0ed147d` are historical; acceptance is the operator's) · public PWA/data UI or no-transform-free local cache-header parity on the Railway edge.
