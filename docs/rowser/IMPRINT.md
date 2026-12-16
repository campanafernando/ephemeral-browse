# Rowser — Encrypted imprint: `rowser-imprint` crate, relay (P2-02/03/06/07/08), partial IndexedDB (P2-04), profile-copy (P2-10) and soak (P2-09)

> State: `rowser-integration` @ `3e09994` (2026-12-15) with the Phase 2 lanes
> merged: `rowser-imprint` crate (`ad8a562`, P2-01..06), wiring/CHIPS/isolated world/caps/clone
> (`f0508b3`, P2-02/03/07/08), profile-copy (`8092ccb`, P2-10) and the 100-clone soak (`b6fc519`,
> P2-09). Phase's final gate: **F 0, G1 0, G2 1171 passed / 0 failed / 2 ignored** (§6.2).
> `imprint_save`/`imprint_clone` are Rowser-profile tools (`rowser` binary default ON; legacy
> aliases OFF). Live relay `:19988`, operator profile/Chrome and OpenBao untouched. Code:
> `rust/crates/rowser-imprint/` (pure core) and `rust/crates/browse-relay/src/rowse.rs`
> §Imprints (driver + tools). Tests: `rust/crates/rowser-imprint/tests/*.rs`,
> `rust/crates/browse-relay/tests/imprint_*.rs`, `rowse_tools.rs`, `rowse_e2e.rs`,
> `rust/crates/browse/tests/mcp_protocol.rs`.

## 0. Where each half lives (P2 extraction)

| Half | Crate | Content |
|---|---|---|
| Pure (schema, caps, CHIPS, scope, cipher, store) | `rowser-imprint` | `ImprintEnvelope`/`ImprintSnapshot` (+`validate`), `CaptureInfo`/`IndexedDbCapture`/`PartialCapture`, `normalize_cookies`/`drop_expired_cookies`, `parse_storage_result`/`storage_restore_expression`/`validate_storage_scope*`/`validate_storage_caps*`, `encrypt_imprint*`/`decrypt_imprint`/`decrypt_snapshot`, `ImprintFileStore`, persistence decision, `origin_of`/`host_of_origin`/`cookie_matches_origin` |
| Driver/tools | `browse-relay` (`rowse.rs`) | `capture_imprint`, `set_imprint_cookies`, `restore_imprint_storage`, `restore_imprint`, `wait_ready`, `aad_origin`, tools `imprint_save`/`imprint_clone`, in-memory cache `IMPRINTS` |

