# Rowser — P2-10: stopped-profile copy (`profile_copy`)

> **Research/evidence note (2026-12-16).** Dated record kept as written; it may describe states that have since changed. Canonical current documentation: [`../README.md`](../README.md).

> State: lane `p2-profile-copy` on `rowser-integration` @ `bb495ee`
> (`rowser-imprint` crate already merged). No live relay `:19988`, no
> operator browser/profile, no commit/push/deploy. Chrome used only
> own headless (`--headless=new --dump-dom`) in temporary directories.
> Lane synthesis: `p2-profile-copy-report.md` (handoff). Sibling contract:
> [`IMPRINT.md`](../IMPRINT.md) (encrypted envelope, `PartialCapture`).

## 1. Decision: when to use (and when not to)

The default path remains the encrypted imprint (`imprint_save` /
`imprint_clone`): cookies + local/sessionStorage, with `partial: true`
declared because IndexedDB, Cache Storage and service workers do **not** enter
the explicit capture (`docs/rowser/IMPRINT.md` §1, §4).

Profile copy is the **explicit fallback** for the case where the caller
sees `partial: true` **and** the session depends on IndexedDB/Cache/SW. In that case,
the whole `user-data-dir` is copied with the browser **stopped** and restored
by relaunching a new Chrome process over the copy — without understanding the format
of any of the databases. Consequences of the decision:

- It is not the default, not automatic: nothing in the relay calls this yet (wiring
  belongs to a later lane; §7). The caller decides, upon seeing `partial:true`.
- It covers by construction whatever the physical copy of the directory contains: LevelDB of
  IndexedDB/localStorage, Cache Storage, service workers, on-disk cookies,
  journal/WAL as they rest.
- The price is a filesystem snapshot, not a session capture: see §5
  (limits) before depending on this in production.

## 2. API (`rust/crates/rowser-imprint/src/profile_copy.rs`)

| Item | Where | Notes |
|---|---|---|
| `copy_profile_dir(src, dst)` | `profile_copy.rs:94` | Default cap `DEFAULT_MAX_PROFILE_BYTES` |
| `copy_profile_dir_limited(src, dst, Option<u64>)` | `profile_copy.rs:101` | `None` = no ceiling (streaming protects memory, not disk) |
| `ProfileCopyReport { files, directories, bytes }` | `profile_copy.rs:62` | Counts only; `directories` includes the root; `bytes` = file payload |
| `profile_has_lock(src)` | `profile_copy.rs:78` | Lock at the profile root (`symlink_metadata`: dangling symlink counts) |
| `PROFILE_LOCK_NAMES` | `profile_copy.rs:46` | `SingletonLock`/`SingletonSocket`/`SingletonCookie` |
| `DEFAULT_MAX_PROFILE_BYTES` (2 GiB) | `profile_copy.rs:52` | See §3.5 |

Reexport in `rowser_imprint::…` (`src/lib.rs:31,42`). No new dependency:
only `std` + `anyhow` + `browse_core::rand::random_hex` (already in the crate).

## 3. Fail-closed contract

1. **Source**: existing directory; a root symlink is refused
   (`validate_source`, `profile_copy.rs:148`). Any symlink in the tree
   (file or directory) refuses the whole copy — nothing at the destination may
   point outside it (`copy_contents`, `:200`). A non-regular file
   (FIFO/socket/device) also refuses (`:225`).
2. **Stopped-Chrome lock at the root** (`profile_has_lock`, `:78`): presence of
   any `Singleton*` at the root refuses **before** copying. A deeper lock aborts the walk in the
   middle (temp removed, destination never created). There is a re-check of the lock
   immediately before the rename (`:131`). Details and weaknesses of the heuristic: §5.2.
3. **Destination**: must not exist (never overwritten, `:163`), the parent must
   exist (we do not silently create parents, `:168`; symlinked parent refused),
   and source/destination may not overlap in canonical space (`:177-182` —
   destination inside the source is the obvious recursion).
4. **Atomicity**: copy to a random temporary sibling
   `<dst>.partial-<rand>` claimed with exclusive creation (`:109-120`),
   0700 on directories and 0600 on files (Unix; mode created already restricted and
   reinforced with chmod — a loose 0644 file at the source becomes 0600 at the destination).
   Streaming in a 64 KiB buffer (`copy_file`, `:233`), `fsync` per file,
   `fsync` per directory when closing its children (`sync_dir`, `:277`), rename
   to the destination and `fsync` of the parent. Any error removes the temp tree
   (`:141-143`): the destination is **complete or absent**, never partial — and a
   pre-existing destination comes out intact (measured in test).
5. **Size ceiling**: the cap is checked **during** streaming
   (`:257-261`, prefix `ResourceExhausted:` as in the rest of the crate). The
   default is 2 GiB — deliberately far from the imprint envelope's 8 MiB cap,
   which makes no sense for a profile (cache/LevelDB). Fresh headless profile
   measured here: ~1.5–2.4 MB (§4); a real profile with cache is orders
   larger, hence the configurable ceiling. `None` turns the ceiling off but streaming
   keeps memory flat; `ProfileCopyReport.bytes` always returns the
   measured size for the caller to decide.
