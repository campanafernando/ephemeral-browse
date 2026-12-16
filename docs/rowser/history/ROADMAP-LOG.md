# Roadmap log

Dated update and measured-state blocks extracted from [`../ROADMAP.md`](../ROADMAP.md) when the
roadmap was made canonical (2026-12-16). They are kept in order, as written; later blocks
supersede earlier ones. **Current truth is in [`../ROADMAP.md`](../ROADMAP.md), not here.**

> **Current integration (2026-12-15):** branch `rowser-integration` @ `803902f` (Phase 3 code +
> p4-relay; docs consolidated on the branch; local commits, no push). Real E2Es green
> (`rowse_e2e`, `rowse_act_e2e`, `ax_e2e`, `ax_roundtrip`, `som`, `stream_b10`,
> `protocol_send_gate`, `human_control`, `token_budget`, `imprint_*`); Rowser flag OFF preserves
> 35 MCP tools/36 registered and protocol v3. Details and limits in [`PERCEPTION.md`](../PERCEPTION.md),
> [`INTEGRATION.md`](../INTEGRATION.md) and [`FLARE-AUDIT-TUNNEL.md`](../FLARE-AUDIT-TUNNEL.md) §8.
> Historical snapshots below (§1, dated notes) are preserved without rewriting.

> **Dated update 2026-12-15 (final Phase 1 state @ `3cc43c1`):** **P0-R3 and
> P0-R4 (core) done**; **P1-06/07/08/09/10/11/12/13 done** behind flag (with the
> honest reservations of the table); **P3-07 (`act`) done**; **P2-04/P2-06 done**;
> **P5-02/04/05 done** (+ `vault_totp`); **`rowser-stream` merged @ `3cc43c1`** with
> `human_control` behind flag; RA-STREAM-01/02/03/04/06 applied (`f4312f1`) and
> P6-01 baseline (`e87932d`). **Still open (do not declare closed):** P0-R1
> (PR/main) and P0-R2 (org) — operator gates; 1 h soak; public egress/WebRTC/DNS;
> real IndexedDB; formal P6-01 corpus; remaining RA-STYLE/RA-PERF/RA-ENG. Backlog
> §3–§9 and §1 are preserved as history; the current state is this note + the table.

> **Gap-wave update 2026-12-15 (@ `4269f50`, supersedes the items cited above):**
> soak **300 s measured** (39,538 hunts/316,304 tasks, RSS 5544→5732 kB +188 kB slope
> 0.63 kB/s, fds 10→10, threads 6→6, zombies 0, permits 0; 30 s baseline; manual 1 h
> `SOAK_FULL=1` still **not run**); **100 browser-context create/dispose**
> `browser_context_lifecycle` (`ace2d10`, browser-level directly in the Raptor; relay/extension
> still without `createBrowserContext` — [`CDP-LIMITS.md`](../research/CDP-LIMITS.md); process-per-Raptor
> remains); **kill+supervisor in a single test** `hunt_kill_supervisor` (`dd41727`+merge
> `43f62ba`); **egress/bypass/WebRTC via tool** measured ([`EGRESS-MEASUREMENTS.md`](../research/EGRESS-MEASUREMENTS.md),
> `4287ddc`) with **407 authenticated via tool NOT supported** (superseded by the final2 note below); RA-STREAM-05 **partial** and
> RA-STREAM-07 **applied** (`1f7f178`). Still open: manual 1 h soak; 407 via tool
> (Fetch/`proxyRef` — operator decision/acceptance or P1-03/P5-08); public egress/DNS leak
> formal; P0-R1/P0-R2/P6-03 (operator gates). **Do not declare the phase closed** if
> 407 via tool/1 h are required as written in §12 (see §12).

> **Research 5–6 consolidated 2026-12-15 (`research2-docs` @ `6610597`):**
> [`RUST-PERF-LOWLEVEL.md`](../research/RUST-PERF-LOWLEVEL.md) and [`RUST-LLM-AGENTS.md`](../research/RUST-LLM-AGENTS.md)
> (synthesis in [`RESEARCH-SYNTHESIS.md`](../research/RESEARCH-SYNTHESIS.md) §1A; `PF-*` backlog §6 and
> `LA-*` §7 in [`RESEARCH-ACTIONS.md`](../research/RESEARCH-ACTIONS.md)). **Nothing of PF-*/LA-* applied**
> and no Phase 1 gate (§12/test7) changed: PF-P0/PF-P1 (baseline/dhat/copies/opt-level/
> allocator measured) and LA-P0/LA-P1 (`outputSchema`, tool error≠protocol, target-model tokenizer,
> S7 conformance, `rmcp`/`rust-mcp-sdk` spikes) remain pending in the measurement queue.

> **Final2 update @ `eee9661` (2026-12-15; supersedes the 407/soak/LA-P0 above):**
> integration with `p1-proxy-auth` (`cab3b7c`/`a373bc7`) and `la-p0` (`c00ac0f`/`eee9661`),
> plus research2 (`d431b99`). **407 authenticated via CLOSED tool** (HTTP+CONNECT,
> [`EGRESS-MEASUREMENTS.md`](../research/EGRESS-MEASUREMENTS.md); limits TLS cert/capability-mint/SOCKS).
> **LA-P0 applied** (`outputSchema` of the 3 tools + real `tools/list` conformance);
> counts OFF 35/36 and ON 46/47 now **MEASURED** via MCP stdio `tools/list` `--tools all`
> (Labs `pdf` off/on) — not just derived; the `plain` surface of OpenCode has fewer (note
> where cited). **Pending:** 1 h soak (in background `p1-soak-ext-3600s.log`; 300 s already
> measured stable), public egress/formal DNS leak + operator acceptance of the local
> evidence, operator gates P0-R1/P0-R2/P6-03; LA-P0-03/LA-P1/PF-* (research, §12/§3).

