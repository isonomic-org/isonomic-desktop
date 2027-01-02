// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The updater end to end, against a server on this machine's loopback:
//! check, download, verify, stage and relaunch, and what each failure
//! leaves behind.

#![cfg(unix)]

mod common;

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{a_day_passes, installed, installed_label, package, Route, Site};
use updates::fetch::{FetchError, Http, Source as _};
use updates::{Stage, State};

fn block_on<T>(work: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(work)
}

fn state(updater: &updates::Updater) -> State {
    updater.state().borrow().clone()
}

/// A process standing in for the running window: it ends when its input
/// closes.
fn old_window() -> std::process::Child {
    Command::new("/bin/sh")
        .args(["-c", "read line"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap()
}

#[test]
fn a_later_release_is_downloaded_verified_and_relaunched_into() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    site.release(&new);
    // The download is somewhere else: the server redirects to it.
    let bytes = std::fs::read(&new.archive).unwrap();
    let moved = format!("/files/{}", new.file);
    site.serve(
        &format!("/stable/{}", new.file),
        Route::RedirectTo(moved.clone()),
    );
    site.serve(&moved, Route::Body(bytes));
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    assert_eq!(state(&updater), State::default());

    // Check, download, verify, stage: all in the background round.
    block_on(updater.round());
    let ready = state(&updater);
    assert_eq!(
        (ready.stage, ready.version.as_str()),
        (Stage::Ready, "0.9.1 (231)")
    );
    assert_eq!(ready.problem, None);
    assert_eq!(site.asked(&moved), 1);
    // Nothing that runs has changed, and the download is not kept twice.
    assert_eq!(installed_label(&install), "0.9.0 (225)");
    assert!(!dir.path().join("updates").exists());

    // A later round finds the same release staged and fetches nothing more.
    block_on(updater.round());
    assert_eq!(state(&updater).stage, Stage::Ready);
    assert_eq!(site.asked(&moved), 1);

    // The click.
    let mut old = old_window();
    updater.relaunch(old.id()).unwrap();
    assert_eq!(state(&updater).stage, Stage::Relaunching);
    assert_eq!(installed_label(&install), "0.9.1 (231)");
    assert!(install.target.join("my-notes.txt").is_file());
    let opened = install.target.join("opened");
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        !opened.exists(),
        "the new version opened before the old one ended"
    );

    // The old window quits: the new version opens.
    drop(old.stdin.take());
    old.wait().unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !opened.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(std::fs::read_to_string(&opened).unwrap(), "0.9.1 (231)\n");

    // The new version's own launch is up to date and cleans up.
    let relaunched = site.updater(&install, ("0.9.1", "231"), dir.path());
    install.clean(&updates::feed::Version::parse("0.9.1", "231").unwrap());
    block_on(relaunched.round());
    assert_eq!(state(&relaunched), State::default());
    assert!(!install.staging().exists());
}

#[test]
fn an_up_to_date_window_fetches_the_feed_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.1 (231)");
    let same = package(dir.path(), "0.9.1", "231");
    site.release(&same);
    let updater = site.updater(&install, ("0.9.1", "231"), dir.path());
    block_on(updater.round());
    assert_eq!(state(&updater), State::default());
    assert_eq!(site.asked("/stable/updates.json"), 1);
    assert_eq!(site.asked(&format!("/stable/{}", same.file)), 0);
    assert_eq!(block_on(updater.latest()), Ok(None));
}

#[test]
fn a_feed_without_its_signers_signature_is_never_acted_on() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    site.release(&new);
    let archive = format!("/stable/{}", new.file);
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());

    // Signed by someone else.
    let other = updates::verify::new_signing_key().unwrap();
    let feed = updates::feed::document(vec![new.manifest.clone()]);
    let forged = updates::verify::sign(&other, feed.as_bytes()).unwrap();
    site.serve("/stable/updates.json.sig", Route::Body(forged.into_bytes()));
    assert!(block_on(updater.latest())
        .unwrap_err()
        .contains("not trusted"));

    // The feed changed after it was signed.
    site.release(&new);
    let mut changed = new.manifest.clone();
    changed["sha256"] = serde_json::json!("0".repeat(64));
    let changed = updates::feed::document(vec![changed]);
    site.serve("/stable/updates.json", Route::Body(changed.into_bytes()));
    assert!(block_on(updater.latest())
        .unwrap_err()
        .contains("not trusted"));

    // No signature at all.
    site.serve(
        "/stable/updates.json.sig",
        Route::RedirectTo("/nowhere".into()),
    );
    block_on(updater.round());

    // None of it is the person's problem, and nothing was downloaded:
    // only that the check could not be made.
    let unread = State {
        unchecked: true,
        ..State::default()
    };
    assert_eq!(state(&updater), unread);
    assert_eq!(site.asked(&archive), 0);
    assert_eq!(install.staged(), None);
}

