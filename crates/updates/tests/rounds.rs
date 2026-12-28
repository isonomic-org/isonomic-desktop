// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Rounds that follow one another, and a round that meets the click:
//! a release that cannot be staged is not downloaded again and again, a
//! check in flight never undoes a relaunch that has begun, a failed
//! relaunch is one change of state, and a feed whose address has a query
//! finds its signature.

#![cfg(unix)]

mod common;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use common::{a_day_passes, installed, installed_label, package, package_of, Route, Site};
use updates::feed::Feed;
use updates::fetch::{Fetching, Http, Source};
use updates::{Stage, State, Trouble, Updater};

fn block_on<T>(work: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(work)
}

fn state(updater: &Updater) -> State {
    updater.state().borrow().clone()
}

/// A process standing in for the running window: it ends when its input
/// closes.
fn old_window() -> Child {
    Command::new("/bin/sh")
        .args(["-c", "read line"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap()
}

type Hook = Box<dyn FnOnce() + Send>;

/// The window's source, with something that happens once, just before
/// the first fetch of an address ending in `at`: the moment a click
/// lands while a round is in flight.
struct Meanwhile {
    at: String,
    hook: Mutex<Option<Hook>>,
}

impl Meanwhile {
    fn before(at: &str) -> Arc<Self> {
        Arc::new(Self {
            at: at.to_string(),
            hook: Mutex::new(None),
        })
    }

    fn happens(&self, hook: impl FnOnce() + Send + 'static) {
        *self.hook.lock().unwrap() = Some(Box::new(hook));
    }

    fn run(&self, url: &str) {
        let hook = url
            .ends_with(&self.at)
            .then(|| self.hook.lock().unwrap().take())
            .flatten();
        if let Some(hook) = hook {
            hook();
        }
    }
}

impl Source for Meanwhile {
    fn get(&self, url: String, limit: u64) -> Fetching<Vec<u8>> {
        self.run(&url);
        Http.get(url, limit)
    }

    fn download(&self, url: String, to: PathBuf, limit: u64) -> Fetching<()> {
        self.run(&url);
        Http.download(url, to, limit)
    }
}

#[test]
fn an_install_folder_that_cannot_be_written_is_found_before_any_download() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    site.release(&new);
    let archive = format!("/stable/{}", new.file);
    // Nothing can be staged: a file is where the staging folder would be.
    std::fs::write(install.staging(), "in the way").unwrap();
    assert!(install
        .can_stage()
        .unwrap_err()
        .contains("cannot be written"));

    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    let first = state(&updater);
    assert_eq!(first.stage, Stage::UpToDate);
    let said = first.problem.clone().unwrap();
    assert!(
        said.contains("0.9.1 (231)") && said.contains("cannot be installed here"),
        "{said}"
    );
    assert_eq!(first.problems, 1);

    // Round after round, and launch after launch: never downloaded, and
    // said once for as long as the window is open.
    block_on(updater.round());
    block_on(updater.round());
    assert_eq!(state(&updater), first);
    block_on(site.updater(&install, ("0.9.0", "225"), dir.path()).round());
    assert_eq!(site.asked(&archive), 0);
    assert!(!dir.path().join("updates").exists());

    // The folder can be written again: the next round takes the release
    // and nothing is wrong any more.
    std::fs::remove_file(install.staging()).unwrap();
    assert_eq!(install.can_stage(), Ok(()));
    assert!(!install.staging().exists());
    block_on(updater.round());
    let ready = state(&updater);
    assert_eq!((ready.stage, ready.problem), (Stage::Ready, None));
    assert_eq!(site.asked(&archive), 1);
}

#[test]
fn a_release_that_cannot_be_unpacked_is_downloaded_once_not_at_every_check() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    // Listed, signed and whole, but not Isonomic inside.
    let bad = package_of(dir.path(), "0.9.1", "231", |folder: &Path, _: &str| {
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(folder.join("README"), "nothing to run\n").unwrap();
    });
    site.release(&bad);
    let archive = format!("/stable/{}", bad.file);

    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    let first = state(&updater);
    assert_eq!(first.stage, Stage::UpToDate);
    let said = first.problem.clone().unwrap();
    assert!(said.contains("does not hold Isonomic"), "{said}");
    assert_eq!(site.asked(&archive), 1);

    // Every six hours after: the feed is read, the download is not.
    let feeds = site.asked("/stable/updates.json");
    block_on(updater.round());
    block_on(updater.round());
    assert_eq!(site.asked("/stable/updates.json"), feeds + 2);
    assert_eq!(site.asked(&archive), 1);
    assert_eq!(state(&updater), first);

    // The next launch remembers too: it does not download it again, and
    // still says it was not installed rather than up to date.
    let relaunched = site.updater(&install, ("0.9.0", "225"), dir.path());
    install.clean(&updates::feed::Version::parse("0.9.0", "225").unwrap());
    block_on(relaunched.round());
    let again = state(&relaunched);
    assert_eq!(
        (again.stage, again.problem.as_deref(), again.about.as_str()),
        (Stage::UpToDate, Some(said.as_str()), "0.9.1 (231)")
    );
    assert_eq!(site.asked(&archive), 1);

    // A day on, the same release is tried once more, and no more.
    a_day_passes(dir.path());
    block_on(relaunched.round());
    block_on(relaunched.round());
    assert_eq!(site.asked(&archive), 2);
    assert_eq!(state(&relaunched).problems, 1);

    // A release with other contents is not held back by the refused one.
    let good = package(dir.path(), "0.9.2", "240");
    site.release(&good);
    block_on(relaunched.round());
    let ready = state(&relaunched);
    assert_eq!(
        (ready.stage, ready.version.as_str(), ready.problem),
        (Stage::Ready, "0.9.2 (240)", None)
    );
    assert!(!dir.path().join("updates").exists());
}

