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
  Handoff/Hunts/Vault/Settings hash routes with disabled `Example only — static, not live`
  previews, fictional `vault://browser/example/*` refs, `[hidden: N characters]`
  placeholder, no live data, no wired actions, no bearer/token in page, no cookies/storage/
  service worker, no fake metrics, no remote/mobile UI. The **product/data UI is not
  implemented**; [`V1-UI-UX.md`](V1-UI-UX.md)/prototype remain spec/wireframe over real
  primitives, and hostname/auth/tenancy (C13), data access without Bearer in page
  (Q2/OP-5), out-of-band token delivery (OP-6), Vault/Metrics on desktop, C3 banner, UX-03
  high-impact policy, OP-3 stack/budget sign-off, OP-4 brand vector and OP-10 copy/nav/
  i18n/screenshot policy are open operator decisions. C11/C12/C15 counters (Flares, slots,
  progress/time) have **no** telemetry today — do not draw them as real metrics. Evidence:
  [`research/FRONTEND-P0-STATIC-SHELL.md`](research/FRONTEND-P0-STATIC-SHELL.md).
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
  is empty until a real CI run seeds it (B5). F12 `release:check` asserts the UI shell budget
  (18,400 B raw measured vs proposed ≤256 KiB ceiling, OP-3 unsigned; index 8,163 B with 29 B
  headroom), version, no source maps/pairing and referenced assets. The last measured full
  gate is **@ `a0ed51e` (2026-12-17)**: F 0 / G1 0 / G2 EXIT 0 **1449 passed / 0 failed /
  2 ignored** (137 result lines; +10 vs 1439); DOC 0 (14 pre-existing real warnings, 0 new);
  counts 35/36 OFF and 46/47 ON; protocol v3. Previous gate @ `9f14af6` (2026-12-16):
  1439 passed / 0 failed / 2 ignored, DOC 0 (14 real warnings). `bun test ./test` has 8
  pre-existing failures (7 `publish-cws` tests need missing `jq`; 1 `file-size` ceiling test
  reflects 10 existing Rust errors); `scripts/folder-shape.sh` reports 0 errors.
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
preview shell at `/ui/` exists: no live data, wired actions or token) ·
browser-context pool via extension · WebRTC in Flare · single-use across restarts without the
replay envs · binary size from another target · shared-host perf numbers as a production
promise · the green final gate as formal acceptance or GA (it is measured @ `a0ed51e`; acceptance is the operator's).
