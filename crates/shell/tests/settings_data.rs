// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Dictionary, Capsule & storage and the pages that wait on the engine.
//! Dictionary's list survives a restart, edits, removes with Undo, and
//! imports a file; Capsule & storage shows the disk and the models' total
//! and asks the engine to delete all data only when it can; Memory,
//! Skills and Backups draw their rows as "Not available yet". Only
//! throwaway data in a memory store and fake engines: nothing on disk is
//! deleted.

extern crate ui as gpui;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_app::{MemorySettings, SettingsStore};
use isonomic_client::Live;
use isonomic_proto::identity::KitStatus;
use shell::logs::LogSource;
use shell::settings::dialogs::delete_all;
use shell::settings::dictionary::{self, Entry};
use shell::settings::engine::{Answer, SettingsEngine};
use shell::settings::pages::{backups, dictionary as page, memory, skills, storage};
use shell::settings::{ids, Settings};
use tokio::sync::watch;
use ui::extra::typed_confirm_dialog::ConfirmEvent;
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, SharedString,
    TestAppContext, WindowBounds, WindowOptions,
};

struct Harness {
    window: AnyWindowHandle,
    view: Entity<Settings>,
}

fn open(
    cx: &mut TestAppContext,
    store: Arc<dyn SettingsStore>,
    engine: Option<Arc<dyn SettingsEngine>>,
) -> Harness {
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
            cx.new(|cx| {
                // These tests check the rows that wait too.
                let mut view = Settings::new(store, engine, cx);
                view.show_left_out(cx);
                view
            })
        })
        .expect("open test window")
    });
    cx.run_until_parked();
    Harness { window, view }
}

fn shows(cx: &mut TestAppContext, h: &Harness, id: &str) -> bool {
    let id = SharedString::from(id.to_string());
    cx.update_window(h.window, |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        window.try_find(id).is_some()
    })
    .unwrap()
}

fn go(cx: &mut TestAppContext, h: &Harness, key: &str) {
    assert!(h.view.update(cx, |view, cx| view.open(key, cx)));
    cx.run_until_parked();
}

fn words(cx: &mut TestAppContext, h: &Harness) -> Vec<String> {
    let model = h.view.read_with(cx, |view, _| view.model().clone());
    model.read_with(cx, |m, _| {
        dictionary::read(m)
            .into_iter()
            .map(|entry| entry.line())
            .collect()
    })
}

#[ui::test]
fn the_dictionary_survives_a_restart(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    let h = open(cx, store.clone(), None);
    go(cx, &h, page::PAGE);
    assert!(shows(cx, &h, &ids::control(page::PAGE, "list")), "empty");
    h.view.update(cx, |view, cx| {
        view.put_word(None, Entry::new("Isonomic", "eye so nom ick"), cx)
            .unwrap();
        view.put_word(None, Entry::new("Capsule", ""), cx).unwrap();
        assert!(view.put_word(None, Entry::new("capsule", ""), cx).is_err());
        view.put_word(Some("Capsule".into()), Entry::new("Capsules", ""), cx)
            .unwrap();
        view.model()
            .update(cx, |m, cx| m.set(dictionary::SUGGEST, true.into(), cx));
    });
    cx.run_until_parked();
    // Rows are found by their place in the list.
    assert!(shows(cx, &h, &ids::control(page::PAGE, "word-1")));

    let again = open(cx, store, None);
    assert_eq!(words(cx, &again), ["Isonomic = eye so nom ick", "Capsules"]);
    let model = again.view.read_with(cx, |view, _| view.model().clone());
    assert!(model.read_with(cx, |m, _| m.flag(dictionary::SUGGEST, false)));
}

#[ui::test]
fn remove_has_undo_and_import_adds_only_new_words(cx: &mut TestAppContext) {
    let h = open(cx, Arc::new(MemorySettings::default()), None);
    go(cx, &h, page::PAGE);
    h.view.update(cx, |view, cx| {
        for word in ["one", "two", "three"] {
            view.put_word(None, Entry::new(word, ""), cx).unwrap();
        }
        view.remove_word("two", cx);
    });
    assert_eq!(words(cx, &h), ["one", "three"]);
    assert!(shows(cx, &h, &ids::control(page::PAGE, "undo")));
    h.view.update(cx, |view, cx| view.undo_remove_word(cx));
    assert_eq!(words(cx, &h), ["one", "two", "three"]);
    assert!(!shows(cx, &h, &ids::control(page::PAGE, "undo")));

    h.view.update(cx, |view, cx| {
        view.import_done(Ok(dictionary::parse_many("TWO\nfour = for\n\n")), cx);
    });
    assert_eq!(words(cx, &h), ["one", "two", "three", "four = for"]);
    assert!(shows(
        cx,
        &h,
        &ids::control(page::PAGE, "import-export.said")
    ));
    // Search narrows the list.
    h.view
        .update(cx, |view, cx| view.search_dictionary("fo".into(), cx));
    assert!(shows(cx, &h, &ids::control(page::PAGE, "word-3")));
    assert!(!shows(cx, &h, &ids::control(page::PAGE, "word-0")));
    // A file that can't be read says why and changes nothing.
    h.view.update(cx, |view, cx| {
        view.import_done(Err("The file couldn\u{2019}t be read.".into()), cx)
    });
    assert_eq!(words(cx, &h).len(), 4);
    assert!(shows(
        cx,
        &h,
        &ids::control(page::PAGE, "import-export.said")
    ));
}

