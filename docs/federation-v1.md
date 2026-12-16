# Federation v1 — one MCP, session-bound `lease`, `vault://`/`fill_secret`, HITL

> Fork addendum (ephemeral-browse): describes modifications to upstream
> `anomalyco/browse` @ `8901003`. MIT License (see `LICENSE`).
> Supersedes the count/session notes in `docs/federation-v0.md` where they
> differ; v0 remains the historical record of the `lease`-only slice.
> Base: branch `federation-mcp@987aaca` plus the integrated session /
> resolver / HITL commits on this branch. **The frozen ephemeral-v1 binary
> (`bdd22a5`) includes none of this slice** — rebuild to ship it.
>
> The close-out addendum (HITL S4b–S4d, opt-in lease enforcement, the HTTP
> resolver client and the production-like OpenBao drill) is summarized with
> its final gates and limits in `docs/federation-close.md`.

## 0. Tool counts (verified from code, `pdf` Labs off)

Counted from `rust/crates/browse-relay/src/surface.rs` (`EXECUTE_SURFACE`,
`tools()`) and the `tools()` registries linked by
`browse/src/relay.rs` `local_tools()` (relay 6 + page 18 + capture 11 +
`execute` 1):

| Surface | Count | Derivation |
|---|---|---|
| linked | 36 | 6 + 18 + 11 + 1 |
| Plain | 34 | linked − `execute` − `pdf` (Labs off) |
| Execute | 6 | `["execute","status","tabs","lease","job_status","job_cancel"]` — unchanged by this slice |
| all_mcp (All/CLI) | 35 | linked − `pdf` (Labs off) |