`rowse.rs` reexports the crate API (`rowse::ImprintEnvelope`, `encrypt_imprint`,
`origin_of`, ...); no local copy remained. `browse-relay` depends on
`rowser-imprint` by path and no longer uses `chacha20poly1305` directly
(`rust/Cargo.lock`: only the package's dependency list changed).

## 1. What a capture covers — and what it declares it does not cover

Every capture (`capture_imprint`) carries a `capture` field (`CaptureInfo`),
inside the ciphertext (snapshot) and as envelope metadata:

```json
{
  "cookies": true,
  "localStorage": true,
  "sessionStorage": true,
  "indexedDB": { "included": false, "reason": "not_implemented", "explicit_partial": true }
}
```

(`indexedDB` is the wire name; in Rust: `indexed_db`.)

- `imprint_save` always returns `partial: true` + the complete `capture` when the
  capture is partial, and `imprint_clone` repeats `partial`/`capture` in the return.
  A silently partial capture never exists: inconsistent coverage
  (`included && explicit_partial`, or excluded without the flag) is refused in
  `CaptureInfo::validate`, at encryption, at store reading and at decryption.
- The clone restores cookies + local/sessionStorage and **never** pretends to restore
  IndexedDB: whoever consumes the return sees `partial:true` and may decide not to
  depend on a session that lives only in IDB.
- Other storages outside the capture (Cache Storage, service workers)
  also do not enter; the public signal of that incompleteness is the same
  `partial:true`, with the `indexedDB` field recording the measured reason (§4).

## 2. Envelope and cipher

- ChaCha20-Poly1305, random 12-byte nonce per save, AAD
  `{imprint_id}|{origin}|1`, hex `sha256` over the ciphertext.
- JSON envelope: `{version:1, imprint_id, name?, created_at, origins, entries,
  bytes, sha256, aad, ciphertext, nonce, capture}` — only ciphertext at rest;
  plaintext only in memory between capture/decryption and zeroed after use in both
  directions (`decrypt_snapshot` does `fill(0)` on success and failure). New output
  fields (`persisted`, `partial`, `capture`) are additions; the previous fields and
  the `required` set do not change.
- Compatibility: old JSON without `capture` (envelope or snapshot) deserializes
  with the default = the explicit exclusion of IndexedDB — honest behavior
  for pre-P2-04 envelopes, with no migration needed.
- `encrypt_*` validates `imprint_id` (whitelist) and non-empty origin before the
  cipher; `decrypt_imprint` validates the whole envelope (caps, AAD shape,
  sha256, nonce) before opening the AEAD.

## 3. P2-06 — Atomic 0600 persistent store

### 3.1 When it persists (security decision)

| Situation | Behavior |
|---|---|
| `OPENCODE_BROWSER_IMPRINT_KEY` set (base64, 32 bytes) | Persists to disk (`persisted:true`); survives a relay restart with the same key+directory. |
| No env key (process-local key) | **Does not persist** (`persisted:false`): the imprint lives only in process memory. No unreadable orphan ciphertext stays on disk. |
| Invalid env key (does not decode to 32 bytes) | Error, as before; nothing is created on disk. |
| Configured store but the write fails (IO/permission) | `imprint_save` **fails closed**; it does not silently fall back to memory. |

**No-key window (explicit decision, P2-06):** without `OPENCODE_BROWSER_IMPRINT_KEY`
the imprint is pure memory (`persisted:false`): a relay restart loses all
imprints and whoever kept them only in memory gets “no imprint ...” on the next clone.
That window is **accepted and declared** (it is the cost of never writing
ciphertext with an ephemeral key), not a bug. A production deployment requires a stable key
(operator custody) **and** `OPENCODE_BROWSER_IMPRINT_DIR` or a stable state
dir; without that the product does not promise imprints across restarts.

The key is never written to disk, log or return. Rotating/removing the env key
makes old envelopes unreadable — decryption fails closed (§5); delete the
store directory when rotating.

### 3.2 Where it lives

- Override: `OPENCODE_BROWSER_IMPRINT_DIR` (**absolute** path; relative is refused).
- Default: `<state>/browse/imprints` (`$XDG_STATE_HOME/browse/imprints`,
  `~/.local/state/browse/imprints`, or under `OPENCODE_BROWSER_HOME` in isolated/test relays)
  — the same layout as `Paths::from_env`, mirrored in the crate
  without depending on `browse-relay`. Never the repo, never shared public `/tmp`.
- One file per imprint: `<imprint_id>.json`. The store directory is created/forced
  0700; ancestors (e.g. the state dir) are the normal relay layout's responsibility.

### 3.3 Writing and reading

- Atomic write via `browse_core::files::write_private`: temp 0600 with
  `create_new` → write → `fsync` of the file → `rename` → `fsync` of the parent;
  on error the temp is removed (no `.partial-*` remains). After the rename the
  file receives an explicit `chmod 0600` (Unix). Concurrency: distinct saves
  do not interfere; two saves of the same id leave **one** whole envelope
  (the last rename wins), never interleaved bytes.
- Only ciphertext + sha256 + metadata go to disk (incl. the `name` label, which is
  non-secret metadata, and the `capture`). A sweep of bytes/test sentinel strings over
  the whole directory = 0 plaintext hits (proved in test).
- Fail-closed reading (`ImprintFileStore::load`): missing file → `None`;
  invalid JSON, size above the ceiling, `imprint_id` ≠ file name
  (swapped envelope), divergent sha256, nonce ≠ 12 bytes, version ≠ 1 or
  inconsistent `capture` → error. Decryption (`decrypt_snapshot`) still checks
  the whole envelope and that the `capture` inside the ciphertext is **identical** to the envelope's;
  divergence (e.g. an envelope tampered to claim IDB coverage)
  is refused.
- Clone lookup: in-memory cache first; on a miss, the on-disk store
  (when configured). A present-but-corrupted envelope on disk is an error,
  never a “not found”.
- Errors never carry values: only `imprint_id` (returned to the caller on save)
  and counts/sizes.

### 3.4 Caps (before writing and before reading/decrypting)

| Cap | Value | Where it bars |
|---|---|---|
| `MAX_IMPRINT_BYTES` | 8 MiB — **ciphertext/stored** cap (A1 fixed 2026-12-16) | serialized capture, `validate`, `save`, `load`, `decrypt` |
| `MAX_IMPRINT_PLAINTEXT_BYTES` | `MAX_IMPRINT_BYTES - 16` (AEAD tag) | `encrypt_*` refuses a larger plaintext before encrypting; a post-encrypt guard re-checks the ciphertext cap |
| `MAX_IMPRINT_ENTRIES` | 10,000 (cookies + storage pairs) | `capture_imprint`, `encrypt_*`, `save`, `load`, `decrypt` |
| `MAX_STORAGE_BYTES` | 2 MiB (serialized `{local,session}` payload) | `capture_imprint`, `storage_restore_expression` |
| `MAX_STORED_IMPRINTS` | 256 files in the store | `save` (counts `*.json` before writing a new id) |
| File on disk | `MAX_IMPRINT_BYTES` + base64 expansion + slack (`max_imprint_file_bytes`) | `save`/`load` |

A cap burst is an explicit error with the stable prefix `ResourceExhausted:` and the
historical substrings `MAX_IMPRINT_BYTES`/`MAX_IMPRINT_ENTRIES` (or
`MAX_STORAGE_BYTES`), with no state/value dump and no truncation. The tools
propagate that error as an `isError:true` result (§5.4).

Envelope metadata (`name`, `created_at`, `origins`, `entries`) is authenticated
(B1 fixed 2026-12-16): the cipher AAD folds in an optional `metadata_sha256`, `validate`
re-checks it and `decrypt_snapshot` cross-checks origins/entries/capture against the
decrypted snapshot. Legacy envelopes without the field still decrypt with the legacy AAD.

### 3.5 `imprint_id` as a file name, with no traversal

Whitelist validation: 1–64 chars of `[A-Za-z0-9_-]`, starting alphanumeric
(`validate_imprint_id`). No dot/slash: `..`, `../x`, `a/b`, `a\x`, `.hidden`,
spaces and over-long ids are refused on save, load and clone; the resulting path
still has the store directory checked as its parent.

## 4. P2-04 — IndexedDB: what was measured and why `PartialCapture`

Spike run on an own headless Chrome (`launch_raptor`, disposable profile,
loopback fixture) with a `probe-db` database (store `kv`, keyPath
`id`) containing simple **and** structured values (nested object, `Date`,
`ArrayBuffer`/typed array, `Blob`). Method and times are single-probe medians
— the permanent test (`idb_spike_real_chrome_...`) does not lock onto these
numbers:

| Path | Measured | Conclusion |
|---|---|---|
| CDP `IndexedDB.enable` | OK (`{}`), ~1–3 ms | The domain opens; it requires `enable` on the session. |
| CDP `requestDatabaseNames {securityOrigin}` | OK, lists the database, ~1–2 ms; with no origin/storageKey/bucket → a protocol error naming the three forms | Enumerable metadata. |
| CDP `requestDatabase {securityOrigin, databaseName}` | OK, returns stores with typed `keyPath`, `autoIncrement` and indexes, ~1–3 ms | Recoverable schema. |
| CDP `requestData` | **`Invalid parameters` in every tried form** (~0–6 ms): no `keyRange`, `keyRange:null`, `{}`, `lower` as a string and as `{string}`, with `skipCount/pageSize`, with `storageKey`, and in snake_case | The CDP data path returned no entries on the pinned Chrome; depending on it would be protocol guesswork. |
| JS `indexedDB.databases()` (via `Runtime.evaluate`, awaitPromise) | OK, lists `{name, version}` | JS enumeration works in the isolated/main world. |
| Naive JS dump `JSON.stringify(getAll())` | Loses types **silently**: `Blob` → `{}`, `ArrayBuffer` → `{}`, `Date` → ISO string | A naive dump is loss disguised as success. |
| JS dump with a custom serializer | Recovers `Date`/`ArrayBuffer` by marking types; `Blob` requires `await blob.arrayBuffer()` per record and `File`/stream handling | A faithful dump is a new typed serializer, with its own caps. |

A complete faithful dump would still need: recreating databases with version, stores
(keyPath/autoIncrement), indexes (unique/multiEntry), composite/array keys,
the autoIncrement counter, cursor order, pagination with a ceiling (a `getAll`
with no ceiling is an OOM waiting to happen), multi-origin/frame scope, and the symmetric restore
— roadmap effort L, with a large silent-corruption surface.
**Decision: explicit `PartialCapture`** (above), never a silently partial copy.
Trail to full IDB later: a typed serializer
with per-origin restore tests + caps (the rest of P2-04) or the stopped-browser profile copy
(P2-10), which covers IDB without understanding the format — implemented as a
crate in [`IMPRINT-PROFILE-COPY.md`](research/IMPRINT-PROFILE-COPY.md) and still **not
wired** into the relay.

Guard note: on the direct Raptor driver these CDP methods do not go through the
`GuardedTabDriver`; on the relay's guarded path, `IndexedDB.*` outside
`enable/disable` requires the tab's origin (or `OPENCODE_BROWSER_ALLOW_ALL_STORAGE=1`)
— one more reason not to improvise the dump.

## 5. P2-02/P2-03/P2-07/P2-08 — relay: CHIPS, isolated world, scope, caps, clone

### 5.1 Capture (`capture_imprint`)

- **Cookies** through the crate's normalizer: `partitionKey` (`topLevelSite`,
  `hasCrossSiteAncestor`), `sourceScheme`, `sourcePort`, `sourceType`,
  `sameParty`, `priority`, `sameSite`, `httpOnly`, `secure` and `expires` are
  preserved; a cookie with `expires > 0 && expires <= now` is discarded;
  session/`-1`/`0` stay. The `origins` filter keeps host-suffix matching (as before).
