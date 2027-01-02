// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Compute, this device only: the device's rows from the engine's profile
//! and catalogue, the figures that wait on the engine said as such, a model
//! picked into the inspector, Add a device going to Devices & sync, and the
//! view the person chose kept across a restart, List first when motion is
//! reduced. Fake engines, with private temporary files for failed saves.

extern crate ui as gpui;

#[allow(dead_code)]
#[path = "support/settings_fake.rs"]
mod fake;

use std::sync::Arc;
use std::time::Duration;

use engine_link::settings::{FileSettings, APPS_DIR};
use isonomic_app::{MemorySettings, SettingsStore};
use serde_json::{json, Value};
use shell::settings::engine::SettingsEngine;
use shell::settings::model::{self, SaveFailed, APP, KEY};
use shell::settings::nav;
use shell::settings::pages::compute::{self, PAGE};
use shell::settings::{ids, Settings};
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
            cx.new(|cx| Settings::new(store, engine, cx).showing_left_out())
        })
        .expect("open test window")
    });
    cx.run_until_parked();
    Harness { window, view }
}

fn filled() -> Arc<dyn SettingsEngine> {
    let (_kept, live) = fake::connected();
    // The sender is dropped: the engine stays as first said.
    Arc::new(fake::Fake {
        live,
        lists: fake::Lists::Filled,
    })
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

fn click(cx: &mut TestAppContext, h: &Harness, id: &str) {
    let id = SharedString::from(id.to_string());
    cx.update_window(h.window, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

fn go(cx: &mut TestAppContext, h: &Harness) {
    assert!(h.view.update(cx, |view, cx| view.open(PAGE, cx)));
    cx.run_until_parked();
}

fn tab(cx: &mut TestAppContext, h: &Harness) -> usize {
    let ix = nav::index(PAGE).expect("compute");
    h.view
        .read_with(cx, |view, cx| view.selection().read(cx).tab_ix(ix))
}

fn choose_tab(cx: &mut TestAppContext, h: &Harness, tab: usize) {
    let ix = nav::index(PAGE).expect("compute");
    let selection = h.view.read_with(cx, |view, _| view.selection().clone());
    selection.update(cx, |selection, cx| selection.select_tab(ix, tab, cx));
    cx.run_until_parked();
}

fn id(name: &str) -> String {
    ids::control(PAGE, name).to_string()
}

#[ui::test]
fn hardware_shows_this_device_and_says_what_waits(cx: &mut TestAppContext) {
    let h = open(cx, Arc::new(MemorySettings::default()), Some(filled()));
    go(cx, &h);
    assert_eq!(tab(cx, &h), 0);
    for shown in [
        "this-device",
        "this-device.badge",
        "memory",
        "disk",
        "chip.small",
    ] {
        assert!(shows(cx, &h, &id(shown)), "{shown}");
    }
    // A model that is not installed does not run here.
    assert!(!shows(cx, &h, &id("chip.large")));
    // Figures with no source are said to wait, never drawn as bars.
    for waiting in ["meters", "gpu", "sandboxes", "inspector.switch-model"] {
        assert!(shows(cx, &h, &format!("{}.why", id(waiting))), "{waiting}");
    }
    // This device is in the inspector until a model is picked.
    assert!(shows(cx, &h, &id("inspector.devices")));
    click(cx, &h, &id("chip.small"));
    assert_eq!(
        h.view
            .read_with(cx, |view, _| view.compute().selected.clone()),
        Some("small".to_string())
    );
    assert!(shows(cx, &h, &id("inspector.context")));
    assert!(!shows(cx, &h, &id("inspector.devices")));
    click(cx, &h, &id("this-device"));
    assert!(shows(cx, &h, &id("inspector.devices")));
}

#[ui::test]
fn flow_is_empty_and_list_says_the_same_as_text(cx: &mut TestAppContext) {
    let h = open(cx, Arc::new(MemorySettings::default()), Some(filled()));
    go(cx, &h);
    choose_tab(cx, &h, 1);
    assert!(shows(cx, &h, &id("flow")));
    assert!(!shows(cx, &h, &id("chip.small")));
    choose_tab(cx, &h, compute::LIST);
    for shown in [
        "list.device",
        "list.memory",
        "list.models",
        "list.model.small",
    ] {
        assert!(shows(cx, &h, &id(shown)), "{shown}");
    }
    for later in ["keep-free", "share-models", "battery", "host-sandboxes"] {
        assert!(shows(cx, &h, &format!("{}.why", id(later))), "{later}");
    }
}

#[ui::test]
fn add_a_device_opens_devices_and_sync(cx: &mut TestAppContext) {
    let h = open(cx, Arc::new(MemorySettings::default()), None);
    go(cx, &h);
    // Without the engine the rows say so; Add a device still works.
    assert!(shows(cx, &h, &format!("{}.why", id("running-here"))));
    click(cx, &h, &id("add-device"));
    assert_eq!(h.view.read_with(cx, |view, cx| view.page(cx)), "devices");
}

#[ui::test]
fn add_a_device_loads_what_devices_and_sync_shows(cx: &mut TestAppContext) {
    let h = open(cx, Arc::new(MemorySettings::default()), Some(filled()));
    go(cx, &h);
    click(cx, &h, &id("add-device"));
    assert_eq!(h.view.read_with(cx, |view, cx| view.page(cx)), "devices");
    // Devices & sync asked the engine for this computer's kind.
    assert!(h
        .view
        .read_with(cx, |view, _| view.account().profile.ready().is_some()));
}

#[ui::test]
fn the_chosen_view_is_kept(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    let h = open(cx, store.clone(), None);
    go(cx, &h);
    choose_tab(cx, &h, 1);
    assert_eq!(
        store
            .get(APP, KEY)
            .and_then(|kept| kept[compute::VIEW].as_str().map(String::from)),
        Some("flow".to_string())
    );
    let again = open(cx, store, None);
    go(cx, &again);
    assert_eq!(tab(cx, &again), 1);
}

#[ui::test]
fn list_comes_first_when_motion_is_reduced(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    store.set(APP, KEY, json!({ "appearance.reduce_motion": true }));
    let h = open(cx, store.clone(), None);
    go(cx, &h);
    assert_eq!(tab(cx, &h), compute::LIST);
    // Nothing was chosen, so nothing is kept.
    assert_eq!(
        store.get(APP, KEY),
        Some(json!({ "appearance.reduce_motion": true }))
    );
}

// Forward to the same file store as the desktop window.
struct File(FileSettings);

impl SettingsStore for File {
    fn get(&self, app: &str, key: &str) -> Option<Value> {
        self.0.get(app, key)
    }

    fn set(&self, app: &str, key: &str, value: Value) {
        self.0.set(app, key, value);
    }

    fn remove(&self, app: &str, key: &str) {
        self.0.remove(app, key);
    }
}

fn refuse_tab(cx: &mut TestAppContext, mut saved: Value, expected: usize, row: &str) {
    let root = tempfile::tempdir().unwrap();
    let reopen = || Arc::new(File(FileSettings::open(root.path()).unwrap()));
    let file = reopen();
    let mut failures = file.0.failures(APP, KEY).unwrap();
    let wait = Duration::from_secs(5);
    file.set(APP, KEY, saved.clone());
    assert!(file.0.wait_written(wait));
    let h = open(cx, file.clone(), None);
    go(cx, &h);
    assert_eq!(tab(cx, &h), expected);

    // Block only the temporary file. The saved file stays readable.
    let obstacle = root.path().join(APPS_DIR).join(format!(".{APP}.json.tmp"));
    std::fs::create_dir(&obstacle).unwrap();
    choose_tab(cx, &h, 0);
    assert!(file.0.wait_written(wait));
    std::fs::remove_dir(&obstacle).unwrap();
    let failed = failures.try_recv().expect("one refused save");
    assert_eq!(failed.app, APP);
    let writes = failed.changes;
    let seen = file.clone();
    let failure = SaveFailed {
        restored: failed.restored.get(KEY).cloned(),
        reason: failed.reason,
        still_current: Box::new(move || seen.0.changes(APP, KEY) == writes),
    };
    // Hand the real write error to the UI on the test executor's thread.
    let model = h.view.read_with(cx, |view, _| view.model().clone());
    cx.update(|cx| model::follow_failures(model, futures::stream::iter([failure]), cx));
    cx.run_until_parked();
    assert!(shows(cx, &h, ids::SAVE_FAILED));
    assert_eq!(tab(cx, &h), expected);
    assert!(shows(cx, &h, &id(row)));
    assert_eq!(file.0.changes(APP, KEY), writes);
    assert_eq!(reopen().get(APP, KEY), Some(saved.clone()));

    // Only a fresh choice may replace the saved tab.
    choose_tab(cx, &h, 0);
    assert!(file.0.wait_written(wait));
    assert!(!shows(cx, &h, ids::SAVE_FAILED));
    assert_eq!(file.0.changes(APP, KEY), writes + 1);
    saved[compute::VIEW] = json!("hardware");
    let again = reopen();
    assert_eq!(again.get(APP, KEY), Some(saved));
    let restarted = open(cx, again, None);
    go(cx, &restarted);
    assert_eq!(tab(cx, &restarted), 0);
}

#[ui::test]
fn a_failed_save_restores_the_compute_tab_until_retry(cx: &mut TestAppContext) {
    refuse_tab(cx, json!({ compute::VIEW: "flow" }), 1, "flow");
}

#[ui::test]
fn a_failed_first_pick_restores_the_reduced_motion_default(cx: &mut TestAppContext) {
    refuse_tab(
        cx,
        json!({ "appearance.reduce_motion": true }),
        compute::LIST,
        "list.device",
    );
}