`lease` is Plain + Execute. `fill_secret` and `hitl` are **Plain (+ All)
only**: they are not Execute-surface entries (Execute clients reach other
tools inside `execute`'s in-process map, which is not a surface listing).
`browse tools` on the All surface lists 35 with `pdf` off. Before this slice
(`lease` only): linked 34 / Plain 32 / Execute 6 / all_mcp 33; before the
close-out slice: linked 35 / Plain 33 / Execute 6 / all_mcp 34. The 26
upstream tools remain intact; `lease` is the 6th fork addition,
`fill_secret` the 7th, `hitl` the 8th.

## 1. One MCP

There is exactly one MCP server: this fork's `browse mcp`. Session identity,
`lease`, `fill_secret` and `hitl` are adaptations of that same binary/config
— no wrapper, second server, service or Docker change. Rebuild/replace the
binary to ship.

## 2. Session identity → lease owner binding

```
MCP tools/call params._meta["ai.opencode/sessionID"]     (string, per-request)
  → validated [A-Za-z0-9._:-]{1,256}                     (browse-core)
  → OpenCode-Browser-Session header, tool calls only     (browse/src/relay.rs)
  → relay SessionClaim task-local                        (browse-relay/src/serve.rs)
  → lease_effective_owner                                (browse-relay/src/tools.rs)
```

- **Source:** `params._meta["ai.opencode/sessionID"]` on each `tools/call`,
  re-derived per request (never loop/pooled state, never era-gated on the
  MCP protocol revision), string-only. Non-string/absent/invalid → no
  header. Sent only on tool calls — never `tools/list`, `/instructions` or
  `GET /tools`. Validated **before** raw header insertion and re-validated
  at the relay (header-injection defence-in-depth, incl. unreadable
  present header bytes classifying as present-invalid, not absent).
- **Effective owner** for `acquire`/`renew`/`release` (`status`/`list`
  ignore claim and owner; output `owner` is the effective owner):

  | Relay claim | Rule |
  |---|---|
  | Valid session `s` | No explicit `owner` → `s`; `owner == s` → `s`; differs → error `owner must match the calling session` (generic, echoes neither value), checked before held-by-other |
  | Present-but-invalid header | → error `invalid session header`, with or without explicit owner (no legacy downgrade at the relay) |
  | Absent (CLI, stress, session-less MCP) | Legacy explicit `owner` required, allowlisted `[A-Za-z0-9._:-]{1,128}` (empty/control/space/`/`/`+`/non-ASCII/>128 refused generically) |

  Two-layer asymmetry is deliberate: the MCP proxy **drops** an invalid
  `_meta` value (→ absent → legacy path), while a **directly sent** invalid
  header is present-invalid at the relay → refused on mutations.
- **Logging:** the session is never a log field and never appears in
  non-lease tool output; lease refusals log generically (`lease refused`),
  and other tools' session-bearing error text is scrubbed. The one
  by-design disclosure is the lease `owner`/holder in the caller's own
  answer (`status`/`list`/holder errors).
- **What this is not:** authentication. Session is correlation among
  cooperating clients — any holder of the relay token can forge a valid
  session header directly over HTTP, and `lease status` teaches them the
  holder id. It stops an honest client naming another session as `owner`.
  The lease is **advisory by default**: no other tool checks it unless the
  opt-in gate below is on, leases/fencing are in relay memory (lost on
  restart, fencing resets), and there is no general tab ownership/policy
  beyond that gate.
  Nested `execute` → `lease` inherits the calling task's session scope.

### Opt-in lease enforcement (`OPENCODE_BROWSER_LEASE_ENFORCE`)

Read from the relay process environment per call. Unset, `0`, `false`,
`off`, empty or any unrecognized value = `Off` (advisory, behaviour
unchanged). `write` (also `1`/`true`/`on`, case/space-insensitive) or `all`
turn the gate on:

| Mode | Gated tools |
|---|---|
| `write` | `fill`, `fill_secret`, `click`, `type`, `press`, `select`, `upload`, `eval`, `execute`, `hitl` |
| `all` | the `write` set + `navigate`, `hover`, `drag`, `scroll`, `dialog`, `emulate`, `webmcp` |

`eval`/`execute` are in `write` because they can mutate the page, and
`execute` runs other tools in-process past the dispatch check. Never gated:
read-only `snapshot`/`wait_for`; bookkeeping/operator `status`, `tabs`,
`lease`, `settings`, `handoff`, `demonstrate`; lent user tabs; and calls
with no numeric `tab` argument (e.g. `navigate` opening a new tab). The
check runs at dispatch after tab resolution and before busy marking or page
work. Caller identity is the existing `lease_effective_owner` (valid MCP
session, else explicit allowlisted `owner`; invalid session or spoofed
owner refuse without naming either). Refusals are actionable
(`ToolOutput::error`) and name the holder/fencing to the caller; the relay
log records only `lease refused`.

**Deployment:** this is an opt-in setting, not a code default. The fork
ships `off`, and a deployment that wants the gate sets exactly
`OPENCODE_BROWSER_LEASE_ENFORCE=write` (or `all`) in the relay's
environment, then restarts the relay. The variable is listed in
`settings::SECURITY_VARIABLES`, so the `settings` tool reports it as
environment-only. Leave it unset unless a deployment needs the gate; unset
the variable and restart to return to advisory behaviour.

Honest limits: no mid-call re-check (a lease expiring during a long call
does not abort it); `hitl` is gated in `write`/`all` on every action
deliberately (its agent-driven start/click interact with the page one
writer at a time, and an `execute` wrapping it is gated too); session-less
CLI callers need the `owner` argument, which the CLI's own schema may not
pass yet; and enforcement still rests on a forgeable session header
(policy, not authentication).

## 3. `vault://` refs + `fill_secret` (generic resolver, no provider)

The public fork ships the `SecretResolver` trait and one generic client,
`HttpSecretResolver` (`browse-relay/src/http_resolver.rs`) — no OpenBao or
any provider-specific HTTP client. At relay startup
`OPENCODE_BROWSER_SECRET_RESOLVER_URL` (optional bearer in
`OPENCODE_BROWSER_SECRET_RESOLVER_TOKEN`) installs it into the process-wide
slot (`browse_relay::set_secret_resolver`, singleton relay); with no URL the
slot stays empty. **Unset = fail closed:** `fill_secret` refuses before
touching the page.

The client POSTs `{"ref":"vault://<path>","frame_origin":"https://host[:port]"|null}`
and expects `{"value":"…","origins":["https://host[:port]", …]}`. URL
validation at construction: `http`/`https`, host present, no userinfo or
fragment (the bearer is a header, never the URL). Default timeout 5 s, body
cap 64 KiB. It fails closed on non-200, timeout, connect error,
oversized/non-JSON body, missing/empty value, missing/empty origins, or any
origin that is not a bare http(s) origin; error text carries the status, never
the body. A plain-`http` resolver URL sends the bearer and value unencrypted
— loopback only; use `https` off-loopback. The sidecar behind the URL is a
private deployment: a reference adapter that maps refs to a vault lives
outside this repo, is not shipped, and owns its own credential and origin
policy.

- **`SecretRef`:** strict `vault://<path>` — letters/digits/`.`/`_`/`-`/`/`
  only, no empty/`.`/`..` segments, no leading/trailing `/`, no
  query/fragment/escapes/control, ≤256 chars. Anything else (incl.
  `VAULT://`, absolute URLs, backslashes) refuses at parse; the resolver is
  never invoked with an invalid ref.
- **`SecretValue`:** no `Serialize`/`Clone`; `Debug`/`Display` print only
  `[hidden: N characters]`; zeroized on drop; empty values refused at
  construction. Plaintext leaves only via `expose()` at the fill call (the
  fill path necessarily copies it into CDP/helper arguments, as `fill`
  does today).
- **`ResolvedSecret`:** value + the exact origins allowed for that ref;
  empty origin set refused at construction. This carries the F8 pair
  binding: the private resolver/config owns the origin↔ref map.
- **`SecretResolver`:** async `resolve(&SecretRef) -> ResolvedSecret`, plus
  `resolve_in_context(&SecretRef, frame_origin)` whose default delegates to
  `resolve`; `fill_secret` uses the context form so the HTTP client can send
  the element frame's origin. Default `Browser` hooks return `None`/refuse,
  so other/fake browsers fail closed.

### `fill_secret` contract + guard order

Args: `secret_ref` (or `ref` when it starts with `vault://`), target
`selector` ‖ `target_ref` ‖ snapshot `ref`, `tab`, optional `force`,
`timeout`. No `submit`, no `allowReadOnly` (read-only refused via the
normal input check). Output on success: `{ref, target, filled:
"[hidden: N characters]"}` plus aftermath — never the value.

1. Parse ref/target (invalid → refuse before page/resolver).
2. Resolver present? (unset → refuse, fails closed.)
3. Resolve target; check the **element's own frame URL** (not main/tab URL —
   OOPIF-safe) via `check_url(explicit=true)`: **https only**, parsed rules
   required (no/unparseable allowlist refuses — never the fail-open
   navigation helper), no userinfo, wildcard-only refuses, private hosts
   need an exact https rule; `about:`/`data:`/`blob:`/`javascript:`/`http:`
   refuse. (Pinned readings: trailing-dot host refused, uppercase host
   allowed via URL normalization.)