- **Storage in the isolated world**: `TabDriver::evaluate` with
  `Realm { frame: main.id, world: World::Isolated }` (main frame of
  `driver.frames()`). A page that overwrites `Object.entries`, the `localStorage`
  global or `Storage.prototype` in the main world neither sees nor alters the capture.
- **Scope**: with a non-empty `origins`, the main frame's origin must be in the
  filter (exact origin match after `origin_of`) **before** reading storage;
  otherwise an error (no silent partial capture).
- **Caps**: `MAX_STORAGE_BYTES` on the storage payload and `MAX_IMPRINT_ENTRIES`
  on the total entries, both fail-closed with no truncation.

### 5.2 Restore (`set_imprint_cookies`/`restore_imprint_storage`)

- Cookies expired at restore time are discarded before
  `Storage.setCookies` (a snapshot may outlive its cookie); CHIPS passes intact.
- Storage only restores if the tab's current origin is among the saved origins
  (`validate_storage_scope`); the crate's expression is JSON-injected, escaped
  (`<>&`, U+2028/29) and capped. It runs in the main frame's isolated world.

### 5.3 Clone (`imprint_clone`)

Order: decrypt → validate storage caps → resolve target → **validate the target's scope
before spawning** (with non-empty storage; a target of another origin is refused without
opening a Raptor) → spawn → `Storage.setCookies` before navigating → navigate →
`wait_ready` (10 s) → restore storage at the saved origin → best-effort cookie
verification. A failure at any step disconnects/cleans up the already-opened Raptors.
The source is immutable: capturing/cloning only reads the envelope/snapshot.