#[test]
fn a_check_in_flight_at_the_click_does_not_undo_the_relaunch() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    site.release(&new);
    let archive = format!("/stable/{}", new.file);
    // The click lands while the periodic check is reading the feed.
    let source = Meanwhile::before("/updates.json.sig");
    let updater = site.updater_with(
        site.feed_url(),
        source.clone(),
        &install,
        ("0.9.0", "225"),
        dir.path(),
    );
    block_on(updater.round());
    assert_eq!(state(&updater).stage, Stage::Ready);
    assert_eq!(site.asked(&archive), 1);

    let mut old = old_window();
    let (clicked, pid) = (Arc::clone(&updater), old.id());
    source.happens(move || clicked.relaunch(pid).unwrap());
    block_on(updater.round());

    // The round found the same release, no longer staged because it is
    // installed. It neither re-arms the button nor fetches it again.
    let after = state(&updater);
    assert_eq!(
        (after.stage, after.version.as_str()),
        (Stage::Relaunching, "0.9.1 (231)")
    );
    assert_eq!(site.asked(&archive), 1);
    assert_eq!(installed_label(&install), "0.9.1 (231)");
    // Nor do later ones, for as long as the window takes to quit.
    block_on(updater.round());
    assert_eq!(state(&updater), after);
    drop(old.stdin.take());
    old.wait().unwrap();
}