> **Phase 1 close @ `9bef366` (2026-12-15; supersedes soak/test8/§12 above):**
> **1 h soak CLOSED/measured** (`p1-soak-ext-3600s.log`: requested=3600s
> elapsed=3600.16957s hunts=485524 tasks=3884192 factory_calls_delta=3884192
> rss_kb 5500->5108 delta -392 slope -0.1 kB/s allowed +8192 fds 10->10
> threads 6->6 zombie_children 0->0; test result 7 passed 0 failed finished
> 3601.68s; EXIT:0); final workspace gate **EXIT 0, 1094 passed/0 failed/2 ignored**
> (`int-workspace-test8.log`/`phase1-final-tests.log`); fmt/clippy 0; LA-P0 applied
> (`c00ac0f`/`eee9661`). **§12 Phase 1 criteria measured and met technically**
> (detail/reservations in §12): 2 isolated Raptors per process, egress/bypass/WebRTC via
> tool + 407 HTTP+CONNECT, 100 browser-contexts browser-level, kill+supervisor in a single
> test, Hunt8 fake ~0.9–1.2 ms (<50 ms), `spawn_raptor`/`hunt` registered, zero secret
> in log (telemetry/P0-R3/LA-P0). **Reservations for formal operator acceptance:** public
> egress/public STUN/formal DNS leak not measured (local evidence via tool); HTTPS
> CONNECT authenticated with proven tunnel but TLS page does not load without an insecure flag
> (self-signed cert); capability-mint fails closed on `proxyRef`; SOCKS5/Digest/NTLM auth
> not measured; 100 contexts browser-level ≠ process-per-Raptor (relay/extension without
> `createBrowserContext`, [`CDP-LIMITS.md`](../research/CDP-LIMITS.md)). Phase 0 remains **not declared
> closed** due to P0-R1/R2 (operator gates); P6-03 parked — **do not start Phase 6**.
> Next: Phase 2 (`PHASE-2-HANDOFF.md`), backlog §5/§10.

> **Phase 3 update @ `803902f` (2026-12-15; supersedes only the Phase 3 snapshot):**
> P3-08..P3-11 lines integrated and measured: real corpus 12 pages median **92.30%** o200k
> (provisional GPT-4o target; `chars/4` errs **42.88%** on AX → **LA-P1-03 triggered**; `token_budget`
> revalidated post-merge), round-trip **58/58 = 100%** (16 roles; loopback fixture), pruning by
> deterministic proptest (2 tests/300 trees), p95 5k **375 ms O2 / 613 ms debug**, caps
> `MAX_AX_NODES=20_000`/`MAX_AX_BYTES=2_000_000` with `ResourceExhausted`, `mode:"aria"`
> byte-identical and OOPIF as a measured limitation; SoM `screenshot{som:true}` with B10 first
> (6 `som` tests, 5 in Chrome + 72 lib). Contract and full numbers in [`PERCEPTION.md`](../PERCEPTION.md);
> details in [`PERCEPTION-TOKENS.md`](../research/PERCEPTION-TOKENS.md) and [`SOM.md`](../SOM.md).
> In parallel: p4-relay (`8304a9c`) closed B10 in the stream, `request_flare`↔`HumanControl` unification,
> `protocol_send` gate at dispatch and durable reaper; p5-vault (`2f05c8d`) delivered registry/audit
> at crate level with wiring pending; research-pf measured PF-P0-01 and confirmed P6-01 1 host/200
> pending. **No phase 0/4/5/6 is declared closed** by this note.

> **Phase 4/5 update @ `bfc1628` (2026-12-15; supersedes only what it cites):** p4-core (`00ddb3e`)
> closed the pause gate in the driver/`check_lease` (nested `execute` via seam, `nested_execute_gate`),
> renewed the expired capability in `Paused` (`view:"renewed"`/`token_renewed`, supersede) and
> reconciled the audit tracks; p4-acceptance (`b19010c`) delivered the 4 formal §12-4 tests;
> p5-wiring (`0c1df3b`) plugged the `ScopedSecretRegistry` and the `VaultAuditRecord` into the live path
> (G1/G2 residuals in [`VAULT-AUDIT.md`](../VAULT-AUDIT.md)); research-product-desktop (`ef6f160`)
> added the desktop/web concept §8 + wireframe ([`PRODUCT-VISUAL.md`](../PRODUCT-VISUAL.md)).
> **Phase 4: §12-4 criteria measured technically with reservations, formal acceptance = operator;
> Phases 0/5/6 remain not closed and P6-03 untouched.** Research status unchanged: LA-P0-03
> measured (provisional target), PF-P0-02 blocked (dhat), P6-01 baseline 1 host (corpus ≥200 pending).

