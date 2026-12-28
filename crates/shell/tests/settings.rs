// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings: every page opens by its key and draws in both themes, the
//! search finds every page, the pages that need the engine say when it is
//! not running, and the window's own settings are kept.

extern crate ui as gpui;

use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_app::{MemorySettings, SettingsStore};
use isonomic_client::Live;
use isonomic_proto::identity::KitStatus;
use serde_json::{json, Value};
use shell::logs::LogSource;
use shell::settings::engine::SettingsEngine;
use shell::settings::pages::account::KitRow;
use shell::settings::pages::first_id;
use shell::settings::{ids, nav, Settings, APP, KEY};
use tokio::sync::watch;
use ui::component::theme::{Theme, ThemeMode};
use ui::test::{TestQueryExt as _, TestWindowExt as _};
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, Role, SharedString,
    TestAppContext, WindowBounds, WindowOptions,
};

/// The engine, reachable or not as the test says.
struct Engine {
    live: watch::Receiver<Live>,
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
}

impl LogSource for Engine {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

struct Harness {
    window: AnyWindowHandle,
    view: Entity<Settings>,
}

fn open_with(
    cx: &mut TestAppContext,
    store: Arc<MemorySettings>,
    engine: Option<Arc<dyn SettingsEngine>>,
) -> Harness {
    open_drawing(cx, store, engine, true)
}

/// The window as people get it, without what this version leaves out.
fn open_shipped(cx: &mut TestAppContext) -> Harness {
    open_drawing(cx, Arc::new(MemorySettings::default()), None, false)
}

/// The window; `left_out` draws what this version leaves out too, as most
/// of these tests check those rows.
fn open_drawing(
    cx: &mut TestAppContext,
    store: Arc<MemorySettings>,
    engine: Option<Arc<dyn SettingsEngine>>,
    left_out: bool,
) -> Harness {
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
            cx.new(|cx| {
                let view = Settings::new(store, engine, cx);
                match left_out {
                    true => view.showing_left_out(),
                    false => view,
                }
            })
        })
        .expect("open test window")
    });
    cx.run_until_parked();
    let h = Harness { window, view };
    frame(cx, &h);
    h
}

fn open(cx: &mut TestAppContext) -> Harness {
    open_with(cx, Arc::new(MemorySettings::default()), None)
}

fn frame(cx: &mut TestAppContext, h: &Harness) {
    cx.update_window(h.window, |_, window, cx| window.render_frame(cx))
        .unwrap();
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

/// Open the page `key` and draw it; the key of the page then on show.
fn go(cx: &mut TestAppContext, h: &Harness, key: &str) -> &'static str {
    let opened = h.view.update(cx, |view, cx| view.open(key, cx));
    assert!(opened, "{key} is a page");
    frame(cx, h);
    frame(cx, h);
    h.view.read_with(cx, |view, cx| view.page(cx))
}

/// The id of something on the first section of `page` on its first tab.
fn first_section(page: &nav::Page) -> String {
    first_id(page)
}

#[ui::test]
fn settings_opens_on_general(cx: &mut TestAppContext) {
    let h = open(cx);
    assert_eq!(h.view.read_with(cx, |view, cx| view.page(cx)), "general");
    assert!(shows(cx, &h, &ids::page("general")));
    assert!(shows(cx, &h, &ids::control("general", "start-at-login")));
}

#[ui::test]
fn every_page_opens_by_its_key_in_both_themes(cx: &mut TestAppContext) {
    let h = open(cx);
    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        cx.update(|cx| Theme::change(mode, None, cx));
        for page in nav::pages() {
            assert_eq!(go(cx, &h, page.key), page.key);
            assert!(shows(cx, &h, &ids::page(page.key)));
            assert!(shows(cx, &h, &first_section(page)), "{}", page.key);
        }
    }
}

#[ui::test]
fn a_later_page_is_not_in_settings(cx: &mut TestAppContext) {
    let h = open(cx);
    for key in nav::LATER {
        assert!(!h.view.update(cx, |view, cx| view.open(key, cx)), "{key}");
    }
    assert_eq!(h.view.read_with(cx, |view, cx| view.page(cx)), "general");
}

