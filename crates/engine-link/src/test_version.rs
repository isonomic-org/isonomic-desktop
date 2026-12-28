// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the test version does that Isonomic does not.
//!
//! It signs in with test accounts, against the hosted test service it was
//! built for (its key read at start, never built in), or else against a stand-in for the sign-in service that runs
//! on this computer. The stand-in is a program beside the
//! window, which starts it, starts it again if it ends, and stops it on
//! Quit. Its accounts and the codes it would mail are in a folder of the
//! Capsule.
//!
//! The test version has a Capsule of its own: a computer let in by the
//! stand-in is one that no other build can read. A Capsule belongs to one
//! account, so another test account starts over in a new one. The old one is
//! set aside, not deleted.

use std::io::{self, Write as _};
use std::os::fd::AsRawFd as _;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use isonomic_proto::locate;

/// The Capsule folder's name, beside Isonomic's own.
pub const CAPSULE: &str = "Isonomic Test";
/// The stand-in's program, beside the window's.
pub const PROGRAM: &str = "email-login-test";
/// The stand-in's folder in the Capsule.
pub const FOLDER: &str = "test-sign-in";
/// Its presence in the Capsule says to start over the next time.
const START_OVER: &str = "start-over";
/// How long after it ended it is started again.
const AGAIN_IN: Duration = Duration::from_secs(5);
/// How long a start waits for the last engine to end before it sets that
/// engine's Capsule aside.
const ENDS_IN: Duration = Duration::from_secs(20);

/// Runs the stand-in, `$0`, over its folder, `$1`, for as long as the window
/// holds the other end of the input: a window that crashed leaves none
/// behind. Either end ends the group both are in.
const KEEPER: &str = r#"{ "$0" "$1"; kill 0; } & read -r _; kill 0"#;

/// The variable that names a hosted test sign-in service, `https://` and a
/// host. The engine reads it, with [`ENV_KEY`], in place of the stand-in.
pub const ENV_URL: &str = "ISONOMIC_TEST_SIGN_IN_URL";
/// The variable that holds that service's test key. Never logged.
pub const ENV_KEY: &str = "ISONOMIC_TEST_SIGN_IN_KEY";
/// The file, beside the test version's Capsule folder, that holds the test
/// key where the variable is not set. The key changes each time the test
/// service is set up again, so it is never in the build.
pub const KEY_FILE: &str = "Isonomic Test sign-in key";

/// The hosted test service this build was made for, as
/// `ISONOMIC_TEST_SIGN_IN_URL` was when it was built, or nothing. A build
/// made without it runs the stand-in on this computer instead. The address
/// is not in the sources: the build that makes the test version supplies
/// it. One that isn't `https://` does not compile.
pub const BUILT_FOR: Option<&str> = hosted(option_env!("ISONOMIC_TEST_SIGN_IN_URL"));

/// The address, if one is given; an empty one counts as not given.
const fn hosted(url: Option<&str>) -> Option<&str> {
    match url {
        Some(url) if !url.is_empty() => {
            assert!(
                secure(url),
                "ISONOMIC_TEST_SIGN_IN_URL must be an https:// address"
            );
            Some(url)
        }
        _ => None,
    }
}

/// `https://` and something after it.
const fn secure(url: &str) -> bool {
    const SCHEME: &[u8] = b"https://";
    let url = url.as_bytes();
    if url.len() <= SCHEME.len() {
        return false;
    }
    let mut i = 0;
    while i < SCHEME.len() {
        if url[i] != SCHEME[i] {
            return false;
        }
        i += 1;
    }
    true
}

fn set(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| !value.is_empty())
}

/// Whether the engine this process starts signs in against a hosted test
/// service: its address is set. Without the key too, the engine offers no
/// sign-in; the stand-in is not run either way.
pub fn hosted_now() -> bool {
    set(ENV_URL)
}

/// The test key in the file at `path`: its first line, trimmed, if any.
pub fn key_in(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let key = text.lines().next()?.trim();
    (!key.is_empty()).then(|| key.to_owned())
}

/// Have the engine this process starts sign in against the hosted test
/// service the build was made for, unless one is named already, with the
/// key from [`KEY_FILE`] beside the Capsule folder unless the variable
/// holds one. Call it first in `main`, while there is one thread, after
/// [`use_own_capsule`].
pub fn use_hosted_sign_in() {
    if hosted_now() {
        return;
    }
    let Some(url) = BUILT_FOR else { return };
    std::env::set_var(ENV_URL, url);
    if set(ENV_KEY) {
        return;
    }
    let capsule = std::env::var_os(locate::ENV_CAPSULE_DIR).map(PathBuf::from);
    let file = capsule.map(|root| root.with_file_name(KEY_FILE));
    match file.as_deref().and_then(key_in) {
        Some(key) => std::env::set_var(ENV_KEY, key),
        None => eprintln!("[isonomic-desktop] no test sign-in key: sign-in is off"),
    }
}