> **Phase 6 update @ `b6398f3` (2026-12-15; supersedes only the Phase 6/P6-01 state above):**
> operator directive of ~21:25 UTC registered (**P6-03 go registered** to execute
> Phase 6 — it is not formal acceptance nor proof that the 3 triggers of `ARCHITECTURE.md` §4
> are satisfied). Wave 1 integrated: **P6-01** corpus of **216 sessions** with
> **40.1% blocked**, but attribution to tells **not proven** (single egress; same
> tells in 100% of sessions) and capacity locked by the pid cgroup (~6; safe ceiling
> measured 4; by memory 22–81) — [`P6-01-CORPUS.md`](../research/P6-01-CORPUS.md); **P6-02** CEF
> prebuilt pinned **measured and recommended** (not "deprecated": the letter of §12-6 is
> not met; no CEF runtime, no CMake build on the host, no Chromium checkout) —
> [`ENGINE-EVAL.md`](../research/ENGINE-EVAL.md); **P6-04** `engine/**` scaffold + `cxx` bridge
> hello-world **5/5** standalone, **without** Chromium checkout/build (infeasible on the host:
> no depot_tools/gn/clang, load 25–31), Path B CEF recommended; **P6-05** `trait
> Engine` + `CdpEngine` + fail-closed `ContentEngine` seam, **17 tests** and rollback
> at the trait level. The `p6-05b-content-engine` lane (real ContentEngine + parity +
> rollback with real backend) was **pending** in this consolidation. **§12-6 not
> closed** — honest item-by-item table in [`P6-ENGINE.md`](../research/P6-ENGINE.md) §7 and in
> §12 below. Earlier historical snapshots are preserved without rewriting.

> **Phase 6 follow-up `p6-05b` @ `2716885` (2026-12-15; supersedes only the "pending"
> above):** `ContentEngine` now drives a **separate host process** via
> closed JSONL protocol v1 (`HostBackend`/`HostConfig`, `HostOp`
> Hello/OpenTab/AttachTab/Tabs/CloseTab/Navigate/Act/Read/AxSnapshot/Shutdown;
> `EngineConfig.content_host`, `rollback()` zeroes the host) — crate **26 tests**
> (lib 6, `conformance_cdp` 4 real Chrome, `conformance_memory` 2,
> `content_host` 9, `selection` 5; commit `46f4406`). **Parity proven =
> boundary contract against in-memory host double** (identical checks
> vs `CdpEngine`; `capture() = None`; AX/act/navigation of the double) and **rollback
> proven** with process tripwire + real Chrome — **not** a real browser/CEF/
> Chromium, no CEF runtime, no rendering/JS parity. `cxx` hello-world bridge
> re-measured **5/5 standalone, not linked** to the workspace
> (no `cxx` in `Cargo.lock`). **§12-6 remains not closed**: triggers 1/2/3
> without complete evidence, CEF recommended ≠ deprecated, bridge without Chromium/
> real host. Likely outcome = `PHASE-6-CONTINUE.md` (orchestrator);
> [`P6-ENGINE.md`](../research/P6-ENGINE.md) §6–§7.

> **Phase 7 consolidation @ `468f0a0` (2026-12-16; supersedes only the current state —
> history above preserved):** pilot **0.0.1** declared (V1 consolidation ≠ GA,
> formal acceptance = operator; **§12-6 remains NOT closed**, `PHASE-6-CONTINUE.md`
> in force). Wave 1 integrated: `p7-github-repo` (merge `7027af4`; `ephemeral-co/rowser`
> private `main` @ `74b6d38` MIT docs-only, `rowser-mcp` public fork `dev`,
> `rowser-integration` @ `a765724`, `ephemeral-v1` resolved; D2–D8 as documented
> assumptions), `p7-visual-discovery`+`p7-visual-swarm` (`37c9232`/`9e53c8c`;
> [`V1-VISUAL-DISCOVERY.md`](../V1-VISUAL-DISCOVERY.md)/[`V1-UI-UX.md`](../V1-UI-UX.md)/
> [`V1-LAUNCH-VISUAL.md`](../V1-LAUNCH-VISUAL.md); preferred brand = multi-raptor swarm
> D-VD2-s; UI spec/wireframe **not implemented**), `p7-auth-captcha-handoff`
> (`ff3c9a1`; P0 `ChallengeKind`/`AuthFlow`/`FactorProvider`/journal v2/smooth crop,
> rollback flag OFF 35/36, P1/P2 residues) and `p7-engine-stress` (`468f0a0`; 9 test
> files/24 tests, F/G1 0, counts re-measured; findings A1/A2/M1–M3/B1–B5).
> Railway monitor read-only recorded as operational risk (volume 93%, estimated cost
> > hard limit — no mutation executed). Single state 0–7:
> [`V1-CONSOLIDATION.md`](V1-CONSOLIDATION.md); consolidated backlog:
> [`V1-BACKLOG.md`](../V1-BACKLOG.md); launch:
> [`V1-LAUNCH-CHECKLIST.md`](../LAUNCH-CHECKLIST.md). **Phase 7 final gate**
> (`p7-final-gate`) is after this consolidation — do not declare it green here.
> Installer remains a **plan** (P0/P1/P2, decisions Q1–Q8 open).

> **Measured state 2026-12-15 (p4-relay `8304a9c`, p4-core `00ddb3e`, p4-acceptance `b19010c`):**
> P4-01..P4-07 base delivered in the crate/relay; **P4-04** B10 in the stream (`FrameGate`); **P4-05**
> `request_flare` unified with `HumanControl` (`FlareActor`); **P4-06** integrated `EventLog` +
> metadata-only `PauseJournal`; **P4-07** concurrency/virtual TTL + single-use token renewal on
> expired `Paused`; pause gate at dispatch, in the driver and in `check_lease` of nested
> `execute`; durable reaper + terminal reconciliation. **P4-08 WebRTC/QUIC not
> started** (ADR-2 only). Evidence in [`FLARE-AUDIT-TUNNEL.md`](../FLARE-AUDIT-TUNNEL.md) §8/§8.8.
> §12-4 measured technically with reservations; formal acceptance = operator.