/// Type `text` into the sidebar's search field.
fn search(cx: &mut TestAppContext, h: &Harness, text: &str) {
    cx.update_window(h.window, |_, window, cx| {
        let field = window
            .find_all_by_role(Role::TextInput)
            .into_iter()
            .next()
            .expect("the search field")
            .bounds();
        let wrapper = window.find("settings").bounds();
        window.click_at("settings", field.center() - wrapper.origin, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.simulate_input(h.window, text);
    cx.run_until_parked();
    frame(cx, h);
    frame(cx, h);
    let typed = cx
        .update_window(h.window, |_, window, _| {
            window.find_all_by_role(Role::TextInput)[0]
                .value()
                .map(str::to_string)
        })
        .unwrap();
    assert_eq!(typed.as_deref(), Some(text), "the search field takes it");
}

/// The pages the sidebar lists, by title.
fn listed(cx: &mut TestAppContext, h: &Harness) -> Vec<String> {
    cx.update_window(h.window, |_, window, _| {
        window
            .find_all_by_role(Role::TreeItem)
            .into_iter()
            .filter_map(|item| item.label().map(str::to_string))
            .collect()
    })
    .unwrap()
}

#[ui::test]
fn the_sidebar_lists_every_page_in_order(cx: &mut TestAppContext) {
    let h = open(cx);
    let titles: Vec<String> = nav::pages().map(|page| page.title.to_string()).collect();
    let shown: Vec<String> = listed(cx, &h)
        .into_iter()
        .filter(|label| titles.contains(label))
        .collect();
    assert_eq!(shown, titles);
}

#[ui::test]
fn the_search_finds_every_page(cx: &mut TestAppContext) {
    for page in nav::pages() {
        let h = open(cx);
        search(cx, &h, page.title);
        let found = listed(cx, &h);
        assert!(
            found.iter().any(|title| title == page.title),
            "searching {}: {found:?}",
            page.title
        );
        // A page that matches no more than its own title is the one shown.
        if found.len() == 1 {
            assert_eq!(h.view.read_with(cx, |view, cx| view.page(cx)), page.key);
        }
        go(cx, &h, page.key);
        assert!(shows(cx, &h, &first_section(page)), "{}", page.title);
    }
}

#[ui::test]
fn the_search_finds_a_section(cx: &mut TestAppContext) {
    let h = open(cx);
    search(cx, &h, "Snapshots");
    assert_eq!(h.view.read_with(cx, |view, cx| view.page(cx)), "backups");
    assert!(shows(cx, &h, "settings.backups.snapshots"));
}

#[ui::test]
fn pages_that_need_the_engine_say_it_is_not_running(cx: &mut TestAppContext) {
    let (tell, live) = watch::channel(Live::default());
    let engine: Arc<dyn SettingsEngine> = Arc::new(Engine { live });
    let h = open_with(cx, Arc::new(MemorySettings::default()), Some(engine));
    // General is the window's own: no banner.
    assert!(!shows(cx, &h, &ids::offline("general")));
    for page in nav::pages() {
        go(cx, &h, page.key);
        assert_eq!(
            shows(cx, &h, &ids::offline(page.key)),
            page.engine,
            "{}",
            page.key
        );
    }
    // Open Engine goes to the Engine page.
    go(cx, &h, "models");
    cx.update_window(h.window, |_, window, cx| {
        window.click("settings.models.offline.open-engine", cx)
    })
    .unwrap();
    frame(cx, &h);
    frame(cx, &h);
    assert_eq!(h.view.read_with(cx, |view, cx| view.page(cx)), "engine");
    // The banner goes when the engine is reached, without asking it.
    go(cx, &h, "account");
    assert!(shows(cx, &h, "settings.account.offline"));
    tell.send_replace(Live {
        connected: true,
        ..Live::default()
    });
    cx.run_until_parked();
    assert!(!shows(cx, &h, "settings.account.offline"));
}

#[ui::test]
fn the_window_s_settings_are_kept_whole(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    store.set(
        APP,
        KEY,
        json!({
            "general.confirm_quit": false,
            "general|confirm-quit|0": true,
            "later.of_a_newer_build": "kept",
        }),
    );
    let h = open_with(cx, Arc::clone(&store), None);
    let model = h.view.read_with(cx, |view, _| view.model().clone());
    assert!(model.read_with(cx, |m, _| m.loaded()));
    assert!(!model.read_with(cx, |m, _| m.flag("general.confirm_quit", true)));
    // A field nothing has set takes its default.
    assert!(model.read_with(cx, |m, _| m.flag("general.menu_bar", true)));
    assert_eq!(
        model.read_with(cx, |m, _| m.text("appearance.mode", "system").to_string()),
        "system"
    );

    model.update(cx, |m, cx| {
        m.set("general.confirm_quit", Value::Bool(true), cx)
    });
    // It shows at once, before it is written.
    assert!(model.read_with(cx, |m, _| m.flag("general.confirm_quit", false)));
    cx.run_until_parked();
    assert_eq!(
        store.get(APP, KEY),
        Some(json!({
            "general.confirm_quit": true,
            "later.of_a_newer_build": "kept",
        }))
    );

    model.update(cx, |m, cx| m.reset(&["general.confirm_quit"], cx));
    cx.run_until_parked();
    assert_eq!(
        store.get(APP, KEY),
        Some(json!({ "later.of_a_newer_build": "kept" }))
    );
}

#[ui::test]
fn a_change_made_before_the_kept_settings_arrive_wins(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    store.set(APP, KEY, json!({ "general.confirm_quit": false }));
    let (window, view) = cx.update(|cx| {
        ui::init(cx);
        let kept = Arc::clone(&store);
        ui::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| Settings::new(kept, None, cx).showing_left_out())
        })
        .expect("open test window")
    });
    let _ = window;
    let model = view.read_with(cx, |view, _| view.model().clone());
    model.update(cx, |m, cx| {
        m.set("general.confirm_quit", Value::Bool(true), cx)
    });
    cx.run_until_parked();
    assert!(model.read_with(cx, |m, _| m.flag("general.confirm_quit", false)));
    assert_eq!(
        store.get(APP, KEY),
        Some(json!({ "general.confirm_quit": true }))
    );
}

