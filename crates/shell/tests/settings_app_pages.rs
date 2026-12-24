// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Apps section of Settings: a page for each app there is and can be
//! given something, that comes and goes with the app while Settings is
//! open. Chat and an invented app stand in for whichever apps there are.

extern crate ui as gpui;

use std::sync::Arc;

use isonomic_app::MemorySettings;
use isonomic_client::Live;
use shell::settings::app_pages::{key, AppPages, InstalledApp};
use shell::settings::engine::SettingsEngine;
use shell::settings::pages::app_page::{part_id, screen};
use shell::settings::{ids, nav, Settings};
use tokio::sync::watch;
use ui::base::test_support::texts;
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, SharedString,
    TestAppContext, WindowBounds, WindowOptions,
};

#[path = "support/settings_fake.rs"]
#[allow(dead_code, reason = "shared with the other Settings tests")]
mod fake;

const CHAT: &str = fake::APP;
const NOTES: &str = "com.example.notes";

struct Harness {
    window: AnyWindowHandle,
    view: Entity<Settings>,
    apps: Entity<AppPages>,
    _live: watch::Sender<Live>,
}

fn app(id: &str, name: &str, kits: &[&str]) -> InstalledApp {
    InstalledApp {
        id: id.into(),
        name: name.into(),
        version: "1.0.0".into(),
        icon: "document".into(),
        kits: kits.iter().map(|kit| (*kit).into()).collect(),
    }
}

fn open(cx: &mut TestAppContext, apps: Vec<InstalledApp>) -> Harness {
    open_sized(cx, apps, (1376., 2000.))
}

fn open_sized(
    cx: &mut TestAppContext,
    apps: Vec<InstalledApp>,
    (width, height): (f32, f32),
) -> Harness {
    let (kept, live) = fake::connected();
    let engine: Arc<dyn SettingsEngine> = Arc::new(fake::Fake {
        live,
        lists: fake::Lists::Filled,
    });
    let list = cx.update(|cx| cx.new(|_| AppPages::default()));
    list.update(cx, |list, cx| list.set(apps, cx));
    let followed = list.clone();
    let (window, view) = cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(width), px(height)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| {
                let store = Arc::new(MemorySettings::default());
                let mut view = Settings::new(store, Some(engine), cx);
                view.use_apps(followed, cx);
                view
            })
        })
        .expect("open test window")
    });
    cx.run_until_parked();
    Harness {
        window,
        view,
        apps: list,
        _live: kept,
    }
}

impl Harness {
    fn go(&self, cx: &mut TestAppContext, page: &str) {
        assert!(self.view.update(cx, |view, cx| view.open(page, cx)));
        cx.run_until_parked();
    }

    fn page(&self, cx: &mut TestAppContext) -> SharedString {
        self.view.read_with(cx, |view, cx| view.page_key(cx))
    }

    fn drawn(&self, cx: &mut TestAppContext, id: SharedString) -> bool {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            window.try_find(id).is_some()
        })
        .unwrap()
    }

    fn says(&self, cx: &mut TestAppContext, text: &str) -> bool {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            texts(window).iter().any(|said| said.text().contains(text))
        })
        .unwrap()
    }

    fn change(
        &self,
        cx: &mut TestAppContext,
        change: impl FnOnce(&mut AppPages, &mut ui::Context<AppPages>),
    ) {
        self.apps.update(cx, change);
        cx.run_until_parked();
    }
}

#[ui::test]
fn a_page_comes_and_goes_with_its_app(cx: &mut TestAppContext) {
    let h = open(cx, vec![]);
    assert!(!h.view.update(cx, |view, cx| view.open(&key(CHAT), cx)));
    h.change(cx, |apps, cx| {
        apps.add(app(CHAT, "Chat", &["files", "web"]), cx)
    });
    h.go(cx, &key(CHAT));
    assert_eq!(h.page(cx), "app/com.isonomic.chat");
    assert!(h.drawn(cx, ids::page(&screen(CHAT))));
    assert!(h.drawn(cx, part_id(CHAT, "folders")));

    // Taken away while it is on show: back to the first page.
    h.change(cx, |apps, cx| apps.remove(CHAT, cx));
    assert_eq!(h.page(cx), nav::FIRST);
    assert!(h.drawn(cx, ids::page(nav::FIRST)));
    assert!(!h.view.update(cx, |view, cx| view.open(&key(CHAT), cx)));
}

