// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! General, Appearance and About: their values survive a restart, the look
//! applies at once and again when the kept settings are read, Reset puts it
//! back, the login item follows the system, and About says where updates
//! stand. Also what the window's settings model must never do: lose the
//! last change, or write when nothing changed.

extern crate ui as gpui;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use isonomic_app::{MemorySettings, SettingsStore};
use serde_json::{json, Value};
use shell::menubar::LoginToggle;
use shell::settings::pages::about::{self, AboutInputs};
use shell::settings::pages::{appearance, general};
use shell::settings::{ids, Settings, APP, KEY};
use shell::updates::{UpdateStage, UpdateStatus};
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

fn open(cx: &mut TestAppContext, store: Arc<dyn SettingsStore>) -> Harness {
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
            cx.new(|cx| Settings::new(store, None, cx).showing_left_out())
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
        window.try_find(id).is_some_and(|found| found.visible())
    })
    .unwrap()
}

fn go(cx: &mut TestAppContext, h: &Harness, key: &str) {
    assert!(h.view.update(cx, |view, cx| view.open(key, cx)));
    cx.run_until_parked();
}

/// A store that counts its writes.
#[derive(Default)]
struct Counted {
    inner: MemorySettings,
    writes: AtomicUsize,
}

impl SettingsStore for Counted {
    fn get(&self, app: &str, key: &str) -> Option<Value> {
        self.inner.get(app, key)
    }
    fn set(&self, app: &str, key: &str, value: Value) {
        self.writes.fetch_add(1, Ordering::SeqCst);
        self.inner.set(app, key, value)
    }
    fn remove(&self, app: &str, key: &str) {
        self.inner.remove(app, key)
    }
}

#[ui::test]
fn general_values_survive_a_restart(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    let h = open(cx, store.clone());
    let model = h.view.read_with(cx, |view, _| view.model().clone());
    model.update(cx, |m, cx| {
        m.set(general::CONFIRM_QUIT, Value::Bool(true), cx);
        m.set(general::KEEP_RUNNING, Value::Bool(false), cx);
    });
    cx.run_until_parked();

    // A new window on the same store: what the last one kept.
    let again = open(cx, store);
    let model = again.view.read_with(cx, |view, _| view.model().clone());
    model.read_with(cx, |m, _| {
        assert!(m.flag(general::CONFIRM_QUIT, false));
        assert!(!m.flag(general::KEEP_RUNNING, true));
        assert!(m.flag(general::MENU_BAR, general::MENU_BAR_DEFAULT));
    });
    go(cx, &again, general::PAGE);
    // No login item in a copy that is not installed: it says so.
    assert!(shows(
        cx,
        &again,
        &ids::control(general::PAGE, general::FIRST)
    ));
}

#[ui::test]
fn the_look_applies_at_once_and_when_it_is_read(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    let h = open(cx, store.clone());
    let base = cx.update(|cx| cx.theme().font_size);
    let model = h.view.read_with(cx, |view, _| view.model().clone());
    go(cx, &h, appearance::PAGE);
    assert!(shows(
        cx,
        &h,
        &ids::control(appearance::PAGE, appearance::MODE_SWITCHER)
    ));

    model.update(cx, |m, cx| {
        m.set(appearance::MODE, json!("dark"), cx);
        m.set(appearance::TEXT_SIZE, json!("larger"), cx);
        m.set(appearance::REDUCE_MOTION, json!(true), cx);
    });
    cx.update(|cx| appearance::apply(&model, cx));
    cx.update(|cx| {
        assert_eq!(cx.theme().mode, ThemeMode::Dark);
        assert!(cx.theme().font_size > base);
        assert!(cx.reduce_motion());
    });
    cx.run_until_parked();

    // Back to light by hand, then a new Settings reads the kept look and
    // applies it.
    cx.update(|cx| ui::appearance::apply(ui::appearance::Appearance::default(), cx));
    let _again = open(cx, store.clone());
    cx.update(|cx| {
        assert_eq!(cx.theme().mode, ThemeMode::Dark);
        assert!(cx.theme().font_size > base);
    });

    // Reset puts every choice back and applies the defaults.
    cx.update(|cx| appearance::reset_now(&model, cx));
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(cx.theme().font_size, base);
        // With no system reading the default is to allow motion.
        assert!(!cx.reduce_motion());
        assert_eq!(
            ui::appearance::applied(cx).motion,
            ui::appearance::Motion::System
        );
    });
    let kept = store.get(APP, KEY).unwrap_or(json!({}));
    for field in appearance::FIELDS {
        assert!(kept.get(field).is_none(), "{field} is cleared");
    }
}

/// A login item the test turns on and off.
struct Login {
    on: AtomicBool,
    refuse: Mutex<Option<String>>,
}

impl LoginToggle for Login {
    fn enabled(&self) -> bool {
        self.on.load(Ordering::SeqCst)
    }
    fn set_enabled(&self, on: bool) -> Result<(), String> {
        if let Some(why) = self.refuse.lock().unwrap().clone() {
            return Err(why);
        }
        self.on.store(on, Ordering::SeqCst);
        Ok(())
    }
}