/// The test version's Capsule under `home`.
pub fn capsule(home: &Path) -> Option<PathBuf> {
    locate::capsule_root(None, Some(home)).map(|root| root.with_file_name(CAPSULE))
}

/// Make this process, and the engine it starts, use the test version's
/// Capsule, unless one is named already. Call it first in `main`, while
/// there is one thread.
pub fn use_own_capsule() {
    if std::env::var_os(locate::ENV_CAPSULE_DIR).is_some() {
        return;
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if let Some(root) = home.as_deref().and_then(capsule) {
        if let Err(error) = set_aside(&root, ENDS_IN) {
            eprintln!("[isonomic-desktop] not started over: {error}");
        }
        std::env::set_var(locate::ENV_CAPSULE_DIR, root);
    }
}

/// Have the next start use a new Capsule in place of the one at `root`.
pub fn start_over(root: &Path) -> io::Result<()> {
    std::fs::write(root.join(START_OVER), "")
}

/// Move the Capsule at `root` aside if it was asked to start over, once no
/// engine runs in it. One that has not ended `within` this long keeps it:
/// then the old account opens, and the person asks again.
fn set_aside(root: &Path, within: Duration) -> io::Result<()> {
    if !root.join(START_OVER).exists() {
        return Ok(());
    }
    let asked = Instant::now();
    while in_use(root)? {
        if asked.elapsed() >= within {
            // A later start must not do it unasked.
            std::fs::remove_file(root.join(START_OVER))?;
            return Err(io::Error::other("its engine is still running"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let aside = (1..)
        .map(|n| root.with_file_name(format!("{CAPSULE} (old {n})")))
        .find(|aside| !aside.exists())
        .expect("a free name");
    std::fs::rename(root, &aside)?;
    std::fs::remove_file(aside.join(START_OVER))
}

/// The lock an engine holds from before it listens until after its services
/// have stopped.
fn lock_of(root: &Path) -> PathBuf {
    locate::engine_socket(root, crate::user_id()).with_extension("lock")
}

fn in_use(root: &Path) -> io::Result<bool> {
    let lock = match std::fs::File::open(lock_of(root)) {
        Ok(lock) => lock,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    // SAFETY: the descriptor is open for this call. The lock, where it is
    // free, goes with it.
    if unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(false);
    }
    let error = io::Error::last_os_error();
    match error.kind() {
        io::ErrorKind::WouldBlock => Ok(true),
        _ => Err(error),
    }
}

#[derive(Default)]
struct Running {
    child: Option<Child>,
    stopped: bool,
}

/// The stand-in, for as long as this window runs.
#[derive(Clone)]
pub struct StandIn(Arc<(Mutex<Running>, Condvar)>);

impl StandIn {
    /// Keep `program` running over the Capsule at `root`, from now until
    /// [`stop`](Self::stop).
    pub fn keep(program: PathBuf, root: &Path) -> io::Result<Self> {
        let folder = root.join(FOLDER);
        let this = Self(Arc::default());
        let kept = this.clone();
        std::thread::Builder::new()
            .name("test-sign-in".into())
            .spawn(move || kept.run(&program, &folder))?;
        Ok(this)
    }

    fn run(&self, program: &Path, folder: &Path) {
        let (running, told) = &*self.0;
        let mut now = running.lock().expect("stand-in lock");
        while !now.stopped {
            let ended = match &mut now.child {
                Some(child) => !matches!(child.try_wait(), Ok(None)),
                None => true,
            };
            if ended {
                now.child = Command::new("/bin/sh")
                    .args(["-c", KEEPER])
                    .args([program, folder])
                    .process_group(0)
                    .stdin(Stdio::piped())
                    // It prints the codes, which are for the window alone.
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .ok();
            }
            now = told.wait_timeout(now, AGAIN_IN).expect("stand-in lock").0;
        }
    }

    /// Stop it, and don't start it again.
    pub fn stop(&self) {
        let (running, told) = &*self.0;
        let mut now = running.lock().expect("stand-in lock");
        now.stopped = true;
        if let Some(mut child) = now.child.take() {
            // Every answer is saved before it is sent, so nothing is lost.
            if let Some(mut input) = child.stdin.take() {
                let _ = input.write_all(b"\n");
            }
            let _ = child.wait();
        }
        told.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_hosted_service_is_an_https_address() {
        assert_eq!(
            hosted(Some("https://sign-in.example")),
            Some("https://sign-in.example")
        );
        assert_eq!(hosted(None), None);
        assert_eq!(hosted(Some("")), None);
        assert!(!secure("http://sign-in.example"));
        assert!(!secure("https://"));
    }

    #[test]
    fn the_key_is_the_first_line_of_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(KEY_FILE);
        assert_eq!(key_in(&file), None);
        std::fs::write(&file, "  test-key \nmore\n").unwrap();
        assert_eq!(key_in(&file).as_deref(), Some("test-key"));
        std::fs::write(&file, "\n").unwrap();
        assert_eq!(key_in(&file), None);
    }

    #[test]
    fn its_capsule_is_beside_isonomics_and_not_the_same() {
        let home = Path::new("/home/ana");
        let own = capsule(home).unwrap();
        let isonomics = locate::capsule_root(None, Some(home)).unwrap();
        assert_ne!(own, isonomics);
        assert_eq!(own.parent(), isonomics.parent());
    }

    #[test]
    fn starting_over_sets_the_capsule_aside_and_deletes_nothing() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join(CAPSULE);
        for account in ["ana", "ben"] {
            std::fs::create_dir(&root).unwrap();
            std::fs::write(root.join("account"), account).unwrap();
            set_aside(&root, Duration::ZERO).unwrap();
            assert!(root.exists(), "not asked to");
            start_over(&root).unwrap();
            set_aside(&root, Duration::ZERO).unwrap();
            assert!(!root.exists());
        }
        for (n, account) in [(1, "ana"), (2, "ben")] {
            let aside = home.path().join(format!("{CAPSULE} (old {n})"));
            let kept = std::fs::read_to_string(aside.join("account")).unwrap();
            assert_eq!(kept, account);
            assert!(!aside.join(START_OVER).exists());
        }
    }

    #[test]
    fn a_capsule_whose_engine_is_still_stopping_is_left_where_it_is() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join(CAPSULE);
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir_all(lock_of(&root).parent().unwrap()).unwrap();
        // An engine that stops no longer listens; it still holds its lock.
        let engine = std::fs::File::create(lock_of(&root)).unwrap();
        // SAFETY: the descriptor is open for this call.
        assert_eq!(unsafe { libc::flock(engine.as_raw_fd(), libc::LOCK_EX) }, 0);
        start_over(&root).unwrap();
        assert!(set_aside(&root, Duration::from_millis(200)).is_err());
        assert!(root.exists() && !root.join(START_OVER).exists());
        start_over(&root).unwrap();
        drop(engine);
        set_aside(&root, Duration::ZERO).unwrap();
        assert!(!root.exists());
    }

    /// A stand-in for the stand-in: it notes its process and its folder.
    fn service(dir: &Path) -> PathBuf {
        let program = dir.join("service");
        let script = format!(
            "#!/bin/sh\necho \"$$ $1\" > {0}.new\nmv {0}.new {0}\nexec sleep 60\n",
            dir.join("pid").display()
        );
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        program
    }

    fn until(what: &str, done: impl Fn() -> bool) {
        let asked = Instant::now();
        while !done() {
            assert!(asked.elapsed() < Duration::from_secs(20), "{what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The process `service` runs as, and its folder, once it has started.
    fn started(dir: &Path) -> (i32, PathBuf) {
        let pid = dir.join("pid");
        until("never started", || pid.exists());
        let said = std::fs::read_to_string(&pid).unwrap();
        std::fs::remove_file(&pid).unwrap();
        let (id, folder) = said.trim().split_once(' ').unwrap();
        (id.parse().unwrap(), folder.into())
    }

    fn alive(id: i32) -> bool {
        // SAFETY: signal 0 only asks whether the process is there.
        unsafe { libc::kill(id, 0) == 0 }
    }

    #[test]
    fn the_stand_in_runs_over_the_capsules_folder_until_it_is_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let kept = StandIn::keep(service(dir.path()), dir.path()).unwrap();
        let (first, folder) = started(dir.path());
        assert_eq!(folder, dir.path().join(FOLDER));
        assert!(alive(first));
        // SAFETY: it is the process this test started.
        unsafe { libc::kill(first, libc::SIGKILL) };
        let (second, _) = started(dir.path());
        assert_ne!(first, second);
        kept.stop();
        until("still running", || !alive(second));
    }

    #[test]
    fn a_window_that_is_gone_leaves_no_stand_in() {
        let dir = tempfile::tempdir().unwrap();
        let kept = StandIn::keep(service(dir.path()), dir.path()).unwrap();
        let (id, _) = started(dir.path());
        // A process that ends closes its end of the input, however it ends.
        let input = {
            let mut now = kept.0 .0.lock().unwrap();
            now.stopped = true;
            now.child.as_mut().unwrap().stdin.take()
        };
        drop(input);
        until("left behind", || !alive(id));
    }
}
