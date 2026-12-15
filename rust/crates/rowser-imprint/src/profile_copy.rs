//! P2-10 stopped-profile copy: the explicit fallback for sessions the encrypted
//! imprint cannot cover.
//!
//! [`crate::CaptureInfo`] partial captures declare `partial: true` because
//! IndexedDB (and Cache Storage / service workers) are not read by the explicit
//! imprint path. When a session depends on that state, this module copies the
//! whole Chrome `user-data-dir` **with the browser stopped** and the copy is
//! restored by simply launching a new Chrome process on it — no format
//! understanding required. It is a fallback, never the default: `imprint_clone`
//! keeps restoring cookies + storage from a partial envelope (see `IMPRINT.md`).
//!
//! Fail-closed contract:
//! - The source must be an existing directory (a symlinked root is refused).
//! - A Chrome singleton lock (`SingletonLock` / `SingletonSocket` /
//!   `SingletonCookie`) at the source root means the browser may still be
//!   running: refuse before copying anything. A lock found deeper in the tree
//!   aborts the copy mid-walk (temp removed, destination never created).
//! - The destination must not exist (never overwritten) and must not overlap
//!   the source.
//! - Only regular files and directories are copied. Any symlink (or other
//!   special file) anywhere in the tree refuses the whole copy, so nothing in
//!   the destination can point outside it.
//! - The copy streams file-by-file into a random sibling temp directory
//!   (`<dst>.partial-<rand>`, 0700 dirs / 0600 files on Unix), fsyncs, then
//!   renames into place. Any error removes the temp tree; the destination is
//!   either complete or absent — never partial.
//! - Size is capped by default ([`DEFAULT_MAX_PROFILE_BYTES`]) and checked
//!   while streaming, so a runaway profile aborts instead of filling the disk;
//!   callers may pass their own cap (or `None`) to
//!   [`copy_profile_dir_limited`]. Streaming means memory stays flat either way.
//!
//! The copied directory contains session secrets (cookie/storage databases,
//! encrypted at rest by Chrome/OS key material). It is created 0700/0600 and
//! must stay outside any repository. This module never reads file *contents*
//! into a report or an error: results are counts and byte totals only, and
//! errors are generic (no profile file names or values).

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail};

/// Chrome singleton-lock entry names. Their presence in a `user-data-dir`
/// means a browser instance owns (or owned very recently) that profile.
pub const PROFILE_LOCK_NAMES: [&str; 3] = ["SingletonLock", "SingletonSocket", "SingletonCookie"];

/// Default size cap for [`copy_profile_dir`]: 2 GiB. Real profiles exceed the
/// 8 MiB imprint cap by orders of magnitude (cache, LevelDB, GPU cache), so
/// the imprint cap is meaningless here; 2 GiB bounds a runaway copy while
/// leaving normal profiles untouched.
pub const DEFAULT_MAX_PROFILE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Maximum directory nesting copied. Chrome profiles nest shallowly; the cap
/// turns a pathological tree into a refusal instead of a stack overflow.
const MAX_PROFILE_DEPTH: usize = 128;

const COPY_BUFFER_BYTES: usize = 64 * 1024;

/// Non-sensitive outcome of a profile copy: how much was copied, never what.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProfileCopyReport {
    /// Regular files copied.
    pub files: u64,
    /// Directories created, including the destination root.
    pub directories: u64,
    /// Total payload bytes copied (file contents only).
    pub bytes: u64,
}

/// Whether a Chrome singleton lock is present at the root of `src`
/// (`SingletonLock` / `SingletonSocket` / `SingletonCookie`, checked with
/// `symlink_metadata` so even a dangling lock symlink counts). This is a
/// heuristic, not proof the browser is stopped: a crashed browser can leave a
/// stale lock, and a browser can start after this check — the copy re-checks
/// before renaming into place, and the caller must still guarantee the
/// browser is stopped.
pub fn profile_has_lock(src: &Path) -> bool {
    PROFILE_LOCK_NAMES.iter().any(|name| std::fs::symlink_metadata(src.join(name)).is_ok())
}

fn io_error() -> anyhow::Error {
    anyhow!("profile copy failed while reading or writing profile files")
}

