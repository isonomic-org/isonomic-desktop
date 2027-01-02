// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Saving the window's own settings: a change that does not reach the disk
//! puts back what was last saved, shows why over every page until the next
//! change, and brings back the saved look, unless a newer change has
//! overtaken the failure; Reset all settings keeps the person's own data.

extern crate ui as gpui;

use std::sync::Arc;

use isonomic_app::{MemorySettings, SettingsStore};
use serde_json::{json, Value};
use shell::settings::account_sign_in::{DISPLAY_NAME, PICTURE};
use shell::settings::model::{self, SaveFailed};
use shell::settings::pages::{appearance, general};
use shell::settings::{ids, Settings, APP, KEY};
use ui::component::theme::{ActiveTheme as _, ThemeMode};
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, SharedString,
    TestAppContext, WindowBounds, WindowOptions,
};

struct Harness {
    window: AnyWindowHandle,
    view: Entity<Settings>,
}

fn open(cx: &mut TestAppContext, store: Arc<MemorySettings>) -> Harness {
    let (window, view) = cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(1376.), px(968.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| Settings::new(store, None, cx))
        })
        .expect("open test window")
    });
    cx.run_until_parked();
    Harness { window, view }
}

/// Draw a frame and say whether the element called `id` is on it.
fn shows(cx: &mut TestAppContext, h: &Harness, id: &str) -> bool {
    let id = SharedString::from(id.to_string());
    cx.update_window(h.window, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id).is_some_and(|found| found.visible())
    })
    .unwrap()
}

#[ui::test]
fn a_failed_save_puts_back_what_was_saved_and_says_why(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    let saved = json!({ general::CONFIRM_QUIT: false, appearance::MODE: "light" });
    store.set(APP, KEY, saved.clone());
    let h = open(cx, Arc::clone(&store));
    let model = h.view.read_with(cx, |view, _| view.model().clone());
    assert!(!shows(cx, &h, ids::SAVE_FAILED));

    model.update(cx, |m, cx| {
        m.set(general::CONFIRM_QUIT, Value::Bool(true), cx);
        m.set(appearance::MODE, json!("dark"), cx);
    });
    cx.update(|cx| appearance::apply(&model, cx));
    cx.run_until_parked();
    cx.update(|cx| assert_eq!(cx.theme().mode, ThemeMode::Dark));

    // The store could not write it: it holds what was saved before.
    store.set(APP, KEY, saved.clone());
    model.update(cx, |m, cx| {
        m.write_failed(Some(saved.clone()), "No space left on device".into(), cx)
    });
    cx.run_until_parked();
    assert!(!model.read_with(cx, |m, _| m.flag(general::CONFIRM_QUIT, true)));
    assert_eq!(
        model.read_with(cx, |m, _| m.save_failed().map(str::to_string)),
        Some("No space left on device".to_string())
    );
    cx.update(|cx| assert_eq!(cx.theme().mode, ThemeMode::Light));
    assert!(shows(cx, &h, ids::SAVE_FAILED));
    // Nothing more is written for the failure itself.
    assert_eq!(store.get(APP, KEY), Some(saved));

    // The next change is tried again, and the reason goes.
    model.update(cx, |m, cx| {
        m.set(general::CONFIRM_QUIT, Value::Bool(true), cx)
    });
    cx.run_until_parked();
    assert!(model.read_with(cx, |m, _| m.save_failed().is_none()));
    assert!(!shows(cx, &h, ids::SAVE_FAILED));
    assert_eq!(
        store
            .get(APP, KEY)
            .and_then(|kept| kept.get(general::CONFIRM_QUIT).cloned()),
        Some(Value::Bool(true))
    );
}

#[ui::test]
fn a_failed_first_save_leaves_every_default(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    let h = open(cx, Arc::clone(&store));
    let model = h.view.read_with(cx, |view, _| view.model().clone());
    model.update(cx, |m, cx| {
        m.set(general::CONFIRM_QUIT, Value::Bool(false), cx)
    });
    model.update(cx, |m, cx| {
        m.write_failed(None, "Permission denied".into(), cx)
    });
    assert!(model.read_with(cx, |m, _| m.value(general::CONFIRM_QUIT).is_none()));
    assert!(shows(cx, &h, ids::SAVE_FAILED));
}

#[ui::test]
fn reset_all_keeps_the_display_name_and_picture(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    store.set(
        APP,
        KEY,
        json!({
            DISPLAY_NAME: "Sam",
            PICTURE: "/pictures/sam.png",
            general::CONFIRM_QUIT: false,
        }),
    );
    let h = open(cx, Arc::clone(&store));
    let model = h.view.read_with(cx, |view, _| view.model().clone());
    model.update(cx, |m, cx| m.reset_all(cx));
    cx.run_until_parked();
    assert_eq!(
        store.get(APP, KEY),
        Some(json!({ DISPLAY_NAME: "Sam", PICTURE: "/pictures/sam.png" }))
    );
}

