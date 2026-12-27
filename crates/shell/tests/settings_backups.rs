// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Backups against the SDK's in-memory engine over the real client:
//! choosing a folder turns the rows on, Back up now saves and says when,
//! another computer's snapshot is named with a way to save on top of it,
//! and a restore lists a folder, fetches one and restarts the engine. A
//! restore without the key names the recovery kit.

extern crate ui as gpui;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_app::MemorySettings;
use isonomic_client::Live;
use isonomic_proto::backup::{Destination, Every, RestoreReady, Snapshot, Snapshots};
use isonomic_proto::identity::KitStatus;
use isonomic_testkit::{TestEngine, OTHER_COMPUTER};
use shell::logs::LogSource;
use shell::settings::backup_engine::EngineBackups;
use shell::settings::backup_ops::NEEDS_KIT;
use shell::settings::backup_port::{Asked, Backup, BackupPort};
use shell::settings::engine::SettingsEngine;
use shell::settings::pages::backups;
use shell::settings::{ids, Settings};
use tokio::runtime::{Handle, Runtime};
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, SharedString,
    TestAppContext, WindowBounds, WindowOptions,
};

const FOLDER: &str = "/Volumes/Backup Disk/Isonomic";

/// The folder, as the test engine names a place backups go.
fn place() -> Destination {
    Destination::Folder {
        path: FOLDER.into(),
    }
}

/// The engine's answers, waited for at once: the test's executor can't
/// see the client's own threads.
struct Answered {
    port: EngineBackups,
    runtime: Handle,
}

impl Answered {
    fn now<T: Send + 'static>(&self, asked: Asked<T>) -> Asked<T> {
        let answer = self.runtime.block_on(asked);
        Box::pin(async move { answer })
    }
}

impl BackupPort for Answered {
    fn get(&self) -> Asked<Backup> {
        self.now(self.port.get())
    }
    fn set_folder(&self, path: String) -> Asked<Backup> {
        self.now(self.port.set_folder(path))
    }
    fn set_automatic(&self, on: bool, every: Every) -> Asked<Backup> {
        self.now(self.port.set_automatic(on, every))
    }
    fn now(&self, after: Option<u64>) -> Asked<Snapshot> {
        self.now(self.port.now(after))
    }
    fn snapshots(&self, folder: Option<String>) -> Asked<Snapshots> {
        self.now(self.port.snapshots(folder))
    }
    fn restore(&self, folder: String, snapshot: Snapshot) -> Asked<RestoreReady> {
        self.now(self.port.restore(folder, snapshot))
    }
    fn restore_cancel(&self) -> Asked<()> {
        self.now(self.port.restore_cancel())
    }
}

struct Engine {
    live: watch::Receiver<Live>,
    port: Arc<Answered>,
    restarts: Arc<AtomicUsize>,
}

impl LogSource for Engine {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

impl SettingsEngine for Engine {
    fn live(&self) -> watch::Receiver<Live> {
        self.live.clone()
    }
    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>> {
        Box::pin(async { Ok(KitStatus::default()) })
    }
    fn shutdown(&self) -> BoxFuture<'static, Result<(), String>> {
        self.restarts.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(()) })
    }
    fn backups(&self) -> Arc<dyn BackupPort> {
        self.port.clone()
    }
}

struct Harness {
    window: AnyWindowHandle,
    view: Entity<Settings>,
    source: Arc<dyn SettingsEngine>,
    engine: TestEngine,
    restarts: Arc<AtomicUsize>,
    _live: watch::Sender<Live>,
    _runtime: Runtime,
}

impl Harness {
    fn shows(&self, cx: &mut TestAppContext, id: &str) -> bool {
        let id = SharedString::from(id.to_string());
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            window.try_find(id).is_some()
        })
        .unwrap()
    }

    /// What Last good backup says, and the destination.
    fn says(&self, cx: &mut TestAppContext) -> String {
        self.view.read_with(cx, |view, _| {
            let data = view.backups();
            let Some(backup) = data.backup.ready() else {
                return String::new();
            };
            format!(
                "{} {:?}",
                backups::status_line(backup, data),
                backup.destination
            )
        })
    }

    fn act(
        &self,
        cx: &mut TestAppContext,
        act: impl FnOnce(&mut Settings, &mut ui::Context<Settings>),
    ) {
        self.view.update(cx, act);
        cx.run_until_parked();
    }
}

