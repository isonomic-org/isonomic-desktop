// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! How long a problem stays said: for as long as the release it is about
//! is the one the feed has, and no longer.

mod common;

use std::path::Path;

use common::{installed, package, package_of, Route, Site};
use updates::{Stage, State, Updater};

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
fn not_isonomic(dir: &Path, version: &str, build: &str) -> common::Package {
    package_of(dir, version, build, |folder: &Path, _: &str| {
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(folder.join("README"), "nothing to run\n").unwrap();
    })
}

#[test]
fn a_problem_goes_when_the_release_is_withdrawn() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    site.release(&not_isonomic(dir.path(), "0.9.1", "231"));
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    let refused = state(&updater);
    assert!(refused.problem.as_deref().unwrap().contains("0.9.1 (231)"));
    assert_eq!(refused.about, "0.9.1 (231)");

    // Still listed, and held back: the notice still holds.
    block_on(updater.round());
    assert_eq!(state(&updater), refused);

    // A check that could not read the feed knows nothing new: it stays,
    // and the state says the check could not be made.
    let signature = "/stable/updates.json.sig";
    site.serve(signature, Route::Body(b"not a signature".to_vec()));
    block_on(updater.round());
    let unread = state(&updater);
    assert!(unread.unchecked);
    assert_eq!(unread.problem, refused.problem);

    // The release is withdrawn: nothing later than what runs, and
    // nothing wrong any more. No new problem was said.
    site.publish(Vec::new());
    block_on(updater.round());
    assert_eq!(
        state(&updater),
        State {
            problems: 1,
            ..State::default()
        }
    );
}

#[test]
fn a_problem_goes_when_the_window_is_already_at_the_newest() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    site.release(&package(dir.path(), "0.9.1", "231"));
    // Nothing can be staged: a file is where the staging folder would be.
    std::fs::write(install.staging(), "in the way").unwrap();
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    let said = state(&updater).problem.unwrap();
    assert!(said.contains("cannot be installed here"), "{said}");

    // The feed goes back to listing only what this window runs.
    site.release(&package(dir.path(), "0.9.0", "225"));
    block_on(updater.round());
    let after = state(&updater);
    assert_eq!((after.stage, after.problem), (Stage::UpToDate, None));
}

#[test]
fn a_problem_about_one_release_goes_when_the_feed_has_another() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    site.release(&not_isonomic(dir.path(), "0.9.1", "231"));
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    assert_eq!(state(&updater).about, "0.9.1 (231)");

    // A later release takes its place, and its download does not arrive
    // (the server has no such file): quiet trouble, tried again later.
    // What was said about the first one is over all the same.
    let later = package(dir.path(), "0.9.2", "240");
    site.publish(vec![later.manifest.clone()]);
    block_on(updater.round());
    let after = state(&updater);
    assert_eq!((after.stage, after.problem), (Stage::UpToDate, None));
    assert_eq!(after.problems, 1);
}

#[test]
fn a_failed_click_stays_said_while_its_release_is_still_on_offer() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    site.release(&package(dir.path(), "0.9.1", "231"));
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    std::fs::write(install.staging().join("old"), "in the way").unwrap();
    assert!(updater.relaunch(1).is_err());
    let failed = state(&updater);
    assert_eq!(failed.stage, Stage::Ready);
    assert_eq!(failed.about, "0.9.1 (231)");
    assert!(failed
        .problem
        .as_deref()
        .unwrap()
        .contains("could not relaunch"));

    // The next check finds the same release, staged: nothing changes.
    block_on(updater.round());
    assert_eq!(state(&updater), failed);

    // Withdrawn from the feed: the staged copy is no longer offered, and
    // what was said about the click on it is over.
    site.publish(Vec::new());
    block_on(updater.round());
    assert_eq!(
        state(&updater),
        State {
            problems: 1,
            failed_clicks: 1,
            // Kept with its count, which is how the window tells a new
            // failed click from one it has said.
            click_answer: failed.problem.clone(),
            ..State::default()
        }
    );
    assert_eq!(install.staged(), None);
}