4. Resolve **once**, bounded `min(timeout, 10s)`; resolver error text is
   never forwarded (it may carry the failed value).
5. **Pair binding:** the frame's origin must be in the resolver-bound
   origin set for that ref (normalized origin), not merely tab-allowlisted.
6. Register the value in the tab's secret registry **before** filling.
7. Fill text fields only (select/checkbox/radio/file kinds refused
   pre-fill), with a fill-time frame re-check on the element actually
   filled; one stale retry re-resolves the target but **never re-resolves
   the secret** (resolver call count stays 1).

### Per-tab redaction (scope and lifetime)

Registry scope is **per-tab**, lifetime = tab-state lifetime (no TTL;
dropped on tab close / relay restart; unbounded per tab — one entry per
distinct filled value). Every registered value is replaced with
`[redacted]` at every length (PIN/OTP-length included, via the always-set)
in raw, JSON-escaped and URL-encoded forms, in: snapshots (text pass, both
modes), serve post-call tool output/warnings, network-stop output, HAR export
bytes (incl. derived `postData`/`queryString`) and `extract` rows.
Numbers/bools equal to a registered value also become `"[redacted]"`.

`eval` and console reads are **refused**, not scrubbed, while a filled secret
is registered: caller script could transform the value past the exact-form
redactor, so no result scrub would make them safe (`eval` in either world,
`browse-page/src/tools.rs`; console read, `browse-capture/src/console.rs`).
The `query` host op behind `page.$$eval`/`locator.evaluateAll` (and the
multi-element reads built on it) refuses on the same condition
(`browse-script/src/query.rs`).

