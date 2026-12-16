# Rowser — Rust Workflow × Browser Automation × UI/UX for Non-Experts (research, 2026-12-15)

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> **Status:** research/docs. It preserves the thesis and steps A–D of the operator note
> ("Consolidated Workflow: Rust × Browser Automation × UI/UX for Non-Expert Users",
> external research without access to the repo) and refines each statement against the real
> scope and moment: `rowser-integration` @ `bfc1628`, Phase 4 measured technically with
> caveats, **no UI**. It implements nothing, changes no phases/gates and invents no
> primitives. Markers: **[E]** measured/read in this lane · **[C]** local code/doc ·
> **[P]** proposal (not a fact nor a measurement).
> It links, without rewriting: [`RESEARCH-INTERVENTION-BRIDGE.md`](RESEARCH-INTERVENTION-BRIDGE.md)
> (bridge/exception queue; C1–C8; gap C3), [`RESEARCH-BRIDGE-ARCHITECTURE.md`](RESEARCH-BRIDGE-ARCHITECTURE.md)
> (reason/execution/queue/human boundary; handoff semantics; metadata-only
> observability; Native Messaging not adopted without trigger/ADR),
> [`PRODUCT-VISUAL.md`](../PRODUCT-VISUAL.md) §1–§8 (mobile+desktop; C9–C15; UI nonexistent),
> [`HUMAN-CONTROL.md`](../HUMAN-CONTROL.md), [`SECURITY.md`](../SECURITY.md),
> [`CDP-LIMITS.md`](CDP-LIMITS.md), [`ROADMAP.md`](../ROADMAP.md) §12/§14/§15.
> No secret/PII/real handle in any example — only placeholders and `vault://…` refs.

## 1. Central thesis (preserved from the operator note)

Combine a **Rust engine+bridge** (low overhead, strong typing, lifecycle,
concurrency/streams without a heavy runtime) with **UI/UX patterns for non-experts**
(conversational/assistive, Gemini-like): the system runs the flow on its own in the
background, translates technical complexity into human language and interrupts the
person **only on an exception/high-impact case** — CAPTCHA, login/2FA, secret/TOTP
approval, explicit handoff to the conventional browser.

Refinement [E]/[C] on the thesis, in one sentence: the Rust engine already exists and is the
measured part; the "translate for the layperson" layer **does not exist as UI** — what exists
is the closed state/audit vocabulary from which a deterministic translation can be
built later (§5), and building that translation from closed metadata (never from page text
or a free LLM) is a security requirement, not copy taste.

## 2. End-to-end anatomy (A–D preserved, verified)

### A) Preparation/isolation

Operator note: the runtime coordinates isolated sessions/contexts via CDP or
WebDriver BiDi (and, with extensions, Native Messaging with size+JSON framing
over stdio, logs to stderr/file so as not to corrupt the channel);
autonomy budget and low noise; translation of technical state (network,
DOM/AXTree, session, queue) into readable states without jargon.

Verification [E]/[C]:

- **15 crates** `browse-*` + `rowser-*` (9 `browse-*` incl. the `browse` binary +
  6 `rowser-*`: flare/imprint/pack/raptor/stream/vault), workspace **v0.4.0**
  (`rust/Cargo.toml`). Headless Chromium **process-per-Raptor** via CDP
  (`browse-cdp`) and **protocol v3** extension (`EXTENSION_PROTOCOL_VERSION = 3`);
  Firefox via **BiDi** (`browse-bidi`). Relay/extension **without**
  `Target.createBrowserContext` (refused `-32000`; guardrail in
  `browse-relay/src/guardrails.rs`) — isolation is the process, not
  BrowserContext ([`CDP-LIMITS.md`](CDP-LIMITS.md) §4; correction C2 of
  `RESEARCH-INTERVENTION-BRIDGE.md`).
- **Native Messaging is not used** [E]: `public/manifest.json` without the
  `nativeMessaging` permission; no `connectNative` in the code; Native Messaging
  crate/example outside `Cargo.lock`. Inherited decision: **do not adopt without
  trigger + ADR + bench** against the current HTTP/WS relay
  ([`RESEARCH-BRIDGE-ARCHITECTURE.md`](RESEARCH-BRIDGE-ARCHITECTURE.md) §4). The
  framing lesson from the note is recorded as a future requirement: if it is ever
  adopted, **logs to stderr/file, never to the channel** (stdout corrupts the
  size+JSON framing).