> **Measured state 2026-12-15 (p5-vault `2f05c8d`, p5-wiring `0c1df3b`):** P5-09/P5-10 **wired
> into the live path** by p5-wiring: `ScopedSecretRegistry` per tab with zeroize/quotas/B10/forms
> (implementation in `rowser-vault`, not in `browse-core/src/registry.rs` as ROADMAP foresaw —
> divergence recorded) and `VaultAuditRecord` emitted at dispatch per fill/TOTP outcome, with
> ids derived from the context and `tab_hash`, without value. **Residuals:** G1-a/b/c (fixed Raptor
> key `"tab"`, transient `String` copies, clear only on some paths) and G2-a/b/c (`jti_hash`
> omitted on fill, `hunt_id`/`imprint_id` depend on args, internal `execute` calls without a
> line) in [`VAULT-AUDIT.md`](../VAULT-AUDIT.md) §6. P5-07/P5-08 **parked**; Phase 5 **not**
> declared closed.

> **p5-docs update 2026-12-15 (Phase 5; supersedes the residuals cited above):**
> `p5-residual` (`eb72999`, merge `f800243`) closed **G1-a/b/c and G2-a/b/c with
> honest limits** (real Raptor/`clear_raptor`/clear paths, `jti_hash`,
> Swarm provenance, internal `execute` audit, structural `reason`);
> `p5-otp` (`4bccc44`) delivered OTP IMAP/webhook crate-level (real mailbox =
> `handoff` parked); `p5-openbao` (`1330317`, merge `8100619`) proved OpenBao
> down → `VaultUnavailable` end-to-end on fake loopback (resolver opt-in,
> without real OpenBao). **§12-5 measured technically with reservations; formal acceptance
> = operator; Phase 5 not declared closed.** Phase final gate in §12 (orchestrator
> slot). P5-08 `proxyRef` fail-closed remains parked; P6-03 untouched.

> **Measured state 2026-12-15 (Wave 1 integrated @ `b6398f3`; detail in
> [`P6-ENGINE.md`](../research/P6-ENGINE.md)):** **P6-01 done with reservation** — 216 sessions,
> 40.1% blocked (21 with status 200/202 via markers), but no tell
> discriminates blocking (`webdriver`/headless UA/800×600 screen/WebGL absent in
> 202/202, ok and blocked equal) ⇒ attribution to tells **not proven**; capacity
> PSS p50 ~231 MB/p95 ~372 MB per Raptor, practical pid-cgroup ceiling ~6
> (measured safe 4), by memory 22 (8 GB)/81 (25% of available) ⇒ >100/host
> **not demonstrated**. **P6-02 done as an evaluation** — CEF `156.0.35+…8078.149`
> prebuilt downloaded (537,910,176 B, index SHA1 matches), extracted ~3.2 GiB,
> wrapper 179/179 in 19.0 s; **recommended, not deprecated** (letter of §12-6 not
> met); no CEF binary executed, no CMake build (host without
> cmake/ninja/gtk-dev) and no Chromium checkout/build. **P6-03 registered** —
> operator directive of 2026-12-15 ~21:25 UTC to execute Phase 6; **not**
> declaring the 3 triggers satisfied/signed nor formal acceptance (trigger 1 without
> impossible requirement proven; trigger 2 without attribution to tells; trigger 3
> staffing ≥2 quarters without evidence in the lanes). **P6-04 honest partial** —
> reproducible `engine/**` scaffold + bidirectional `cxx` hello-world bridge
> **5/5 standalone**; **without** Chromium checkout/build (infeasible on the host: no
> depot_tools/gn/clang, load 25–31; cited cost ≥100 GB/45–120 min), `BUILD.gn`
> never went through `gn gen`; Path B (CEF host) is what P6-02 recommends.
> **P6-05 (Wave 1) done as a boundary** — crate `rowser-engine` with
> `trait Engine`, real `CdpEngine`, **fail-closed** `ContentEngine` seam
> (`linked_backend=None`, no FFI), Memory×Cdp conformance suite and selection
> rollback proven at the trait level (**17 tests**).
> **P6-05b done as a contract over a host double** (commit `46f4406`, integrated
> @ `2716885`; detail in [`P6-ENGINE.md`](../research/P6-ENGINE.md) §6) — `ContentEngine`
> drives a **separate host process** via closed JSONL v1 (`HostBackend`;
> `HostOp` Hello/OpenTab/AttachTab/Tabs/CloseTab/Navigate/Act/Read/
> AxSnapshot/Shutdown), `EngineConfig.content_host` present and
> `rollback()` zeroing `content_host: None`; crate **26 passed/0 failed**
> (lib 6, `conformance_cdp` 4 real Chrome, `conformance_memory` 2,
> `content_host` 9, `selection` 5). **Parity = boundary contract**
> (identical checks vs `CdpEngine`) against an **in-memory host double** —
> `capture()` absent, AX/act/navigation of the double, **without** CEF/
> real Chromium runtime nor rendering/JS parity. **Rollback proven**
> with process tripwire + real Chrome (the host runs on content selection,
> not after rollback). `cxx` bridge re-measured **5/5 standalone, not
> linked** to the workspace (no `cxx` in `Cargo.lock`; phases 1–5 untouched).
> No promise of `//content`/CEF without evidence (C9): `//content` was not
> built, CEF did not run and no C++ host was built.

