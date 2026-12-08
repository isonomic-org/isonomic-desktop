// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The installed copy: which shapes update, staging a download, putting
//! it in place, undoing that, and cleaning up at the next launch.

#![cfg(unix)]

mod common;

use std::path::Path;

use common::{installed, installed_label, package};
use updates::feed::{Feed, Release, Version};
use updates::install::{Install, Os, StageError, STAGING};

fn release(package: &common::Package) -> Release {
    let feed = updates::feed::document(vec![package.manifest.clone()]);
    Feed::parse(feed.as_bytes()).unwrap().releases[0].clone()
}

#[test]
fn only_an_installed_release_updates_itself() {
    let dir = tempfile::tempdir().unwrap();
    // The Mac's app, wherever it was put and whatever it is called.
    let mac = Install::find(
        Os::Mac,
        Path::new("/Applications/Isonomic 2.app/Contents/MacOS/isonomic-desktop"),
    )
    .unwrap();
    assert_eq!(mac.target, Path::new("/Applications/Isonomic 2.app"));
    // Beside the app, under the app's own name.
    assert_eq!(
        mac.staging(),
        Path::new("/Applications").join(format!("{STAGING}-Isonomic 2"))
    );
    assert_eq!(mac.launch_path(), mac.target);
    // A release folder on Linux and Windows.
    let linux = installed(dir.path(), "0.9.0 (225)");
    assert_eq!(linux.staging(), linux.target.join(STAGING));
    assert_eq!(linux.launch_path(), linux.target.join("isonomic-desktop"));
    let exe = linux.target.join("isonomic-desktop.exe");
    let windows = Install::find(Os::Windows, &exe).unwrap();
    assert_eq!(windows.launch_path(), exe);
    // A build folder, or a program outside an app: never.
    let build = dir.path().join("target/debug");
    std::fs::create_dir_all(&build).unwrap();
    assert_eq!(
        Install::find(Os::Linux, &build.join("isonomic-desktop")),
        None
    );
    assert_eq!(
        Install::find(Os::Mac, &build.join("isonomic-desktop")),
        None
    );
    assert_eq!(
        Install::find(Os::Mac, Path::new("/x/Contents/MacOS/isonomic-desktop")),
        None
    );
    // An app opened from its disk image.
    assert_eq!(
        Install::find(
            Os::Mac,
            Path::new("/Volumes/Isonomic/Isonomic.app/Contents/MacOS/isonomic-desktop")
        ),
        None
    );
    // An app the system runs from a place of its own, never moved by the person.
    assert_eq!(
        Install::find(
            Os::Mac,
            Path::new(
                "/private/var/folders/ab/T/AppTranslocation/1234/d/Isonomic.app/Contents/MacOS/isonomic-desktop"
            )
        ),
        None
    );
}

#[test]
fn a_download_is_staged_then_swapped_in_and_the_old_copy_is_set_aside() {
    let dir = tempfile::tempdir().unwrap();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    assert_eq!(install.staged(), None);

    install.stage(&new.archive, &release(&new)).unwrap();
    let staged = install.staged().unwrap();
    assert_eq!(
        (staged.version.as_str(), staged.build.as_str()),
        ("0.9.1", "231")
    );
    // Staging changes nothing that runs.
    assert_eq!(installed_label(&install), "0.9.0 (225)");

    let swap = install.swap().unwrap();
    assert_eq!(installed_label(&install), "0.9.1 (231)");
    let engine = std::fs::read_to_string(install.target.join("isonomic-capsule")).unwrap();
    assert!(engine.contains("0.9.1 (231)"));
    let service = install.target.join("sidecars/database/bin/server");
    assert!(std::fs::read_to_string(service).unwrap().contains("0.9.1"));
    // What the release does not hold stays; the old copy is set aside.
    assert!(install.target.join("my-notes.txt").is_file());
    let old = install.staging().join("old/isonomic-desktop");
    assert!(std::fs::read_to_string(old)
        .unwrap()
        .contains("0.9.0 (225)"));
    drop(swap);

    // The next launch, as the new version, removes what was left.
    install.clean(&Version::parse("0.9.1", "231").unwrap());
    assert!(!install.staging().exists());
    assert_eq!(installed_label(&install), "0.9.1 (231)");
}

#[test]
fn a_swap_can_be_undone_and_the_release_stays_staged() {
    let dir = tempfile::tempdir().unwrap();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    install.stage(&new.archive, &release(&new)).unwrap();

    install.swap().unwrap().undo();
    assert_eq!(installed_label(&install), "0.9.0 (225)");
    let engine = std::fs::read_to_string(install.target.join("isonomic-capsule")).unwrap();
    assert!(engine.contains("0.9.0 (225)"));
    assert!(install.staged().is_some());
    // And it can still be put in place.
    install.swap().unwrap();
    assert_eq!(installed_label(&install), "0.9.1 (231)");
}