- **`//content` only Phase 6/P6-03, untouched** [C]: phases 0–5 are CDP/extension/BiDi;
  P6-01 measured on 1 host, formal corpus ≥200 sessions pending
  ([`ROADMAP.md`](../ROADMAP.md) §12-Phase 6; correction C9 of `PRODUCT-VISUAL.md` §8.4).
- **Autonomy budget / low noise** [C]: exists as a resource limit,
  not as an interruption budget — `PackLimits {max_raptors: 16,
  max_contexts: 32, max_cdp_inflight: 128}` (defaults, `rowser-pack/src/limits.rs`)
  with RAII semaphores; with nothing pending, the bridge screen should stay calm
  ("Nothing waiting for you", `RESEARCH-INTERVENTION-BRIDGE.md` §5). An
  **interruption** budget (how many times the person may be woken, quiet hours) does not exist
  — gap handled in §7 [P].

Technical state → readable: see the deterministic table in §5. The raw material is already
metadata-only and closed by design: `LeaseState`/`RaptorState`/`HuntStatus`
are `snake_case`-serialized enums; audit uses closed fields
(`AuditRecord`, `EventLog`, `VaultAuditRecord`) — ids, origin, state, time,
outcome; never token, typed text, cookie, secret or frame
(`rowser-stream/src/state.rs:143-154`, `rowser-flare/src/audit.rs`,
`rowser-vault/src/audit.rs:169-178`).

### B) Trigger detection / minimal intervention

Operator note: pause only on an explicit low-confidence trigger/anti-bot
block/sensitive/irreversible action — CAPTCHA/slider/visual challenge;
login/2FA/TOTP/unlock/secret confirmation; high-impact actions (submission,
payment, account/permission change).

Verification: the first two groups **exist**; the third **does not exist as a
business gate** — it is the biggest gap in this section (§6) [E]/[C]:

| Trigger | Real primitive | Status |
|---|---|---|
| Interactive anti-bot challenge | `browse-page/src/challenge.rs`: `classify()` by vendor/kind (`cloudflare`, `perimeterx`, `datadome`, `akamai`, `imperva`, `aws-waf`, `hcaptcha`, `recaptcha`, `generic` × `interactive`/`non-interactive`/`block`); `detect()` waits for `non-interactive` up to the budget (`wait_ms()`, env, default 15 s, cap 60 s) and recommends `handoff` or `stop` | Exists [C] |
| HITL pause per Raptor/tab | `request_flare` unified with `HumanControl` via `FlareActor` (sole owner of the lease); in-tab card/WS stream; `GatedTab` + `protocol_send` gate in dispatch and nested `execute` via `check_lease` (`browse-script/src/host.rs`, `browse-relay/src/browser.rs`) | Exists; technical acceptance with caveats (§3) [C] |
| Login/2FA/consent (human) | `human_control` with `challenge_kind` closed in the tool (`captcha`, `2fa`, `consent`, `generic` default — `browse-relay/src/human_control.rs`) + `Paused` lease awaiting a human | Exists as takeover; there is **no** generic "login page" detector — the caller/agent declares the kind [C] |
| Secret/TOTP | `vault_fill` delegates to blind `fill_secret` (ref `vault://…`, `[hidden: N characters]`); `vault_totp` RFC 6238 single-use, code only inside a zeroized `SecretValue`; the live wiring emits a `VaultAuditRecord` per outcome (`browse-relay/src/serve.rs`, `log.rs`) | Exists [C] |
| **High-impact action** (submission/payment/account/permission change) | — | **No business gate exists.** There are mechanism guardrails (per-tab read-only, write lease, pause gate, destructive CDP prohibitions in the relay) but **no semantic classification of the page action**. Safe proposal in §6 [P] |

Distinction the UX must preserve [P]: **low-confidence trigger** (the system
does not know whether it can proceed — CAPTCHA, unknown challenge) ≠ **irreversible action**
(the system knows what it will do and the effect does not come back — submit, pay, change
permission). The first asks "solve it for me"; the second asks "confirm with
origin, scope and expiration visible". Mixing the two in the same copy is the error to
avoid (§6, UX-03/UX-07).

### C) UI/UX for non-experts (Gemini/HITL)