6. **No leak in error/log**: errors are generic (no profile file name,
   no values); the return carries only counts and total bytes.
   The module never interprets content (copies opaque bytes).
7. **Secrets**: the copied directory contains session secrets (cookie/storage databases
   encrypted at rest by Chrome/OS material — the copy itself includes that material, §5.5). It stays 0700/0600, must live
   **outside any repo** and be treated as a credential: never log it,
   never commit it, delete it when discarding the session.

## 4. Measurements (evidence of this lane)

Environment: worktree `/tmp/opencode/p2-profile-copy` @ `bb495ee`,
`CARGO_TARGET_DIR=/tmp/opencode/target-p2-profile`, `CARGO_BUILD_JOBS=2`,
Chrome `/tmp/opencode/chrome/chrome-linux64/chrome` via
`BROWSE_TEST_CHROME` (own headless, temporary profile).

| Measurement | Result |
|---|---|
| `cargo test -p rowser-imprint --test profile_copy --locked -- --test-threads=1` | **9 passed, 0 failed** (~0.9 s) |
| `cargo test -p rowser-imprint --locked -- --test-threads=1` | **45 passed, 0 failed** (36 previous + 9 new; unit 0, doc 0) |
| `cargo clippy -p rowser-imprint --all-targets --locked -- -D warnings` | clean (after 2 test fixes: const-assert, useless `vec!`) |
| `cargo fmt --all -- --check` | clean |
| Real Chrome roundtrip — run 1 | copy: **138 files, 76 dirs, 2,403,216 bytes**; relaunched on the copy, cookie and localStorage present in the DOM |
| Real Chrome roundtrip — run 2 | copy: **137 files, 76 dirs, 1,492,532 bytes**; idem green assert |
| `BROWSE_TEST_CHROME` set to a missing binary | test **fails** (`Chrome env … points at a missing binary`) — a set env never becomes a silent skip |

Details of the Chrome test (`tests/profile_copy.rs:410`): loopback HTTP fixture
(`127.0.0.1:0`, own thread with clean stop) serves `/set` with
`Set-Cookie: pc=…; Max-Age=3600` and a script that writes `localStorage`; headless Chrome
seeds the profile and exits; the test confirms the absence of a lock
(`profile_has_lock == false` — a clean exit removes the `SingletonLock`), copies,
relaunches on the copy and reads `document.cookie` + `localStorage.getItem` reflected
in the DOM via `/get`. Bounded timeout (60 s/launch), child killed on Drop,
profiles/server removed on Drop. No `--virtual-time-budget`: no
assisted flush was needed — the process's clean exit sufficed in both runs.

FS matrix (all with an assert of “nothing left behind”: no destination and no
`.partial-*` beside it): tree with subdirs/300 KB file (content and
modes checked byte by byte), existing destination preserved, lock at the root
(the 3 names; `SingletonLock` as a dangling symlink, which is the real format),
nested lock, symlink to file, symlink to directory (escape), FIFO,
missing source/source file/destination inside source/missing parent, cap
bursting mid-way (temp removed) and cap `None` copying, empty profile.

## 5. Limitations, gaps and risks (honest)

### 5.1 A stopped snapshot is neither a live migration nor an atomic copy of the source
The guaranteed atomicity is of the **destination** (complete or absent). Relative to the
source, it is a sequential snapshot: if something writes to the source during the copy,
the result may mix states from different instants (e.g. an inconsistent LevelDB
between `.log` and `.ldb`). The “browser stopped” premise belongs to the
caller — the code only verifies it heuristically (§5.2). There is no filesystem
snapshot (LVM/btrfs/ZFS) nor write pause.

### 5.2 The lock check is a heuristic, in both directions
- **False negative (the dangerous one)**: lock removed but the browser still alive
  writing (shutdown in progress), or a browser that **starts during** the
  copy. Mitigations present: a nested lock aborts the walk, a re-check
  immediately before the rename (`profile_copy.rs:131`), and on Unix the
  opened file is checked by `(dev, ino)` against the `lstat`
  (`:234-241`) — an inode swap mid-way is refused. Honest residue:
  there is a TOCTOU window between the re-check and the `rename`; a destination
  **created in that window** as an empty directory by the same user could
  be replaced by the rename (a rename over an empty directory succeeds
  on Unix). We do not use `renameat2(RENAME_NOREPLACE)` because it would require a new dep
  (`libc` is not a dependency of the crate). Accepted threat model:
  the user's own directory, with no hostile concurrent writer.
- **False positive (the annoying one)**: a Chrome crash leaves an orphaned `SingletonLock`
  and the copy is refused until someone cleans the profile. Desired behavior
  (fail-closed); the caller needs a conscious manual-cleanup path — deleting a live browser's profile lock corrupts the session.