> **Dated reconciliation 2026-12-16 (V1 consolidation) — read before §14.1:** the operator directive of
> 2026-12-16 executed "Phase 7" as **final V1 consolidation + stress +
> UI/UX/visual** (session handoff `PHASE-7-HANDOFF.md`), a scope **distinct** from this §14
> (HumanControl/Flare product layer, H7-*). Both definitions coexist by layer:
> the consolidation delivered a single measured state, auth/crop P0, stress and visual spec
> ([`V1-CONSOLIDATION.md`](V1-CONSOLIDATION.md)) — it does **not** close H7 items (UI/SDK/mobile/a11y,
> H7-06/H7-15 etc. remain backlog in [`V1-BACKLOG.md`](../V1-BACKLOG.md)), does **not** implement the
> UI (spec in [`V1-UI-UX.md`](../V1-UI-UX.md)) and does **not** close §12-6. No historical text
> of this section was rewritten.

> **State 2026-12-15 (final @ `3cc43c1`):** the crate/relay part of H7-01 (p95 ≤250 ms),
> H7-02 (crop measured), H7-03 (grace/reconnection), H7-04 (`busy`/resume), H7-05
> (webhook/CLI/`contract_json`) and H7-09 (`human_control` behind the flag) is **merged**
> in the integration (`659309c`/`3cc43c1`); what remains is the product layer
> (UI/SDK/full notification/panel for `take_pending_token`), the `protocol_send` gate at relay
> dispatch, B10, durability, OOPIF, a11y and the human gates H7-15.

> **Post-`p4-relay` update (2026-12-15, @ `8304a9c`/`716a331`):** the `protocol_send` gate
> at relay dispatch, B10 in the stream, the `request_flare`↔`HumanControl` unification and the durable
> reaper **were closed in the relay** ([`FLARE-AUDIT-TUNNEL.md`](../FLARE-AUDIT-TUNNEL.md) §8).
> **Post-`p4-core` (`00ddb3e`):** the gate closed in the driver (`GuardedTabDriver::protocol_send`/
> `check_paused`) and in `check_lease` of nested `execute`; `take_over` on expired `Paused`
> renews the token (supersede, OOB) and the audit tracks are reconciled (§8.8).
> **Still open:** real `execute` not linked in relay tests, `foreground`/`bringToFront`,
> key/replay in memory, single-host journal, WebRTC/QUIC (ADR-2), UI/SDK/mobile/a11y and H7-15.
> Phase 7 is **not** declared closed.

---

## Snapshot: measured state (2026-12-15)

| Phase | Delivery | Status | Evidence |
|---|---|---|---|
| **0** | `rowser` CLI/package, alias `ephemeral-browse`, brand, isolated updater, docs + contract of the 9 tools | **DONE in local branch** | `rowser-phase0` @ `112774a`,`398f974`; 829 tests / 0 failures; clippy 0; live relay same pid/port; missing PR/merge and gate G0 (org) |
| **1** | Isolated Raptor (`Target.createBrowserContext`) + Flank (proxy/TZ/locale/viewport) | **PROTOTYPE** | `rowser-phase1` @ `680b95d`, `browse-cdp/tests/browser_context.rs` (2 green tests, 4 runs); product nonexistent. Update 2026-12-15: Flank hardening (`flank_hardening.rs`, 5 real-Chrome tests) proved HTTPS `CONNECT`+407 with TLS tunnel, bypass, SOCKS5 and isolated egress in Chrome; relay `chrome.debugger` still not proven and the integrated driver does not do proxy auth |
| **2** | Imprint (cookies/localStorage/IndexedDB encrypted, clone) | design | `ARCHITECTURE.md` §5, `TOOLS.md` §8–9, research §3.4/§4-F2 |
| **3** | Perception (`ax_snapshot` AXTree + bounds + SoM + tokens) | design | `ARCHITECTURE.md` §4–5, `TOOLS.md` §4, research §3.3 |
| **4** | Flare (pause per Raptor, single-use tunnel TTL) | design | `ARCHITECTURE.md` §5, `TOOLS.md` §7, `SECURITY.md` §3 |
| **5** | Vault (`rowser-vault`, TOTP/OTP, zeroize) | design | `ARCHITECTURE.md` §5, `TOOLS.md` §6, research §4-F5 |
| **6** | Engine `//content` + `cxx::bridge` | **trigger, do not start** | `ARCHITECTURE.md` §4 (3 objective triggers) |

---

## Snapshot: task status @ `3cc43c1` (2026-12-15)

