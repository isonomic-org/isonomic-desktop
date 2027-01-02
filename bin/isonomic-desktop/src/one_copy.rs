// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! One window per Capsule. The Mac starts an app once and hands a second
//! start to it; elsewhere nothing does, so the first copy holds a lock in
//! its Capsule and listens beside it. A later copy finds the lock held,
//! asks the first to come to the front (and to open its links), and ends
//! before it has started anything of its own.

use std::path::Path;

/// What a later copy sends when it has no link to open: just come to the
/// front.
pub const SHOW: &str = "isonomic://show";

/// The lock file, in the Capsule, and the socket a later copy calls, in
/// the Capsule's folder for sockets.
#[cfg(all(unix, not(target_os = "macos")))]
const LOCK: &str = "window.lock";
#[cfg(all(unix, not(target_os = "macos")))]
const CALL: &str = "window.call";

/// Where the socket a later copy calls is: beside the engine's, which
/// moves to a short folder when the Capsule's path is too long for one.
#[cfg(all(unix, not(target_os = "macos")))]
fn call(root: &Path, user_id: u32) -> std::path::PathBuf {
    isonomic_proto::locate::run_dir(root, user_id).join(CALL)
}

/// The first copy's hold on its Capsule, for as long as it runs.
pub struct Held {
    #[cfg(all(unix, not(target_os = "macos")))]
    _lock: std::fs::File,
    #[cfg(all(unix, not(target_os = "macos")))]
    listener: Option<std::os::unix::net::UnixListener>,
}

/// Take the Capsule at `root`, of the person `user_id`, for this copy. Another copy holds it: that
/// one is asked to show itself and open `links`, and this one ends here.
/// None where the system keeps one copy itself, or the lock can't be had.
pub fn claim(root: &Path, user_id: u32, links: &[String]) -> Option<Held> {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::io::Write as _;
        use std::os::unix::net::{UnixListener, UnixStream};

        let lock = std::fs::File::create(root.join(LOCK)).ok()?;
        if lock.try_lock().is_err() {
            // The first copy may be a moment from listening.
            let first = (0..20).find_map(|_| {
                let tried = UnixStream::connect(call(root, user_id));
                if tried.is_err() {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                tried.ok()
            });
            match first.ok_or("it doesn't answer") {
                Ok(mut first) => {
                    let said = if links.is_empty() {
                        format!("{SHOW}\n")
                    } else {
                        links.iter().map(|link| format!("{link}\n")).collect()
                    };
                    let _ = first.write_all(said.as_bytes());
                    std::process::exit(0);
                }
                Err(error) => {
                    eprintln!(
                        "[isonomic-desktop] Isonomic is already open on this Capsule: {error}"
                    );
                    std::process::exit(1);
                }
            }
        }
        // A socket left by a copy that ended without tidying up. Without
        // one the lock is still kept: a later copy then ends unanswered.
        let at = call(root, user_id);
        let _ = at.parent().map(std::fs::create_dir_all);
        let _ = std::fs::remove_file(&at);
        let listener = UnixListener::bind(&at).ok();
        Some(Held {
            _lock: lock,
            listener,
        })
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    {
        let _ = (root, user_id, links);
        None
    }
}

impl Held {
    /// Hand what each later copy says to `links`, the window's own queue,
    /// for the rest of the run.
    pub fn serve(self, links: futures::channel::mpsc::UnboundedSender<String>) {
        #[cfg(all(unix, not(target_os = "macos")))]
        std::thread::spawn(move || {
            use std::io::BufRead as _;
            let _lock = self._lock;
            let Some(listener) = self.listener else {
                // Kept for the rest of the run all the same.
                loop {
                    std::thread::park();
                }
            };
            for call in listener.incoming().flatten() {
                for line in std::io::BufReader::new(call).lines().map_while(Result::ok) {
                    let _ = links.unbounded_send(line);
                }
            }
        });
        #[cfg(not(all(unix, not(target_os = "macos"))))]
        let _ = links;
    }
}

#[cfg(all(test, unix, not(target_os = "macos")))]
mod tests {
    use super::*;
    use futures::StreamExt as _;

    /// The first copy holds the Capsule; what a later one asks reaches it.
    #[test]
    fn a_later_copy_hands_its_links_to_the_first() {
        let capsule = tempfile::tempdir().unwrap();
        let held = claim(capsule.path(), 0, &[]).expect("the first copy holds it");
        let again = std::fs::File::create(capsule.path().join(LOCK)).unwrap();
        assert!(again.try_lock().is_err(), "a second copy would start too");
        let (links, mut opened) = futures::channel::mpsc::unbounded();
        held.serve(links);
        let mut call = std::os::unix::net::UnixStream::connect(call(capsule.path(), 0)).unwrap();
        std::io::Write::write_all(
            &mut call,
            format!("{SHOW}\nisonomic://chat/new\n").as_bytes(),
        )
        .unwrap();
        drop(call);
        let said = futures::executor::block_on(async {
            vec![opened.next().await.unwrap(), opened.next().await.unwrap()]
        });
        assert_eq!(said, [SHOW, "isonomic://chat/new"]);
    }
}
