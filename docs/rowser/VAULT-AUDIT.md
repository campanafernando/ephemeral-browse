# VAULT-AUDIT — P5-09 registry/restart + P5-10 audit ids Swarm

> Current status (2026-12-16): the scoped registry and the closed-field audit are wired into
> the live relay path; G1-a/b/c and G2-a/b/c are closed with honest limits (§2/§3/§6); OTP is
> crate-level and the OpenBao resolver is opt-in with backoff proven on a fake (§4).
> **§12-5 measured technically with reservations; formal acceptance = operator; the phase is
> not declared closed.** Isolated final gate of the phase @ `071aa87` (1273 passed / 0 failed /
> 2 ignored; F/G1/doc 0; 13 warnings) in §5. English; ids EN; no secret/PII.

## 1. Measured state @ `9d9e5f6` (before this lane)

| Piece | Where it lives | Measured state |
|---|---|---|
| `SecretRegistry` live in the relay | `browse-core/src/lib.rs:237` (`pub mod secrets` inline) | `Mutex<HashSet<String>>` with **plaintext strings**; `register(value: &str)` `:249` copies; `values()` `:260` clones all; **no `Drop`, no zeroize, no clear/evict of values** (only `forget_password_target` for B10 targets). Imported in `browse-page/src/secret.rs:15`. |
| Per-tab scope (live) | `browse-core/src/lib.rs:294` `tab_registry` | Registry created on demand in the tab's `TabState` (`get_or_insert`); comment `:220-222`: lives in `TabState`, dies with the tab or relay restart, never scrubs another tab. Scope = tab; **no Raptor dimension** and no wipe on drop (`String` free ≠ zeroize). |
| Consumption in the relay | `browse-relay/src/serve.rs:75` `tab_secret_registry` + `:80` `scrub_output` | Per-tab scrub before log/client. Correct at tab scope; inherits the non-zeroize above. |
| `SecretValue` (rowser-vault) | `rowser-vault/src/secret.rs:13` | `Vec<u8>` with zeroize on `Drop` (`:81` post-lane) and redacted `Debug`. **No registry existed in `rowser-vault`** before this lane. |
| Relay log | `browse-relay/src/log.rs:18` `relay_log` | Free line `event key=value …` per event, free `&[(&str, Value)]` fields, truncated at 64k chars (`:33`). **No structural Swarm id, no audit type.** |
| Existing audit | `rowser-flare/src/audit.rs:92` | Closed fields for **Flare pauses** (raptor/hunt/origin/ttl), not for vault/fill; `expect` debt at `:177` recorded in the Phase 3 handoff. Not consumed by the relay (P4-05). |
| `VaultUnavailable` | `rowser-vault/src/openbao.rs:49` | Closed type; `RetryPolicy::backoff_after` `:95` (doubles, cap 5s); `read_kv` tries up to `max_attempts` (`:209-220`). Existing fake-vault loopback tests (`openbao_retries_with_backoff_and_then_succeeds`, `openbao_timeout_is_unavailable_…`). No `OpenBaoClient` in `browse-relay`/`browse-page` (resolver is the panel's) → backoff is **crate-level**, not relay↔OpenBao end-to-end. **Superseded by p5-openbao (§4):** end-to-end proven on fake loopback; real OpenBao not measured. |

## 2. P5-09 — registry per Raptor/tab + zeroize/drop + durability

Implemented in `rowser-vault` (owned files of the p5-vault lane; the wiring in
`browse-core` came later, in p5-wiring, and the residuals in p5-residual — §2
below; G1 closed with limits in §6):

- `ScopedSecretRegistry` (`rowser-vault/src/registry.rs:61`), key
  `(raptor_id, tab_id)`: `register` `:77`, `clear_tab` `:101` (closes/evicts the
  tab), `clear_raptor` `:110` (closes the Raptor), `entry_count`, `scope_count`,
  `redact_text` (exact scope only), quotas `MAX_ENTRIES_PER_TAB=64` /
  `MAX_SCOPES=4096` (fail-closed, no silent evict of a live entry).
- Zeroize at three points: (i) each entry is a `SecretValue` (drop zeroes);
  (ii) `clear_*` calls `SecretValue::zeroize()` (`secret.rs:51`, new) on
  each entry **before** removing it from the map (`registry.rs` `wipe_scopes`);
  (iii) registry `Drop` (`registry.rs:161`) zeroes everything and clears the map.
  Errors are static labels (`RegistryError`); `Debug` prints only
  counts + durability — never a value or scope.
- **Durability decision (explicit): memory only.**
  `REGISTRY_DURABILITY = "memory-only-lost-on-process-restart"`
  (`registry.rs:32`). No secret on disk. Process restart (or registry drop)
  loses all entries: the scrub window closes until a new
  fill/register, and the consumer is warned by this constant + this doc.
  Accepted and documented risk, as ROADMAP P5-09 asks.
- Proof: `rowser-vault/tests/registry_zeroize.rs` (3 tests) —
  `registry_zeroize_scoped_by_raptor_and_tab` (tab×tab and
  Raptor×Raptor isolation, dedupe, clean `Debug`, selective clear_tab/clear_raptor,
  value unrecoverable after wipe), `registry_zeroize_drop_loses_everything`
  (post-restart shape starts empty), `registry_zeroize_rejects_bad_scope_and_empty_value_without_echo`.
- **Live wiring (p5-wiring, G1 closed):** `browse_core::secrets::SecretRegistry`
  (`browse-core/src/lib.rs`) now keeps the values in a `ScopedSecretRegistry`
  per tab instance (key `(raptor_id="tab", tab_id)` — fixed Raptor
  component because neither `TabState` nor the `Browser` trait expose the tab's Raptor; the
  isolation between tabs is by instance in `TabState` + scope key).
  Public API intact (`new/register/is_empty/values/redact_text/redact_value`,
  `password_targets/remember/forget` B10, `tab_registry/tab_values`); the scrub
  forms `forms_of` (JSON/URL) remain in `browse-core` over the new
  `ScopedSecretRegistry::values_text` (`registry.rs`). New in the live
  registry surface: `try_register` (typed fail-closed: empty/quota 64) and `clear()`
  (scope `clear_tab` + B10 targets, zeroes before removing). Legacy `register()`
  remains best-effort. The fills (`fill_secret`/`vault_totp` and the `blind_fill`
  adapter) use `try_register` **before** typing: exceeded quota refuses
  the fill with a static-label error, without the value. Cleanup on close: registry
  `Drop` (with `TabState`) zeroes via `ScopedSecretRegistry`; dispatch clears
  explicitly on `tabs` close (`tab`/`tabs`) and `destroy_raptor` clears the Raptor's
  tab before disconnect (§3). Proof:
  `browse-relay/tests/vault_wiring.rs::vault_wiring_registry_scrubs_forms_isolates_tabs_quota_clear_and_b10`
  + regressions `rowse-vault registry_zeroize`, `browse-page --lib` (secret/B10)
  and `browse-core --lib`.
- **Residual G1 closed (p5-residual `eb72999`, merge `f800243`):**
  - G1-a real: `Browser::raptor_id` (default synchronous trait method, `None`
    in fakes) + `RelayBrowser` deriving the Raptor of the direct tab; `tab_registry`
    keys `(raptor_id, tab_id)` real with `"tab"` fallback only for
    non-Raptor/extension tab; `clear_raptor` and `destroy_raptor` clear **all**
    tabs of the Raptor and audit `RegistryCleared` with the real `raptor_id`.
  - G1-c clear paths: the wipe+audit of the close lives in the `tabs` tool
    (`tab`/`tabs`/group/`idleMinutes`, including close coming from inside
    `execute`), with the `(raptor, hunt, imprint)` scope captured before; the
    housekeeping `reap_idle` likewise; `destroy_hunt_raptor` wipes+audits the
    Raptor's tabs with `hunt_id` before disconnect; `Drop` remains the final
    wipe.
  - G1-b: `redact_text`/`redact_value` are zeroizing and no longer materialize
    a plaintext `String` of the values; the public API `values()` is preserved and
    documented as a transient plaintext copy (**limit**).
  - Proof: `vault_wiring`, `vault_residual` (new), `registry_zeroize`,
    `rowse_e2e` in own headless real Chrome; `rowse-vault` 63/0,
    relay vault/audit/rowse_tools/vault_residual 33/0, `browse-page --lib`
    116/0, `browse-core --lib` 20/0, `browse-script` 19/0, `browse-relay --lib`
    220/1 ignored, `rowse_e2e` 1/0, F/G1 0 (report `p5-residual-report.md`).

## 3. P5-10 — audit with Swarm ids (closed fields)

- `VaultAuditRecord` (`rowser-vault/src/audit.rs:168`): closed set —
  `event` (`VaultAuditEvent` enum `:54`), `raptor_id`, `session_id`,
  `hunt_id`, `imprint_id` (tokens validated `[A-Za-z0-9._:-]`, ≤256 since
  p5-residual; it was 128 in the original delivery),
  `tab_hash` and `jti_hash` (SHA-256 truncated 16 hex with domain prefix;
  `jti_hash` raw in `:42`), `reason` (closed enum `:93`, with
  `from_openbao` mapping `OpenBaoError` without copying text). **There is no free
  field**: secret, TOTP code, text, cookie and token have nowhere to enter.
- Hash at mint: `CapabilityBind::jti_hash` (`capability.rs:99`) +
  delegations in `IssuedCapability` (`:234`) and `VerifiedCapability` (`:263`) —
  the raw `jti` remains private/redacted in `Debug`; only the hash leaves.
- `from_field_pairs` (`audit.rs:290`): rebuilds from rendered pairs
  accepting **only** known keys; extra key
  (`secret`/`value`/`token`/`password`/`totp`/`cookie`/…) →
  `AuditError::UnknownField` without echoing; duplicate → `DuplicateField`.
- Relay helper: `browse_relay::log::relay_audit` (`log.rs:59`) emits
  `vault_audit event=… raptor_id=… …` via the existing `relay_log` (same cap
  64k; values are validated tokens/hashes, never whitespace-bearing).
- Proof: `browse-relay/tests/audit_ids.rs` (4 tests) —
  `audit_ids_line_contains_swarm_ids_and_jti_hash_without_secrets`,
  `audit_ids_relay_helper_writes_the_closed_line_to_the_log_file` (real
  line in the log file via `set_path`),
  `audit_ids_rejects_extra_fields_and_bad_ids_without_echo`,
  `audit_ids_vault_unavailable_reason_and_backoff_are_metadata_only`
  (closed reason + `RetryPolicy` doubling/cap at the policy level).
- **Live wiring (p5-wiring; superseded points are in the residual below):** relay dispatch
  (`browse-relay/src/serve.rs::call_tool_with_session`, helper
  `emit_vault_audit` + `crate::log::relay_vault_outcome`) emits a
  `VaultAuditRecord` per outcome of `fill_secret`, `vault_fill` and `vault_totp`
  — success (`vault.fill_succeeded`), tool error and early refusals
  (invalid argument/tab, lease, human pause, busy tab, unregistered tool)
  as `vault.fill_refused` with `reason` from the closed set mapped by
  static substring of the already scrubbed text (never copying the text). Ids:
  `session_id` from the validated header claim (present only on the HTTP path; the
  public `call_tool` uses a missing claim), `raptor_id` derived from the key of the
  tab's direct driver (`driver:cdp:<id>`) when it is a Raptor tab, `tab_hash` from
  the numeric id, `hunt_id`/`imprint_id` only when the arguments already carry them
  (`hunt_id|huntId`, `imprint_id|imprintId` — no producer emits them today on
  fill; not invented). `jti_hash` stays **omitted** on this path: no
  `jti` reaches dispatch (`ResolvedSecret` does not carry it; the mint lives in the
  resolver/panel) — the helper accepts the hash when a path has it.
  Ids outside the record charset/limit are omitted by the setter, never echoed
  (a valid session may have up to 256 chars in the core; at wiring time >128 fell
  outside the audit; the residual below raised the limit to 256).
  The registry wipe on close is also audited (`vault.registry_cleared`):
  `tabs` close in dispatch and `destroy_raptor` in `rowse.rs` (task-local
  `SESSION` session). Proof:
  `vault_wiring.rs::vault_wiring_dispatch_and_helper_audit_lines_carry_ids_without_canary`
  (real relay with stubs, real log file: 3 succeeded + 2 refused, zero
  canary/value/seed/code/ref in the `vault_audit` lines) + `audit_ids` (4).
- **Residual G2 closed (p5-residual `eb72999`):**
  - G2-a real `jti_hash`: `ResolvedSecret::jti_hash` (16 lowercase hex validated,
    never raw `jti`/token/capability) filled by `HttpSecretResolver` from
    the `v1.<payload>.<mac>` payload when it is readable base64url JSON with
    `jti`; absent/opaque → omitted, never invented. The fill sink and the
    `vault_audit` line carry `jti_hash=` when it exists.
  - G2-b real Swarm ids: `relay::State.raptor_provenance` populates
    `hunt_id`/`imprint_id` at the real Raptor creation point
    (`HuntChromeFactory::create`, `imprint_clone`) and removes them on destroy; validated args
    take precedence and nothing is invented. `MAX_AUDIT_ID_LEN=256`,
    aligned with `browse_core::valid_session_id`.
  - G2-c internal execute + structural reason: `FillAuditSink`/`FILL_AUDIT`
    task-local in `browse-core`; dispatch scopes the sink and an `execute` emits
    **1 line per internal fill** (same session/raptor/ids), without a line of its own.
    `reason` is the typed `VaultAuditReason` at the refusal point
    (target/registry/capability/vault/invalid); the substring mapper was
    removed and a mint failure separates `CapabilityRefused` from
    `VaultUnavailable`.
  - Proof: `vault_residual`, `vault_wiring`, `audit_ids`, `execute_fill_audit`
    (browse-script, no Chrome), `http_resolver` and the real-Chrome `rowse_e2e`
    above. **Limits:** `values()` plaintext copy preserved; hunt provenance
    without a named test outside Chrome; a Raptor that crashes without destroy keeps the
    entry until restart (metadata); the fill chain is proven in parts (no fill
    Chrome e2e via http fixture); refusals outside the fill fall into
    `InvalidRequest`/no fact; `jti_hash` only when the payload is readable.

## 4. Parked / delivered per item (operator decisions preserved)

- **P5-07 OTP IMAP/webhook: delivered crate-level (`4bccc44`, local merge).**
  `rowser-vault/src/otp/` (new): `OtpResolver` with total deadline and defined
  order, `resolve_before_flare(hook)` calling Flare **only 1×** on failure,
  `OtpCode` zeroizing without `Display`/`Clone`, single-use cache per truncated
  digest (never the code), HTTP webhook (body ≤256 KiB zeroized,
  redirect off) and IMAP over injectable `ImapTransport` (implicit TLS 993
  transport `TlsImapTransport` delivered 2026-12-16, `f8-otp-tls` `0bac305`), closed errors without
  URL/credential/body/code. Proof: `otp_imap` 6, `otp_resolve` 5,
  `otp_webhook` 6, `rowser-vault` 89/0, F/G1 0 (report `p5-otp-report.md`).
  **Real mailbox = human gate `handoff` (parked)**; wiring in
  `request_flare`/fill remains API/documentation (no new tool; surface
  35/36 OFF and 46/47 ON intact). Detail/limits: [`OTP.md`](OTP.md).
- **P5-08 `proxyRef`: parked, decision kept.** Real resolver/bind remains
  **not** open; fail-closed with binding `https://proxy.invalid`
  (`browse-relay/src/rowse.rs:137`, `PROXY_REF_ORIGIN`) is the contract until the
  operator decides to open it. Nothing changed in this phase.
- **OpenBao down → `VaultUnavailable`: end-to-end on fake (p5-openbao
  `1330317`, merge `8100619`).** `OpenBaoSecretResolver` opt-in in
  `browse-relay/src/vault_resolver.rs` + `read_kv_text` in `rowser-vault`;
  stable labels `vault_unavailable`/`vault_forbidden`/`vault_not_found`/
  `vault_bad_response`; bindings validated at construction; zero
  env/plaintext fallback. Backoff/attempts measured with fake OpenBao loopback
  (`vault_unavailable` 5/0), real dispatch with metadata-only audit
  `reason=vault_unavailable` (stub reconciled with the structural reason in
  `5b491e8`), `audit_ids` 4/0, `rowser-vault` 61/0, F/G1 0 (report
  `p5-openbao-report.md`). **Limits:** resolver **not installed by
  default** (production keeps the HTTP panel resolver), no real OpenBao/TLS,
  transient `String` copy in `read_kv_text`, static bindings, no
  reload/rotation at runtime. Smoke with real OpenBao = operator gate
  (token only via vault/`fill_secret`).

## 5. Evidence (lane gates; report totals, not the final gate)

Environment: `CARGO_TARGET_DIR=/tmp/opencode/target-p5-wiring`, test `HOME`
`/tmp/opencode/home-p5-wiring`, `CARGO_BUILD_JOBS=2`, logs in
`/tmp/opencode/p5-wiring-logs/`. Base `9533637`. (p5-vault lane gates at
`9d9e5f6`/`2f05c8d` remain in its report: 61 vault + 4 audit_ids.)

| Gate | Command | Result |
|---|---|---|
| F | `cargo fmt --all -- --check` | exit 0 (`fmt-check.log`) |
| G1 | `cargo clippy -p browse-core -p browse-page -p browse-relay -p rowser-vault --all-targets --locked -- -D warnings` | exit 0 (`clippy.log`) |
| T1 | `cargo test -p rowser-vault --locked -- --test-threads=1` | **61 passed / 0 failed** (52 unit + 3 `registry_zeroize` + 6 `rfc6238` + 0 doc) (`test-rowser-vault.log`) |
| T1 | `cargo test -p browse-relay --test audit_ids --locked -- --test-threads=1` | **4 passed / 0 failed** (`test-audit-ids.log`) |
| T1 | `cargo test -p browse-relay --test vault_wiring --locked -- --test-threads=1` | **2 passed / 0 failed** (`test-vault-wiring.log`) |
| Regression | `cargo test -p browse-relay --test rowse_tools --locked -- --test-threads=1` | **22 passed / 0 failed** (`test-rowsetools.log`) |
| Regression rig | `cargo test -p browse-relay --test rowse_e2e --locked -- --test-threads=1` (own Chrome container, no other lane running) | **1 passed / 0 failed** (`test-rowse-e2e.log`) |
| Regression | `cargo test -p browse-page --lib --locked -- --test-threads=1` | **114 passed / 0 failed** (secret/B10) (`test-browse-page-lib.log`) |
| Extra | `cargo test -p browse-core --lib --locked` | **20 passed / 0 failed** (`test-browse-core-lib.log`) |
| Extra | `cargo test -p browse-script --test execute_secret_guard --locked -- --test-threads=1` | **1 passed / 0 failed** (`test-execute-secret-guard.log`) |

No live operator relay/real secret/live OpenBao (own test relay
on the ephemeral port + headless Chrome container only in `rowse_e2e`). No new
`unsafe`, no `unwrap`/`expect` in production, no new external lib
(only the path dep `browse-core -> rowser-vault`, already in the workspace; `Cargo.lock`
+1 edge line). No new tool/schema: counts OFF 35/36 and ON 46/47
intact by construction (diff without spec/tool), with the surface covered by the
`rowse_tools`/`browse-page --lib` tests above. Forbidden files untouched:
`browse-core/src/driver.rs`, `browse-relay/src/{browser,drivers,human_control}.rs`,
`rowser-stream/**`, `rowser-flare/**`, docs outside this file.

Totals of the closing lanes (each in its report; do not sum across lanes,
different bases/targets):

| Lane | Commit | Measured evidence |
|---|---|---|
| `p5-vault` | `2f05c8d` | `rowser-vault` 61/0; `audit_ids` 4/0; `rowse_tools` 20/0; F/G1 0 |
| `p5-wiring` | `0c1df3b` | `rowser-vault` 61/0; `audit_ids` 4/0; `vault_wiring` 2/0; `rowse_tools` 22/0; `rowse_e2e` 1/0 Chrome; `browse-page --lib` 114/0; `browse-core --lib` 20/0; `execute_secret_guard` 1/0 |
| `p5-residual` | `eb72999` | `rowser-vault` 63/0; relay vault/audit/rowse_tools/vault_residual 33/0; `rowse_e2e` 1/0 Chrome; `browse-page --lib` 116/0; `browse-core --lib` 20/0; `browse-script` 19/0; `browse-relay --lib` 220/1 ignored; F/G1 0 |
| `p5-otp` | `4bccc44` | `rowser-vault` 89/0 (+28 OTP); F/G1 0; `cargo check` core/relay 0 |
| `p5-openbao` | `1330317` | `vault_unavailable` 5/0; `audit_ids` 4/0; `rowser-vault` 61/0; `vault_wiring` 2/0 (regression); F/G1 0 |

**Isolated final gate of the phase @ `071aa87` (target `/tmp/opencode/target-final5`;
logs `/tmp/opencode/final-gate-p5/logs/`):** F 0; G1 workspace clippy
`-D warnings` 0; G2 workspace `--test-threads=1` Chrome pinned **EXIT 0,
1273 passed / 0 failed / 2 ignored** (97 binaries + 14 doc-tests; 111 blocks;
+45 passed/+6 binaries vs Phase 4 `1228`; `mcp_tools_list_counts_are_measured_per_surface_and_labs`
ok = 35/36 OFF / 46/47 ON; zero `FAILED/panicked/no Chromium found/skipping`);
`cargo doc --workspace --no-deps --locked` 0 with **13 warnings** (11
pre-existing + 2 new private doc links `REGISTRY_RAPTOR_SCOPE` in
`browse-core`, non-fatal); secret/PII scan diff `6956257..071aa87` 0 real
hits; live relay pid 558 intact. Attempt 1 (`logs-attempt1/`) had a timing
flake in `browse-capture --test live live_capture_tools` under loadavg ~34
(`screenshotFallback` null; no capture/cdp file touched), isolated retry 1/0 and full
attempt 2 above. Phases 0/4/5/6 remain not declared
closed (formal operator acceptance pending).

## 6. Gaps / limitations / risks

- **G1 (closed with limits; p5-wiring + p5-residual `eb72999`):** the live
  path uses `ScopedSecretRegistry` with real `(raptor_id, tab_id)` key (§2).
  Honest limits: (a) `values()` (preserved API) returns plaintext `String`
  copies to whoever already seeds redactors (capture) — they are not zeroized; the
  scoped storage and the scrub paths are; (b) the non-Raptor/extension tab
  falls into the fixed `"tab"` component; the registry is one instance per
  tab (`TabState`), so `clear_raptor` on a shared registry wipes
  all tabs of the Raptor, but in the live process the instance is the tab's; (c)
  durability is memory only (`REGISTRY_DURABILITY`): restart loses the
  registry and reopens the scrub window until a new fill; (d) `tabs`/`status`
  listing scrubs with each registry in turn (no merged copy).
- **G2 (closed with limits; p5-residual `eb72999`):** dispatch emits per
  outcome (§3). Limits: (a) `jti_hash` only exists when the mint payload is
  readable base64url JSON with `jti` — opaque/encrypted payload omits the field
  (never invented); (b) hunt provenance is populated by construction in the
  real factory, but has no named test outside Chrome (Chrome reserved for
  `rowse_e2e`; imprint is proven there); a Raptor that crashes without destroy
  keeps the entry in the map until the relay ends (metadata, does not persist); (c)
  the fill chain is proven in parts (fake loopback resolver, fill unit,
  dispatch with stubs, execute host with stubs, registry/destroy in real
  Chrome) — without a single fill Chrome e2e because the fixture is loopback http and
  `check_secret_target` requires an https frame; (d) refusals outside the fill
  (`execute` parse/timeout, panic) fall into the `InvalidRequest` fallback or do not
  generate a fact; (e) the public `call_tool` (no header) audits without `session_id`.
- **G3:** 16-hex truncated hash (64 bits) is correlation, not proof — a
  deliberate collision is possible in theory; enough for audit/log, do not use as
  authentication.
- **G4:** Swarm ids outside the `[A-Za-z0-9._:-]`/≤256 charset are omitted by the
  audit setter (fail-closed; `MAX_AUDIT_ID_LEN=256` since p5-residual,
  aligned with `browse_core::valid_session_id`); raptor/hunt/imprint producers
  remain limited by their own validators.
- **G5 (designed in p5-wiring):** quota 64/tab of the live registry; fills
  refuse it fail-closed before typing (`try_register`). Legacy `register()`
  (tests, seedings) remains best-effort and may refuse silently — whoever
  depends on guaranteed scrub on the live path should use `try_register`.
- **G6 (closed in p5-wiring):** `values_text` + adapter `forms_of` cover
  the JSON/URL forms on the live path (proven in `vault_wiring`); non-UTF-8
  values remain impossible in the core text registry (`&str`).
- **G7:** P5-08 parked (§4); P5-07 crate-level with real mailbox parked
  (`handoff`); OpenBao resolver opt-in, no real OpenBao/TLS measured; P6-03 is a
  recorded operator directive for Phase 6 (a CEF runtime spike ran 2026-12-16,
  §12-6 still open); Phase 5 **not** declared closed (§12-5 measured technically with
  reservations; formal acceptance = operator).

## 7. Next step

What remains depends on the operator or future integration, not this lane: (1)
operator decision on P5-08 (`proxyRef` fail-closed); (2) real mailbox
credential for P5-07 via `handoff` (the IMAP TLS 993 adapter is delivered; public-server
trust and webhook signature remain); (3)
install `OpenBaoSecretResolver` at an explicit wiring point (default remains
the panel) and smoke with real OpenBao (token only via vault/`fill_secret`);
(4) OTP wiring in `request_flare`/fill when there is a product decision.
The isolated final gate of the phase stays in the §5/orchestrator slot; no formal
acceptance is declared here. Phase 6 runs only under the recorded P6-03 operator directive
(a CEF runtime spike ran 2026-12-16; §12-6 remains open).
