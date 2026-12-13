# Federation v1 — one MCP, session-bound `lease`, `vault://`/`fill_secret`, HITL rect

> Fork addendum (ephemeral-browse): describes modifications to upstream
> `anomalyco/browse` @ `8901003`. MIT License (see `LICENSE`).
> Supersedes the count/session notes in `docs/federation-v0.md` where they
> differ; v0 remains the historical record of the `lease`-only slice.
> Base: branch `federation-mcp@987aaca` plus the integrated session /
> resolver / HITL commits on this branch. **The frozen ephemeral-v1 binary
> (`bdd22a5`) includes none of this slice** — rebuild to ship it.

## 0. Tool counts (verified from code, `pdf` Labs off)

Counted from `rust/crates/browse-relay/src/surface.rs` (`EXECUTE_SURFACE`,
`tools()`) and the `tools()` registries linked by
`browse/src/relay.rs` `local_tools()` (relay 6 + page 17 + capture 11 +
`execute` 1):

| Surface | Count | Derivation |
|---|---|---|
| linked | 35 | 6 + 17 + 11 + 1 |
| Plain | 33 | linked − `execute` − `pdf` (Labs off) |
| Execute | 6 | `["execute","status","tabs","lease","job_status","job_cancel"]` — unchanged by this slice |
| all_mcp (All/CLI) | 34 | linked − `pdf` (Labs off) |

`lease` is Plain + Execute. `fill_secret` is **Plain (+ All) only**: it is
not an Execute-surface entry (Execute clients reach other tools inside
`execute`'s in-process map, which is not a surface listing). Before this
slice (`lease` only): linked 34 / Plain 32 / Execute 6 / all_mcp 33. The 26
upstream tools remain intact; `lease` is the 6th fork addition,
`fill_secret` the 7th.

## 1. One MCP

There is exactly one MCP server: this fork's `browse mcp`. Session identity,
`lease` and `fill_secret` are adaptations of that same binary/config — no
wrapper, second server, service or Docker change. Rebuild/replace the binary
to ship.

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
- **What this is not:** authentication or enforcement. Session is
  correlation among cooperating clients — any holder of the relay token can
  forge a valid session header directly over HTTP, and `lease status`
  teaches them the holder id. It stops an honest client naming another
  session as `owner`. The lease itself **remains advisory**: no other tool
  checks it, leases/fencing are in relay memory (lost on restart, fencing
  resets), and there is still no tab ownership/policy. Nested
  `execute` → `lease` inherits the calling task's session scope.

## 3. `vault://` refs + `fill_secret` (generic resolver, no provider)

The public fork ships the **trait only** — no OpenBao or any provider HTTP
client. A private deployment installs its resolver at startup via
`browse_relay::set_secret_resolver(...)` (process-wide slot; the relay is a
singleton per process). **Unset = fail closed:** `fill_secret` refuses
before touching the page, so production builds of this branch never fill a
secret until a private resolver is installed.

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
- **`SecretResolver`:** async `resolve(&SecretRef) -> ResolvedSecret`.
  Default `Browser` hooks return `None`/refuse, so other/fake browsers fail
  closed.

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
modes), `eval` results (value pass, both worlds), serve post-call tool
output/warnings, network-stop output, HAR export bytes (incl. derived
`postData`/`queryString`), and `extract` rows. Numbers/bools equal to a
registered value also become `"[redacted]"`.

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
- Capture-layer gaps: console capture, recording files and screenshot
  pixels are not scrubbed at capture (serve scrubbing covers relay tool
  output; a text-type secret is visible in pixels, password-type fields
  are browser-masked). The background `end_with_tab` network result is
  seeded with no registry (still scrubbed when returned through the relay;
  in-process consumers of the stored result bypass seeding).
- Resolver slot is process-global (fine for the singleton relay; a
  multi-relay embedder needs it on the relay struct).
- Resolver-lane tests used a fake resolver + fake driver (no Chromium in
  that environment). A real-browser OOPIF e2e now exists
  (`fill_secret_into_a_real_oopif_on_the_bound_origin` and its mirror
  refusal in `browse-page/tests/chromium.rs`, cross-origin via
  127.0.0.1/localhost with `--site-per-process`); the earlier §5 claim of a
  Chromium OOPIF run predated that fixture and is corrected there.

## 4. HITL challenge rect (S4a only)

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

Out of scope (later slices): CDP clip/screenshot crop, stream, offset
click, resume. The rect is a detection-time snapshot (not tracked if the
widget moves) and a best-effort label for a human handoff — it is not an
instruction to click/fill anything, and must be re-validated by any future
crop consumer. Cleared outcomes keep the last detection's target fields.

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

Browser gate (a skip is **not** a pass):

```sh
test -x "$BROWSE_TEST_CHROME" || { echo "FAIL: no browser"; exit 1; }
cargo test -p browse-page --test chromium -- --nocapture 2>&1 | tee /tmp/page-tests.log
! grep -qi "skipping" /tmp/page-tests.log
```

HITL e2e (`a_challenge_carries_the_first_visible_selector_and_its_page_rect`)
ran with Chrome for Testing **159.0.8154.59**: `browse-page --test
chromium` **39/39** (HITL e2e included), `browse-capture --test live`
**4/4**, skips=0. (The same paragraph's earlier claim of a real-Chromium
`fill_secret` OOPIF run was wrong when written -- no such fixture existed;
the OOPIF e2e was added later, see the resolver limits above.) The real OpenBao lab test
(`browse-page --test openbao_it`) is **6/6** with
`OPENBAO_TOKEN_FILE=<lab>/root-token.txt` and `BROWSE_TEST_CHROME=<chrome>`;
it skips offline (no lab/token), so set both for a real run:

```sh
OPENBAO_TOKEN_FILE=/path/to/openbao-lab/root-token.txt \
BROWSE_TEST_CHROME=/path/to/chrome \
cargo test -p browse-page --test openbao_it -- --test-threads=1
```


Stress (disposable box, real browser; built Rust binary mandatory — the
default TS CLI has neither `lease` nor `fill_secret`):

```sh
BROWSE_STRESS_BINARY=<built rust browse> node stress/run-scenarios.ts --only lease-race
```

`lease-race` races four explicit owners on one numeric tab (session-less
legacy path). **Note:** a session-race stress scenario (distinct `_meta`
sessions racing one tab) is designed in the test matrix but is **not in
this tree** — session concurrency is covered locally by `mcp_protocol` /
`lease_tests` (incl. pooled-process interleave), not by stress. There is
no stress scenario yet for `fill_secret` or the challenge rect.

Acceptance shape: refusal-before-fill for every `fill_secret` guard;
generic lease errors with neither session canary in MCP stdout/relay log;
canary absent from snapshot/eval/HAR/extract at PIN4/OTP7/MID8/LONG16
lengths; resolver called exactly once across a stale retry; challenge
detection intact with rect absent when unresolvable.

## 6. OpenBao lab evidence (summary — see `docs/openbao-lab.md`)

A pinned OpenBao **2.7.3** loopback dev lab (KV v2 / AppRole / response
wrapping / declarative file audit) ran 114/114 checks plus a 28/28 Raft
snapshot restore drill. It proves server semantics only — the public fork
has no OpenBao client, and dev-mode semantics (in-memory, auto-unseal) must
never be read as production Raft behavior. Five corrections to earlier
design notes are recorded in `docs/openbao-lab.md` (declarative audit,
snapshotter `read`+`update`, `X-Vault-Wrap-TTL` header,
`secret_id_accessor`, restore `-force` with original shares).