| ID | Status | SHA | Evidence / honest limit |
|---|---|---|---|
| P0-R3 | **Closed** | `8c63bdb` | `browse-script` refuses `eval`/`page.evaluate`/`locator.evaluate`/`query` (`$$eval`/`evaluateAll`) in a tab with a secret registry (same error as `eval`, no value, before attach); test `browse-script --test execute_secret_guard` |
| P1-06 | Done (crate) | `571385d` | `rowser-raptor`: actor/states/parent→child cancel token/no `Mutex`; 5 unit + 16 integration. No real driver adapter (left to P1-07/P1-08) |
| P1-07 | Done (crate) | `1cce7ff` | `rowser-pack`: `PackLimits`, scheduler, Hunt validate/barrier/`CollectAll`/`FailFast`/timeout/drain; 15 unit + 12 integration; barrier p95 8 ~0.9–1.2 ms <50 ms (fake, no Chrome) |
| P1-08 | Done (Rowser profile) | `38f9559` | `launch_raptor` typed error `isolated_context_not_available`, no fallback to user profile, cleanup/profile `0700`, loopback endpoint; `spawn_raptor`/`destroy_raptor` with 2 real Raptors; flag OFF 6 / ON 13+1 (relay) |
| P1-09 | Done (Rowser profile) | `26b1b09` (merge `606c540`); `supervise` `dd41727` | `hunt` tool registered: tasks 1..8, full validation before spawning, no `eval`/JS/`steps`; `collectAll`/`failFast`/`barrier`/timeout with cleanup of the call's Raptors; optional `supervise` arg (default `true`, `CollectAll` only, refills ≤1× `driver_lost`) (see `INTEGRATION.md`) |
| P1-10 | Done (Rowser profile) | `38f9559` | Flank `geolocation` per Raptor + TZ/locale/UA/viewport/geo tested (`raptor_flank`, `spawn_raptor`, `rowse_e2e`); `grantPermissions` is browser-level in the dedicated process; OOPIF/worker outside |
| P1-11 | Done (measured decision) | `a145376` | [`CDP-LIMITS.md`](../research/CDP-LIMITS.md): relay/extension Chrome 159 refuses `Target.createBrowserContext`/browser-level `Not allowed`, TZ/locale only trusted clients; keeps process-per-Raptor |
| P1-12 | Done (1 h soak measured) | `84c6133` + gap-wave `@4269f50` + soak-ext 3600s | Short 3 s soak + **300 s measured** (39,538 hunts/316,304 tasks, RSS 5544→5732 kB +188 kB slope 0.63 kB/s, fds 10→10, threads 6→6, zombies 0, permits 0; 30 s baseline) + **1 h measured** (requested=3600s elapsed=3600.16957s hunts=485524 tasks=3884192 factory_calls_delta=3884192 RSS 5500→5108 kB delta -392 slope -0.1 kB/s allowed +8192 fds 10→10 threads 6→6 zombie_children 0→0; 7 passed finished 3601.68s EXIT:0, `p1-soak-ext-3600s.log`); failpoints/supervisor `driver_lost`→Failed→new Raptor (`CollectAll`), `FailFast` without refill; 100 targets create/dispose `getTargets` 3→3, fds 13→13 (valid); kill real Chrome → failure without zombie + relaunch. Kill+supervisor in a **single test** (`hunt_kill_supervisor`, `dd41727`); 100 browser-contexts browser-level measured (`browser_context_lifecycle`, `ace2d10`) |
| P1-13 | Done (crate) | `1cce7ff` | Metadata-only telemetry: Swarm ids/outcome/duration, no free text/secret (canary absence proven) |
| P3-01 | Done (real scope diverges from plan) | prototype `ea7337c`; integration `rowse.rs` | `Accessibility.getFullAXTree` via `TabDriver::protocol_send` (`collect_ax` `rowse.rs:836`), not in `browse-cdp/src/ax.rs` as the plan foresaw. Frames/OOPIF: main session only; measured limitation (§12-3). |
| P3-02 | Done (real scope diverges from plan) | `a269f65` | `prune_ax_nodes` `rowse.rs:780` (not `browse-page/src/ax/prune.rs`): focused/actionable/role/name invariants, `ignored` discarded, name 100 chars; deterministic proptest 300 trees (`ax_props`). |
| P3-03 | Done | `a269f65` | Bounds by `backendNodeId` (`DOM.getBoxModel`, `getContentQuads` fallback) in a window of 16 concurrent (`AX_BOUNDS_CONCURRENCY` `rowse.rs:641`); no cache between snapshots; viewport intersection not applied in AX (box bounds). |
| P3-04 | Partially done | `a269f65` | `eN` refs coined per snapshot and cached per tab/document; `compact` serializer + `ax` JSON; **`diff` not implemented** (outside the schema). |
| P3-05 | Done (Rowser profile) | `a269f65` | `ax_snapshot` with `mode` `compact`/`aria`/`ax`; `maxItems`/`maxTokens` truncate with `truncated`; `mode:"aria"` byte-identical to `snapshot`; `output_schema` only in `mode:"ax"` (LA-P0-01). |
| P3-06 | Done by design (no `redact.rs`) | `a269f65` | `value` is never read nor emitted; `StaticText`/`InlineTextBox` descendants under value roles are pruned (`ax_value_text_nodes` `rowse.rs:738`); canaries covered in E2E. There is no textual redaction of `value` because it does not enter. |
| P3-07 | Done (Rowser profile) | `0704832` (+`48805e8`) | `act` tool by `ref`/`backendNodeId` with `DOM.describeNode` recheck; no CSS from name/id, no `secret_ref`/JS, text not echoed; lease gate includes `act`/`vault_fill`/`vault_totp`; `rowse_tools` 18, `rowse_act_e2e` 1. Limits: main frame, `aria` refs outside, no hit-test/upload/drag/dialog |
| P3-08 | Done (Rowser profile) | `30a189a` (doc `dfd7974`, merge `4e386fb`) | `screenshot{som:true}` option (not a new tool; capture 11): viewport PNG only, cap 80, map `n→backend/role/name/bounds`; B10 before capture/AX; 6 `som` tests (5 Chrome) + 72 lib + 91 regression; no latency p95. [`SOM.md`](../SOM.md) |
| P3-09 | Measured (LA-P0-03 measured; LA-P1-03 triggered) | `2a20502` (merge `03bb737`) | Corpus 12 real offline pages (2,047,641 bytes, sha256 in the manifest; CSP `default-src 'none'`): median **92.30%** o200k (chars4 95.17%, cl100k 92.25%, hf_gpt2 94.71%); 4/12 <80%; provisional GPT-4o target (DeepSeek 1214 without public tokenizer); AX chars/4 error median 42.88% → LA-P1-03. [`PERCEPTION-TOKENS.md`](../research/PERCEPTION-TOKENS.md) |
| P3-10 | Measured | `67d0eb5` (merge `ff3734a`) | `ax_roundtrip` **58/58 = 100%** (16 roles; 9 `<option>` without box excluded and counted; probe1 91.23% fixed in the test); loopback fixture without re-render/SPA. [`PERCEPTION.md`](../PERCEPTION.md) §3.2 |
| P3-11 | Measured | `a269f65` + bench `e49b9fb` | p95 5k **375 ms O2** (613 ms debug; budget 500/1000); caps `MAX_AX_NODES=20_000`/`MAX_AX_BYTES=2_000_000` with `ResourceExhausted` before serializing; `mode:"aria"` byte-identical; OOPIF measured limitation; pruning bench release p50 2.87/p95 9.37 ms. [`PERCEPTION.md`](../PERCEPTION.md) §3.4–3.7 |
| P4-04/05/07 + gate | Closed in relay/driver; §12-4 measured with reservations (phase not closed) | `8304a9c` + `00ddb3e` + `b19010c` | B10 in stream (`stream_b10`), `request_flare`↔`HumanControl` (`flare_unified`), gate at dispatch (`protocol_send_gate`) and in driver/`check_lease` (`nested_execute_gate`), durable reaper (`durable_reaper` 2), token renewal on expired `Paused`, reconciliation; `flare_acceptance` **4/0** (§12-4). Limits: real `execute` not linked, `foreground`, WebRTC not started. [`FLARE-AUDIT-TUNNEL.md`](../FLARE-AUDIT-TUNNEL.md) §8/§8.8 |
| P5-09/P5-10 | Live wiring + G1/G2 residuals **closed with limits** | `2f05c8d` + `0c1df3b` + `eb72999` | `ScopedSecretRegistry` per tab zeroize/quotas/B10/forms and clear paths; `VaultAuditRecord` at dispatch with ids/`tab_hash`/`jti_hash`/provenance without value, structural `reason` and audited internal `execute`; `vault_wiring`/`vault_residual` 33, `rowse_e2e` 1 Chrome, `rowser-vault` 63, `browse-page` 116. Limits in [`VAULT-AUDIT.md`](../VAULT-AUDIT.md) §6 |
| P5-07 | Delivered crate-level; real mailbox parked (`handoff`) | `4bccc44` | `rowser-vault/src/otp/`: HTTP webhook + IMAP (injectable transport), closed errors, zeroizing `OtpCode`, single-use cache, `resolve_before_flare`; `rowser-vault` 89/0; wiring in `request_flare` = API/doc; real mailbox = human gate. [`OTP.md`](../OTP.md) |
| P5-02 (OpenBao end-to-end) | Opt-in resolver + backoff proven on fake | `1330317` (merge `8100619`) | `OpenBaoSecretResolver` in `vault_resolver.rs`, closed labels, bound origins, zero env/plaintext fallback; `vault_unavailable` 5/0, `audit_ids` 4/0; **not installed by default**; no real OpenBao/TLS. [`VAULT-AUDIT.md`](../VAULT-AUDIT.md) §4 |
| PF-P0-01 | Baseline measured (nothing applied) | `4556f9c` | 5 hotspots p50/p95/p99/p999 in release, N and fixture; `ax_prune` 5k p50 3.037/p95 5.968 ms; `jpeg_crop_encode` 1280×720 p50 12.28 ms. [`PF-P0-BASELINE.md`](../research/PF-P0-BASELINE.md) |
| PF-P0-02 | **Blocked** | `4556f9c` | `dhat` outside the offline cache (no valgrind/heaptrack/perf); labeled retained-bytes proxy + analytical count [C] — **never called dhat**. Next: dhat as a dev-dep when the owning lane allows Cargo.toml + network |
| P6-01 | Baseline re-measured (1 host) | `4556f9c` | `headless_tells` 1 passed 0.92 s @ `07b2f3c`; corpus ≥200 sessions **not measured**; P6-02 not started; P6-03 untouched |
| P0-R4 | Done (core) | `8d88f86` (merge `0e3ce14`) | Edition 2024, pinned toolchain 1.99.1, rustfmt 160/Max, core deny/warn lints. **Pending:** MSRV/`rust-version`, `pedantic`/`missing_docs`/`unreachable_pub`/`allow_attributes` per wave, `#[non_exhaustive]`, `# Errors` (RA-STYLE-01..08) |
| P2-04 | Done (explicit decision) | `c7cd575` (merge `467b61a`) | IDB spike measured → explicit `PartialCapture` (`partial:true`); real IndexedDB **not** captured |
| P2-06 | Done (Rowser profile) | `c7cd575` (merge `467b61a`) | Atomic 0600 ciphertext-only store when there is a stable env key (`persisted:true`); without env key, memory (`persisted:false`) |
| P5-02/04/05 | Done (crate) | `2b6cc8f` (merge `9584d49`) | `rowser-vault`: OpenBao KV2 client, capability+lease+replay, blind fill in the Raptor. `vault_fill`/`vault_totp` in the Rowser profile |
| RA-STREAM-01/02/03/04/06 | Applied | `f4312f1` (merge `6ffbb2e`) | WS bounded 64/128 MiB, latest-only screencast queue 2 + single-task ack, base64 `spawn_blocking` >128 KiB, broadcast 512/256, `StreamStats`. **Limits:** 2 min RSS soak without consumer for RA-STREAM-02 acceptance **not re-run** (the 300 s of the P1-12 soak is another harness) |
| RA-STREAM-05 | **Partial** | `1f7f178` (merge `d591169`) | `browse-cdp` network bounded 512 + terminal reserve 64 and console bounded 256 (reserve 1) + drop counters in `StreamStats`; `browse-bidi/src/capture.rs` still `unbounded_channel`, outside this lane's scope |
| RA-STREAM-07 | **Applied** | `1f7f178` (merge `d591169`) | `StreamMetrics` (`frames_sent`/`dropped_frames`/`coalesced_frames`/`status_dropped`) in `rowser-stream` + additive status JSON + documented ack semantics (ADR-12: audit/latency + soft window, not flow-control credit) |
| P1-02 (100 contexts) | Done (browser-level in the Raptor) | `ace2d10` (merge `ed61bfb`) | `browse-cdp/tests/browser_context_lifecycle.rs`: 100 `createBrowserContext`/`disposeBrowserContext` 512 ms, `getBrowserContexts` 0→0, `getTargets` 3→3, fds 13→13, `disposeOnDetach` cycle 0; 2 contexts isolate cookies/localStorage. Via `RaptorDriver::send_browser_command` (new raw browser-level); relay/extension still without `createBrowserContext` ([`CDP-LIMITS.md`](../research/CDP-LIMITS.md)); process-per-Raptor remains; old 100-target test (`context_lifecycle`) remains valid |
| P1-12 (kill+supervisor) | Done (single test) | `dd41727` (merge `43f62ba`) | `hunt_kill_supervisor`: kills Chrome PID mid-Hunt → probe `driver_lost` (frames bounded/closed) → `Failed/driver_lost` → `HuntTool` supervisor in `CollectAll` refills ≤1× with remaining deadline/new `raptor_id`; sibling continues; cleanup 0 processes/profiles. `supervise` optional arg default `true` `CollectAll` only; `FailFast` never refills; refused URL not retried. Limits: sibling sequential in the test, refill post-drain, kill at launch classifies `failed` without retry |
| P1-03/P1-04 (egress) | Measured via tool (**407 authenticated CLOSED** HTTP+CONNECT, `a373bc7`) | `4287ddc` (merge `4269f50`); proxy-auth `a373bc7` (merge `cab3b7c`) | [`EGRESS-MEASUREMENTS.md`](../research/EGRESS-MEASUREMENTS.md): egress via proxy tool A/B 127.0.0.1/127.0.0.2 distinct; real IPv4 bypass honored; DNS via proxy; HTTP 407 authenticated via `flank.proxyRef`+`Fetch` → `proxied-ok`; HTTPS CONNECT 407 authenticated → TLS tunnel bytes>0 (TLS page does not load: self-signed cert, no insecure flag); zero-launch/missing-canary negatives; userinfo `ERR_NO_SUPPORTED_PROXIES`, `configured` output without secret; WebRTC host mDNS, srflx local STUN 127.0.0.1 with egress 127.0.0.2 (does not follow HTTP proxy); public egress/DNS intercept/public STUN **not measured** |
| LA-P0-01/02/04/05 | Applied/audited/measured (`c00ac0f`, merge `eee9661`) | `c00ac0f` | `outputSchema` in `ax_snapshot`/`vault_fill`/`human_control`; tool error≠protocol already `isError:true` (MCP test); real `tools/list` stdio `--tools all`: OFF 35/36, ON 46/47 (Labs off/on) — `plain` surface has fewer, not measured. **LA-P0-03 measured in Phase 3** (`2a20502`): provisional target `o200k`, `chars/4` error 42.88% on AX → LA-P1-03 triggered; `maxTokens*4` remains until target decision ([`PERCEPTION-TOKENS.md`](../research/PERCEPTION-TOKENS.md)) |
| P6-01 (RA-ENG-07) | Baseline applied | `e87932d` (merge `4026300`) | [`P6-01-HEADLESS-TELLS.md`](../research/P6-01-HEADLESS-TELLS.md): 1 host Chrome 159 (webdriver/UA/screen/WebGL etc.); formal corpus ≥200 sessions **pending**; mitigation not applied |
| stream/`human_control` | Merged in the Rowser profile | `659309c` (final merge `3cc43c1`) | Crate `rowser-stream` + relay tool in the Rowser profile; token out-of-band; honest limitations in §14.1 and `HUMAN-CONTROL.md` |
| P0-R1 / P0-R2 / P6-03 | **Operator gates** | — | PR/merge to `main`, org/visibility decision and phase 6 go/no-go **are not** lane tasks; phase 6 does not start without P6-03 |