### 5.4 Tools (P2-08)

- `imprint_save`/`imprint_clone` declare an `outputSchema`; the real output is
  validated against it in the E2E (`schema_mismatch == None`) and the schemas are
  checked in `mcp_protocol` (keeping the 35/36/46/47 counts).
- Caps return an error with the `ResourceExhausted:` prefix and the cap substring,
  as an `isError:true` result (no panic, no state dump).

## 6. Measured evidence (Phase 2 lanes + final gate @ `3e09994`)

### 6.1 Per lane

Environment: `CARGO_TARGET_DIR=/tmp/opencode/target-p2`, `CARGO_BUILD_JOBS=2`,
Chrome `/tmp/opencode/chrome/chrome-linux64/chrome`.

| Gate | Command | Result |
|---|---|---|
| `rowser-imprint` crate (p2-crate, `ad8a562`) | `cargo test -p rowser-imprint --locked -- --test-threads=1` | 36 passed, 0 failed (cookies 4, crypto 7, envelope 6, idb 5, store 10, web_storage 4) |
| crate + profile-copy (p2-profile-copy, `8092ccb`) | idem | **45 passed** (36 + profile_copy 9) |
| store + IDB | `cargo test -p browse-relay --test imprint_store --locked -- --test-threads=1` | 10 passed, 0 failed |
| hardening | `cargo test -p browse-relay --test imprint_clone_hardening --locked -- --test-threads=1` | 5 passed, 0 failed |
| CHIPS/isolated Chrome | `cargo test -p browse-relay --test imprint_capture_e2e --locked -- --test-threads=1` | 2 passed, 0 failed |
| 100-clone soak (p2-soak, `b6fc519`) | `cargo test -p browse-relay --test imprint_clone_soak --locked -- --test-threads=1` | 1 passed, 0 failed (exact gate 67.0 s) |
| fake tools | `cargo test -p browse-relay --test rowse_tools --locked -- --test-threads=1` | 20 passed, 0 failed |
| E2E relay+Chrome | `cargo test -p browse-relay --test rowse_e2e --locked -- --test-threads=1` | 1 passed, 0 failed |
| MCP | `cargo test -p rowser --test mcp_protocol --locked -- --test-threads=1` | 10 passed, 0 failed |
| relay lib | `cargo test -p browse-relay --lib --locked` | 218 passed, 0 failed, 1 ignored |
| clippy | `cargo clippy -p browse-relay -p rowser --all-targets --locked -- -D warnings` | ok |
| fmt | `cargo fmt --all -- --check` | ok |