Operator note: calm state by default (nothing pending = clean screen, no raw logs);
suggestion/confirmation/execution + quick-action chips; show the why
in 1 short sentence + minimal context + balanced-weight actions
(Solve/Approve, Skip/Cancel, Take over in browser), countering automatic clicking
from automation bias; progressive disclosure (session IDs, process
origin, logs, engine state collapsed under optional sections).

Refinement [C]/[P]:

- **There is no UI today** — neither mobile, nor desktop, nor bridge. `PRODUCT-VISUAL.md`
  §1–§8 and `RESEARCH-INTERVENTION-BRIDGE.md` are concepts/wireframes (C12/C15:
  numbers like `64 slots`, `65%`, `0 Flares` are illustrative, with no telemetry
  behind them). Everything in this section is **spec for the future product layer**
  (Phase 7/H7-06 + private cloud), not a description of an existing screen.
- Patterns that stay [P]: calm by default; **one** active item at a time; why in
  1 short sentence derived from a closed template (§5); quick-action chips;
  progressive disclosure for ids/logs/engine state.
- Automation-bias countermeasure, hardened [P]: the "one click approves" default is the
  enemy. For an ordinary item (challenge), Solve/Skip with balanced visual weight.
  For a secret or high-impact item, there is **no** single optimistic primary
  button: the screen shows origin + scope + expiration + `vault://` ref
  (never the value) and requires explicit confirmation (§6). Skipping records an
  outcome in the metadata-only audit — skipping is never silent
  (`RESEARCH-INTERVENTION-BRIDGE.md` §5: forbidden transitions).
- What the screen **never** shows [E] (guardrails, [`SECURITY.md`](../SECURITY.md)):
  secret value, TOTP code/seed, takeover token (OOB, single-use),
  password in cleartext — **B10**: with a revealed field, no
  snapshot/screenshot/recording/HAR/eval of the tab; pixels are not redacted, the only
  protection is not capturing/publishing (B10 wired in the stream via `FrameGate`).

### D) One-off resolution, browser handoff and resume

Operator note: the person resolves only the queued item and the runtime resumes from
the exact point; redirection to the main browser (full broadcast)
with the extension installed, with a warning that full human broadcast is not
recommended for large automations; understandable outcome and return to the
pipeline or clear termination.

Refinement [C]: deterministic resume **exists in the engine** — `release` →
`verifying` → `resumed` (terminal for this challenge), siblings never stop
(`flare_acceptance`: 3 real Chrome Raptors, A pauses/resumes, B/C complete;
caveat: headless card, no real operator — H7-15 remains open). The
**full-broadcast redirection to the main browser does not exist**
(gap **C3**): today there is takeover per Raptor/tab via `rowser-stream` (WS/JPEG
loopback, OOB token) and a lent tab via the extension (legacy `handoff`,
`lent`) — two separate worlds, separate profiles, **nothing migrates**
cookies/tabs/state between them (§8). Drawing the C3 button as if it existed is
forbidden by the bridge research itself: either disabled with a gap badge, or
omitted until a decision (§10).

## 3. Real moment (2026-12-15, `rowser-integration` @ `bfc1628`) [E]/[C]

| Piece | Measured state | Honest caveat |
|---|---|---|
| Engine | 15 crates, v0.4.0; CDP process-per-Raptor + protocol v3 extension + BiDi; 35 default tools, Rowser flag OFF intact | No `createBrowserContext` in the relay/extension; `//content` Phase 6/P6-03 untouched |
| Phase 4 — HITL pause | `request_flare` unified with `HumanControl` (`FlareActor`); in-tab card / WS stream; lease per `(raptor, tab, origin)`; `GatedTab`/`protocol_send` gate + nested `execute` via `check_lease`; single-use OOB token **renewable** in expired `Paused` (`auth_renewed`, `view:"renewed"`, `token_renewed:true` — pause deadline untouched); B10 in the stream; metadata-only single-host `PauseJournal` (atomic 0600, reap after restart); audit reconciliation `EventLog`/`AuditRecord`; `flare_acceptance` 3 real Chrome Raptors | Phase 4 **not declared closed** (`ROADMAP.md` §12): formal operator acceptance caveats; headless card ≠ real operator (H7-15); token×pause TTL/in-memory key/single-host journal open |
| Phase 5 — vault | `ScopedSecretRegistry` per tab (zeroize/quotas) + closed-field `VaultAuditRecord` **live on the path** (dispatch emits per `fill_secret`/`vault_fill`/`vault_totp` outcome) | Recorded divergence: `VAULT-AUDIT.md` (p5-wiring) marks G1/G2 **closed on the live path** with residuals (Raptor component fixed to `"tab"` per instance; `jti_hash` omitted in dispatch; internal `execute` without an audit line); the text of `ROADMAP.md` §12-Phase 5 and `SECURITY.md` still says "wiring pending". This lane **does not edit** those docs (out of scope); the code truth is the one from p5-wiring |
| Phase 3 — perception | AX/SoM (`ax_snapshot`/`act`), perception tokens measured | Not a UI surface; it is the raw material a future Raptor card would summarize |
| Phase 6 | P6-01 baseline 1 host (Chrome 159); formal corpus ≥200 sessions **pending** | P6-02 only with a measured trigger; P6-03 = operator decision |
| UI/product | **Nonexistent.** Concepts: `PRODUCT-VISUAL.md` (mobile §3 + desktop §8, C9–C15), bridge (`RESEARCH-INTERVENTION-BRIDGE.md`, C1–C8) | None of the concept numbers (64 idle, 0 Flares, 65%, 0m42s) has real telemetry behind it (C11/C12/C15) |