#[ui::test]
fn the_page_on_show_stays_when_the_apps_before_it_change(cx: &mut TestAppContext) {
    let (chat, notes) = (app(CHAT, "Chat", &["files"]), app(NOTES, "Notes", &["web"]));
    let h = open(cx, vec![chat.clone(), notes.clone()]);
    h.go(cx, &key(NOTES));
    h.change(cx, |apps, cx| apps.remove(CHAT, cx));
    assert_eq!(h.page(cx), key(NOTES));
    h.change(cx, |apps, cx| apps.set(vec![chat, notes], cx));
    assert_eq!(h.page(cx), key(NOTES));
    assert!(h.drawn(cx, part_id(NOTES, "approvals")));

    // Opened in the same step as the list changed: the page asked for wins.
    h.view.update(cx, |view, cx| {
        view.app_list()
            .clone()
            .update(cx, |apps, cx| apps.remove(NOTES, cx));
        assert!(view.open(&key(CHAT), cx));
    });
    cx.run_until_parked();
    assert_eq!(h.page(cx), key(CHAT));
}

#[ui::test]
fn a_page_shows_only_what_the_app_can_be_given(cx: &mut TestAppContext) {
    let h = open(cx, vec![app(NOTES, "Notes", &["files"])]);
    h.go(cx, &key(NOTES));
    assert!(h.drawn(cx, part_id(NOTES, "link-folder")));
    assert!(h.drawn(cx, part_id(NOTES, "approvals")));
    assert!(!h.says(cx, "Web access"));
    assert!(h.says(cx, "Only you can change this. Notes can\u{2019}t."));

    // A newer version of the app asks for the web.
    h.change(cx, |apps, cx| {
        apps.add(app(NOTES, "Notes", &["files", "web"]), cx)
    });
    assert_eq!(h.page(cx), key(NOTES));
    assert!(h.says(cx, "Web access"));

    // And one that asks for nothing has no page.
    h.change(cx, |apps, cx| apps.add(app(NOTES, "Notes", &[]), cx));
    assert_eq!(h.page(cx), nav::FIRST);
    assert!(!h.says(cx, "Notes"));
}

#[ui::test]
fn a_refusal_is_said_only_on_its_own_app_s_page(cx: &mut TestAppContext) {
    let both = vec![app(CHAT, "Chat", &["web"]), app(NOTES, "Notes", &["web"])];
    let h = open(cx, both);
    h.go(cx, &key(CHAT));
    // The fake engine takes no changes.
    h.view
        .update(cx, |view, cx| view.set_web(CHAT.into(), true, cx));
    cx.run_until_parked();
    assert!(h.drawn(cx, part_id(CHAT, "failed")));
    h.go(cx, &key(NOTES));
    assert!(!h.drawn(cx, part_id(NOTES, "failed")));

    // An answer that comes after its page was left.
    h.view.update(cx, |view, cx| {
        view.set_web(CHAT.into(), true, cx);
        assert!(!view.privacy_data().busy_of(CHAT).is_empty());
        assert!(view.privacy_data().busy_of(NOTES).is_empty());
    });
    cx.run_until_parked();
    assert!(!h.drawn(cx, part_id(NOTES, "failed")));
}

#[ui::test]
fn a_long_folder_line_leaves_unlink_in_the_smallest_window(cx: &mut TestAppContext) {
    let h = open_sized(cx, vec![app(CHAT, "Chat", &["files"])], (720., 600.));
    h.go(cx, &key(CHAT));
    let right = cx
        .update_window(h.window, |_, window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let unlink = window.try_find(part_id(CHAT, "folders.f1.unlink"));
            unlink.expect("Unlink is drawn").bounds().right()
        })
        .unwrap();
    assert!(right <= px(720.), "{right:?}");
}

#[ui::test]
fn a_thousand_apps_are_listed_and_opened(cx: &mut TestAppContext) {
    let many = (0..1000).map(|n| {
        let id = format!("com.example.app-{n}");
        app(&id, &format!("App {n}"), &["files", "web"])
    });
    let h = open(cx, many.collect());
    h.go(cx, "app/com.example.app-999");
    let started = std::time::Instant::now();
    assert!(h.drawn(cx, part_id("com.example.app-999", "folders")));
    eprintln!("two frames took {:?}", started.elapsed());
}
