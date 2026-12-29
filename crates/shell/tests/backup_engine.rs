// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The backup port over the SDK's in-memory engine: choosing a folder,
//! saving, another computer's snapshot, and restoring on a computer that
//! has nothing yet, with each refusal's code kept.

use std::time::Duration;

use isonomic_proto::backup::{Destination, Every};
use isonomic_proto::ErrorCode;
use isonomic_testkit::{TestEngine, BACKUP_NAME, OTHER_COMPUTER};
use shell::settings::backup_engine::EngineBackups;
use shell::settings::backup_ops::{words, CANT_OPEN};
use shell::settings::backup_port::BackupPort as _;
use tokio::runtime::Runtime;

const FOLDER: &str = "/Volumes/Backup Disk/Isonomic";

struct Rig {
    runtime: Runtime,
    engine: TestEngine,
    backups: EngineBackups,
}

impl Rig {
    fn new() -> Rig {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let engine = runtime.block_on(async { TestEngine::new() });
        let backups = EngineBackups::new(engine.client_on(runtime.handle()));
        Rig {
            runtime,
            engine,
            backups,
        }
    }

    fn wait<T>(&self, answer: impl std::future::Future<Output = T>) -> T {
        let limit = Duration::from_secs(10);
        let answer = async { tokio::time::timeout(limit, answer).await };
        self.runtime.block_on(answer).expect("answered in time")
    }
}

#[test]
fn a_folder_is_chosen_saved_to_and_listed() {
    let rig = Rig::new();
    let first = rig.wait(rig.backups.get()).unwrap();
    assert!(first.destination.is_none() && first.last.is_none());
    let set = rig.wait(rig.backups.set_folder(FOLDER.into())).unwrap();
    let folder = Destination::Folder {
        path: FOLDER.into(),
    };
    assert_eq!(set.destination, Some(folder));
    let on = rig
        .wait(rig.backups.set_automatic(true, Every::Weekly))
        .unwrap();
    assert!(on.automatic);
    assert_eq!(on.every, Every::Weekly);
    let saved = rig.wait(rig.backups.now(None)).unwrap();
    assert_eq!(saved.number, 1);
    let listed = rig.wait(rig.backups.snapshots(None)).unwrap();
    assert_eq!(listed.items, std::slice::from_ref(&saved));
    assert_eq!(rig.wait(rig.backups.get()).unwrap().last, Some(saved));
}

#[test]
fn another_computers_snapshot_is_named_and_can_be_saved_on_top_of() {
    let rig = Rig::new();
    rig.wait(rig.backups.set_folder(FOLDER.into())).unwrap();
    rig.wait(rig.backups.now(None)).unwrap();
    let theirs = rig
        .engine
        .backup()
        .other_computer_saves(&Destination::Folder {
            path: FOLDER.into(),
        });
    let refused = rig.wait(rig.backups.now(None)).unwrap_err();
    assert!(refused.is(ErrorCode::BackupConflict));
    let named = refused.snapshot.expect("the other computer's snapshot");
    assert_eq!(named.computer.as_deref(), Some(OTHER_COMPUTER));
    let saved = rig.wait(rig.backups.now(Some(theirs.number))).unwrap();
    assert_eq!(saved.number, theirs.number + 1);
}

#[test]
fn a_restore_is_fetched_and_refusals_say_why() {
    let rig = Rig::new();
    let fake = rig.engine.backup();
    rig.wait(rig.backups.set_folder(FOLDER.into())).unwrap();
    let saved = rig.wait(rig.backups.now(None)).unwrap();
    let listed = rig
        .wait(rig.backups.snapshots(Some(FOLDER.into())))
        .unwrap();
    assert_eq!(listed.items[0].backup, BACKUP_NAME);
    // Without the key, another computer has to allow this one.
    fake.set_key(false);
    let refused = rig
        .wait(rig.backups.restore(FOLDER.into(), saved.clone()))
        .unwrap_err();
    assert!(refused.is(ErrorCode::BackupKeyMissing));
    assert_eq!(words(&refused), CANT_OPEN);
    // A computer that holds chats is never merged into.
    fake.set_key(true);
    fake.set_used(true);
    let refused = rig
        .wait(rig.backups.restore(FOLDER.into(), saved.clone()))
        .unwrap_err();
    assert!(refused.is(ErrorCode::BackupNotFresh));
    assert_eq!(words(&refused), refused.message);
    // A fresh one fetches it; the engine's next start puts it in place.
    fake.set_used(false);
    let ready = rig.wait(rig.backups.restore(FOLDER.into(), saved)).unwrap();
    assert!(rig.wait(rig.backups.get()).unwrap().restore.is_some());
    assert_eq!(fake.start_again(), Some(ready));
}

#[test]
fn a_fetched_restore_can_be_thrown_away() {
    let rig = Rig::new();
    rig.wait(rig.backups.set_folder(FOLDER.into())).unwrap();
    let saved = rig.wait(rig.backups.now(None)).unwrap();
    rig.wait(rig.backups.restore(FOLDER.into(), saved)).unwrap();
    rig.wait(rig.backups.restore_cancel()).unwrap();
    assert!(rig.wait(rig.backups.get()).unwrap().restore.is_none());
}

#[test]
fn changes_are_told_while_a_save_runs() {
    let rig = Rig::new();
    let mut changes = rig.backups.changes().expect("the engine tells changes");
    rig.wait(rig.backups.set_folder(FOLDER.into())).unwrap();
    rig.wait(changes.changed()).unwrap();
    let seen = changes.borrow_and_update().clone().expect("a backup");
    assert!(seen.destination.is_some());
}

#[test]
fn vault_refusal_keeps_the_folder_and_does_not_fall_back_to_it() {
    let rig = Rig::new();
    let folder = rig.wait(rig.backups.set_folder(FOLDER.into())).unwrap();
    let refused = rig
        .wait(rig.backups.set_destination(Destination::VAULT))
        .unwrap_err();
    assert!(refused.is(ErrorCode::RemoteDisabled));
    let listed = rig
        .wait(rig.backups.snapshots_at(Some(Destination::VAULT)))
        .unwrap_err();
    assert!(listed.is(ErrorCode::RemoteDisabled));
    let current = rig.wait(rig.backups.get()).unwrap();
    assert_eq!(current.destination, folder.destination);
}

#[test]
fn vault_can_be_listed_and_restored_after_switching_to_a_folder() {
    let rig = Rig::new();
    rig.engine.models().set_remote_enabled(true);
    rig.wait(rig.backups.set_destination(Destination::VAULT))
        .unwrap();
    let saved = rig.wait(rig.backups.now(None)).unwrap();
    rig.wait(rig.backups.set_folder(FOLDER.into())).unwrap();
    let folder = rig.wait(rig.backups.snapshots(None)).unwrap();
    assert!(folder.items.is_empty());
    let listed = rig
        .wait(rig.backups.snapshots_at(Some(Destination::VAULT)))
        .unwrap();
    assert_eq!(listed.items, std::slice::from_ref(&saved));
    let ready = rig
        .wait(rig.backups.restore_from(Destination::VAULT, saved.clone()))
        .unwrap();
    assert_eq!(ready.snapshot, saved);
}