### Limits (honest)

- The destination site **still receives the secret** — blindness protects
  the model/logs/snapshot/eval/HAR path, not the origin. Page JS (main
  world always) can read the filled field; tool-result scrubbing does not
  stop the site itself.
- A value echoed by the page into a **different tab** is not scrubbed there
  (accepted residual; per-tab scope is pinned by test). Exception: the
  whole-listing `tabs`/`status` results (every tab's URL/title) are scrubbed
  with the union of all tabs' registries, so a filled value a page wrote
  into its own URL cannot ride out in a listing (T-LEAK-01).
- Capture-layer gaps: recording files and screenshot pixels are not
  scrubbed at capture (console reads are refused while a secret is
  registered; a text-type secret is visible in pixels, password-type fields
  are browser-masked). The background `end_with_tab`
  network result is
  seeded with no registry (still scrubbed when returned through the relay;
  in-process consumers of the stored result bypass seeding).
- Resolver slot is process-global (fine for the singleton relay; a
  multi-relay embedder needs it on the relay struct).
- Real-browser OOPIF e2e now exists (`fill_secret_into_a_real_oopif_on_the_bound_origin`
  and its mirror/pair refusals in `browse-page/tests/chromium.rs`, cross-origin
  127.0.0.1/localhost with `--site-per-process`); the earlier §5 claim that it
  had not run is corrected there. The HTTP-resolver path also ran end to end
  with a real lab and Chrome through the private adapter (`openbao_it`, §6).
- Pair binding is enforced twice: the private sidecar may refuse a mismatched
  `frame_origin` at resolve time (first line), and the relay re-checks the
  origin↔ref pair after resolve (second line). Either way nothing is filled.

## 4. HITL challenge rect and `hitl` (S4a–S4d)

`Detection`/`Outcome` (`browse-page/src/challenge.rs`) now carry, from the
first visible probe selector (probe order): `selector`, `frame` (driver
frame id, main or child — not a URL) and `rect_css {x,y,width,height}` in
page CSS pixels, composed via the existing `element_rect_in_page`
frame-owner chain (main frame first, then child frames; nested offsets
added). Exposed in the challenge JSON of navigate/click aftermath
(fields absent when unknown — never zeros/nulls): no visible selector →
detection intact, all three omitted; element re-rendered away/no box →
`selector` stays, `frame`/`rect_css` omitted. Resolution is best-effort,
bounded at 2 s. `Outcome.url` is now **origin only** (`scheme://host[:port]`
— userinfo/path/query/fragment dropped), so challenge outcome/warning
cannot leak a token-bearing URL. Examples:

```json
{ "vendor": "cloudflare", "kind": "block", "status": "blocked",
  "url": "https://shop.example", "recommendation": "stop",
  "selector": ".cf-turnstile", "frame": "<frame id>",
  "rect_css": { "x": 400.0, "y": 300.0, "width": 80.0, "height": 60.0 } }
```

The rect is a detection-time snapshot (not tracked if the widget moves) and
a best-effort label for a human handoff — it is not an instruction to
click/fill anything. Cleared outcomes keep the last detection's target
fields.

### `hitl` tool (S4b–S4d, post-v1)

One Plain-surface tool (`browse-page/src/hitl.rs`, per-tab state beside
snapshot refs) keeps a challenge session per tab:

| Action | Behaviour |
|---|---|
| `start {timeoutSeconds?}` | Re-probes. Only an interactive challenge with `selector`+`frame`+`rect_css` opens a session (random id, busy key `hitl`); a live session is returned again (`reused:true`). No challenge → `state:"cleared"`. Unusable challenge → `ok:false`, `fallback:"handoff"`. |
| `frame {sessionId?, format?, quality?}` | Re-resolves the element (scrolls it into view when possible), refuses when still off-viewport, and returns a cropped image (`png`/`jpeg`/`webp`) plus `seq`, rect, size, `scale`, `dpr`, `pageZoom`, viewport and `expiresInMs`. |
| `click {fx, fy, button?}` | Validates fractions 0..=1, input-checks the tab, re-resolves the rect at dispatch (never stale coordinates), maps the fraction to viewport CSS px, refuses off-viewport points, then uses the normal click path. |
| `status` | Re-probes without waiting: `active`, `cleared`, `completed` (tombstone replay), `none`, `expired`, `mismatch`. |
| `resume` | Re-probes: cleared → clears session + busy key, stores a tombstone, `outcome:"cleared"` (replay is idempotent). Still challenged → `ok:false, state:"blocked"`, session kept. |

The crop is cut from a clip-less viewport capture (`browse-cdp` raster), never
a CDP `clip` on a visible tab. Expiry (default 600 s, max 3600) clears the
session and answers `fallback:"handoff"`; an element gone at frame/click does
the same. The session is in-memory (lost on relay restart), there is no
cancel action, and the phone/PWA UI is private by design and not in this repo.
Fractions are caller-supplied from a person looking at a frame: browse never
solves a challenge, and a captcha/2FA/SMS/selfie/payment gate stays with the
operator through `handoff`.

## 5. Tests / stress runbook

Local gates (per-lane target dir; no repo-wide `cargo fmt`):

```sh
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR=/tmp/opencode/target-<lane>
cd rust
cargo test -p browse-core            # validator, SecretRef/Value/registry
cargo test -p browse-relay           # lease/session/domain/surface
cargo test -p browse --test mcp_protocol   # two-client session+lease e2e
cargo test -p browse-page            # fill_secret (fake driver), challenge rect
cargo test -p browse-capture         # seeded HAR/network/extract redaction
cargo check --workspace --all-targets
```

Recorded per-lane results (not re-summed as an integrated run):
session lane — `browse-relay` 186 passed (+1 ignored), `mcp_protocol` 4
passed (incl. the session-bind e2e with raw obs-text header refusal),
`browse-core` 15; resolver lane — `browse-relay` 187 passed (+1 ignored,
`firefox_live` 1 passed), `browse-core` 17, `browse-page` lib 78 +
integration 38+7+1 (Chromium harness self-skips without a browser);
hitl lane — `browse-page` lib 67, chromium tests compiled/skipped. One pre-existing
`browse-capture` failure reproduced identically on the clean base
(`recording::tests::stop_reports_what_the_file_holds`, webm frame count) —
unrelated to this slice; recheck before trusting a capture-suite red run.

Close-out lanes (same rule: per-lane evidence, not an integrated run):
`hitl-stream` — `browse-page` lib **88**, chromium **41** (real Chrome,
skips=0), `browse-relay` lib 190 (+1 ignored), `mcp_protocol` 4;
`lease-policy` — `browse-relay` lib **193** (+1 ignored), `mcp_protocol` **5**;
`openbao-provider` — HTTP-resolver units **7**, page `secret` lib 17, private
adapter proof **10/10**, `openbao_it` **8** (real lab + Chrome + adapter),
workspace crates all passed, `cargo check --workspace --all-targets` clean;
`openbao-prodlike` (no repo) — local drill **110/110 checks** (see
`docs/openbao-lab.md`).

Browser gate (a skip is **not** a pass):

```sh
test -x "$BROWSE_TEST_CHROME" || { echo "FAIL: no browser"; exit 1; }
cargo test -p browse-page --test chromium -- --nocapture 2>&1 | tee /tmp/page-tests.log
! grep -qi "skipping" /tmp/page-tests.log
```

HITL e2e (`a_challenge_carries_the_first_visible_selector_and_its_page_rect`
plus the two `hitl_*` cases) and the security OOPIF/challenge additions ran
with Chrome for Testing **159.0.8154.59**: `browse-page --test chromium`
**46/46** (1 thread; skips=0), `browse-capture --test live` **4/4**
(skips=0). The real OpenBao lab test (`browse-page --test openbao_it`)
has **8** tests on the close-out branch: with the private HTTP adapter
running and `OPENCODE_BROWSER_SECRET_RESOLVER_URL` set, **8 passed**; the
adapter-backed test self-skips without them (the 6 lab+Chrome tests still
run). With `OPENBAO_TOKEN_FILE=<lab>/root-token.txt` and
`BROWSE_TEST_CHROME=<chrome>`:

```sh
OPENCODE_BROWSER_SECRET_RESOLVER_URL=http://127.0.0.1:<adapter-port>/resolve \
OPENCODE_BROWSER_SECRET_RESOLVER_TOKEN=<adapter bearer, if any> \
OPENBAO_TOKEN_FILE=/path/to/openbao-lab/root-token.txt \
BROWSE_TEST_CHROME=/path/to/chrome \
cargo test -p browse-page --test openbao_it -- --test-threads=1
```

It skips offline (no lab/token), so set both for a real run; the adapter is a
private sidecar, not part of this repo.


Stress (disposable box, real browser; built Rust binary mandatory — the
default TS CLI has no `lease`, `fill_secret` or `hitl`):

```sh
BROWSE_STRESS_BINARY=<built rust browse> node stress/run-scenarios.ts --only lease-race
```

`lease-race` races four explicit owners on one numeric tab (session-less
legacy path). **Note:** scenarios for distinct-session racing, lease
enforcement, `fill_secret` (fake HTTPS resolver), HITL frame/offset/resume
and relay restart are designed but are **not in this tree** — session
concurrency is covered locally by `mcp_protocol` / `lease_tests`
(incl. pooled-process interleave), and the new features by the close-out
lane tests. One box caveat from the design: the relay is a singleton started
by the first MCP/CLI child, so `OPENCODE_BROWSER_LEASE_ENFORCE` or a resolver
URL does nothing until the relay process is restarted; a box wrapper must
assert a new relay pid per phase or a run is a false pass.

Acceptance shape: refusal-before-fill for every `fill_secret` guard;
generic lease errors with neither session canary in MCP stdout/relay log;
canary absent from snapshot/eval/HAR/extract at PIN4/OTP7/MID8/LONG16
lengths; resolver called exactly once across a stale retry; challenge
detection intact with rect absent when unresolvable.

## 6. OpenBao lab evidence (summary — see `docs/openbao-lab.md`)

A pinned OpenBao **2.7.3** loopback dev lab (KV v2 / AppRole / response
wrapping / declarative file audit) ran 114/114 checks plus a 28/28 Raft
snapshot restore drill. It proves server semantics only — the public fork
has no provider-specific OpenBao client (only the generic HTTP resolver
above), and dev-mode semantics (in-memory, auto-unseal) must never be read
as production Raft behavior. Five corrections to earlier design notes are
recorded in `docs/openbao-lab.md` (declarative audit, snapshotter
`read`+`update`, `X-Vault-Wrap-TTL` header, `secret_id_accessor`, restore
`-force` with original shares).

A local production-like drill on the same pinned binary (config-mode Raft,
**5 shares / threshold 3**, seal/unseal, declarative audit, AppRole,
snapshot/RPO, restart-sealed, rotation, fresh-node restore with the original
shares) also ran **110/110 checks**. It is a local drill, not a production
deployment; the production topology (private Raft service, no public domain,
TLS, real shares, seal monitor, backup) remains a separate operator-approved
deployment. Details: `docs/openbao-lab.md`.