#[ui::test]
fn start_at_login_follows_the_system(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    let h = open(cx, store.clone());
    let login = Arc::new(Login {
        on: AtomicBool::new(true),
        refuse: Mutex::new(None),
    });
    let toggle: Arc<dyn LoginToggle> = login.clone();
    h.view.update(cx, |view, cx| view.use_login(toggle, cx));
    cx.run_until_parked();
    let row =
        |cx: &mut TestAppContext| h.view.read_with(cx, |v, _| v.login_row().cloned().unwrap());
    assert_eq!(row(cx).on, Some(true));

    h.view.update(cx, |view, cx| view.set_login(false, cx));
    cx.run_until_parked();
    assert_eq!(row(cx).on, Some(false));
    assert!(!login.enabled());
    assert_eq!(
        store
            .get(APP, KEY)
            .and_then(|v| v.get(general::START_AT_LOGIN).cloned()),
        Some(json!(false))
    );

    // Refused: the switch shows what the system still says, and why.
    *login.refuse.lock().unwrap() = Some("not allowed".into());
    h.view.update(cx, |view, cx| view.set_login(true, cx));
    cx.run_until_parked();
    let refused = row(cx);
    assert_eq!(refused.on, Some(false));
    assert_eq!(refused.error.as_deref(), Some("not allowed"));
    assert!(!refused.busy);
}

#[ui::test]
fn about_says_where_updates_stand(cx: &mut TestAppContext) {
    let h = open(cx, Arc::new(MemorySettings::default()));
    go(cx, &h, about::PAGE);
    assert!(shows(cx, &h, &ids::control(about::PAGE, about::FIRST)));
    assert!(shows(
        cx,
        &h,
        &ids::control(about::PAGE, about::UPDATE_STATUS)
    ));
    let (word, _, line) = about::update_word(&AboutInputs::default());
    assert_eq!((word, line.as_str()), ("Not set up", about::NOT_SET_UP));
    assert!(!shows(cx, &h, &relaunch()));

    let relaunched = Arc::new(AtomicBool::new(false));
    let flag = relaunched.clone();
    let ready = AboutInputs {
        updates_on: true,
        status: UpdateStatus {
            stage: UpdateStage::Ready,
            version: "0.9.1 (231)".into(),
            ..UpdateStatus::default()
        },
        relaunch: Some(about::relaunch_action(move |_| {
            flag.store(true, Ordering::SeqCst)
        })),
        acknowledgements: None,
        report: None,
    };
    h.view.update(cx, |view, cx| view.set_about(ready, cx));
    assert!(shows(cx, &h, &relaunch()));
    cx.update_window(h.window, |_, window, cx| window.click(relaunch(), cx))
        .unwrap();
    cx.run_until_parked();
    assert!(relaunched.load(Ordering::SeqCst));

    // A sub-page opens in place, with Back.
    h.view.update(cx, |view, cx| {
        view.selection()
            .update(cx, |s, cx| s.open_sub_page(about::SUB_PAGES[1].0, cx))
    });
    cx.run_until_parked();
    assert!(shows(cx, &h, &about::sub_page_id("about/terms")));
}

/// A later release whose download broke off is not "Up to date".
#[test]
fn about_names_a_release_whose_download_broke_off() {
    let missed = AboutInputs {
        updates_on: true,
        status: UpdateStatus {
            missed: "0.9.1 (231)".into(),
            ..UpdateStatus::default()
        },
        relaunch: None,
        acknowledgements: None,
        report: None,
    };
    let (word, _, line) = about::update_word(&missed);
    assert_eq!(word, "Available");
    assert!(
        line.starts_with("Version 0.9.1 (231) is available"),
        "{line}"
    );
}

#[ui::test]
fn waiting_for_writes_never_loses_the_last_change(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    let h = open(cx, store.clone());
    let model = h.view.read_with(cx, |view, _| view.model().clone());
    model.update(cx, |m, cx| m.set(general::CONFIRM_QUIT, json!(true), cx));
    // Waiting on the writes so far leaves them in order with the next.
    let first = model.read_with(cx, |m, _| m.flushed());
    model.update(cx, |m, cx| m.set(general::CONFIRM_QUIT, json!(false), cx));
    let last = model.read_with(cx, |m, _| m.flushed());
    cx.update(|cx| {
        cx.spawn(async move |_| {
            first.await;
            last.await;
        })
        .detach()
    });
    cx.run_until_parked();
    assert_eq!(
        store.get(APP, KEY),
        Some(json!({ general::CONFIRM_QUIT: false }))
    );
}

#[ui::test]
fn a_reset_before_loading_that_changes_nothing_writes_nothing(cx: &mut TestAppContext) {
    let store = Arc::new(Counted::default());
    store
        .inner
        .set(APP, KEY, json!({ "later.of_a_newer_build": 1 }));
    let view = cx.update(|cx| {
        ui::init(cx);
        let kept: Arc<dyn SettingsStore> = store.clone();
        ui::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| Settings::new(kept, None, cx).showing_left_out())
        })
        .expect("open test window")
        .1
    });
    let model = view.read_with(cx, |view, _| view.model().clone());
    model.update(cx, |m, cx| m.reset(&[general::CONFIRM_QUIT], cx));
    cx.run_until_parked();
    assert_eq!(store.writes.load(Ordering::SeqCst), 0);
    assert_eq!(
        store.get(APP, KEY),
        Some(json!({ "later.of_a_newer_build": 1 }))
    );
}

fn relaunch() -> SharedString {
    ids::control(about::PAGE, about::RELAUNCH)
}