#[test]
fn a_download_in_flight_at_the_click_is_not_staged_over_the_relaunch() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let first = package(dir.path(), "0.9.1", "231");
    site.release(&first);
    let second = package(dir.path(), "0.9.2", "240");
    let source = Meanwhile::before(&second.file);
    let updater = site.updater_with(
        site.feed_url(),
        source.clone(),
        &install,
        ("0.9.0", "225"),
        dir.path(),
    );
    block_on(updater.round());
    assert_eq!(state(&updater).version, "0.9.1 (231)");

    // A later release appears, and the click on the staged one lands
    // while it is being fetched.
    site.release(&second);
    let feed = updates::feed::document(vec![second.manifest.clone()]);
    let later = Feed::parse(feed.as_bytes()).unwrap().releases[0].clone();
    let mut old = old_window();
    let (clicked, pid) = (Arc::clone(&updater), old.id());
    source.happens(move || clicked.relaunch(pid).unwrap());
    let outcome = block_on(updater.prepare(&later));

    // The download is dropped: what the click put in place stays, the
    // staging folder is not written again, and nothing is said.
    assert_eq!(outcome, Err(Trouble::Quiet("a relaunch has begun".into())));
    assert_eq!(site.asked(&format!("/stable/{}", second.file)), 1);
    assert_eq!(installed_label(&install), "0.9.1 (231)");
    assert_eq!(install.staged(), None);
    assert!(!install.staging().join("new/isonomic-desktop").exists());
    assert!(!dir.path().join("updates").exists());
    let after = state(&updater);
    assert_eq!(
        (after.stage, after.version.as_str(), after.problem),
        (Stage::Relaunching, "0.9.1 (231)", None)
    );
    drop(old.stdin.take());
    old.wait().unwrap();
}

#[test]
fn a_relaunch_that_fails_the_same_way_twice_is_said_twice() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    site.release(&package(dir.path(), "0.9.1", "231"));
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    std::fs::write(install.staging().join("old"), "in the way").unwrap();

    assert!(updater.relaunch(1).is_err());
    let once = state(&updater);
    assert!(updater.relaunch(1).is_err());
    let twice = state(&updater);
    // The same words, and still a second failure to tell.
    assert_eq!(once.problem, twice.problem);
    assert!(twice.problem.unwrap().contains("could not relaunch"));
    assert_eq!((once.problems, twice.problems), (1, 2));
    assert_eq!((once.failed_clicks, twice.failed_clicks), (1, 2));
    assert_eq!((once.stage, twice.stage), (Stage::Ready, Stage::Ready));

    // The click that works takes the old failure down with it.
    std::fs::remove_file(install.staging().join("old")).unwrap();
    let mut old = old_window();
    updater.relaunch(old.id()).unwrap();
    let begun = state(&updater);
    assert_eq!((begun.stage, begun.problem), (Stage::Relaunching, None));
    drop(old.stdin.take());
    old.wait().unwrap();
}

#[test]
fn a_failed_relaunch_is_never_seen_as_the_button_back_without_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    site.release(&package(dir.path(), "0.9.1", "231"));
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    std::fs::write(install.staging().join("old"), "in the way").unwrap();

    // Someone follows the state as the window does, as fast as it can,
    // while click after click fails.
    let seen = updater.state();
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop = Arc::clone(&done);
    let watcher = std::thread::spawn(move || {
        let mut states = Vec::new();
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            let now = seen.borrow().clone();
            if states.last() != Some(&now) {
                states.push(now);
            }
        }
        states.push(seen.borrow().clone());
        states
    });
    const CLICKS: u64 = 300;
    for _ in 0..CLICKS {
        assert!(updater.relaunch(1).is_err());
    }
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    let states = watcher.join().unwrap();

    // Whatever it caught: a relaunch under way with nothing said, or the
    // button back together with the reason. Never the button back with
    // the reason still to come.
    for state in &states {
        assert_eq!(state.problems, state.failed_clicks, "{state:?}");
        match state.stage {
            Stage::Relaunching => assert_eq!(state.problem, None, "{state:?}"),
            Stage::Ready => assert_eq!(
                state.problem.is_some(),
                state.failed_clicks > 0,
                "{state:?}"
            ),
            other => panic!("{other:?} while clicks fail: {state:?}"),
        }
    }
    let last = states.last().unwrap();
    assert_eq!((last.stage, last.failed_clicks), (Stage::Ready, CLICKS));
    assert_eq!(installed_label(&install), "0.9.0 (225)");
}