### 6.2 Phase's final gate (`final-gate`, 2026-12-15 12:27–12:41Z)

Worktree `/tmp/opencode/final-gate` @ `3e0999404190187e600b0e2d21825d57f4a912e1` (= integration,
precondition: no parallel Chrome lane; G2 ran isolated, 1st run). Logs with the full SHA
in the header in `/tmp/opencode/final-gate/logs/`.

| Gate | Command | Exit | Measured |
|---|---|---|---|
| F fmt | `cargo fmt --all -- --check` | **0** | 1 s |
| G1 clippy | `cargo clippy --workspace --all-targets --locked -- -D warnings` | **0** | 0 warnings, 40.12 s |
| G2 test | `BROWSE_TEST_CHROME=… cargo test --workspace --locked -- --test-threads=1` | **0** | **89 blocks, 1171 passed / 0 failed / 2 ignored**, ~11.5 min |
| doc | `cargo doc --workspace --no-deps --locked` | **0** | 11 **pre-existing** warnings outside the new crates (`rowser-stream`, `browse-relay`, bins, `rowser-vault`) |
| scan | secret/PII regex over the 5874 added lines of the diff `b7080cd..3e09994` | — | **0 real hits** (test canaries/synthetic fixtures classified) |

Delta vs the Phase 1 gate @ `9bef366` (1094/0/2 in 73 blocks): **+77 passed, +16 blocks**, ignored
unchanged (2, pre-existing: `screencast::tests::measure_base64_decode` and
`tests::memory_after_big_results`). No “no Chromium found”.

### 6.3 §12-2 × final-gate evidence