#[test]
fn a_download_that_differs_from_the_signed_feed_is_refused_and_said() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    site.release(&new);
    let archive = format!("/stable/{}", new.file);
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());

    // The same size, one byte different.
    let mut bytes = std::fs::read(&new.archive).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    site.serve(&archive, Route::Body(bytes.clone()));
    block_on(updater.round());
    let refused = state(&updater);
    assert_eq!(refused.stage, Stage::UpToDate);
    let said = refused.problem.clone().unwrap();
    assert!(
        said.contains("0.9.1 (231)") && said.contains("SHA-256"),
        "{said}"
    );
    assert_eq!(install.staged(), None);
    // The download is not kept; only the note of what was refused is.
    let kept: Vec<_> = std::fs::read_dir(dir.path().join("updates"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(kept, [updates::refused::NOTE]);
    assert!(updater.relaunch(1).is_err());
    assert_eq!(installed_label(&install), "0.9.0 (225)");

    // The next checks, and the next launch, do not fetch it again, and
    // say nothing more.
    block_on(updater.round());
    block_on(site.updater(&install, ("0.9.0", "225"), dir.path()).round());
    assert_eq!(site.asked(&archive), 1);
    assert_eq!(state(&updater), refused);

    // A day on it is tried once more. Longer than the feed lists:
    // stopped, not kept.
    a_day_passes(dir.path());
    bytes.extend_from_slice(&[0; 4096]);
    site.serve(&archive, Route::Body(bytes));
    block_on(updater.round());
    assert_eq!(site.asked(&archive), 2);
    let said = state(&updater).problem.unwrap();
    // Said as what it is: not the release, and not "downloaded".
    assert!(
        said.contains("was not installed: the server sent more than the")
            && said.contains("bytes the release lists")
            && !said.contains("downloaded"),
        "{said}"
    );
    assert_eq!(state(&updater).problems, 2);
    assert_eq!(state(&updater).failed_clicks, 0);
    assert_eq!(install.staged(), None);
    // No part of it is kept, and it is not fetched again at every check.
    let kept: Vec<_> = std::fs::read_dir(dir.path().join("updates"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(kept, [updates::refused::NOTE]);
    block_on(updater.round());
    assert_eq!(site.asked(&archive), 2);

    // The right file, when it is next tried, is taken: nothing is wrong
    // any more, and nothing is held back.
    a_day_passes(dir.path());
    site.release(&new);
    block_on(updater.round());
    let ready = state(&updater);
    assert_eq!((ready.stage, ready.problem), (Stage::Ready, None));
    assert!(!dir.path().join("updates").exists());
}

#[test]
fn a_server_that_cannot_be_reached_is_tried_again_and_not_said() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    // The feed lists a download the server does not have.
    site.publish(vec![new.manifest.clone()]);
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    // Not said, but not up to date either: the release it found is known.
    let missed = State {
        missed: "0.9.1 (231)".into(),
        ..State::default()
    };
    assert_eq!(state(&updater), missed);

    // No feed at all: not said as a problem, only that the check could
    // not be made.
    site.serve("/stable/updates.json", Route::RedirectTo("/nowhere".into()));
    block_on(updater.round());
    let unread = State {
        unchecked: true,
        ..State::default()
    };
    assert_eq!(state(&updater), unread);

    // It comes back: the next round takes the release.
    site.release(&new);
    block_on(updater.round());
    assert_eq!(state(&updater).stage, Stage::Ready);
}

#[test]
fn a_release_staged_before_is_offered_at_the_next_launch_without_a_download() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    site.release(&new);
    let archive = format!("/stable/{}", new.file);
    block_on(site.updater(&install, ("0.9.0", "225"), dir.path()).round());
    assert_eq!(site.asked(&archive), 1);

    // The window was quit without relaunching, and is opened again.
    let again = site.updater(&install, ("0.9.0", "225"), dir.path());
    install.clean(&updates::feed::Version::parse("0.9.0", "225").unwrap());
    block_on(again.round());
    assert_eq!(state(&again).stage, Stage::Ready);
    assert_eq!(site.asked(&archive), 1);

    // Offline at the launch after that: still on offer.
    let offline = site.updater(&install, ("0.9.0", "225"), dir.path());
    site.serve("/stable/updates.json", Route::RedirectTo("/nowhere".into()));
    block_on(offline.round());
    assert_eq!(state(&offline).stage, Stage::Ready);
    assert_eq!(state(&offline).version, "0.9.1 (231)");
}

#[test]
fn a_relaunch_that_cannot_replace_the_install_says_so_and_keeps_running() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    site.release(&new);
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    // Nothing is ready yet: a click (there is no button) does nothing,
    // and the state says nothing about it.
    assert!(updater.relaunch(1).is_err());
    assert_eq!(state(&updater), State::default());
    block_on(updater.round());

    // The place the old copy is set aside to cannot be made.
    std::fs::write(install.staging().join("old"), "in the way").unwrap();
    let why = updater.relaunch(1).unwrap_err();
    assert!(why.contains("could not be replaced"), "{why}");
    let after = state(&updater);
    assert_eq!(after.stage, Stage::Ready);
    // The problem is the click's answer.
    assert_eq!((after.problems, after.failed_clicks), (1, 1));
    let said = after.problem.unwrap();
    assert!(
        said.contains("could not relaunch into 0.9.1 (231)"),
        "{said}"
    );
    assert_eq!(installed_label(&install), "0.9.0 (225)");

    // Once it can, the same click works.
    std::fs::remove_file(install.staging().join("old")).unwrap();
    let mut old = old_window();
    updater.relaunch(old.id()).unwrap();
    assert_eq!(installed_label(&install), "0.9.1 (231)");
    drop(old.stdin.take());
    old.wait().unwrap();
}

