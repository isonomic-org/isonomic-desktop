// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Things cut short or led astray: a swap stopped halfway is put back at
//! the next launch, an archive whose folder is a link is refused, a
//! download that ends early is tried again, a problem found once a
//! relaunch has begun is not said, a notice that the install folder
//! cannot be written goes once it can be, and a staged release is not
//! withdrawn because the system's version could not be read.

#![cfg(unix)]

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use common::{installed, installed_label, package, Package, Route, Site};
use updates::feed::{Feed, Machine, Release, Version};
use updates::fetch::{Fetching, Http, Source};
use updates::install::{Install, StageError};
use updates::{verify, Config, Stage, State, Updater};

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

fn release(package: &Package) -> Release {
    let feed = updates::feed::document(vec![package.manifest.clone()]);
    Feed::parse(feed.as_bytes()).unwrap().releases[0].clone()
}

type Hook = Box<dyn FnOnce() + Send>;

/// The window's source, with something that happens once, just before
/// the download of a file ending in `at` starts.
struct Meanwhile {
    at: String,
    hook: Mutex<Option<Hook>>,
}

impl Source for Meanwhile {
    fn get(&self, url: String, limit: u64) -> Fetching<Vec<u8>> {
        Http.get(url, limit)
    }

    fn download(&self, url: String, to: PathBuf, limit: u64) -> Fetching<()> {
        let hook = url
            .ends_with(&self.at)
            .then(|| self.hook.lock().unwrap().take())
            .flatten();
        if let Some(hook) = hook {
            hook();
        }
        Http.download(url, to, limit)
    }
}

#[test]
fn an_archive_whose_folder_is_a_link_to_elsewhere_is_not_staged() {
    let dir = tempfile::tempdir().unwrap();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    // A folder outside that holds a program by the right name, and an
    // archive whose one entry is a link to it.
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("isonomic-desktop"), "#!/bin/sh\n").unwrap();
    let stage = dir.path().join("linked");
    std::fs::create_dir_all(&stage).unwrap();
    std::os::unix::fs::symlink(&outside, stage.join("Isonomic")).unwrap();
    let archive = dir.path().join("linked.tar.gz");
    let made = Command::new("tar")
        .arg("-C")
        .arg(&stage)
        .arg("-czf")
        .arg(&archive)
        .arg("Isonomic")
        .status()
        .unwrap();
    assert!(made.success());

    let why = install.stage(&archive, &release(&new)).unwrap_err();
    assert!(
        matches!(&why, StageError::Refused(text) if text.contains("does not hold Isonomic")),
        "{why}"
    );
    assert_eq!(install.staged(), None);
    assert!(outside.join("isonomic-desktop").is_file());
}

#[test]
fn a_swap_cut_short_is_put_back_at_the_next_launch() {
    let dir = tempfile::tempdir().unwrap();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    install.stage(&new.archive, &release(&new)).unwrap();
    let staging = install.staging();

    // What the swap does, stopped partway: one item added, one replaced,
    // and one moved aside whose new one had not arrived yet.
    std::fs::create_dir_all(staging.join("old")).unwrap();
    // The release also brings an item the installed copy never had.
    std::fs::write(staging.join("new/added"), "new").unwrap();
    let note = r#"["added","isonomic-capsule","isonomic-desktop"]"#;
    std::fs::write(staging.join("swapping"), note).unwrap();
    std::fs::rename(staging.join("new/added"), install.target.join("added")).unwrap();
    for name in ["isonomic-desktop", "isonomic-capsule"] {
        std::fs::rename(install.target.join(name), staging.join("old").join(name)).unwrap();
    }
    std::fs::rename(
        staging.join("new/isonomic-desktop"),
        install.target.join("isonomic-desktop"),
    )
    .unwrap();
    assert_eq!(installed_label(&install), "0.9.1 (231)");

    // The next launch, still the old version, puts it all back.
    install.clean(&Version::parse("0.9.0", "225").unwrap());
    assert_eq!(installed_label(&install), "0.9.0 (225)");
    let engine = std::fs::read_to_string(install.target.join("isonomic-capsule")).unwrap();
    assert!(engine.contains("0.9.0 (225)"));
    assert!(!staging.join("swapping").exists());
    // What the release added is the staged copy's again.
    assert!(!install.target.join("added").exists());
    assert!(staging.join("new/added").is_file());
    // The release is still staged, whole, and can be put in place.
    assert_eq!(install.staged().unwrap().build, "231");
    install.swap().unwrap();
    assert_eq!(installed_label(&install), "0.9.1 (231)");
    assert!(!staging.join("swapping").exists());
}

