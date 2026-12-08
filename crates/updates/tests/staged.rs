// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A release already staged, while the feed moves on: it stays on offer,
//! and clickable, while a later one is fetched; a later one that fails
//! leaves it as it was; and it goes once the feed no longer lists it.

#![cfg(unix)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use common::{installed, package, package_of, Package, Route, Site};
use updates::fetch::{Fetching, Http, Source};
use updates::{Stage, State, States, Updater};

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

/// A release that is listed, signed and whole, but not Isonomic inside.
fn not_isonomic(dir: &Path, version: &str, build: &str) -> Package {
    package_of(dir, version, build, |folder: &Path, _: &str| {
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(folder.join("README"), "nothing to run\n").unwrap();
    })
}

/// Serve `package` beside the feed without listing it.
fn serve(site: &Site, package: &Package) {
    let bytes = std::fs::read(&package.archive).unwrap();
    site.serve(&format!("/stable/{}", package.file), Route::Body(bytes));
}

/// The window's source, noting the state on show when a download starts.
#[derive(Default)]
struct Watching {
    states: Mutex<Option<States>>,
    seen: Mutex<Vec<State>>,
}

impl Source for Watching {
    fn get(&self, url: String, limit: u64) -> Fetching<Vec<u8>> {
        Http.get(url, limit)
    }

    fn download(&self, url: String, to: PathBuf, limit: u64) -> Fetching<()> {
        if let Some(states) = self.states.lock().unwrap().as_ref() {
            self.seen.lock().unwrap().push(states.borrow().clone());
        }
        Http.download(url, to, limit)
    }
}

#[test]
fn a_later_release_that_fails_leaves_the_staged_one_on_offer_and_clickable() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let first = package(dir.path(), "0.9.1", "231");
    site.release(&first);
    let watching = Arc::new(Watching::default());
    let source: Arc<dyn Source> = watching.clone();
    let updater = site.updater_with(
        site.feed_url(),
        source,
        &install,
        ("0.9.0", "225"),
        dir.path(),
    );
    *watching.states.lock().unwrap() = Some(updater.state());
    block_on(updater.round());
    assert_eq!(state(&updater).stage, Stage::Ready);

    // A later release is listed, and turns out not to be Isonomic.
    let later = not_isonomic(dir.path(), "0.9.2", "240");
    serve(&site, &later);
    site.publish(vec![first.manifest.clone(), later.manifest.clone()]);
    block_on(updater.round());

    // While it was fetched, the staged one was still the button.
    let seen = watching.seen.lock().unwrap().clone();
    let during = seen.last().unwrap();
    assert_eq!(
        (during.stage, during.version.as_str()),
        (Stage::Ready, "0.9.1 (231)")
    );
    // And it still is, with the later one's problem said.
    let after = state(&updater);
    assert_eq!(
        (after.stage, after.version.as_str()),
        (Stage::Ready, "0.9.1 (231)")
    );
    assert_eq!(after.about, "0.9.2 (240)");
    assert_eq!(install.staged().unwrap().build, "231");
}

#[test]
fn a_staged_release_the_feed_withdraws_is_no_longer_offered() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let first = package(dir.path(), "0.9.1", "231");
    site.release(&first);
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    assert_eq!(state(&updater).stage, Stage::Ready);

    // Still listed: it stays.
    block_on(updater.round());
    assert_eq!(state(&updater).stage, Stage::Ready);

    // Withdrawn, with nothing later left: not offered, not kept.
    site.publish(Vec::new());
    block_on(updater.round());
    assert_eq!(state(&updater).stage, Stage::UpToDate);
    assert_eq!(install.staged(), None);
    assert!(updater.relaunch(1).is_err());
}

#[test]
fn a_staged_release_replaced_in_the_feed_by_another_build_goes() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    site.release(&package(dir.path(), "0.9.1", "231"));
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());

    // The same version, another build, which this server does not have:
    // the first is gone, and nothing is offered until the other arrives.
    let other = package(dir.path(), "0.9.1", "232");
    site.publish(vec![other.manifest.clone()]);
    block_on(updater.round());
    assert_eq!(install.staged(), None);
    assert_eq!(state(&updater).stage, Stage::UpToDate);
}

#[test]
fn a_click_on_a_button_whose_release_has_gone_says_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    site.release(&package(dir.path(), "0.9.1", "231"));
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    assert_eq!(state(&updater).stage, Stage::Ready);

    // The staged copy goes between the drawing of the button and the
    // click: the click changes nothing on disk, fails no click and says
    // nothing; the button goes.
    install.discard_staged();
    assert!(updater.relaunch(1).is_err());
    let after = state(&updater);
    assert_eq!((after.stage, after.failed_clicks), (Stage::UpToDate, 0));
    assert_eq!((after.problem, after.click_answer), (None, None));
    assert_eq!(common::installed_label(&install), "0.9.0 (225)");
}

/// The window's source, with `hook` run as each download finishes.
struct Hooked<F>(F);

impl<F: Fn() + Send + Sync + 'static> Source for Hooked<F> {
    fn get(&self, url: String, limit: u64) -> Fetching<Vec<u8>> {
        Http.get(url, limit)
    }

    fn download(&self, url: String, to: PathBuf, limit: u64) -> Fetching<()> {
        let done = Http.download(url, to, limit);
        let hook = &self.0;
        hook();
        done
    }
}

#[test]
fn a_folder_that_cannot_be_written_while_staging_is_not_a_refused_release() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    site.release(&new);
    // After the folder was tried, something takes the staging folder's
    // place: staging cannot write there.
    let staging = install.staging();
    let in_the_way = staging.clone();
    let source: Arc<dyn Source> = Arc::new(Hooked(move || {
        let _ = std::fs::write(&in_the_way, "in the way");
    }));
    let updater = site.updater_with(
        site.feed_url(),
        source,
        &install,
        ("0.9.0", "225"),
        dir.path(),
    );
    block_on(updater.round());
    let said = state(&updater);
    assert_eq!(said.stage, Stage::UpToDate);
    let text = said.problem.unwrap();
    assert!(text.contains("cannot be installed here"), "{text}");
    // Not noted as refused: the next check, once the folder can be
    // written, downloads it again and stages it.
    let note = dir.path().join("updates").join(updates::refused::NOTE);
    assert!(!note.exists());
    std::fs::remove_file(&staging).unwrap();
    block_on(site.updater(&install, ("0.9.0", "225"), dir.path()).round());
    assert_eq!(install.staged().unwrap().build, "231");
    assert_eq!(site.asked(&format!("/stable/{}", new.file)), 2);
}

#[test]
fn a_folder_the_swap_cannot_move_is_found_before_any_download() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let install = installed(dir.path(), "0.9.0 (225)");
    let folder = install.target.join("resources");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
    // An account that writes everywhere (an administrator's) is not held
    // back by this, and the swap would not be either.
    let unwritable = std::fs::write(folder.join("probe"), "").is_err();
    let tried = install.can_stage();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    if unwritable {
        assert!(tried.unwrap_err().contains("cannot be written"));
    }
    assert_eq!(install.can_stage(), Ok(()));
    assert!(!install.staging().exists());
}
