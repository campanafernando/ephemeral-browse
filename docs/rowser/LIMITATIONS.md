# Rowser — known limitations and risks

> **Pilot 0.0.1**, in evolution and to be tested; pilot ≠ GA, formal acceptance =
> operator. This doc gathers measured limits — do not promise beyond this in copy/UI/release.
> Backlog with severity/owner/plan in [`V1-BACKLOG.md`](V1-BACKLOG.md); guarantees in
> [`SECURITY.md`](SECURITY.md); capacity and trust numbers in
> [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md). §12-6 remains **open**.

## 1. Engine and platform

- **No `//content`:** the product uses headless Chromium process-per-Raptor via
  CDP/extension (protocol v3) and Firefox via BiDi (beta). `//content`/CEF is gated phase 6
  (§12-6 **not closed**: CEF recommended ≠ passed over and no runtime executed; `cxx` bridge
  only standalone hello-world; `ContentEngine` with **contract** parity over a host double, no
  real CEF/Chromium host). Evidence: [`research/P6-ENGINE.md`](research/P6-ENGINE.md),
  [`research/ENGINE-EVAL.md`](research/ENGINE-EVAL.md). See C9 in
  [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) §8.4.
- **Limited capacity per host:** practical ceiling measured by the pid cgroup (~6;
  safe 4 per wave) and PSS/Raptor ~231–245 MB p50. By memory 22–81 would fit depending on
  budget; **>100 Raptors/host not demonstrated**. No idle-slots endpoint (C12: "64 slots" is
  illustrative).
- **No UI:** [`V1-UI-UX.md`](V1-UI-UX.md)/prototype are spec/wireframe over real primitives;
  hostname/auth/tenancy (C13), Vault/Metrics on desktop, C3 banner and UX-03 policy are open
  operator decisions. C11/C12/C15 counters (Flares, slots, progress/time) have **no**
  telemetry today — do not draw them as real metrics.
- **Profile:** the `rowser` binary selects the Rowser profile by default (46/47 tools); the
  legacy `browse`/`ephemeral-browse` aliases select the legacy profile (35/36). The profile can
  be overridden with `--profile rowser|legacy`, `ROWSER_PROFILE` (fallback
  `OPENCODE_BROWSER_PROFILE`) or the boolean `OPENCODE_BROWSER_ROWSER_TOOLS`/`ROWSER_TOOLS`.
  Counts are per profile and do not change with a switch.

## 2. Perception, network and data

- **OOPIF:** main session outside the main AX tree (measured limitation); same-origin iframe
  reachable via snapshot/aria, not covered in AX.
- **P95 under contention:** AX e2e 5k oscillated around the 500 ms budget on a
  shared host (M3: 518.75 ms FAIL in one attempt, 481 ms PASS in another); a perf number
  is only valid at the isolated gate, with the environment named. Not re-measured since.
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
  ([`research/PERCEPTION-TOKENS.md`](research/PERCEPTION-TOKENS.md)).

## 3. Secrets, auth and humans in the loop

- **Replay durability:** TOTP/OTP/recovery single-use is durable only when the opt-in replay
  envs are configured (`OPENCODE_BROWSER_TOTP_REPLAY_PATH` / `OPENCODE_BROWSER_OTP_REPLAY_PATH`);
  without them it is in-process (B3), and a code evicted from a full cache can be accepted
  again. Do not promise single-use across restarts by default. FIFO eviction and the lack of a
  cross-process lock are documented limits.
- **Auth P1 residues:** real `FactorBackend` (relay tool invocation + driver evidence) and
  `human_control` action `apply` are delivered, but the automatic path with the flag ON was
  not exercised end to end; real `OtpResolver` (IMAP TLS/webhook; real mailbox = `handoff`)
  remains open; client UI for coalesced events/cursor is spec. See backlog §2.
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
  `@ephemeral/rowser`, per-target size script) and locally validated; no GitHub Actions run
  was executed and the binary-size baseline is empty until a real CI run seeds it (B5). The
  last measured full gate is Phase 7 @ `7e2767c` (1347/0/2); **a new final gate is pending**
  for the current tree.
- **Daemon/doctor:** `rowser doctor [--json]` is implemented read-only (it never starts,
  stops or switches the relay) and the deploy artifacts exist under `deploy/`. Switching the
  live relay `:19988` to Rowser, installing the unit and pairing/2FA remain operator gates.
  Pinned managed runtime and signing are still plan.
- **Operation of this host (measured 2026-12-16, may change):** `/root` volume at ~93%,
  estimated Railway cost above the hard limit in the period, OpenCode DB with internal free pages,
  receiver backup retention not converged. Detail and plan in backlog §4 — these are
  operational risks of the development environment, **not** claims about the product on
  another host.
- **Supply chain:** prebuilt CEF without verified signature; `Cargo.lock` without `cxx`
  (standalone bridge outside the workspace); new dependencies require trigger+bench/ADR.

## 5. What NOT to trust (anti-claim summary)

`//content` at runtime · CEF executed · browser parity of `ContentEngine` ·
>100 Raptors/host · 64 slots / 0 Flares / 65% as metrics · existing mobile/web UI ·
browser-context pool via extension · WebRTC in Flare · single-use across restarts without the
replay envs · binary size from another target · shared-host perf numbers as a production
promise · a green final gate for the current tree (the last one was @ `7e2767c`).