#[test]
fn a_swap_that_finished_but_kept_its_note_is_not_undone() {
    let dir = tempfile::tempdir().unwrap();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    install.stage(&new.archive, &release(&new)).unwrap();
    let staging = install.staging();
    let names: Vec<String> = std::fs::read_dir(staging.join("new"))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .filter(|name| name != ".isonomic-update")
        .collect();
    install.swap().unwrap();
    assert_eq!(installed_label(&install), "0.9.1 (231)");
    // The process ended before the note was removed.
    std::fs::write(
        staging.join("swapping"),
        serde_json::json!(names).to_string(),
    )
    .unwrap();

    // The next launch is the new version, and it stays.
    install.clean(&Version::parse("0.9.1", "231").unwrap());
    assert_eq!(installed_label(&install), "0.9.1 (231)");
    assert!(!staging.join("swapping").exists());
}

#[test]
fn a_swap_cut_short_that_cannot_be_put_back_removes_nothing() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    install.stage(&new.archive, &release(&new)).unwrap();
    let staging = install.staging();
    // Stopped after the old program was moved aside, before its new one
    // arrived.
    std::fs::create_dir_all(staging.join("old")).unwrap();
    std::fs::write(staging.join("swapping"), r#"["isonomic-desktop"]"#).unwrap();
    std::fs::rename(
        install.target.join("isonomic-desktop"),
        staging.join("old/isonomic-desktop"),
    )
    .unwrap();
    // The installed folder can no longer be written to.
    let mode = |mode| std::fs::Permissions::from_mode(mode);
    std::fs::set_permissions(&install.target, mode(0o555)).unwrap();
    let unwritable = std::fs::write(install.target.join("probe"), "").is_err();
    install.clean(&Version::parse("0.9.0", "225").unwrap());
    std::fs::set_permissions(&install.target, mode(0o755)).unwrap();
    if unwritable {
        // The old program and the note are still there, for a later
        // launch to put back.
        assert!(staging.join("old/isonomic-desktop").is_file());
        assert!(staging.join("swapping").exists());
        assert!(staging.join("new").is_dir());
    }
}

#[test]
fn a_swap_that_fails_and_is_undone_leaves_nothing_to_put_back() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    install.stage(&new.archive, &release(&new)).unwrap();
    // Nothing in the installed folder can be moved; its working folder
    // can still be written.
    let mode = |mode| std::fs::Permissions::from_mode(mode);
    std::fs::set_permissions(&install.target, mode(0o555)).unwrap();
    // An account that writes everywhere (an administrator's) is not held
    // back by this.
    let unwritable = std::fs::write(install.target.join("probe"), "").is_err();
    let tried = install.swap();
    std::fs::set_permissions(&install.target, mode(0o755)).unwrap();
    if unwritable {
        assert!(tried.is_err());
        assert_eq!(installed_label(&install), "0.9.0 (225)");
        assert!(!install.staging().join("swapping").exists());
        assert!(install.staged().is_some());
    }
}

