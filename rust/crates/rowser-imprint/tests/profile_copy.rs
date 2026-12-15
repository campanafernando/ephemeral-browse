//! P2-10 profile copy: FS unit matrix (modes, atomicity, lock/symlink/cap
//! refusals) plus a real-Chrome roundtrip (headless own Chrome, loopback
//! fixture): seed a profile, stop the browser, copy it, relaunch on the copy
//! and observe the cookie + localStorage again.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rowser_imprint::{DEFAULT_MAX_PROFILE_BYTES, PROFILE_LOCK_NAMES, copy_profile_dir, copy_profile_dir_limited, profile_has_lock};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(name: &str) -> Self {
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("rowser-imprint-profile-{}-{name}-{unique}-{nanos}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Names of `.partial-*` leftovers directly inside `dir` (must always be empty
/// after a copy, success or failure).
fn partial_leftovers(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.file_name().is_some_and(|name| name.to_string_lossy().contains(".partial-")))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(unix)]
fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn write_file(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn copies_tree_contents_modes_and_report() {
    let root = TempRoot::new("tree");
    let src = root.path().join("src");
    let dst = root.path().join("dst");

    let big: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    write_file(&src.join("a.txt"), b"hello");
    write_file(&src.join("sub").join("b.bin"), &[0, 1, 2, 250, 255]);
    write_file(&src.join("sub").join("deep").join("c.txt"), b"deep-content");
    write_file(&src.join("big.bin"), &big);
    #[cfg(unix)]
    {
        // Loose source modes must be tightened, never propagated.
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(src.join("a.txt"), std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::set_permissions(src.join("sub"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let report = copy_profile_dir(&src, &dst).unwrap();
    assert_eq!(report.files, 4);
    assert_eq!(report.directories, 3, "root + sub + deep");
    assert_eq!(report.bytes, 5 + 5 + 12 + big.len() as u64);

    assert_eq!(std::fs::read(dst.join("a.txt")).unwrap(), b"hello");
    assert_eq!(std::fs::read(dst.join("sub").join("b.bin")).unwrap(), [0, 1, 2, 250, 255]);
    assert_eq!(std::fs::read(dst.join("sub").join("deep").join("c.txt")).unwrap(), b"deep-content");
    let copied_big = std::fs::read(dst.join("big.bin")).unwrap();
    assert_eq!(copied_big.len(), big.len());
    assert_eq!(copied_big.first().copied(), big.first().copied());
    assert_eq!(copied_big.last().copied(), big.last().copied());
    assert_eq!(copied_big.iter().map(|b| u64::from(*b)).sum::<u64>(), big.iter().map(|b| u64::from(*b)).sum::<u64>());

    #[cfg(unix)]
    {
        assert_eq!(mode_of(&dst), 0o700);
        assert_eq!(mode_of(&dst.join("sub")), 0o700);
        assert_eq!(mode_of(&dst.join("a.txt")), 0o600);
        assert_eq!(mode_of(&dst.join("big.bin")), 0o600);
    }
    assert!(partial_leftovers(root.path()).is_empty(), "no temp sibling may remain after success");
}

#[test]
fn refuses_existing_destination_and_preserves_it() {
    let root = TempRoot::new("dst-exists");
    let src = root.path().join("src");
    write_file(&src.join("a.txt"), b"new");
    let dst = root.path().join("dst");
    write_file(&dst.join("marker.txt"), b"keep-me");

    let error = copy_profile_dir(&src, &dst).unwrap_err().to_string();
    assert!(error.contains("already exists"), "{error}");
    assert_eq!(std::fs::read(dst.join("marker.txt")).unwrap(), b"keep-me");
    assert!(!dst.join("a.txt").exists(), "existing destination must be untouched");
    assert!(partial_leftovers(root.path()).is_empty());
}

#[test]
fn refuses_chrome_lock_at_root_and_nested() {
    for lock_name in PROFILE_LOCK_NAMES {
        let root = TempRoot::new(&format!("lock-{lock_name}"));
        let src = root.path().join("src");
        write_file(&src.join("a.txt"), b"x");
        #[cfg(unix)]
        if lock_name == "SingletonLock" {
            // Real Chrome leaves a dangling symlink: must still count.
            std::os::unix::fs::symlink("somehost-12345", src.join(lock_name)).unwrap();
        } else {
            write_file(&src.join(lock_name), b"");
        }
        #[cfg(not(unix))]
        write_file(&src.join(lock_name), b"");

        assert!(profile_has_lock(&src), "{lock_name} must be detected");
        let dst = root.path().join("dst");
        let error = copy_profile_dir(&src, &dst).unwrap_err().to_string();
        assert!(error.contains("singleton lock"), "{lock_name}: {error}");
        assert!(std::fs::symlink_metadata(&dst).is_err(), "refusal must not create the destination");
        assert!(partial_leftovers(root.path()).is_empty());
    }

    // Nested lock (any level) also refuses.
    let root = TempRoot::new("lock-nested");
    let src = root.path().join("src");
    write_file(&src.join("Default").join("SingletonLock"), b"");
    let dst = root.path().join("dst");
    assert!(copy_profile_dir(&src, &dst).is_err());
    assert!(std::fs::symlink_metadata(&dst).is_err());
    assert!(partial_leftovers(root.path()).is_empty());

    // Clean profile: no lock reported.
    let clean = root.path().join("clean");
    write_file(&clean.join("Default").join("Preferences"), b"{}");
    assert!(!profile_has_lock(&clean));
}

#[cfg(unix)]
#[test]
fn refuses_symlinks_file_and_dir() {
    let root = TempRoot::new("symlink");
    let outside = root.path().join("outside");
    write_file(&outside.join("secret.txt"), b"outside");
    write_file(&outside.join("inner.txt"), b"inner");

    // Symlink to a file.
    let src_file = root.path().join("src-file");
    write_file(&src_file.join("a.txt"), b"x");
    std::os::unix::fs::symlink(outside.join("secret.txt"), src_file.join("link.txt")).unwrap();
    let dst = root.path().join("dst-file");
    let error = copy_profile_dir(&src_file, &dst).unwrap_err().to_string();
    assert!(error.contains("symbolic link"), "{error}");
    assert!(std::fs::symlink_metadata(&dst).is_err());

    // Symlink to a directory (the escape case: following it would copy outside src).
    let src_dir = root.path().join("src-dir");
    write_file(&src_dir.join("a.txt"), b"x");
    std::os::unix::fs::symlink(&outside, src_dir.join("linkdir")).unwrap();
    let dst2 = root.path().join("dst-dir");
    let error = copy_profile_dir(&src_dir, &dst2).unwrap_err().to_string();
    assert!(error.contains("symbolic link"), "{error}");
    assert!(std::fs::symlink_metadata(&dst2).is_err());
    assert!(partial_leftovers(root.path()).is_empty());
}

#[cfg(unix)]
#[test]
fn refuses_special_file() {
    let root = TempRoot::new("fifo");
    let src = root.path().join("src");
    write_file(&src.join("a.txt"), b"x");
    let fifo = src.join("pipe");
    let status = Command::new("mkfifo").arg(&fifo).status().expect("mkfifo must run");
    assert!(status.success());
    let dst = root.path().join("dst");
    let error = copy_profile_dir(&src, &dst).unwrap_err().to_string();
    assert!(error.contains("non-regular"), "{error}");
    assert!(std::fs::symlink_metadata(&dst).is_err());
    assert!(partial_leftovers(root.path()).is_empty());
}

#[test]
fn refuses_missing_file_and_overlapping_sources() {
    let root = TempRoot::new("invalid");
    let dst = root.path().join("dst");

    // Missing source.
    assert!(copy_profile_dir(&root.path().join("nope"), &dst).is_err());
    assert!(std::fs::symlink_metadata(&dst).is_err());

    // Source is a file, not a directory.
    let file_src = root.path().join("file-src");
    write_file(&file_src, b"x");
    assert!(copy_profile_dir(&file_src, &dst).is_err());
    assert!(std::fs::symlink_metadata(&dst).is_err());

    // Destination inside the source would copy the tree into itself.
    let src = root.path().join("src");
    write_file(&src.join("a.txt"), b"x");
    let inside = src.join("copy");
    let error = copy_profile_dir(&src, &inside).unwrap_err().to_string();
    assert!(error.contains("overlap"), "{error}");
    assert!(std::fs::symlink_metadata(&inside).is_err());

    // Missing destination parent is refused (no silent parent creation).
    let orphan = root.path().join("no-such-parent").join("dst");
    assert!(copy_profile_dir(&src, &orphan).is_err());
    assert!(partial_leftovers(root.path()).is_empty());
}

#[test]
fn cap_aborts_atomically_and_uncapped_works() {
    // The default cap is a profile-sized bound, never the 8 MiB imprint cap.
    const _: () = assert!(DEFAULT_MAX_PROFILE_BYTES > 8 * 1024 * 1024);

    let root = TempRoot::new("cap");
    let src = root.path().join("src");
    write_file(&src.join("a.bin"), &[7u8; 100]);
    let dst = root.path().join("dst");

    let error = copy_profile_dir_limited(&src, &dst, Some(10)).unwrap_err().to_string();
    assert!(error.contains("ResourceExhausted"), "{error}");
    assert!(std::fs::symlink_metadata(&dst).is_err(), "cap abort must leave no destination");
    assert!(partial_leftovers(root.path()).is_empty(), "cap abort must remove the temp tree");

    // Same source copies fine uncapped.
    let report = copy_profile_dir_limited(&src, &dst, None).unwrap();
    assert_eq!(report.bytes, 100);
    assert_eq!(std::fs::read(dst.join("a.bin")).unwrap().len(), 100);
}

#[test]
fn empty_profile_copies_as_empty_directory() {
    let root = TempRoot::new("empty");
    let src = root.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let dst = root.path().join("dst");
    let report = copy_profile_dir(&src, &dst).unwrap();
    assert_eq!(report, rowser_imprint::ProfileCopyReport { files: 0, directories: 1, bytes: 0 });
    assert!(dst.is_dir());
    #[cfg(unix)]
    assert_eq!(mode_of(&dst), 0o700);
}

// ---------- real Chrome roundtrip ----------

const COOKIE_VALUE: &str = "pcval9f3";
const STORAGE_VALUE: &str = "pv7d2";
const CHROME_TIMEOUT: Duration = Duration::from_secs(60);

fn chrome_binary() -> Option<PathBuf> {
    for var in ["BROWSE_TEST_CHROME", "OPENCODE_BROWSER_CHROME"] {
        if let Ok(value) = std::env::var(var)
            && !value.trim().is_empty()
        {
            let path = PathBuf::from(value);
            assert!(path.is_file(), "Chrome env {var} points at a missing binary");
            return Some(path);
        }
    }
    let well_known = PathBuf::from("/tmp/opencode/chrome/chrome-linux64/chrome");
    well_known.is_file().then_some(well_known)
}

struct KillOnDrop(std::process::Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Runs the given headless Chrome `--dump-dom`, bounded by [`CHROME_TIMEOUT`];
/// returns the dumped DOM. A launch failure or timeout fails the test.
fn chrome_dump_dom(chrome: &Path, user_data_dir: &Path, url: &str) -> String {
    let mut command = Command::new(chrome);
    command
        .args(["--headless=new", "--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage", "--no-first-run", "--disable-extensions", "--hide-scrollbars"])
        .arg(format!("--user-data-dir={}", user_data_dir.display()))
        .arg("--dump-dom")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = KillOnDrop(command.spawn().expect("Chrome must launch"));
    let deadline = Instant::now() + CHROME_TIMEOUT;
    let status = loop {
        if let Some(status) = child.0.try_wait().expect("waiting on Chrome must work") {
            break status;
        }
        assert!(Instant::now() < deadline, "Chrome exceeded the {CHROME_TIMEOUT:?} timeout");
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut dom = String::new();
    if let Some(mut stdout) = child.0.stdout.take() {
        let _ = stdout.read_to_string(&mut dom);
    }
    assert!(status.success(), "Chrome exited with {status}");
    dom
}

struct FixtureServer {
    addr: std::net::SocketAddr,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl FixtureServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback fixture");
        listener.set_nonblocking(true).expect("nonblocking listener");
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !thread_stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        std::thread::spawn(move || handle_connection(stream));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        });
        Self { addr, stop, handle: Some(handle) }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.addr.port())
    }
}

impl Drop for FixtureServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn handle_connection(mut stream: std::net::TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut request = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                request.extend_from_slice(&chunk[..read]);
                if request.windows(4).any(|w| w == b"\r\n\r\n") || request.len() > 64 * 1024 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let request_line = String::from_utf8_lossy(&request).lines().next().unwrap_or_default().to_string();
    let path = request_line.split_whitespace().nth(1).unwrap_or("/");

    let (extra_headers, body): (&str, String) = if path.starts_with("/set") {
        (
            &format!("Set-Cookie: pc={COOKIE_VALUE}; Path=/; Max-Age=3600\r\n"),
            format!("<html><body><script>localStorage.setItem('pk','{STORAGE_VALUE}')</script>seeded</body></html>"),
        )
    } else if path.starts_with("/get") {
        (
            "",
            "<html><body><div id=\"out\"></div><script>document.getElementById('out').textContent='COOKIE:'+document.cookie+' LS:'+(localStorage.getItem('pk')||'none')</script></body></html>".to_string(),
        )
    } else {
        ("", String::new())
    };
    let status = if path.starts_with("/set") || path.starts_with("/get") { "200 OK" } else { "404 Not Found" };
    let response = format!("HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n{extra_headers}\r\n{body}", body.len());
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

#[test]
fn chrome_profile_roundtrip_cookie_and_storage_survive_copy() {
    let Some(chrome) = chrome_binary() else {
        eprintln!("SKIP chrome_profile_roundtrip: no Chrome binary (set BROWSE_TEST_CHROME)");
        return;
    };
    let server = FixtureServer::start();
    let root = TempRoot::new("chrome");
    let src = root.path().join("src-profile");
    let dst = root.path().join("dst-profile");
    std::fs::create_dir_all(&src).unwrap();

    // Seed: own headless Chrome writes a cookie + localStorage, then exits.
    let seeded_dom = chrome_dump_dom(&chrome, &src, &server.url("/set"));
    assert!(seeded_dom.contains("seeded"), "seed page did not load: {seeded_dom:.200}");
    assert!(!profile_has_lock(&src), "clean Chrome exit must leave no singleton lock");

    // Copy the stopped profile and relaunch on the copy.
    let report = copy_profile_dir(&src, &dst).unwrap();
    eprintln!("profile-copy chrome: files={} directories={} bytes={}", report.files, report.directories, report.bytes);
    assert!(report.files > 0 && report.bytes > 0, "copied profile must not be empty");

    let restored_dom = chrome_dump_dom(&chrome, &dst, &server.url("/get"));
    assert!(restored_dom.contains(&format!("pc={COOKIE_VALUE}")), "cookie missing after copy: {restored_dom:.300}");
    assert!(restored_dom.contains(&format!("LS:{STORAGE_VALUE}")), "localStorage missing after copy: {restored_dom:.300}");
}