fn failure(restored: Value, current: bool) -> SaveFailed {
    SaveFailed {
        restored: Some(restored),
        reason: "Read-only file system".into(),
        still_current: Box::new(move || current),
    }
}

#[ui::test]
fn a_failure_shows_unless_a_newer_change_overtook_it(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    let h = open(cx, Arc::clone(&store));
    let model = h.view.read_with(cx, |view, _| view.model().clone());
    let (tell, failures) = futures::channel::mpsc::unbounded();
    cx.update(|cx| model::follow_failures(model.clone(), failures, cx));
    model.update(cx, |m, cx| {
        m.set(general::CONFIRM_QUIT, Value::Bool(true), cx)
    });
    cx.run_until_parked();

    // A newer change has reached the store since: the failure is old.
    let old = json!({ general::CONFIRM_QUIT: false });
    tell.unbounded_send(failure(old.clone(), false)).unwrap();
    cx.run_until_parked();
    assert!(model.read_with(cx, |m, _| m.save_failed().is_none()));
    assert!(model.read_with(cx, |m, _| m.flag(general::CONFIRM_QUIT, false)));

    // Nothing newer: the saved values come back and the reason shows.
    tell.unbounded_send(failure(old, true)).unwrap();
    cx.run_until_parked();
    assert!(!model.read_with(cx, |m, _| m.flag(general::CONFIRM_QUIT, true)));
    assert!(shows(cx, &h, ids::SAVE_FAILED));
}

#[ui::test]
fn only_a_failed_folder_choice_can_be_retried(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    let old = tempfile::tempdir().unwrap();
    let next = tempfile::tempdir().unwrap();
    let saved = json!({ general::FILES_FOLDER: old.path(), general::CONFIRM_QUIT: false });
    store.set(APP, KEY, saved.clone());
    let h = open(cx, store.clone());
    assert!(h.view.update(cx, |view, cx| view.open(general::PAGE, cx)));
    let model = h.view.read_with(cx, |view, _| view.model().clone());
    let (tell, failures) = futures::channel::mpsc::unbounded();
    cx.update(|cx| model::follow_failures(model.clone(), failures, cx));
    let button = |name: &str| ids::part(&ids::control(general::PAGE, "files-folder"), name);
    let retry = button("retry");
    let change = button("change");
    let choose = |cx: &mut TestAppContext| {
        h.view.update(cx, |view, cx| view.choose_files_folder(cx));
        cx.simulate_path_prompt_response(|asked| {
            assert!(asked.directories && !asked.files && !asked.multiple);
            Some(vec![next.path().to_path_buf()])
        });
        cx.run_until_parked();
    };
    let restore = |cx: &mut TestAppContext| {
        store.set(APP, KEY, saved.clone());
        tell.unbounded_send(failure(saved.clone(), true)).unwrap();
        cx.run_until_parked();
    };
    // A failure on a switch must never arm a folder retry.
    model.update(cx, |m, cx| m.set(general::CONFIRM_QUIT, json!(true), cx));
    cx.run_until_parked();
    restore(cx);
    assert!(shows(cx, &h, &change));
    assert!(!shows(cx, &h, &retry));

    // Only the folder should be retried, not another lost preference.
    model.update(cx, |m, cx| m.set(general::CONFIRM_QUIT, json!(true), cx));
    choose(cx);
    restore(cx);
    assert!(shows(cx, &h, &retry));
    assert!(!shows(cx, &h, &change));
    assert!(model.read_with(cx, |m, _| m.value(general::FILES_FOLDER)
        == Some(&json!(old.path()))));
    assert_eq!(store.get(APP, KEY), Some(saved.clone()));
    cx.update_window(h.window, |_, window, cx| window.click(retry.clone(), cx))
        .unwrap();
    cx.run_until_parked();
    assert!(shows(cx, &h, &change));
    assert!(!shows(cx, &h, &retry));
    assert!(model.read_with(cx, |m, _| m.save_failed().is_none()));
    assert_eq!(
        store.get(APP, KEY),
        Some(json!({
            general::FILES_FOLDER: next.path(),
            general::CONFIRM_QUIT: false,
        }))
    );

    // Another failure makes Retry available again. A later reset removes it.
    restore(cx);
    assert!(shows(cx, &h, &retry));
    model.update(cx, |m, cx| m.reset_all(cx));
    cx.run_until_parked();
    assert!(shows(cx, &h, &change));
    assert!(!shows(cx, &h, &retry));
    choose(cx);
    tell.unbounded_send(failure(saved, false)).unwrap();
    cx.run_until_parked();
    assert!(!shows(cx, &h, &retry));
    assert!(model.read_with(cx, |m, _| m.value(general::FILES_FOLDER)
        == Some(&json!(next.path()))));
}