#[ui::test]
fn reset_all_settings_keeps_the_dictionary(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    let h = open(cx, store.clone(), None);
    h.view.update(cx, |view, cx| {
        view.put_word(None, Entry::new("kept", ""), cx).unwrap();
        view.model()
            .update(cx, |m, cx| m.set(dictionary::SUGGEST, true.into(), cx));
        view.reset_all(cx);
    });
    cx.run_until_parked();
    let again = open(cx, store.clone(), None);
    assert_eq!(words(cx, &again), ["kept"]);
    let model = again.view.read_with(cx, |view, _| view.model().clone());
    assert!(!model.read_with(cx, |m, _| m.flag(dictionary::SUGGEST, false)));

    // Reset before the kept settings are read keeps the list too.
    let view = cx.update(|cx| {
        let (_, view) = ui::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| {
                // These tests check the rows that wait too.
                let mut view = Settings::new(store.clone(), None, cx);
                view.show_left_out(cx);
                view
            })
        })
        .expect("open test window");
        view.update(cx, |view, cx| view.reset_all(cx));
        view
    });
    cx.run_until_parked();
    let model = view.read_with(cx, |view, _| view.model().clone());
    let flushed = model.read_with(cx, |m, _| m.flushed());
    cx.foreground_executor().block_test(flushed);
    let kept = store
        .get(shell::settings::APP, shell::settings::KEY)
        .unwrap();
    assert_eq!(dictionary::from_value(&kept[dictionary::WORDS]).len(), 1);
}

#[ui::test]
fn nothing_changes_the_list_before_it_is_read(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    store.set(
        shell::settings::APP,
        shell::settings::KEY,
        serde_json::json!({ dictionary::WORDS: [{"word": "kept"}] }),
    );
    let (refused, added) = cx.update(|cx| {
        ui::init(cx);
        let (_, view) = ui::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| {
                // These tests check the rows that wait too.
                let mut view = Settings::new(store.clone(), None, cx);
                view.show_left_out(cx);
                view
            })
        })
        .expect("open test window");
        view.update(cx, |view, cx| {
            let refused = view.put_word(None, Entry::new("early", ""), cx);
            let added = view.add_words(vec![Entry::new("early", "")], cx);
            (refused, added)
        })
    });
    assert_eq!(refused, Err(shell::settings::dictionary_ops::STILL_READING));
    assert_eq!(added.added, 0);
    cx.run_until_parked();
    let kept = store
        .get(shell::settings::APP, shell::settings::KEY)
        .unwrap();
    assert_eq!(dictionary::from_value(&kept[dictionary::WORDS]).len(), 1);
}

/// An engine that says whether it can delete all data, and counts asks.
struct Engine {
    live: watch::Receiver<Live>,
    can: bool,
    asked: Arc<AtomicUsize>,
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
        Box::pin(async { Ok(()) })
    }
    fn can_delete_all_data(&self) -> bool {
        self.can
    }
    fn delete_all_data(&self) -> Answer<()> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Err("Refused in this test.".to_string()) })
    }
}

fn with_engine(cx: &mut TestAppContext, can: bool) -> (Harness, Arc<AtomicUsize>) {
    let (tell, live) = watch::channel(Live {
        connected: true,
        ..Live::default()
    });
    // Kept for the test's length, so the engine stays reachable.
    std::mem::forget(tell);
    let asked = Arc::new(AtomicUsize::new(0));
    let engine: Arc<dyn SettingsEngine> = Arc::new(Engine {
        live,
        can,
        asked: Arc::clone(&asked),
    });
    let h = open(cx, Arc::new(MemorySettings::default()), Some(engine));
    (h, asked)
}

#[ui::test]
fn delete_all_waits_for_an_engine_that_can(cx: &mut TestAppContext) {
    let (h, asked) = with_engine(cx, false);
    go(cx, &h, storage::PAGE);
    let delete = ids::control(storage::PAGE, "delete-all");
    assert!(shows(cx, &h, &ids::part(&delete, "why")), "not available");
    h.view.update(cx, |view, cx| view.delete_all_data(cx));
    cx.run_until_parked();
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    // The disk is read from the system.
    assert!(shows(cx, &h, &ids::control(storage::PAGE, storage::FIRST)));

    let (h, asked) = with_engine(cx, true);
    go(cx, &h, storage::PAGE);
    assert!(!shows(cx, &h, &ids::part(&delete, "why")));
    // Through the typed dialog: Cancel asks nothing, Confirm asks once.
    for (event, times) in [(ConfirmEvent::Cancel, 0), (ConfirmEvent::Confirm, 1)] {
        let weak = h.view.downgrade();
        let typed = cx
            .update_window(h.window, |_, window, cx| delete_all::open(weak, window, cx))
            .unwrap();
        cx.run_until_parked();
        assert!(shows(cx, &h, &delete_all::id()));
        typed.update(cx, |_, cx| cx.emit(event));
        cx.run_until_parked();
        assert!(!shows(cx, &h, &delete_all::id()), "the dialog closes");
        assert_eq!(asked.load(Ordering::SeqCst), times);
    }
    assert!(shows(cx, &h, &ids::part(&delete, "failed")));
}

#[ui::test]
fn pages_that_wait_say_not_available_yet(cx: &mut TestAppContext) {
    let (h, _) = with_engine(cx, false);
    for (key, first) in [
        (memory::PAGE, memory::FIRST),
        (skills::PAGE, skills::FIRST),
        (backups::PAGE, "automatic"),
    ] {
        go(cx, &h, key);
        let row = ids::control(key, first);
        assert!(shows(cx, &h, &ids::part(&row, "why")), "{key}");
    }
    go(cx, &h, backups::PAGE);
    assert!(shows(cx, &h, &ids::control(backups::PAGE, backups::FIRST)));
}
