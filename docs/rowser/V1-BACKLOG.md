# Rowser backlog (findings + open decisions)

> Current as of 2026-12-16 (Phase 8/9 continuation). Pilot 0.0.1; formal acceptance =
> operator; §12-6 not closed. Items delivered by the continuation lanes are marked
> **FIXED** with the measured evidence; everything unmarked is still a gate or an operator
> decision. Canonical index: [`README.md`](README.md); limits: [`LIMITATIONS.md`](LIMITATIONS.md);
> launch gates: [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md).

## 1. Stress findings (A1/A2/M1–M3/B1–B5)

| ID | Sev. | Finding | Suggested owner | Plan |
|---|---|---|---|---|
| A1 | **High** | Inconsistent imprint cap at the boundary: plaintext up to `MAX_IMPRINT_BYTES` encrypts, but ciphertext (+16 B tag) is rejected by `validate` — unusable envelope in `(MAX-16, MAX]`. Evidence: new test `p7_imprint_stress.rs`. | `rowser-imprint` | **FIXED (2026-12-16, `p8-imprint-fixes`):** `MAX_IMPRINT_PLAINTEXT_BYTES = MAX_IMPRINT_BYTES - IMPRINT_AEAD_TAG_BYTES`; encrypt refuses above it and re-checks the ciphertext cap; boundary test `MAX-16` ok / above fail-closed. |
| A2 | **High** (CI/release) | Stale workflows after rename: `ci.yml`/`perf.yml` use `-p browse` (real package is `rowser`); scripts point to nonexistent `release.yml` and npm `@opencode/browse` vs `@ephemeral/rowser`. Pilot 0.0.1 with no functional pipeline in this tree. | CI/GitHub/installer | **FIXED (2026-12-16, `p8-ci-release`):** workflows use `-p rowser`/`rowser`; `release.yml` exists as a `workflow_dispatch` dry run; npm identity `@ephemeral/rowser(-<target>)`; per-target `scripts/binary-size.ts`. Locally validated (YAML parse, typecheck, `bun run release:check`, package dry run); **no GitHub Actions run executed** yet. |
| M1 | Medium | Host content does not close on malformed frame/wrong id (`content_host.rs` reads line without cap; wrong parse/id does not call `close_with`). Host is trusted local (not a sandbox): impact = robustness/DoS by a broken host. | `rowser-engine` | **FIXED (2026-12-16, `p8-engine-host`):** capped line reader (`MAX_FRAME_BYTES` 8 MiB) and fail-closed `close_with`/`start_kill` on over-cap, unparseable JSON, wrong id and wrong shape; 4 breach tests. |
| M2 | Medium | Unbounded channels outside the CDP path: `browse-script` host, WS handshake writer, `browse-bidi` capture/transport (RA-STREAM-05 residual). The CDP path is already bounded. | owning crates | **FIXED (2026-12-16, `p8-bounds-channels`):** `channel(256)` for the four paths with backpressure or typed drop counters (`dropped_outbound`, capture drops); no new unbounded channel; CDP path untouched. |
| M3 | Medium | AX e2e p95 (5k, Chrome) at the edge of the 500 ms budget under shared host: attempt 1 FAIL (518.75 ms, loadavg ~30), attempt 2 PASS (481 ms). Parser/prune with no regression (p95 CPU 5.20 ms). | perf/final gate | **OPEN:** re-run at the **isolated** final gate (no other Chrome lane); if it fails idle, profile relay/Chrome serialization and review budget/ADR. Record attempts (do not hide). |
| B1 | Low | Imprint envelope metadata (`origins`/`entries`/`name`/`created_at`) outside the AEAD; `decrypt_snapshot` only compares `capture`. | `rowser-imprint` | **FIXED (2026-12-16, `p8-imprint-fixes`):** optional `metadata_sha256` folded into the effective AAD plus snapshot cross-check of origins/entries/capture; tamper and legacy-envelope tests. |
| B2 | Low | `StreamServer::shutdown` aborts accept/hubs, but accepted connections (`tokio::spawn` detached) are not tracked — an open WS can survive shutdown. | `rowser-stream` | **FIXED (2026-12-16, `p8-stream-shutdown`):** `JoinSet` tracks connections; shutdown closes them with 1001, drains under a 2 s grace and aborts the rest; shutdown test with an open pre-auth and an authed connection. |
| B3 | Low | In-memory FIFO single-use TOTP/OTP replay (lost on restart; evicted code accepted again — confirmed in test); `find_step` returns early (timing leaks the step position). | `rowser-vault` | **FIXED with limits (2026-12-16, `p8-auth-p1`):** durable metadata-only `ReplayStore` in `rowser-vault`, opt-in via `OPENCODE_BROWSER_TOTP_REPLAY_PATH` / `OPENCODE_BROWSER_OTP_REPLAY_PATH` (no env = memory, rollback); `find_step` scans the whole skew window. The relay providers still use the in-memory cache unless the envs are configured. |
| B4 | Low | `deny(unsafe_code)` missing in `rowser-stream`/`rowser-flare`; pre-existing `unsafe` outside `rowser-ffi` (mostly with `// SAFETY:`, at least one without an explicit marker). 0 new `unsafe` in Phase 7. | rowser crates | **FIXED (2026-12-16):** `#![deny(unsafe_code)]` in `rowser-stream` and `rowser-flare` (`p8-stream-shutdown`) and the missing `// SAFETY:` marker in `browse-relay/src/host.rs` (`p8-bounds-channels`); no new `unsafe`. |
| B5 | Low | Measured host release binary 10,120,656 B (default target) vs historical 9.15 MB glibc/zigbuild — different targets, **not** proof of regression. | release (after A2) | **FIXED as tooling (2026-12-16, `p8-ci-release`):** `scripts/binary-size.ts` compares only the same target (`--strict`, `--update`, `--summary`); CI measures `linux-x64`; the baseline file starts empty and is seeded from a real CI run. No like-for-like size claim yet. |