#[test]
fn a_download_that_cannot_be_written_is_said_as_that_and_tried_at_the_next_check() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    site.release(&new);
    let archive = format!("/stable/{}", new.file);
    // The folder downloads are kept in cannot be made: a file is there.
    let downloads = dir.path().join("updates");
    std::fs::write(&downloads, "in the way").unwrap();

    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    let first = state(&updater);
    assert_eq!(first.stage, Stage::UpToDate);
    let said = first.problem.clone().unwrap();
    // Nothing was downloaded, and the words do not say something was.
    assert!(
        said.contains("0.9.1 (231) could not be downloaded: the file could not be written")
            && said.contains("at the next check")
            && !said.contains("not installed"),
        "{said}"
    );
    assert_eq!((first.problems, first.failed_clicks), (1, 0));
    assert_eq!(site.asked(&archive), 0);
    assert_eq!(std::fs::read_to_string(&downloads).unwrap(), "in the way");

    // The same at the next check: tried again, said once.
    block_on(updater.round());
    assert_eq!(state(&updater), first);

    // The release is not held back for a day: once the folder can be
    // made, the very next check takes it, in this window or the next.
    std::fs::remove_file(&downloads).unwrap();
    block_on(updater.round());
    let ready = state(&updater);
    assert_eq!((ready.stage, ready.problem), (Stage::Ready, None));
    assert_eq!(site.asked(&archive), 1);
}

#[test]
fn a_download_is_taken_only_from_the_server_the_feed_is_on() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let other = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    let bytes = std::fs::read(&new.archive).unwrap();
    let archive = format!("/stable/{}", new.file);
    other.serve(&archive, Route::Body(bytes.clone()));
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());

    // A signed entry that says its download is on another server is not
    // a release for this window: nothing is fetched and nothing is said.
    let mut away = new.manifest.clone();
    away["url"] = format!("{}{archive}", other.base).into();
    site.publish(vec![away]);
    block_on(updater.round());
    assert_eq!(state(&updater), State::default());
    assert_eq!(other.asked(&archive), 0);

    // Beside the feed, but the server sends the window elsewhere for it:
    // not followed. Said, and tried again at the next check.
    site.publish(vec![new.manifest.clone()]);
    site.serve(
        &archive,
        Route::RedirectTo(format!("{}{archive}", other.base)),
    );
    block_on(updater.round());
    let refused = state(&updater);
    assert_eq!(refused.stage, Stage::UpToDate);
    let said = refused.problem.clone().unwrap();
    assert!(
        said.contains("could not be downloaded") && said.contains("not one updates may come from"),
        "{said}"
    );
    assert_eq!(other.asked(&archive), 0);
    assert_eq!(install.staged(), None);

    // Another folder of the feed's own server is fine, named in full.
    let kept = format!("/files/{}", new.file);
    site.serve(&kept, Route::Body(bytes));
    let mut moved = new.manifest.clone();
    moved["url"] = format!("{}{kept}", site.base).into();
    site.publish(vec![moved]);
    block_on(updater.round());
    let ready = state(&updater);
    assert_eq!((ready.stage, ready.problem), (Stage::Ready, None));
    assert_eq!(site.asked(&kept), 1);
    assert_eq!(other.asked(&archive), 0);
}

#[test]
fn a_feed_address_with_a_query_finds_its_signature_and_its_download() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    site.release(&new);
    // The feed and its signature are served only under the query.
    let serve_under_query = |path: &str| {
        let body = block_on(Http.get(format!("{}{path}", site.base), 1 << 20)).unwrap();
        site.serve(&format!("{path}?channel=beta"), Route::Body(body));
        site.serve(path, Route::RedirectTo("/nowhere".into()));
    };
    serve_under_query("/stable/updates.json");
    serve_under_query("/stable/updates.json.sig");

    let url = format!("{}?channel=beta#latest", site.feed_url());
    let updater = site.updater_with(url, Arc::new(Http), &install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    assert_eq!(state(&updater).stage, Stage::Ready);
    assert_eq!(site.asked("/stable/updates.json?channel=beta"), 1);
    assert_eq!(site.asked("/stable/updates.json.sig?channel=beta"), 1);
    assert_eq!(site.asked("/stable/updates.json?channel=beta.sig"), 0);
    assert_eq!(site.asked(&format!("/stable/{}", new.file)), 1);
}