#[test]
fn a_download_that_is_not_isonomic_is_not_staged() {
    let dir = tempfile::tempdir().unwrap();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");

    // Not an archive at all.
    let junk = dir.path().join("junk.tar.gz");
    std::fs::write(&junk, b"not an archive").unwrap();
    let why = install.stage(&junk, &release(&new)).unwrap_err();
    assert!(
        matches!(&why, StageError::Refused(text) if text.contains("could not be unpacked")),
        "{why}"
    );
    assert_eq!(install.staged(), None);

    // An archive of something else.
    let other = dir.path().join("other");
    std::fs::create_dir_all(other.join("folder")).unwrap();
    std::fs::write(other.join("folder/readme"), "hello").unwrap();
    let archive = dir.path().join("other.tar.gz");
    let made = std::process::Command::new("tar")
        .arg("-C")
        .arg(&other)
        .arg("-czf")
        .arg(&archive)
        .arg("folder")
        .status()
        .unwrap();
    assert!(made.success());
    let why = install.stage(&archive, &release(&new)).unwrap_err();
    assert!(
        matches!(&why, StageError::Refused(text) if text.contains("does not hold Isonomic")),
        "{why}"
    );
    assert_eq!(install.staged(), None);
    assert!(install.swap().is_err());
    assert_eq!(installed_label(&install), "0.9.0 (225)");
}

#[test]
fn a_later_download_that_fails_leaves_the_staged_release_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let install = installed(dir.path(), "0.9.0 (225)");
    let first = package(dir.path(), "0.9.1", "231");
    install.stage(&first.archive, &release(&first)).unwrap();
    let staged = install.staged().unwrap();

    let later = package(dir.path(), "0.9.2", "240");
    let junk = dir.path().join("junk.tar.gz");
    std::fs::write(&junk, b"not an archive").unwrap();
    assert!(install.stage(&junk, &release(&later)).is_err());
    assert_eq!(install.staged(), Some(staged));
    assert!(!install.staging().join("next").exists());

    // One that passes takes its place.
    install.stage(&later.archive, &release(&later)).unwrap();
    assert_eq!(install.staged().unwrap().build, "240");
    install.discard_staged();
    assert_eq!(install.staged(), None);
}

#[test]
fn a_launch_keeps_a_later_staged_release_and_drops_any_other() {
    let dir = tempfile::tempdir().unwrap();
    let install = installed(dir.path(), "0.9.0 (225)");
    let new = package(dir.path(), "0.9.1", "231");
    install.stage(&new.archive, &release(&new)).unwrap();
    std::fs::create_dir_all(install.staging().join("unpack/half")).unwrap();

    // Still on the old version: the staged one is kept for the click.
    install.clean(&Version::parse("0.9.0", "225").unwrap());
    assert!(install.staged().is_some());
    assert!(!install.staging().join("unpack").exists());
    // Already on it, by some other way: nothing is kept.
    install.clean(&Version::parse("0.9.1", "231").unwrap());
    assert!(!install.staging().exists());
}

#[test]
fn a_mac_app_is_replaced_whole_beside_itself() {
    // The disk image is opened by the Mac's own tools; the replacement is
    // the same renames everywhere, so it is checked here.
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("Isonomic.app");
    let program = |root: &Path, text: &str| {
        std::fs::create_dir_all(root.join("Contents/MacOS")).unwrap();
        std::fs::write(root.join("Contents/MacOS/isonomic-desktop"), text).unwrap();
    };
    program(&app, "old");
    std::fs::write(app.join("Contents/only-in-old"), "x").unwrap();
    let install = Install::find(Os::Mac, &app.join("Contents/MacOS/isonomic-desktop")).unwrap();
    program(&install.staging().join("new/Isonomic.app"), "new");
    let marker = r#"{"version": "0.9.1", "build": "231", "sha256": "00"}"#;
    std::fs::write(install.staging().join("ready.json"), marker).unwrap();

    install.swap().unwrap();
    let now = std::fs::read_to_string(app.join("Contents/MacOS/isonomic-desktop")).unwrap();
    assert_eq!(now, "new");
    // The whole app went, not its files one by one.
    assert!(!app.join("Contents/only-in-old").exists());
    assert!(install
        .staging()
        .join("old/Isonomic.app/Contents/only-in-old")
        .exists());
}