## 4. The 4 critical points (preserved) → where they are handled

1. **Handoff/return friction** — state/session predictability when the
   human takes over the tab and returns to the flow → §8 (separate profiles, C3 gap, resume).
2. **Anti-fatigue in queues** — group/prioritize blockers by process/urgency
   without interrupting at the wrong time nor ignoring critical ones → §7 (the real queue today is by
   lease, without a UI queue; `wait_ms`/`depth` are gaps to derive, not fields).
3. **Translation limits without losing context** — summarize the reason without hiding
   the essential for a safe decision → §5 (deterministic template of closed
   metadata + never-hide list) and §6 (high impact).
4. **Scale boundary** — signal the limit between one-off supervision and high
   volume → §9 (mandatory copy C11/C12/C15, real `PackLimits` vs mock).

## 5. Translating technical → lay state (deterministic, closed metadata)

**Golden rule [P, requirement for any future UI]:** every sentence shown to the
person is assembled from a **deterministic template** fed **only** by
closed engine metadata (state enums, closed `challenge_kind`, normalized origin
`scheme://host`, timestamps, opaque ids, enum outcomes). Never:

- page text (title, detector `signal`, body) — the page is untrusted input:
  prompt injection, spoof ("your bank asks…") and PII leak through it;
- free LLM text about the page — same risk class, plus
  non-determinism;
- secret value, TOTP code, token, or any field outside the closed
  set (audit already rejects extra/duplicate fields: `VaultAuditRecord::
  from_field_pairs`, 7-field `EventLog`).

Displayable origin = output of `origin_of()` (`browse-page`/`challenge.rs`):
`scheme://host[:port]`, without userinfo/path/query/fragment (path may carry a
token). Detector vendor/kind are closed enums — displayable; `signal` (text
of up to 160 chars derived from the page) is **not** displayable to the layperson.

### 5.1 `LeaseState` (9 states — `rowser-stream/src/state.rs:30-49`)

The UI strings below are template keys localized to PT-BR/EN (i18n note in §5); the English wording is shown.

| Real state | Plain language | Person sees / does |
|---|---|---|
| `running` | Running | Nothing — calm screen, nothing pending |
| `challenge_detected` | Needs your attention | Item enters the queue; no action required yet |
| `handoff_requested` | Waiting for you | "The work stopped only in this process. You can resolve it whenever you want." |
| `paused` | Waiting for you | Same + time left until it expires (derived from `expires_unix`) |
| `human_active` | You're in control | "Hand back control when you're done — the work continues on its own." |
| `verifying` | Handing back | Transient; actions disabled (anti double-click) |
| `resumed` | Done — continuing on its own | Closes the item; the next one in the queue visibly takes over |
| `failed` | Couldn't be completed | Closed reason (`outcome`: e.g. `human_disconnected`, revoked); never free text |
| `expired` | Expired | "This request ran out. If you still need it, the work will ask again." — never reactivate an expired token |

`agent_paused=true` in `handoff_requested|paused|human_active|verifying` is the
only part the copy must reflect as a consequence ("only this process stopped; the others keep going") — a fact proven in `flare_acceptance`, not a promise.

### 5.2 `RaptorState` (5 — `rowser-raptor/src/state.rs:12-26`) and `HuntStatus` (5 + modes)