| # | Criterion (`ROADMAP.md:301`) | Evidence | Result |
|---|---|---|---|
| 1 | only ciphertext+sha256, 0 plaintext | `crypto.rs:41` `roundtrip_and_plaintext_never_in_envelope`; `store.rs:66` `canary_never_touches_disk`; 0600/0700 store `store.rs:82`; soak `scan_clean` | PASS |
| 2 | wrong key/AAD fails | `crypto.rs:55` `wrong_key_fails_closed`; `:62` `tamper_matrix_fails_closed`; `store.rs:95` tamper/id-swap; AAD `{imprint_id}\|{origin}\|1` | PASS |
| 3 | CHIPS preserved, expired discarded | `cookies.rs:17` golden jar; `:44` expiry boundary; `imprint_clone_hardening.rs:206,259`; real Chrome `imprint_capture_e2e.rs:103` | PASS (loopback http; production HTTPS not measured) |
| 4 | full IDB **or** explicit `PartialCapture` | `idb.rs:7` default = explicit partial; `:48` legacy→partial; `imprint_store` IDB metadata spike works but the dump is lossy | PASS by the **alternative clause** (`partial:true`) — real IDB is not captured (by design) |
| 5 | clone ≥2 logged-in/isolated Raptors, immutable source | `rowse_e2e`: 2 clones restore cookie+local/sessionStorage, mutating A does not affect B/source, another origin refused without spawning; fake-driver hardening `imprint_clone_hardening.rs:206,237,245,259,318`; `imprint_capture_e2e.rs:103,160` isolated-world/main-world poison | PASS (real Chrome + fake-driver) |
| 6 | `MAX_IMPRINT_BYTES` enforced | `envelope.rs:83` caps→`ResourceExhausted`; `web_storage.rs:35`; `store.rs:131`; `imprint_clone_hardening.rs:245,318` (entries, without touching a browser); `rowse.rs:2445` in the tool | PASS (bytes + entries) |
| 7 | 100 clones RSS ±5%, no fd leak | `imprint_clone_soak.rs:436`; run2 `--nocapture`: RSS **29976→30320 kB (+344, +1.1%)**, band ±1498, **fds 15→15**, warmup 75, 100 clones verified, 64.1 s; exact gate PASS 67.0 s; in the final gate 1p in 69.51 s | PASS (`--nocapture` off → lane numbers; the internal ±5% assert holds) |