fn open(cx: &mut TestAppContext) -> Harness {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    let port = Arc::new(Answered {
        port: EngineBackups::new(engine.client_on(runtime.handle())),
        runtime: runtime.handle().clone(),
    });
    let (live_tx, live) = watch::channel(Live {
        connected: true,
        ..Live::default()
    });
    let restarts = Arc::new(AtomicUsize::new(0));
    let source: Arc<dyn SettingsEngine> = Arc::new(Engine {
        live,
        port,
        restarts: Arc::clone(&restarts),
    });
    let (window, view) = window_on(cx, Arc::clone(&source));
    Harness {
        window,
        view,
        source,
        engine,
        restarts,
        _live: live_tx,
        _runtime: runtime,
    }
}

/// A Settings window over `source`, on Backups.
fn window_on(
    cx: &mut TestAppContext,
    source: Arc<dyn SettingsEngine>,
) -> (AnyWindowHandle, Entity<Settings>) {
    let store = Arc::new(MemorySettings::default());
    let (window, view) = cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(1376.), px(2400.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| Settings::new(store, Some(source), cx))
        })
        .expect("open test window")
    });
    cx.run_until_parked();
    assert!(view.update(cx, |view, cx| view.open(backups::PAGE, cx)));
    cx.run_until_parked();
    (window, view)
}

#[ui::test]
fn a_folder_turns_backups_on_and_back_up_now_saves(cx: &mut TestAppContext) {
    let h = open(cx);
    let none = ids::control(backups::PAGE, backups::NONE);
    assert!(h.shows(cx, &none), "nothing backed up yet");
    let now = ids::control(backups::PAGE, "now");
    assert!(h.shows(cx, &now));
    assert!(!h.shows(cx, &ids::part(&now, "why")), "no longer waits");
    h.act(cx, |v, cx| v.set_backup_folder(FOLDER.into(), cx));
    assert!(h.says(cx).contains(FOLDER));
    h.act(cx, |v, cx| v.set_backup_automatic(true, Every::Hourly, cx));
    assert!(h.engine.backup().get().automatic);
    h.act(cx, |v, cx| v.back_up_now(None, cx));
    assert!(!h.shows(cx, &none), "a snapshot is saved");
    assert!(h.says(cx).contains("Saved"), "{}", h.says(cx));
    assert_eq!(h.engine.backup().snapshots_in(&place()).len(), 1);
}

#[ui::test]
fn another_computers_backup_is_named_and_saved_on_top_of(cx: &mut TestAppContext) {
    let h = open(cx);
    h.act(cx, |v, cx| v.set_backup_folder(FOLDER.into(), cx));
    h.act(cx, |v, cx| v.back_up_now(None, cx));
    h.engine.backup().other_computer_saves(&place());
    h.act(cx, |v, cx| v.back_up_now(None, cx));
    let conflict = ids::control(backups::PAGE, "conflict");
    assert!(h.shows(cx, &conflict));
    let named = h.view.read_with(cx, |v, _| v.backups().conflict.clone());
    assert_eq!(
        named.and_then(|s| s.computer).as_deref(),
        Some(OTHER_COMPUTER)
    );
    h.act(cx, |v, cx| v.back_up_now(Some(2), cx));
    assert!(!h.shows(cx, &conflict));
    assert_eq!(h.engine.backup().snapshots_in(&place()).len(), 3);
}

#[ui::test]
fn a_restore_is_fetched_then_the_engine_restarts(cx: &mut TestAppContext) {
    let h = open(cx);
    h.act(cx, |v, cx| v.set_backup_folder(FOLDER.into(), cx));
    h.act(cx, |v, cx| v.back_up_now(None, cx));
    h.act(cx, |v, cx| v.list_restore_folder(FOLDER.into(), cx));
    let from = ids::control(backups::PAGE, "restore-from");
    assert!(
        h.shows(cx, &ids::part(&from, "0")),
        "the snapshot is offered"
    );
    let snapshot = h.engine.backup().snapshots_in(&place())[0].clone();
    // Without the key: the recovery kit is named, nothing is fetched.
    h.engine.backup().set_key(false);
    h.act(cx, |v, cx| v.restore_snapshot(snapshot.clone(), cx));
    let said = h
        .view
        .read_with(cx, |v, _| v.backups().restore_failed.clone());
    assert_eq!(said.as_deref(), Some(NEEDS_KIT));
    assert!(!h.shows(cx, &ids::part(&from, "restart")));
    h.engine.backup().set_key(true);
    h.act(cx, |v, cx| v.restore_snapshot(snapshot, cx));
    assert!(h.shows(cx, &ids::part(&from, "restart")));
    h.act(cx, |v, cx| v.finish_restore(cx));
    assert_eq!(h.restarts.load(Ordering::SeqCst), 1);
    // The engine starts again and puts it in place; the page reads anew.
    assert!(h.engine.backup().start_again().is_some());
    h.act(cx, |v, cx| v.refresh(cx));
    assert!(!h.shows(cx, &from), "done");
}