| Real | Plain language |
|---|---|
| `Ready` | Ready |
| `Busy` | Working |
| `PausedForHuman` | Paused, waiting for you |
| `Failed` | Having a problem (detail only under progressive disclosure) |
| `Closed` | Closed |
| `HuntStatus::Completed` | Completed |
| `HuntStatus::PartialFailure` (`CollectAll`) | Completed with failures in part |
| `HuntStatus::FailedFast` (`FailFast`) | Stopped at the first failure |
| `HuntStatus::Cancelled` | Cancelled |
| `HuntStatus::TimedOut` | Timed out |

Modes `CollectAll`/`FailFast` never appear raw to the layperson; they become the consequence
("the other processes keep going" × "the set stopped at the first failure").

### 5.3 `challenge_kind` (closed in the tool) + detector kinds + fill/TOTP outcomes

| Closed metadata | Plain language (template) |
|---|---|
| `challenge_kind=captcha` | "Security check (visual challenge)" |
| `challenge_kind=2fa` | "Two-step confirmation" |
| `challenge_kind=consent` | "Your permission is needed" |
| `challenge_kind=generic` (default) | "Something needs your hand in this process" |
| detector `kind=interactive` | "The site is asking for a check that only a person can solve" |
| detector `kind=non-interactive` | (silence — the system waits out the `wait_ms` budget on its own; it only becomes an item if it does not clear) |
| detector `kind=block` | "The site refused the visit. We won't insist." (`stop` recommendation; never a retry loop — §B) |
| `vault.fill_succeeded` | "Credential applied without showing the value" |
| `vault.fill_refused` + closed `reason` | "We did not apply the credential: {closed reason}" |
| `vault.unavailable` | "Vault unavailable right now" |
| `vault.registry_cleared` | (progressive disclosure only) |
| TOTP approved | "Confirmation code applied once" — **never** the code |

### 5.4 Never hide (even when summarizing)

Origin (`scheme://host`), irreversible action when declared (§6), scope of the
request (which process/Raptor, in product language), expiration (time
left until `expires_unix`), ref `vault://<app>/<name>` (only the ref — **never the
value**), and B10 (if the screen cannot show/capture due to a revealed password, it says
so instead of a mysterious empty screen). Progressive disclosure [P]: session/challenge
ids, `tab_hash`/`jti_hash`, audit logs, engine state
(`PackLimits`, semaphores) go under "Details", collapsed by default — with
PT-BR/EN i18n in the templates (keys per state/kind, never translation of page
text). Future objective tests: golden templates per state (UX-01/UX-07).

## 6. Triggers and high-impact policy (gap + safe proposal)

### 6.1 What exists

Mechanism, not business: per-tab read-only refuses destructive CDP commands;
write lease (`OPENCODE_BROWSER_LEASE_ENFORCE`) refuses writes without ownership;
pause gate refuses page tools during takeover (minimal bookkeeping allowlist);
B10 refuses capture with a revealed password; `fill_secret` blind and
single-use. None of this knows that a click on "Pay" differs from a click
on "Next" [E].

### 6.2 What is missing

No policy declaration "this action is high impact" in Hunt/Pack/tool.
Heuristics over page text ("the button says Pay") is explicitly **rejected**
as a design [P]: text is spoofable, changes by language/site and becomes arbitrary JS
in disguise — forbidden by the intent guardrail (`PRODUCT-VISUAL.md` §6.1:
intent never becomes arbitrary JS/CSS).

### 6.3 Safe proposal [P] (becomes UX-03; depends on operator decision)

1. **Explicit declaration at the source:** whoever builds the Hunt/Pack declares, via a
   closed enum, the class of each step/action (`read_only`, `interact`, `submit`,
   `payment`, `account_change`, `permission_change`) — or a per-
   (origin, action) allowlist grant. No declaration = minimal class; never infer
   from the page.