## 2. P1/P2 residuals — auth/captcha (from `p7-auth-captcha-handoff`)

| Priority | Item | Plan/verification |
|---|---|---|
| P1 | Real execution of `FactorBackend` in the automatic flow (call `vault_totp`/`fill_secret`/OTP via `ToolContext` + real page evidence) | **FIXED with limits (2026-12-16, `p8-auth-p1`):** `RelayToolInvoker` runs the real tool through `delegate_tool` with all guards, `DriverEvidenceSource` reads closed boolean evidence from the real driver, and `human_control` action `apply` advances the flow. Residues: the automatic path with the flag ON was not exercised end to end (seam-tested; flag-OFF handoff e2e), quota pre-check is "registry reachable", capability pre-check is "resolver present", OTP still hands off. |
| P1 | Durable replay across restarts (TOTP/recovery/OTP) | **PARTIAL (2026-12-16, `p8-auth-p1`):** durable metadata-only store exists in `rowser-vault` and is opt-in by env (`OPENCODE_BROWSER_TOTP_REPLAY_PATH` / `OPENCODE_BROWSER_OTP_REPLAY_PATH`); the relay providers still use the in-memory cache unless configured. FIFO eviction can re-allow an old code; no cross-process lock. |
| P1 | Real `OtpResolverProvider` (IMAP TLS 993 / signed webhook) | No TLS in workspace; real mailbox = `handoff` (P5-07 remains parked). |
| P1 | Client UI: `getCoalescedEvents()`, rendered optimistic cursor, per-Raptor/panel OOB queue | Wire accepts `coalesced`; `OptimisticCursor` is visual-only with no dispatch. The UI itself is spec ([`V1-UI-UX.md`](V1-UI-UX.md)). |
| P1 | Journal v2→v1 downgrade with active flow discards entry metadata in the old binary | No secret loss (metadata only); documented. |
| P2 | WebP/PNG/WebRTC/rayon/new codec | Only with bench/ADR (WebRTC only ADR-2 trigger). |

## 3. Installer/packaging (plan only — [`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md))

| Priority | Item | Owner/gate |
|---|---|---|
| P0 | Read-only `rowser doctor` (version/paths/relay probe/extension/`--json`, zero writes, no browser launch) | **FIXED (2026-12-16, `p9-daemon-doctor`):** implemented in `browse/src/doctor.rs` with deterministic JSON, exit codes, warns/gates and no writes; deploy artifacts in `deploy/` and a second-instance smoke (`scripts/rowse-doctor-smoke.sh`). Live relay switch remains an operator gate. |
| P0 | Runtime spec/order under `paths.data` + per-target size baseline **in CI** | **PARTIAL (2026-12-16):** `scripts/binary-size.ts` + CI measurement exist (A2 fixed); the baseline file is empty until a real CI run seeds it with `--update`. |
| P0 | Close/document BiDi unbounded residual | = M2, **FIXED** (bounded capture/transport). |
| P1 | Pinned CfT runtime on demand (SHA-256 verified at implementation); manifest/artifact signing decision; own release channel or upstream confirmation | Installer plan gates Q3/Q4/Q5. |
| P2 | CEF runtime spike; Native Messaging if the gate triggers; rewire `trait Engine` to the relay with conformance | §12-6/triggers; ADR+bench. |

## 4. Operation (Railway/OpenCode — monitor 2026-12-16)