- Lock present but browser long dead = refusal. Absent lock ≠ proof
  of a stopped browser (§5.1).

### 5.3 Journal/WAL and the “toppled” state
We copy bytes as they are. With the browser cleanly shut down, LevelDB already
checkpointed at shutdown. With a profile of an engine **dead by crash**
(journal/WAL unapplied), the copy is faithful and recovery is Chrome's own
when relaunched over the copy — not measured in this lane (only a clean exit
was measured). A transaction present only in a dead process's WAL may or may not
survive depending on Chrome's recovery; do not promise otherwise.

### 5.4 Portability
- 0700/0600 modes are only applied on Unix. Off Unix files are born
  with the platform defaults (no chmod) — on Windows
  `File::open(dir).sync_all()` tends to fail and the copy refuses everything:
  **not tested on Windows/macOS**; this lane measured Linux/pinned Chrome.
- Directory `fsync` propagates errors (fail-closed): exotic filesystems
  where dir sync fails make the copy impossible instead of silently
  non-durable. On a common local fs (measured tmpfs/ext4) it works.
- **Another machine/user**: not measured. The copy includes Chrome's vault
  material (`Local State` etc.); if that material is bound to the
  OS/user keyring, cookies/storage may not decrypt in another
  context. Measured only: same host, same user, new process.
- Legitimate symlinks in an aged real profile refuse the whole copy
  (safe, but may surprise). Measured: a fresh profile after a clean exit
  contains no symlink beyond the already-removed lock. The operator's profile was **not**
  touched, by scope — the refusal rate on real profiles is unknown.
- Hardlinks at the source become independent files at the destination (content
  copied again): safe (no link to the outside is preserved), but the
  report's `bytes` counts duplicates and the destination disk may grow beyond
  the source's apparent size.

### 5.5 Secrets and destination lifecycle
The destination is, itself, a complete session credential (broader than
an imprint: it includes everything Chrome stored). 0700/0600 mitigate reading
by third parties on the same host, but: whoever reads the destination reads the session. Nothing here
periodizes/deletes destinations — the caller owns the lifecycle (create outside
the repo, delete at the end, do not log content paths). Rotating the
site's secret (revoking the session) remains the real invalidation.

### 5.6 Other deliberate limits
- Maximum nesting depth 128 (`profile_copy.rs:55`): above
  that the copy refuses (protection against a pathological tree, not a real profile
  limit).
- The cap counts **payload bytes copied**, not disk blocks; a `None` cap
  does not protect against a full disk (only streaming protects memory).
- Generic errors with no file name hinder operational debugging —
  a deliberate anti-leak trade-off (§3.6). Local debugging: reproduce with
  the test tree, not with the real profile.
- The relay does **not** consume the module yet: no new tool, no flag.
  `PartialCapture` remains the public contract until the wiring lane
  decides the surface (dedicated tool × explicit parameter).

## 6. Tests

```bash
export CARGO_TARGET_DIR=/tmp/opencode/target-p2-profile CARGO_BUILD_JOBS=2
export BROWSE_TEST_CHROME=/tmp/opencode/chrome/chrome-linux64/chrome
cargo test -p rowser-imprint --test profile_copy --locked -- --test-threads=1 --nocapture
cargo test -p rowser-imprint --locked -- --test-threads=1
cargo clippy -p rowser-imprint --all-targets --locked -- -D warnings
cargo fmt --all -- --check
```

Coverage (`tests/profile_copy.rs`): tree/modes/report copy (`:67`),
existing destination (`:110`), root+nested locks (`:125`), file/dir symlink
(`:165`), special file/FIFO (`:193`), invalid sources and
overlap (`:208`), atomic cap + `None` (`:237`), empty profile (`:258`),
real Chrome roundtrip (`:410`). The Chrome test skips **only** if no
Chrome exists (the `BROWSE_TEST_CHROME`/`OPENCODE_BROWSER_CHROME` envs or the
known pinned path); with an env set and a missing binary it **fails**
(measured, §4) — the “no Chrome installed” branch is the only one not exercised
on this machine (the pinned one is present).

## 7. Next step

1. Relay wiring lane (p2-relay-core/final): decide the surface —
   probably an explicit tool/flag separate from `imprint_clone`, which can only
   be invoked with the session browser **stopped** (the tool layer
   needs to stop/confirm the session first; this module does not know how to stop anyone's
   browser).
2. Link this doc from `IMPRINT.md` in the final docs lane
   (out of this lane's scope; `IMPRINT.md` untouched here).
3. Before use with a real profile: measure the symlink refusal rate on an
   aged profile and the restore behavior after a crash death
   (unapplied WAL, §5.3) and after a machine/user change (§5.4).
4. If the rename TOCTOU window (§5.2) stops being acceptable, switch
   to `renameat2` NOREPLACE behind an approved minimal dep.