2. **Gate before the action:** a high class requires Flare approval (`human_control`)
   with the card showing origin, scope, expiration and consequence in a closed
   template ("You are about to confirm a payment on this site. This cannot be
   undone.") — never from page copy. Single-use approval,
   audited like the existing lease/vault events.
3. **No arbitrary JS:** the declaration is structured data validated as
   `HuntRequest` (ids/url/flank), not code; the existing `act` already refuses
   page CSS selector/name/id and revalidates the target before dispatch — the policy
   leans on that seam, it does not open another.
4. **Low confidence ≠ irreversible:** CAPTCHA/unknown pauses to solve
   (§B/C); high impact pauses to **confirm** (greater friction, no "approve all"
   shortcut, no auto-advance). Confusing them = hiding risk.

## 7. Anti-fatigue flow/queue (real today × proposal)

### 7.1 Real [E]/[C]

- "Queue" today = the set of leases per `(raptor, tab, origin)` (+ the
  `PausedForHuman` pause of that Raptor); same session/challenge → `busy`. Triple
  metadata-only audit: stream `AuditRecord` (`start|take_over|auth|
  resume_auth|auth_renewed|release|revoke|fail|expire|disconnect|
  auth_failed`), flare `EventLog`, `VaultAuditRecord` per fill outcome.
- **Does not exist:** unified UI queue, prioritization, grouping by process,
  notification with quiet hours, queue aging, `enqueued_at`/`wait_ms`
  (queue)/`priority`/`group` fields in the lease. Real `LeaseView` fields:
  `protocol, challenge_id, raptor_id, tab_id, origin, challenge_kind, state,
  created_unix, expires_unix, outcome?`. From `VaultAuditRecord`: closed event
  + Swarm ids/**hashes** + closed `reason`.
- Anti-false-gap nuances [E]: (a) `wait_ms` **exists**, but it is the challenge
  probe wait budget (`OPENCODE_BROWSER_CHALLENGE_WAIT_MS`, default
  15 s) and `waitedMs` measures the probe wait — **not** intervention-queue aging;
  (b) `ResourceSnapshot.waiting` measures `PackLimits` semaphore wait
  (Raptors/contexts/CDP) — **not** human-queue depth;
  (c) time-in-queue and time-until-expiration are **derivable** from `created_unix`/
  `expires_unix` + client clock, but no aggregate (`depth`,
  queue `wait_ms`) is emitted today. UX-02 starts by deriving, and only asks for a new
  field if derivation is not enough.

### 7.2 Proposal [P] (becomes UX-02; read model over existing metadata first)

- **Order:** active first (what is `paused`/`human_active`); the rest by
  derived urgency: shortest time-until-expiration first; tie-break by arrival
  (`created_unix`). Never silently reorder an item the person is already
  viewing — regroup only at the edge (a new item enters grouped; the active item does not jump).
- **Grouping by process:** items of the same Raptor/Hunt collapse into one card
  ("2 things in this process: 1 now, 1 next"); resolving the active one promotes
  the next **visibly** (no silent auto-advance beyond that promotion).
- **Anti-fatigue without hiding critical items:** 1 notification per burst (summary
  "N things waiting", not N alerts); quiet hours are **scheduling of
  the notice**, never of expiration — a critical item near expiration breaks the
  silence 1 time, with the reason in a closed template; notification rate limit
  with a declared cap. Symmetric risk recorded: summarizing too much = missing
  the deadline (lease expires in minutes); alerting too much = fatigue and automatic clicking.
  The balance is an operator policy (§10), not a default hidden in the code.
- **Never:** auto-resolve CAPTCHA/secret, approve due to no response,
  or treat `expired` as partial success. Expired = leaves the top; if the job
  re-requests it, it enters as a new request.

## 8. Handoff and return (real semantics × expectation to design)

### 8.1 Real [C]

- **Separate profiles, nothing migrates:** Raptor tab (isolated process, own
  profile) × operator's main-browser tab (protocol v3 extension,
  still named **"OpenCode Browse" 0.4.0** — rename pending, C1) × **lent** tab
  (`lent` via the extension, pause via legacy `handoff` with a message
  on the tab). Cookies/login from one world do not appear in the other.
- **Native takeover:** `human_control request → take_over` (single-use OOB
  token, renewable if the `Paused` pause is still alive and the token expired) →
  `human_active` → `release` → `verifying` → `resumed`. Siblings keep going the whole
  time. Disconnection without release: short grace (5 s) → resume with ticket or
  `failed/human_disconnected` + revocation. Single-host `PauseJournal` persists
  minimal metadata for the post-restart reap (a live lease is not resumable without the
  in-memory key — say so, do not hide it).
- **Gap C3:** redirecting the "full broadcast of all tabs" to the main browser
  **does not exist**. The bridge banner is a concept spec: disabled
  with a gap badge or omitted until a decision (§10). Takeover per tab/Raptor exists;
  "all tabs" does not.

### 8.2 Expectation to design [P] (becomes UX-05)

Expectation copy in a closed template, before any takeover:

- "You're taking over **only this process**, in its own session. Nothing in your
  main browser changes, and what you do here does not go back to it."
- "If you close this screen, the request keeps waiting until {time} and then
  expires — the work doesn't break; it asks again if it still needs it."
- "When you hand back control, the work continues from the exact point where it stopped."
  (only where the lease guarantees it; in the `lent`/extension world the sentence is different:
  "the tab goes back to you" — never mix the two contracts in the same copy.)
- Return = plain-language record of the closed audit: who/when/which
  outcome (`resumed`, `failed`, `expired`, `vault.fill_*` with a closed `reason`),
  without content. Contract divergence between the two worlds is
  exactly the friction of critical point #1 — the UX must name it, not remove it
  by cosmetics.

## 9. Honest scale boundary

- **Mandatory and non-hideable copy** (already fixed in the bridge research,
  inherited here): "Not recommended for large automations — use only for
  one-off supervision. Headless Rowser handles fast execution in the background."
  Scale = isolated headless in the background; human = one-off exception. Continuous
  supervision of dozens of Raptors by broadcast is a product anti-pattern
  (I/O bottleneck, state contamination, loss of isolation —
  `RESEARCH-BRIDGE-ARCHITECTURE.md` §1).
- **Real numbers vs mock** [E]: real default `PackLimits` = 16 Raptors /
  32 contexts / 128 CDP in flight, with `ResourceSnapshot {active, waiting, peak,
  max}` per resource. Mock of the concepts (C11/C12/C15): `64 isolated Raptors
  idle`, `0 Flares`, `65%`, `0m42s`, `● Pack ready · N slots` — **none has an
  endpoint/telemetry today**. Rule: a number only enters the screen when there is
  metadata-only measurement behind it; no fake telemetry, no decorative counter.
- **Limits the copy cannot hide:** process-per-Raptor (cost per
  process), in-memory lease + single-host journal, WS/JPEG without TLS/WebRTC
  (loopback; WebRTC only with trigger/ADR — H7-08), token without a panel (OOB delivery
  via hook/webhook), no auth/tenancy/billing (product layer/private cloud,
  operator decisions). Future metrics: metadata only (Swarm ids,
  state counters, times) — never content/secret/text.

## 10. What is valuable for the following phases (UX-01..07 [P] + do-not)

Prioritization for the product layer (Phase 7/H7-* + operator gates);
no item authorizes UI before the product/deploy gates, nor touches P6-03.

| ID | Actionable item [P] | Anchored in | Objective acceptance (future) |
|---|---|---|---|
| UX-01 | Deterministic layperson vocabulary/templates (§5.1–5.3) PT-BR+EN, from closed enums; golden tests per state/kind/outcome | `LeaseState`/`RaptorState`/`HuntStatus`/`challenge_kind`/`VaultAuditEvent` | No page/LLM string in the path; template snapshot per state |
| UX-02 | Anti-fatigue queue read model: group by process, urgency by derived expiration, 1 notification/burst, quiet hours for notices (not expiration) | §7; existing `created_unix`/`expires_unix`; new fields (queue `priority`/`group`/`wait_ms`) only if derivation is not enough | No new field first; then [P] |
| UX-03 | Declared high-impact policy (closed Hunt/Pack enum or allowlist per origin+action) with a Flare gate before submit/payment/change | §6; existing `act`/`check_lease` seam | No text heuristic; no arbitrary JS |
| UX-04 | Progressive disclosure + a11y + i18n: details (ids/logs/engine) collapsed; visible focus, targets ≥44 px, `aria-live`, keyboard, reduced-motion; PT-BR/EN by template key | H7-06; `PRODUCT-VISUAL.md` §6.6–6.7 | A11y checklist; i18n by template, not by page |
| UX-05 | Handoff/return with named expectation (§8.2): separate profiles, C3 as a labeled gap, deterministic resume, plain-language record of the closed audit | H7-03/H7-04/H7-15; `human_control` release→resumed | Copy distinguishes Raptor contract × lent tab |
| UX-06 | Scale honesty/real metrics: mandatory §9 copy; slots/`PackLimits` from `ResourceSnapshot`; C11/C12/C15 only with real metadata-only telemetry | `PackLimits`/`ResourceSnapshot`; H7-05 | Zero decorative numbers on screen |
| UX-07 | Determinism/copy security as a cross-cutting gate: lint/test that fails if a decision string comes from the page/free LLM, or hides origin/scope/expiration/ref/B10 | §5 golden rule; `SECURITY.md` | CI copy gate before any screen |

**Do not** (explicit): UI before the product/auth/deploy gates; free LLM
(or page text) generating decision copy; Native Messaging without
trigger+ADR+bench; `//content`/Phase 6 without P6-03; auto-click/auto-approval
on CAPTCHA, secret or high impact; hiding risk/expiration/`vault://` ref;
promising `createBrowserContext`, C3 redirect, C11/C12/C15 telemetry or
"Rowser extension" before they exist/are decided.

## 11. Gaps, risks, operator decisions, next step

### Gaps/risks

- **G-UX1 (largest):** high impact without a business gate (§6) — mechanism exists,
  semantics does not. Risk that the future UI "solves" it with a text heuristic.
- **G-UX2:** human queue without a read model (group/prioritize/anti-fatigue) — today
  only individual leases; fatigue × expiration is an undecided trade-off (§7).
- **G-UX3:** C3 (all-tabs redirect) and extension rename (C1) pending —
  the banner cannot promise a nonexistent destination.
- **G-UX4:** no auth/tenancy/OOB token panel, no UI/SDK (H7-05/H7-06),
  single-host journal, key/replay in memory — the product layer inherits
  all of this; honest copy (§9) is part of the design, not a footer.
- **Translation risk:** a template that simplifies too much hides origin/scope/
  expiration (unsafe decision); a template too loose reintroduces jargon.
  Mitigation: UX-01+UX-07 (closed + golden tests), §5.4 never-hide.
- Recorded documentary divergence (§3, Phase 5): `ROADMAP.md` §12/`SECURITY.md`
  lag behind `VAULT-AUDIT.md` p5-wiring — fixing it is its own lane, not this one.

### Pending operator decisions

1. C3: implement the full-broadcast redirect or retire the banner?
2. High-impact policy (§6.3): per-Hunt/Pack enum × allowlist per origin?
3. Anti-fatigue: quiet hours, notification cap and who may break the silence?
4. Rename "Rowser extension" (C1) and UI hostname/auth/tenancy (C13)?
5. Do C11/C12/C15 numbers become real telemetry (UX-06) or disappear from the copy?

### Next step

Decide the items above (starting with C3 and UX-03), then prototype the bridge
on top of the existing `human_control`/`request_flare`/`vault_fill`/`vault_totp`
with the UX-01 templates — C3 banner only with a real destination. Without a decision, this
document is the specification (research) of the layperson workflow, not a UI promise.

## References

`RESEARCH-INTERVENTION-BRIDGE.md` (C1–C8, C3), `RESEARCH-BRIDGE-ARCHITECTURE.md`
(Native Messaging §4, handoff §6, observability §7), `PRODUCT-VISUAL.md`
§1–§8 (C9–C15), `HUMAN-CONTROL.md` (§2 states, §13 limits), `SECURITY.md`
(B10 §2/§8, vault §8.2), `CDP-LIMITS.md` (no `createBrowserContext`),
`ROADMAP.md` §12 (per-phase readiness), §14 (Phase 7/H7-*), §15 (product),
`VAULT-AUDIT.md` (p5-wiring G1/G2 + residuals), `FLARE-AUDIT-TUNNEL.md` §8.
Code read in this lane: `rowser-stream/src/state.rs` (LeaseState/LeaseView/
AuditRecord), `rowser-raptor/src/state.rs`, `rowser-pack/src/{hunt,limits}.rs`,
`browse-page/src/challenge.rs` (kinds, `wait_ms()`, `waitedMs`, `origin_of`),
`browse-relay/src/{human_control,browser,serve,log,guardrails}.rs`,
`browse-script/src/host.rs` (nested `check_lease`), `rowser-vault/src/audit.rs`,
`public/manifest.json` (no `nativeMessaging`; "OpenCode Browse" 0.4.0),
`browse-relay/tests/flare_acceptance.rs` (3 Raptors, real Chrome). Method:
operator note preserved (§1–§4) and each statement verified against
`rowser-integration` @ `bfc1628` — divergences become explicit corrections (§2–§3), never silent edits.