| Sev. | Item | Plan (safe order) |
|---|---|---|
| Critical-op | `opencode-data` volume 93% (4649/5000 MB), backup burst ~110 MB/h before the move | Alert ≥85% on volume; prune only via the infra guarded script (dry-run + snapshot, outside the burst); check move loop. Operator gate. |
| High-op | `opencode` memory pinned at the ceiling (95.8% 1h snapshot; no OOM proven in log) | Correlate drops with restart events in an operator window; investigate subprocesses per session. |
| High-op | Estimated cost USD 37.54 > hard 30 (soft 15 almost reached, day 7/31; memory 85%) | Operator financial decision: raise limit, sleep serverless bridges or reduce allocated memory. |
| Medium-op | OpenCode DB 36.5% free pages (~165 MB; recoverable `VACUUM`) | Fresh consistent backup → test restore → no-lane window → `VACUUM` (never at peak). |
| Medium-op | Deployed receiver retention 2500 vs target 48 | Verify intact file on Drive (read-only) → dry-run → reduce; never copy a value between services (opposite semantics). |
| Medium-op | Operational blindness: post-boot stdout missing (opencode/browser/thin-api); Railway healthcheck missing in 6/10 | Robust endpoint + alarm before enabling healthcheck (R5), one service at a time. |
| Medium-op | `mirror-forwarder`: spawn per connection + unbounded CDP channel (code; no current symptom) | Suggested diff in the lane report (semaphore 32 + `channel(256)` try_send) with crate tests before deploy. |
| Low-op | Panel: `LoginLimiter`/`SessionRevocationStore` caches without proactive purge | Suggested diff in the report (opportunistic pop / retain of expired) + `pytest bridge/tests`. |
| Low-op | Inert automations (4 paused/done) + noisy 1m watchdog (1717 runs) | Removal/evaluation via official UI by the operator (no official API in this version); note recreation before removing. `openbao-volume` 108 MB: read-only `ls` + rotation+HUP in a window, no redeploy without planned unseal. |

## 5. Operator / open decisions (not presumed)

| Item | State | Decision needed |
|---|---|---|
| D2 visibility | Applied assumption: `rowser` private (history sanitized 2026-12-16: single root commit, no PII), `rowser-mcp` public; brand repo `ephemeral` not created | Open `ephemeral-co/rowser`? Create brand repo? |
| D3 license | Assumption: existing MIT kept; **Apache-2.0 not invented** | Open-core (Apache-2.0 engine/protocols) vs full MIT. |
| D5 archive | Assumption: private README tombstone, `archived=false` | Archive `ephemeral-opencode`/`EPHEMERAL` after the structure ends? |
| D6 private destination | Assumption: kept at `campanafernando/` | Transfer to `ephemeral-co` or keep personal? |
| D7 branches | Selective push; other local heads bundle-only | Formal human review of G-scan fixtures; push more heads? |
| D8 default branch | `rowser-mcp`=`dev`, `rowser`=`main` | Change `rowser-mcp` default? |
| GitHub `totp_secret` in the vault | Contains an already-consumed recovery code (no value in this doc) | Replace with the real base32 setup key or clear; passkey on remote Chromium = partial support → record as `HumanRelay`. |
| UX-03 (high impact) | Policy is an operator decision | Closed enum per Hunt/Pack vs origin+action allowlist. |
| P0-R1 / P0-R2 | Parked (PR/merge; org/visibility/license) | Operator gates pre-GA. |
| P5-08 `proxyRef` | Fail-closed kept | Proxy capability mint implementation decision. |
| Telemetry C11/C12/C15 | No endpoint today (0 Flares / 64 slots / 65% / 0m42s are illustrative) | Become real metadata-only telemetry or leave the copy. |
| C3 redirect | "redirect all tabs" banner with no decision | Exists in V1 or retired? |
| Hostname/auth/tenancy (C13) | `my.ephemeral.co` is a concept; UI/auth/tenancy nonexistent | Final hostname, auth/tenancy model, Vault/Metrics in desktop v1? |
| LA-P1-03 | Real tokenizer of the target model pending (`o200k` provisional; `chars/4` errs 42.88% on AX) | Measure with the target tokenizer when available. |
| PF-P0-02 | `dhat` blocked (outside the offline cache) | dhat as dev-dep when the owning lane allows + network. |
| §12-6 (gaps) | Triggers 1/2/3 without complete evidence; CEF with no runtime; no real host; >100/host not demonstrated | Controlled egress to attribute 40.1%; host with no pid cap; CEF runtime spike + real C++ host; staffing evidence ≥2 quarters. |
| Swarm symbol vector | Only JPEG presentation raster (crop+scale derivatives) | Brand owner to provide vector/high-resolution standalone for print/large. |
| Installer Q1–Q8 | Version/channel/pinned runtime/signing/`doctor`/Native Messaging/Raptor browsers | Approve minimum P0 scope (Q1/Q2/Q6) before P1. |

Links: [`V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md) · [`LIMITATIONS.md`](LIMITATIONS.md) ·
[`LAUNCH-CHECKLIST.md`](LAUNCH-CHECKLIST.md) · [`ROADMAP.md`](ROADMAP.md) ·
[`P6-ENGINE.md`](research/P6-ENGINE.md) · [`SECURITY.md`](SECURITY.md)