#[test]
fn a_problem_a_check_finds_once_the_relaunch_has_begun_is_not_said() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let first = package(dir.path(), "0.9.1", "231");
    site.release(&first);
    let second = package(dir.path(), "0.9.2", "240");
    let source = Arc::new(Meanwhile {
        at: second.file.clone(),
        hook: Mutex::new(None),
    });
    let updater = site.updater_with(
        site.feed_url(),
        source.clone(),
        &install,
        ("0.9.0", "225"),
        dir.path(),
    );
    block_on(updater.round());
    assert_eq!(state(&updater).version, "0.9.1 (231)");

    // A later release whose download will not match its SHA-256, and
    // the click on the staged one lands as it starts.
    let mut wrong = second.manifest.clone();
    wrong["sha256"] = "0".repeat(64).into();
    let bytes = std::fs::read(&second.archive).unwrap();
    site.serve(&format!("/stable/{}", second.file), Route::Body(bytes));
    site.publish(vec![first.manifest.clone(), wrong]);
    let mut old = Command::new("/bin/sh")
        .args(["-c", "read line"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let (clicked, pid) = (Arc::clone(&updater), old.id());
    *source.hook.lock().unwrap() = Some(Box::new(move || clicked.relaunch(pid).unwrap()));
    block_on(updater.round());

    // The download was refused, and that is a line in the log only.
    assert_eq!(site.asked(&format!("/stable/{}", second.file)), 1);
    let after = state(&updater);
    assert_eq!(
        (after.stage, after.version.as_str(), after.problem),
        (Stage::Relaunching, "0.9.1 (231)", None)
    );
    assert_eq!(after.problems, 0);
    assert_eq!(installed_label(&install), "0.9.1 (231)");
    drop(old.stdin.take());
    old.wait().unwrap();
}

#[test]
fn a_download_that_ends_early_is_tried_again_and_not_refused() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    site.release(&new);
    let archive = format!("/stable/{}", new.file);
    // The server sends fewer bytes than the feed lists, and says that is
    // all there is.
    let bytes = std::fs::read(&new.archive).unwrap();
    site.serve(&archive, Route::Body(bytes[..bytes.len() / 2].to_vec()));

    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    let first = state(&updater);
    assert_eq!((first.stage, first.problem), (Stage::UpToDate, None));
    // Not a problem, but not up to date either: the release is known.
    assert_eq!(first.missed, "0.9.1 (231)");
    assert_eq!(site.asked(&archive), 1);
    let note = dir.path().join("updates").join(updates::refused::NOTE);
    assert!(!note.exists());

    // The next check downloads it again, and this time it is whole.
    site.serve(&archive, Route::Body(bytes));
    block_on(updater.round());
    let ready = state(&updater);
    assert_eq!((ready.stage, ready.problem), (Stage::Ready, None));
    assert!(ready.missed.is_empty());
    assert_eq!(site.asked(&archive), 2);
}

#[test]
fn a_folder_that_can_be_written_again_ends_its_notice_whatever_the_download_does() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    // Listed, but the server does not have the file.
    site.publish(vec![new.manifest.clone()]);
    // A file is where the staging folder would be: it cannot be made,
    // whoever runs this.
    std::fs::write(install.staging(), "in the way").unwrap();
    let updater = site.updater(&install, ("0.9.0", "225"), dir.path());
    block_on(updater.round());
    let said = state(&updater).problem.unwrap();
    assert!(said.contains("cannot be written"), "{said}");

    // The folder can be written: the notice goes, though the download
    // then does not arrive.
    std::fs::remove_file(install.staging()).unwrap();
    block_on(updater.round());
    let after = state(&updater);
    assert_eq!((after.stage, after.problem), (Stage::UpToDate, None));
    assert_eq!(site.asked(&format!("/stable/{}", new.file)), 1);
}

/// The updater of a Mac whose system's version is `system`, if it could
/// be read.
fn on_a_mac(site: &Site, install: &Install, system: Option<Vec<u64>>, dir: &Path) -> Arc<Updater> {
    let key = verify::public_key_of(&site.signing_key).unwrap();
    Updater::new(
        Config::new(site.feed_url(), &key).unwrap(),
        Arc::new(Http),
        install.clone(),
        Version::parse("0.9.0", "225").unwrap(),
        Machine {
            os: "macos".into(),
            arch: "x86_64".into(),
            system,
        },
        &dir.join("updates"),
    )
}

#[test]
fn a_staged_release_stays_when_the_system_version_cannot_be_read() {
    let dir = tempfile::tempdir().unwrap();
    let site = Site::start();
    let install = installed(dir.path(), "0.9.0 (225)");
    let mut new = package(dir.path(), "0.9.1", "231");
    new.manifest["os"] = "macos".into();
    new.manifest["minimum_macos"] = "13.0".into();
    site.release(&new);
    block_on(on_a_mac(&site, &install, Some(vec![14, 2]), dir.path()).round());
    let staged = install.staged().unwrap();
    assert!(
        Feed::parse(updates::feed::document(vec![new.manifest.clone()]).as_bytes())
            .unwrap()
            .lists(&staged)
    );

    // The next launch cannot read the system's version: the copy staged
    // for this machine stays, and stays on offer.
    let updater = on_a_mac(&site, &install, None, dir.path());
    block_on(updater.round());
    assert_eq!(install.staged(), Some(staged));
    let after = state(&updater);
    assert_eq!(
        (after.stage, after.version.as_str(), after.problem),
        (Stage::Ready, "0.9.1 (231)", None)
    );
}
