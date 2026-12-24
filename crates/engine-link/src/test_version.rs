// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the test version does that Isonomic does not.
//!
//! It signs in with test accounts, against a stand-in for the sign-in
//! service that runs on this computer. The stand-in is a program beside the
//! window, which starts it, starts it again if it ends, and stops it on
//! Quit. Its accounts and the codes it would mail are in a folder of the
//! Capsule.
//!
//! The test version has a Capsule of its own: a computer let in by the
//! stand-in is one that no other build can read. A Capsule belongs to one
//! account, so another test account starts over in a new one. The old one is
//! set aside, not deleted.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use isonomic_proto::locate;

/// The Capsule folder's name, beside Isonomic's own.
pub const CAPSULE: &str = "Isonomic Test";
/// The stand-in's program, beside the window's.
pub const PROGRAM: &str = "email-login-test";
/// The stand-in's folder in the Capsule.
pub const FOLDER: &str = "test-sign-in";
/// Its presence in the Capsule says to start over the next time.
const START_OVER: &str = "start-over";
/// How long after it ended it is started again. One left behind by a window
/// that crashed holds its port, and serves the same folder.
const AGAIN_IN: Duration = Duration::from_secs(5);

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
        if let Err(error) = set_aside(&root) {
            eprintln!("[isonomic-desktop] not started over: {error}");
        }
        std::env::set_var(locate::ENV_CAPSULE_DIR, root);
    }
}

/// Have the next start use a new Capsule in place of the one at `root`.
pub fn start_over(root: &Path) -> io::Result<()> {
    std::fs::write(root.join(START_OVER), "")
}

/// Move the Capsule at `root` aside if it was asked to start over, unless
/// an engine still runs in it: then it is asked again the next time.
fn set_aside(root: &Path) -> io::Result<()> {
    if !root.join(START_OVER).exists() {
        return Ok(());
    }
    if in_use(root) {
        return Err(io::Error::other("its engine is still running"));
    }
    let aside = (1..)
        .map(|n| root.with_file_name(format!("{CAPSULE} (old {n})")))
        .find(|aside| !aside.exists())
        .expect("a free name");
    std::fs::rename(root, &aside)?;
    std::fs::remove_file(aside.join(START_OVER))
}

#[cfg(unix)]
fn in_use(root: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(locate::window_socket(root, crate::user_id())).is_ok()
}

#[cfg(not(unix))]
fn in_use(_: &Path) -> bool {
    false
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
                now.child = Command::new(program)
                    .arg(folder)
                    .stdin(Stdio::null())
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
            let _ = child.kill();
            let _ = child.wait();
        }
        told.notify_all();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::time::Instant;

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
            set_aside(&root).unwrap();
            assert!(root.exists(), "not asked to");
            start_over(&root).unwrap();
            set_aside(&root).unwrap();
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
    fn a_capsule_whose_engine_runs_is_left_where_it_is() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join(CAPSULE);
        let socket = locate::window_socket(&root, crate::user_id());
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let _engine = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        start_over(&root).unwrap();
        assert!(set_aside(&root).is_err());
        assert!(root.join(START_OVER).exists());
    }

    #[test]
    fn the_stand_in_runs_over_the_capsules_folder_until_it_is_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("service");
        let pid = dir.path().join("pid");
        let script = format!(
            "#!/bin/sh\necho \"$$ $1\" > {0}.new\nmv {0}.new {0}\nexec sleep 60\n",
            pid.display()
        );
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let kept = StandIn::keep(program, dir.path()).unwrap();
        let asked = Instant::now();
        while !pid.exists() {
            assert!(asked.elapsed() < Duration::from_secs(20), "never started");
            std::thread::sleep(Duration::from_millis(10));
        }
        let said = std::fs::read_to_string(&pid).unwrap();
        let (id, folder) = said.trim().split_once(' ').unwrap();
        assert_eq!(Path::new(folder), dir.path().join(FOLDER));
        let id: i32 = id.parse().unwrap();
        // SAFETY: signal 0 only asks whether the process is there.
        let alive = || unsafe { libc::kill(id, 0) == 0 };
        assert!(alive());
        kept.stop();
        assert!(!alive());
    }
}
