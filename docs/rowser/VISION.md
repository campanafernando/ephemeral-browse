# Rowser — Vision

> **Status:** positioning note, documentation only. Rowser is **pilot 0.0.1** — an initial
> version, in evolution and to be tested. This is **not GA** and not a formal acceptance;
> formal acceptance always belongs to the **operator**. **§12-6 is not closed**: no
> `//content` runtime exists and the 2026-12-16 CEF runtime spike is not a production engine
> (AX unsupported), and the engine gate stays governed by
> [`P6-ENGINE.md`](research/P6-ENGINE.md) and [`V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md).
>
> This document states the ambition **and** separates it from what exists: Horizon A is
> delivered and measured, Horizon B is gated R&D, Horizon C is the long-term vision.
> Nothing in Horizon B or C is a release promise.
>
> Markers: `[E]` external source or measurement quoted with its date; `[C]` local repo/doc
> verified at the current consolidated state; `[P]` proposal or judgement, not a fact.
> Capacity and trust numbers live in [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md).

## 1. Thesis

**Rowser is the agent-native browser for parallel swarms.**

A traditional browser is a foreground surface for one human: one window, one profile, one
pair of hands on the keyboard. An agent swarm is the opposite shape — many concurrent
identities, long-running work, untrusted page content, valuable credentials and a human who
should be interrupted only when judgement is actually needed.

Rowser takes that shape seriously. Its unit is not the tab but the **Raptor**: an isolated
browser identity that can run beside its siblings, carry its own network and state, pause
alone for a human, and be audited without recording what it saw.

Why this has to exist `[P]`:

- **Parallelism is the new default.** One agent doing one page at a time leaves most of the
  machine idle; a Hunt of isolated Raptors matches how agent work actually arrives.
- **Isolation is the new tab.** Cookies, storage, proxy and identity must not leak between
  tasks. Process-per-Raptor is the current answer `[C]` ([`ARCHITECTURE.md`](ARCHITECTURE.md)).
- **Secrets must never enter the agent.** A browser that resolves `vault://` refs itself and
  returns `[hidden: N characters]` removes the whole class of "credential in the prompt"
  failures.
- **Humans are exception handlers, not operators.** CAPTCHA, 2FA, passkeys, consent and
  payment confirmation are human gates; Rowser should pause one Raptor, hand a faithful
  view to the human, and resume — never solve, farm or bypass.
- **Observability must not become surveillance.** A log of ids, closed enums and outcomes
  is enough to operate; page text, secrets and tokens are not needed and must not be kept.

## 2. The vocabulary

| Name | What it is | Today `[C]` |
|---|---|---|
| **Rowser** | The product and the agent-native browser idea; CLI/MCP binary `rowser` (alias `ephemeral-browse`). | Exists as a Rust binary and MCP relay; pilot 0.0.1. |
| **Rowser pack** | The control plane: queues, concurrency, lifecycle, relay, MCP surface. | Crate set `browse-*` + `rowser-*`; deployed as a single relay process. |
| **Raptor** | An isolated browser session/identity: own Chromium process, profile, CDP endpoint, proxy and state. | Real: `launch_raptor` is typed and fail-closed; process-per-Raptor. |
| **Hunt** | A synchronized parallel wave of Raptors with bounded concurrency. | Real in the Rowser profile: `rowse-pack` scheduler + `hunt` tool. |
| **Flank** | Network and identity isolation per Raptor: proxy, timezone, locale, viewport, geolocation. | Real via `--proxy-server` and CDP emulation; 407 auth measured for HTTP and CONNECT. |
| **Imprint** | Encrypted snapshot of authenticated state, clonable between Raptors. | Real for cookies + local/sessionStorage; IndexedDB is an explicit `PartialCapture`. |
| **Flare** | The ephemeral human-in-the-loop pause: only the blocked Raptor stops, the rest continue. | Unified into native `HumanControl`; transport is WS/JPEG today. |
| **Vault** | Blind secret references, capability-bound fills and TOTP, with metadata-only audit. | Real: `vault://`, `fill_secret`, `vault_totp`, zeroizing registry, closed-field audit. |
| **Metrics** | Metadata-only counters and limits for operating a swarm. | Stream counters and telemetry exist; aggregation UI is `[P]`, not implemented. |

The preferred brand mark is the **multi-raptor swarm** (operator directive 2026-12-16,
D-VD2-s): the product is a pack, not a mascot ([`BRAND.md`](BRAND.md),
[`V1-VISUAL-DISCOVERY.md`](V1-VISUAL-DISCOVERY.md)).

## 3. What changes

### 3.1 Against a traditional browser

| Traditional browser | Rowser direction | Honest state |
|---|---|---|
| Tabs share one profile and one identity. | Each Raptor is an isolated identity with its own profile and proxy. | Process-per-Raptor delivered `[C]`; dense multi-context pool not shipped. |
| The human is always in the foreground. | The agent runs the Hunt; the human is pulled in by exception (Flare/Handoff). | `HumanControl` + `request_flare` real in the Rowser profile; UI is spec only. |
| Extensions and pages are trusted to behave. | Page content is untrusted; the relay keeps capability, lease and origin checks. | Guards exist; `execute` is not an OS sandbox `[C]`. |
| The profile is the identity. | Identity is an encrypted Imprint that can be cloned deliberately. | Cookies + web storage delivered; real IndexedDB, profile-copy wiring and KMS are open. |
| One proxy setting for everything. | Flank is per Raptor; egress is an isolation dimension. | Proxy/TZ/locale/geo delivered; WebRTC does not follow the HTTP proxy (measured). |
| Logs and dashboards record what was on screen. | Audit is metadata-only by construction. | Delivered in the secret/audit path; metrics endpoints still partial. |

### 3.2 Against fragile automation

Most browser automation is glue: selectors that drift, sleeps that hide races, one shared
profile, credentials pasted into prompts, unbounded channels, log files with page text, and
retry loops against anti-bot walls. Rowser's answer, in order of maturity `[C]`:

- **Address by accessibility identity, not CSS luck.** `ax_snapshot` and `act` use AX refs
  and `backendNodeId` with a `DOM.describeNode` recheck; no CSS is derived from page text.
- **Bounded by construction.** Hunt concurrency uses `PackLimits` semaphores; CDP writers,
  screencast and broadcast have bounded queues with drop counters.
- **Fail closed.** A Raptor launch that cannot isolate returns a typed error and never
  falls back to the user's profile; a vault without a binding refuses instead of guessing.
- **Pause instead of sleep.** A blocked Raptor enters an explicit human state; siblings keep
  running; the tunnel is single-use and destroyed on resolve/timeout.
- **Say what is unknown.** Typed errors, closed reasons, no fake counters. The UI spec
  leaves unknown progress hatched rather than inventing a percentage.

This is the real differentiator: not a larger tool list, but a browser whose contracts are
isolation, blindness and honesty `[P]` (supported by the pattern survey in
[`RESEARCH-MODERN-BROWSERS-AGENTIC.md`](research/RESEARCH-MODERN-BROWSERS-AGENTIC.md) `[E]`).

## 4. Principles

These are design commitments. Each is stated with what is measured and what remains open;
none of them is a blanket security claim.

### 4.1 Zero-trust between components

The agent, the MCP client, the relay, the Raptor and the page are separate trust domains.
The relay validates origin, tab, ref and lease at every step. `[C]` Delivered: fail-closed
launch (`isolated_context_not_available`, loopback CDP, `0700` profile), capability HMAC v1
bound to `(ref, origin, tab, fh)`, lease fencing, origin-bound resolver, replay caches,
generic errors without a value oracle. `[P]` Open: capability enforcement is still default
off in production; `execute` has a qualified guard, not a sandbox; the extension infobar and
enterprise `chrome.debugger` policy remain visible operational facts.

### 4.2 Blind secrets

The agent receives references, never values. `vault://` is resolved inside the relay and the
only allowed hint is `{ref, target, filled: "[hidden: N characters]"}`. `[C]` Delivered:
no reveal tool, zeroizing `SecretValue`, per-tab scoped registry with clear paths,
closed-field `VaultAuditRecord` (`jti_hash`, no value), TOTP single-use window, B10
("never capture while a password is revealed"). `[P]` Open: pixels are not redacted by
design; the imprint key comes from the environment today; real OpenBao/TLS is not measured;
replay is in memory by default (a durable metadata-only store is opt-in by env).

### 4.3 Human in the loop

The human is a first-class actor, not a video stream. `[C]` Delivered: `HumanControl`
lease per Raptor/tab/origin/challenge, single-use `rstr1` token delivered out of band,
rotating resume ticket, per-Raptor pause with siblings continuing, faithful input pump
(input→paint p95 54–71 ms measured), crop tied to the element, metadata-only audit.
`[P]` Open: the web/mobile UI is a specification; WebRTC/QUIC is not started; no captcha is
ever solved by Rowser.

### 4.4 Metadata-only observability

Operators need to know what happened, not what the page said. `[C]` Delivered:
`rowser-pack` telemetry emits only Swarm ids/outcome/duration; audit records use closed
fields and ids; `StreamMetrics` exposes aggregate frame counters. `[P]` Open: there is no
idle-slot or Flare counter, no aggregate progress endpoint, and no Metrics UI; those numbers
must stay out of copy until real.

## 5. The two experiences

**For agents** `[C]`: an MCP surface (35/36 tools on the legacy profile, 46/47 on Rowser,
protocol v3 intact), typed schemas and `outputSchema` on the new tools, stable errors, AX
snapshots instead of raw HTML, refs that survive only while the element exists, and a Hunt
that returns partial results honestly.

**For humans** `[P]`: a calm swarm console — intent first, one active intervention at a time,
progressive disclosure, no fake counters, no remote-desktop-as-default. The visual and UX
specs are [`V1-UI-UX.md`](V1-UI-UX.md), [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) and
[`HUMAN-CONTROL.md`](HUMAN-CONTROL.md); **no UI is implemented yet** `[C]`.

## 6. Three horizons

### Horizon A — delivered and measured (pilot 0.0.1)

What exists today, with the Rowser profile where noted `[C]`:

- A Rust control plane and MCP relay over Chromium (CDP/extension, protocol v3) and
  Firefox/Zen (WebDriver BiDi, beta).
- Isolated Raptors: one headless Chromium process per identity, loopback DevTools,
  temporary `0700` profile, per-Raptor Flank (proxy, timezone, locale, UA, viewport, geo).
- Hunt: bounded scheduler, barrier/`CollectAll`/`FailFast`/timeout/drain, supervisor refill
  on `driver_lost`, metadata-only telemetry.
- Imprint: ChaCha20-Poly1305 envelope with AAD and sha256, clone between isolated Raptors;
  cookies and local/sessionStorage; IndexedDB declared partial.
- Perception: `ax_snapshot` (`compact`/`aria`/`ax`), `act` by ref, on-demand SoM; median
  92.30% token reduction over a 12-page corpus (`o200k`, provisional target).
- Flare/HumanControl: native per-Raptor pause, single-use token, WS stream, crop, input
  pump, multi-operator arbitration.
- Vault: blind fill, TOTP RFC 6238, capability/lease/replay, zeroizing registry, closed
  audit fields; durable metadata-only replay store opt-in by env.
- Measured capacity: 4 concurrent Raptors safe on the shared host; wave 6 failed on the
  shared pid cgroup (so ~6 is not a capacity number); PSS p50 ~231–245 MB, p95 ~372–381 MB
  per Raptor; hunt admission control is bounded (4–8 + queue).
- Measured detection: 216 sessions, **40.1% blocked**, attribution to tells **not proven**.
- Product profile: the `rowser` binary runs the Rowser profile by default (46/47 tools) while
  the legacy `browse`/`ephemeral-browse` aliases keep 35/36; read-only `rowser doctor [--json]`
  and the `deploy/` artifacts exist. Installing the daemon and switching the live relay remain
  operator gates.
- The last measured full gate is @ `9f14af6` (2026-12-16): F 0 / G1 0 / G2 EXIT 0 1439 passed /
  0 failed / 2 ignored / DOC 0 (14 real warnings, 0 fatal), MCP counts 35/36 OFF and 46/47 ON,
  protocol v3. A green gate is not formal acceptance: acceptance is the operator's and is
  not declared by this document.

Horizon A is a working, measured browser control plane. It is **not** a finished product:
no UI, no GA, no `//content`, no demonstrated >100 Raptors/host.

### Horizon B — R&D, explicitly gated

Each item below is a question with a measurable answer, not a feature promise.

| Track | Question | Gate / current evidence |
|---|---|---|
| **Engine depth (CEF / `//content`)** | Does an embedded engine measurably beat the CDP/headless path on the things that matter (tells, parity, AX, RSS)? | §12-6 **not closed**. CEF prebuilt `156.0.35+…8078.149` measured and recommended; a **CEF runtime spike was executed on 2026-12-16** (headless host speaking HostOp JSONL v1, driven through `ContentEngine`/`HostBackend`; AX unsupported) but there is still **no production engine and no browser parity**, and `//content` is not built ([`CEF-RUNTIME-SPIKE.md`](research/CEF-RUNTIME-SPIKE.md), [`P6-ENGINE.md`](research/P6-ENGINE.md), [`ENGINE-EVAL.md`](research/ENGINE-EVAL.md)). The next honest step is the operator decision on the §12-6 criterion, not a promise. |
| **Scale** | What is the real Raptors/host ceiling without a shared pid cap, and what admission policy keeps it safe? | Today 4 measured safe; wave 6 failed at the shared pid cgroup; **>100 never demonstrated**; memory planning says 22 (8 GB) to 81 (25% of host) ([`P6-01-CORPUS.md`](research/P6-01-CORPUS.md), [`CAPACITY-ADMISSION.md`](research/CAPACITY-ADMISSION.md)). Measure on a dedicated host before claiming any number. |
| **Egress and anti-bot** | How much of the 40.1% is IP reputation and how much is headless tells? | Single egress; the same tells appear in blocked and ok sessions; curl from the same host already got 403 from several sites. Needs controlled egress, never stealth. |
| **Product surface** | Can Rowser be the default profile, a daemon and a real UI rather than a flag? | Profile default ON and the read-only `doctor` are delivered (2026-12-16); the daemon install/live relay switch is an operator gate and the UI is spec only ([`V1-BACKLOG.md`](V1-BACKLOG.md)). |

Horizon B closes only with numbers and an operator decision. The honest rule: an item
moves from dream to claim only when its gate in [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md)
§6 has evidence.

### Horizon C — the revolution `[P]`

If the gated work succeeds, Rowser becomes the browser layer of agent swarms in a
**private cloud**: every agent gets an isolated Raptor; identities persist and move as
encrypted Imprints; secrets never leave the Vault; humans supervise by exception across a
queue of challenges; and every action is auditable in metadata-only form. Teams could run
hundreds of parallel identities on their own infrastructure, with the same contracts as a
single Raptor.

This is the ambition that justifies the project. It is also the part with the least
evidence today: multi-tenant hosting, durable state, >100 scale, the engine choice and the
product UI are all Horizon B questions first. No date, no GA and no `//content` promise is
attached to Horizon C.

## 7. What Rowser does not claim

Anti-claims, kept in sync with [`LIMITATIONS.md`](LIMITATIONS.md):

- **Not GA.** Pilot 0.0.1; V1 consolidation ≠ general availability; acceptance is the
  operator's.
- **No `//content` runtime and no CEF production engine.** No Chromium embedder was built; a
  CEF runtime spike ran on 2026-12-16 (AX unsupported), which is not browser parity.
- **§12-6 is not closed.** The three triggers are not all proven or signed.
- **No >100 Raptors/host claim.** The measured ceiling on the shared host was 4 safe.
- **No stealth claim.** 40.1% blocked is a measurement, not a bypass result; Rowser does not
  promise to defeat anti-bot systems and does not solve CAPTCHAs.
- **No fake metrics.** `64 slots`, `65%`, `0m42s` and `0 Flares` in concept art are
  illustrative copy, not telemetry.
- **No UI claim.** The web/mobile console is a specification and prototype, not a shipped
  product.
- **No full-browser-cloning claim.** Imprint covers cookies and web storage; IndexedDB is
  explicitly partial.
- **No whole-stack sandbox claim.** The extension profile is visible, page content reaches
  the MCP client, and `execute` is not an OS sandbox.

## 8. How progress is judged

Ambition without measurement is marketing. The measurable gates live in:

- [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md) §6 — the resolution plan (P0/P1/P2) with
  acceptance evidence for capacity, egress attribution, CEF runtime, profile/daemon and
  documentation canon.
- [`P6-ENGINE.md`](research/P6-ENGINE.md) §7 — the item-by-item §12-6 table.
- [`ROADMAP.md`](ROADMAP.md) §12 and [`V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md) §1 — the
  per-phase honest state.
- [`V1-BACKLOG.md`](V1-BACKLOG.md) §5 — decisions that remain the operator's.

A claim is allowed when a cited measurement in one of those documents supports it, and is
removed when it does not. That rule is the vision's only non-negotiable part.

## 9. Links

- Capacity, cost and trust: [`CAPACITY-AND-TRUST.md`](CAPACITY-AND-TRUST.md)
- State per phase: [`V1-CONSOLIDATION.md`](history/V1-CONSOLIDATION.md) · [`ROADMAP.md`](ROADMAP.md)
- Limits and backlog: [`LIMITATIONS.md`](LIMITATIONS.md) · [`V1-BACKLOG.md`](V1-BACKLOG.md)
- Engine: [`P6-ENGINE.md`](research/P6-ENGINE.md) · [`ENGINE-EVAL.md`](research/ENGINE-EVAL.md) · [`P6-01-CORPUS.md`](research/P6-01-CORPUS.md)
- Security and humans: [`SECURITY.md`](SECURITY.md) · [`HUMAN-CONTROL.md`](HUMAN-CONTROL.md) · [`VAULT-AUDIT.md`](VAULT-AUDIT.md)
- Product surface: [`V1-UI-UX.md`](V1-UI-UX.md) · [`PRODUCT-VISUAL.md`](PRODUCT-VISUAL.md) · [`V1-VISUAL-DISCOVERY.md`](V1-VISUAL-DISCOVERY.md)
- Architecture and research: [`ARCHITECTURE.md`](ARCHITECTURE.md) · [`RESEARCH-MODERN-BROWSERS-AGENTIC.md`](research/RESEARCH-MODERN-BROWSERS-AGENTIC.md) · [`RESEARCH-INFRA-HOSTING.md`](research/RESEARCH-INFRA-HOSTING.md)
- Docs index: [`README.md`](README.md)