#[test]
fn fetching_takes_https_only_and_never_more_than_allowed() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    site.serve("/big", Route::Body(vec![7; 5000]));
    let url = format!("{}/big", site.base);
    assert_eq!(block_on(Http.get(url.clone(), 5000)).unwrap().len(), 5000);
    assert_eq!(
        block_on(Http.get(url.clone(), 4999)),
        Err(FetchError::TooLarge)
    );
    assert_eq!(
        block_on(Http.get(format!("{}/none", site.base), 10)),
        Err(FetchError::Status(404))
    );

    // A download is whole or absent.
    let to = dir.path().join("big.bin");
    assert_eq!(
        block_on(Http.download(url.clone(), to.clone(), 100)),
        Err(FetchError::TooLarge)
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    block_on(Http.download(url, to.clone(), 5000)).unwrap();
    assert_eq!(std::fs::read(&to).unwrap(), vec![7; 5000]);

    // Plain HTTP to anywhere else, and a redirect to it, are not followed.
    let plain = "http://updates.example/updates.json".to_string();
    assert_eq!(
        block_on(Http.get(plain.clone(), 10)),
        Err(FetchError::NotAllowed)
    );
    site.serve("/out", Route::RedirectTo(plain));
    assert_eq!(
        block_on(Http.get(format!("{}/out", site.base), 10)),
        Err(FetchError::NotAllowed)
    );
    // A server that redirects for ever is given up on.
    // Nor is a redirect to another server, HTTPS or not.
    site.serve("/away", Route::RedirectTo("https://files.example/a".into()));
    assert_eq!(
        block_on(Http.get(format!("{}/away", site.base), 10)),
        Err(FetchError::NotAllowed)
    );
    // A path takes the place of a query asked with no path.
    site.serve("/?x=1", Route::RedirectTo("/big".into()));
    let from_query = block_on(Http.get(format!("{}?x=1", site.base), 5000));
    assert_eq!(from_query.unwrap().len(), 5000);
    site.serve("/loop", Route::RedirectTo("/loop".into()));
    assert!(matches!(
        block_on(Http.get(format!("{}/loop", site.base), 10)),
        Err(FetchError::Network(_))
    ));
}