#[ui::test]
fn a_fetched_restore_is_offered_in_a_new_window(cx: &mut TestAppContext) {
    let h = open(cx);
    h.act(cx, |v, cx| v.set_backup_folder(FOLDER.into(), cx));
    h.act(cx, |v, cx| v.back_up_now(None, cx));
    h.act(cx, |v, cx| v.list_restore_folder(FOLDER.into(), cx));
    let snapshot = h.engine.backup().snapshots_in(&place())[0].clone();
    h.act(cx, |v, cx| v.restore_snapshot(snapshot, cx));
    let (window, view) = window_on(cx, Arc::clone(&h.source));
    let again = Harness { window, view, ..h };
    let from = ids::control(backups::PAGE, "restore-from");
    assert!(again.shows(cx, &ids::part(&from, "restart")));
    again.act(cx, |v, cx| v.cancel_restore(cx));
    assert!(again.engine.backup().get().restore.is_none());
    assert!(!again.shows(cx, &from));
}

#[ui::test]
fn reading_again_brings_newer_snapshots(cx: &mut TestAppContext) {
    let h = open(cx);
    h.act(cx, |v, cx| v.set_backup_folder(FOLDER.into(), cx));
    h.act(cx, |v, cx| v.back_up_now(None, cx));
    h.engine.backup().other_computer_saves(&place());
    let count = |h: &Harness, cx: &mut TestAppContext| {
        h.view.read_with(cx, |v, _| {
            v.backups().snapshots.ready().map(|s| s.items.len())
        })
    };
    let before = count(&h, cx);
    h.act(cx, |v, cx| v.refresh(cx));
    assert_ne!(count(&h, cx), before, "read again on refresh");
}

#[ui::test]
fn a_new_folder_forgets_the_old_folders_conflict(cx: &mut TestAppContext) {
    let h = open(cx);
    h.act(cx, |v, cx| v.set_backup_folder(FOLDER.into(), cx));
    h.act(cx, |v, cx| v.back_up_now(None, cx));
    h.engine.backup().other_computer_saves(&place());
    h.act(cx, |v, cx| v.back_up_now(None, cx));
    assert!(h.view.read_with(cx, |v, _| v.backups().conflict.is_some()));
    h.act(cx, |v, cx| v.set_backup_folder("/Volumes/Other".into(), cx));
    assert!(h.view.read_with(cx, |v, _| v.backups().conflict.is_none()));
}

#[ui::test]
fn a_restore_can_be_cancelled(cx: &mut TestAppContext) {
    let h = open(cx);
    h.act(cx, |v, cx| v.set_backup_folder(FOLDER.into(), cx));
    h.act(cx, |v, cx| v.back_up_now(None, cx));
    h.act(cx, |v, cx| v.list_restore_folder(FOLDER.into(), cx));
    let snapshot = h.engine.backup().snapshots_in(&place())[0].clone();
    h.act(cx, |v, cx| v.restore_snapshot(snapshot, cx));
    h.act(cx, |v, cx| v.cancel_restore(cx));
    let from = ids::control(backups::PAGE, "restore-from");
    assert!(!h.shows(cx, &from));
    assert!(h.engine.backup().get().restore.is_none());
}

#[ui::test]
fn a_folder_that_cant_be_read_says_why_once(cx: &mut TestAppContext) {
    let h = open(cx);
    h.act(cx, |v, cx| v.set_backup_folder(FOLDER.into(), cx));
    h.act(cx, |v, cx| v.back_up_now(None, cx));
    h.engine.backup().unplug(&place());
    h.act(cx, |v, cx| v.list_restore_folder(FOLDER.into(), cx));
    let (said, listed) = h.view.read_with(cx, |v, _| {
        let data = v.backups();
        let listed = data.restoring.as_ref().map(|r| r.snapshots.clone());
        (data.restore_failed.clone(), listed)
    });
    assert_eq!(said, None, "said once, as the step's line");
    assert!(matches!(
        listed,
        Some(shell::settings::data::Loaded::Failed(_))
    ));
}