#[ui::test]
fn nothing_kept_is_lost_to_a_change_before_it_is_read(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    store.set(APP, KEY, json!({ "later.of_a_newer_build": 1 }));
    let view = cx.update(|cx| {
        ui::init(cx);
        let kept = Arc::clone(&store);
        ui::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| Settings::new(kept, None, cx).showing_left_out())
        })
        .expect("open test window")
        .1
    });
    let model = view.read_with(cx, |view, _| view.model().clone());
    model.update(cx, |m, cx| {
        m.set("general.menu_bar", Value::Bool(false), cx)
    });
    cx.run_until_parked();
    assert_eq!(
        store.get(APP, KEY),
        Some(json!({ "general.menu_bar": false, "later.of_a_newer_build": 1 }))
    );
}

#[ui::test]
fn a_reset_before_the_kept_settings_arrive_is_kept(cx: &mut TestAppContext) {
    let store = Arc::new(MemorySettings::default());
    store.set(
        APP,
        KEY,
        json!({ "general.confirm_quit": false, "later.of_a_newer_build": 1 }),
    );
    let view = cx.update(|cx| {
        ui::init(cx);
        let kept = Arc::clone(&store);
        ui::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| Settings::new(kept, None, cx).showing_left_out())
        })
        .expect("open test window")
        .1
    });
    let model = view.read_with(cx, |view, _| view.model().clone());
    model.update(cx, |m, cx| m.reset(&["general.confirm_quit"], cx));
    cx.run_until_parked();
    assert!(model.read_with(cx, |m, _| m.flag("general.confirm_quit", true)));
    assert_eq!(
        store.get(APP, KEY),
        Some(json!({ "later.of_a_newer_build": 1 }))
    );
}

#[ui::test]
fn the_kit_row_says_the_engine_is_not_running_and_asks_once_it_is(cx: &mut TestAppContext) {
    let (tell, live) = watch::channel(Live::default());
    let engine: Arc<dyn SettingsEngine> = Arc::new(Engine { live });
    let h = open_with(cx, Arc::new(MemorySettings::default()), Some(engine));
    h.view.update(cx, |view, cx| view.refresh(cx));
    cx.run_until_parked();
    let row = h.view.read_with(cx, |view, _| view.kit().cloned());
    assert_eq!(
        row,
        Some(KitRow::Failed("the engine is not running".into()))
    );
    assert_eq!(row.unwrap().status(), "Unknown");
    // Drawn without asking again, while the engine is still not running.
    go(cx, &h, "account");
    assert_eq!(
        h.view.read_with(cx, |view, _| view.kit().cloned()),
        Some(KitRow::Failed("the engine is not running".into()))
    );
    tell.send_replace(Live {
        connected: true,
        ..Live::default()
    });
    cx.run_until_parked();
    assert_eq!(
        h.view.read_with(cx, |view, _| view.kit().cloned()),
        Some(KitRow::Known(KitStatus::default()))
    );
}

#[ui::test]
fn the_menu_bar_row_is_offered_only_where_there_is_a_menu_bar_icon(cx: &mut TestAppContext) {
    let h = open(cx);
    assert!(shows(cx, &h, &ids::control("general", "start-at-login")));
    assert_eq!(
        shows(cx, &h, &ids::control("general", "menu-bar")),
        shell::menubar::SHOWN
    );
    assert_eq!(shell::menubar::SHOWN, cfg!(target_os = "macos"));
}

#[ui::test]
fn rows_for_a_later_version_are_left_out_of_the_window(cx: &mut TestAppContext) {
    let h = open_shipped(cx);
    assert!(shows(cx, &h, &ids::control("general", "files-folder")));
    // A row that waits on the engine stays, with its reason.
    assert!(shows(
        cx,
        &h,
        &format!("{}.why", ids::control("general", "open-on"))
    ));
    for later in ["apps-kept-loaded", "time-format", "first-day-of-week"] {
        let why = format!("{}.why", ids::control("general", later));
        assert!(!shows(cx, &h, &why), "{later}");
    }
}

#[gpui::test]
fn only_this_device_is_left_out_of_the_window(cx: &mut TestAppContext) {
    let link = ids::control("privacy", "summary.only-this-device");
    // Drawn where the window shows what this version leaves out...
    let h = open_with(cx, Arc::new(MemorySettings::default()), None);
    go(cx, &h, "privacy");
    assert!(shows(cx, &h, &link));
    // ...and not in the window people get, though the note stays.
    let h = open_shipped(cx);
    go(cx, &h, "privacy");
    assert!(!shows(cx, &h, &link));
    assert!(shows(cx, &h, &ids::control("privacy", "summary")));
}