/// Copies a stopped Chrome profile directory to a new destination.
///
/// Requires `src` to be an existing directory with no Chrome singleton lock,
/// and `dst` (whose parent must exist) to not exist yet. Copies to a random
/// sibling temp directory (0700/0600 on Unix) with per-file fsync, then
/// atomically renames it to `dst`; any failure removes the temp tree and
/// leaves `dst` absent. Total copied bytes are capped at
/// [`DEFAULT_MAX_PROFILE_BYTES`].
pub fn copy_profile_dir(src: &Path, dst: &Path) -> anyhow::Result<ProfileCopyReport> {
    copy_profile_dir_limited(src, dst, Some(DEFAULT_MAX_PROFILE_BYTES))
}

/// [`copy_profile_dir`] with an explicit byte cap (`None` = uncapped, still
/// streamed so memory stays flat; the returned report always carries the
/// measured size).
pub fn copy_profile_dir_limited(src: &Path, dst: &Path, max_bytes: Option<u64>) -> anyhow::Result<ProfileCopyReport> {
    validate_source(src)?;
    validate_destination(src, dst)?;

    let parent = dst.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let dst_name = dst.file_name().ok_or_else(|| anyhow!("profile copy destination is invalid"))?.to_string_lossy();

    // Claim the temp root with an exclusive create, so the failure cleanup
    // below only ever removes a tree this call created.
    let mut temp: Option<PathBuf> = None;
    for _ in 0..16 {
        let candidate = parent.join(format!("{dst_name}.partial-{}", browse_core::rand::random_hex(8)));
        match create_private_dir(&candidate) {
            Ok(()) => {
                temp = Some(candidate);
                break;
            }
            Err(_) => continue,
        }
    }
    let temp = temp.ok_or_else(|| anyhow!("profile copy could not allocate a temporary sibling directory"))?;

    let mut stats = ProfileCopyReport { directories: 1, ..ProfileCopyReport::default() };
    let copied = copy_contents(src, &temp, &mut stats, max_bytes, 0).and_then(|()| sync_dir(&temp));
    let copied = match copied {
        Ok(()) => Ok(stats),
        Err(error) => Err(error),
    };
    let copied = copied.and_then(|stats| {
        // Re-check right before the rename: the browser (or another writer)
        // may have started, or the destination may have appeared, mid-copy.
        if profile_has_lock(src) {
            bail!("profile copy refused: a Chrome singleton lock is present (the browser may still be running); stop the browser before copying its profile");
        }
        if std::fs::symlink_metadata(dst).is_ok() {
            bail!("profile copy refused: the destination already exists (existing profiles are never overwritten)");
        }
        std::fs::rename(&temp, dst).map_err(|_| io_error())?;
        sync_parent(dst);
        Ok(stats)
    });
    if copied.is_err() {
        let _ = std::fs::remove_dir_all(&temp);
    }
    copied
}

fn validate_source(src: &Path) -> anyhow::Result<()> {
    match std::fs::symlink_metadata(src) {
        Ok(meta) if meta.file_type().is_symlink() => bail!("profile copy refused: the source profile path is a symbolic link"),
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => bail!("profile copy source is not an existing directory"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => bail!("profile copy source is not an existing directory"),
        Err(_) => bail!("profile copy source is not an existing directory"),
    }
    if profile_has_lock(src) {
        bail!("profile copy refused: a Chrome singleton lock is present (the browser may still be running); stop the browser before copying its profile");
    }
    Ok(())
}

fn validate_destination(src: &Path, dst: &Path) -> anyhow::Result<()> {
    match std::fs::symlink_metadata(dst) {
        Ok(_) => bail!("profile copy refused: the destination already exists (existing profiles are never overwritten)"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => bail!("profile copy destination already exists or cannot be checked"),
    }
    let parent = dst.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    match std::fs::symlink_metadata(parent) {
        Ok(meta) if meta.file_type().is_symlink() => bail!("profile copy refused: the destination parent is a symbolic link"),
        Ok(meta) if meta.is_dir() => {}
        _ => bail!("profile copy destination parent is not an existing directory"),
    }
    if dst.file_name().is_none() {
        bail!("profile copy destination is invalid");
    }
    // Overlap: canonical source vs. destination resolved through its parent.
    let src_real = std::fs::canonicalize(src).map_err(|_| anyhow!("profile copy source is not an existing directory"))?;
    let parent_real = std::fs::canonicalize(parent).map_err(|_| io_error())?;
    let dst_real = parent_real.join(dst.file_name().ok_or_else(|| anyhow!("profile copy destination is invalid"))?);
    if dst_real == src_real || dst_real.starts_with(&src_real) || src_real.starts_with(&dst_real) {
        bail!("profile copy refused: source and destination overlap");
    }
    Ok(())
}

fn create_private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(path)?
    }
    #[cfg(not(unix))]
    std::fs::create_dir(path)?;
    Ok(())
}