P2-10 (fallback, outside §12-2's text): `profile_copy.rs` (287 l) + 9 tests including real Chrome
`tests/profile_copy.rs:410` — PASS at the gate (9p). **The relay does not consume it** (no tool/flag) — see §7.

### 6.4 Measured behavior

- **CHIPS (real Chrome, loopback http):** `Storage.setCookies` accepted a partitioned cookie
  (`secure:true`, `sameSite:"None"`, `partitionKey.topLevelSite`
  = origin, fixture's `sourcePort`). The capture preserved
  `partitionKey {topLevelSite:"http://127.0.0.1", hasCrossSiteAncestor:false}`,
  `sourceScheme:"Secure"`, `sourcePort`, `expires`; the restore on a second tab
  returned the cookie with the same `partitionKey`/`sourceScheme`/`sourcePort`.
  (Chrome normalizes `topLevelSite` to the siteless port.)
- **Isolated world (real Chrome):** a page that in the main world overwrites
  `Object.entries` (throw), the `localStorage` global (fake object) and
  `Storage.prototype.setItem` (throw) → `capture_imprint` read the real values
  (`k=real`, `s=real-session`), `restore_imprint_storage` wrote the pairs and a
  re-capture read them back; a restore with a foreign origin refused.
- **Clone E2E (relay + Chrome):** 2 cloned Raptors restore cookie +
  localStorage + sessionStorage; mutating clone A does not affect clone B nor the
  source; the source keeps its original values; a target of another origin refused
  without spawning a Raptor; a 2 MiB+1 value in `localStorage` → `imprint_save` fails
  `ResourceExhausted ... MAX_STORAGE_BYTES`.
- **Cap in the tool (clone):** an envelope forged on disk with 10,001 entries →
  `imprint_clone` fails `ResourceExhausted ... MAX_IMPRINT_ENTRIES` before
  opening any Raptor (the test re-executes the binary in a child process with the env
  key, because edition 2024 has no safe `set_var`).
- **Plaintext on disk:** canary sweep over the whole store directory = 0
  hits (crate/`imprint_store` test).
- **100-clone soak:** 9 historical runs (p2-soak report): with no single arena the
  runs 1–3 failed the band (+5.6% to +10.5%) through per-thread glibc arena retention;
  with `GLIBC_TUNABLES=arena_max=1:trim_threshold=65536` via the test's re-exec
  (no `unsafe`), RSS stays flat (+1.1–1.7%) and fds stable. Reading:
  a bounded cache/pool filling up, not a linear leak (the slope decelerates in all
  runs) — n=100 does not distinguish the two (§7).

### 6.5 Profile-copy (P2-10)

Own doc: [`IMPRINT-PROFILE-COPY.md`](research/IMPRINT-PROFILE-COPY.md). Measured summary:
9 crate tests + real Chrome roundtrip 2× (copy 138 files/76 dirs/2,403,216 B
and 137/76/1,492,532 B; relaunched at the destination, cookie + localStorage present);
missing `BROWSE_TEST_CHROME` → **FAILED as required** (a set env never becomes a
skip). Use trigger: the caller sees `partial:true` and the session depends on
IndexedDB/Cache/SW; restore = relaunch Chrome in the copied directory. Never the default.

## 7. Remaining honest limits

- IndexedDB (and Cache Storage/service workers) are **not** captured nor
  restored; `partial:true` is the contract. Sessions depending on them ask for
  P2-10 or a future typed dump. §12 closes by the explicit alternative clause
  (`PartialCapture`), **not** by full IDB capture — whoever reads “full IndexedDB”
  isolated overestimates the coverage.
- Main frame only: iframe storage does not enter the capture.
- The `origins` filter must include the tab's exact origin: a host-only filter is
  refused before the storage read (the message says to pass the full origin).
- A storage restore requires the exact saved origin; `imprint_clone` with an explicit `url`
  of another origin is refused when there is storage (no spawn).
- CHIPS was proved over loopback http with real Chrome; partitioned cookies in
  production (HTTPS/`SameSite=None; Secure; Partitioned`) were not measured here.
  A malformed `partitionKey` (without the expected types) is omitted by the crate's
  normalization and the cookie stays unpartitioned (a trusted CDP emits correct types).
- `wait_ready` still uses `Runtime.evaluate` in the main world for
  `document.readyState` (readiness only, no session values). The post-clone verification
  is best-effort: it reads cookies and does not compare values.
- Without `OPENCODE_BROWSER_IMPRINT_KEY` there is no persistence (accepted window, §3.1);
  with it, the on-disk envelope is readable only with the **same** key. The key lives
  in the relay environment (operator custody): whoever reads the environment reads the key; the
  store adds no at-rest key encryption beyond 0700/0600.
  Rotating the key makes old envelopes unreadable (delete the store when rotating).
- The store count cap is checked before writing; under a race of distinct saves
  it is approximate at the margin (the atomic rename is the hard guarantee).
- A symlink planted inside the store by whoever already writes to the owner's 0700 directory
  is not the threat model (the directory is the user's own).
- A session cookie (with no `expires`/`-1`) is restored with no expiration; Chrome quotas and
  domain rules may still refuse a cookie at restore, and then the
  `Storage.setCookies` error surfaces to the caller.
- **Soak (P2-09):** measures the test relay's process, **not** Chrome's RSS
  (each clone launches a transient headless Chrome of hundreds of MB, outside the
  `VmRSS`); a sequential count=1 does not prove N simultaneous clones; n=100 does not
  distinguish a bounded cache from a slow leak; a debug build ≠ the release binary; the PASS
  depends on glibc tunables (`arena_max=1`+trim via re-exec) — on musl/another
  libc it returns to the runs 1–3 behavior (±5% may fail); without tuning the real relay
  may retain +1.7–3 MB over the first hundreds of clones (a pending product decision:
  accept or tune the arena in the binary); a flake under load (a 30 s navigation timeout)
  is infra, with verified cleanup.
- **Profile-copy (P2-10):** a snapshot ≠ live (a source writing during the copy =
  a mix of instants; “browser stopped” is the caller's premise, the lock is
  heuristic with a TOCTOU window); crash WAL/journal not measured; Windows/macOS portability
  and cross-machine/user not measured (cookies may not decrypt
  outside the original keyring); an internal symlink in an aged profile ⇒ total refusal;
  cap = payload bytes (`None` does not protect the disk). **The relay does not
  expose a profile-copy tool/flag** (wiring = a future lane; the lane's decision).
- A new `expect` in production outside this crate: `rowser-flare/src/audit.rs:177`
  (§ ROADMAP/FLARE-AUDIT-TUNNEL) — a serialization panic path of an own struct.

## 8. Next step

- Stress/product round: a ≥1000-clone soak on the release binary as a separate process
  (the real relay's RSS + Chrome's PSS per clone), an arena-tuning decision
  in the relay; CHIPS over real HTTPS; multi-origin restore; a typed IDB dump
  with caps.
- Decide the profile-copy wiring (dedicated tool × flag × parameter) with the
  browser confirmed stopped before copying; measure symlink refusals on a real profile,
  post-crash restore (WAL) and cross-machine.
- Before release: decide the production key custody (stable key +
  state dir + rotation) and document the memory window for the end user.