/// Copies the children of `src_dir` into the already-created `dst_dir`,
/// fsyncing `dst_dir` once its children are in place.
fn copy_contents(src_dir: &Path, dst_dir: &Path, stats: &mut ProfileCopyReport, max_bytes: Option<u64>, depth: usize) -> anyhow::Result<()> {
    if depth > MAX_PROFILE_DEPTH {
        bail!("profile copy refused: the profile nests too deeply");
    }

    let mut entries: Vec<std::fs::DirEntry> = std::fs::read_dir(src_dir).map_err(|_| io_error())?.collect::<Result<_, _>>().map_err(|_| io_error())?;
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let name = entry.file_name();
        if PROFILE_LOCK_NAMES.iter().any(|lock| name == *lock) {
            bail!("profile copy refused: a Chrome singleton lock is present (the browser may still be running); stop the browser before copying its profile");
        }
        let child_src = entry.path();
        let child_dst = dst_dir.join(&name);
        let meta = entry.metadata().map_err(|_| io_error())?;
        // `DirEntry::metadata` does not follow symlinks.
        let file_type = meta.file_type();
        if file_type.is_symlink() {
            bail!("profile copy refused: the profile contains a symbolic link");
        } else if file_type.is_dir() {
            create_private_dir(&child_dst).map_err(|_| io_error())?;
            stats.directories += 1;
            copy_contents(&child_src, &child_dst, stats, max_bytes, depth + 1)?;
        } else if file_type.is_file() {
            copy_file(&child_src, &child_dst, stats, max_bytes, &meta)?;
        } else {
            bail!("profile copy refused: the profile contains a non-regular file");
        }
    }
    sync_dir(dst_dir)
}

fn copy_file(src: &Path, dst: &Path, stats: &mut ProfileCopyReport, max_bytes: Option<u64>, src_meta: &std::fs::Metadata) -> anyhow::Result<()> {
    let mut input = File::open(src).map_err(|_| io_error())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let opened = input.metadata().map_err(|_| io_error())?;
        if (opened.dev(), opened.ino()) != (src_meta.dev(), src_meta.ino()) {
            bail!("profile copy refused: a profile entry changed while copying");
        }
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut output = options.open(dst).map_err(|_| io_error())?;

    let mut buffer = [0u8; COPY_BUFFER_BYTES];
    loop {
        let read = input.read(&mut buffer).map_err(|_| io_error())?;
        if read == 0 {
            break;
        }
        if let Some(cap) = max_bytes
            && stats.bytes.saturating_add(read as u64) > cap
        {
            bail!("ResourceExhausted: profile copy exceeds the maximum profile size ({cap} bytes)");
        }
        output.write_all(&buffer[..read]).map_err(|_| io_error())?;
        stats.bytes += read as u64;
    }
    output.sync_all().map_err(|_| io_error())?;
    drop(output);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dst, std::fs::Permissions::from_mode(0o600)).map_err(|_| io_error())?;
    }
    stats.files += 1;
    Ok(())
}

fn sync_dir(path: &Path) -> anyhow::Result<()> {
    File::open(path).and_then(|dir| dir.sync_all()).map_err(|_| io_error())
}

fn sync_parent(path: &Path) {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty())
        && let Ok(dir) = File::open(parent)
    {
        let _ = dir.sync_all();
    }
}
