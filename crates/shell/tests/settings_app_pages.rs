// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Apps section of Settings: a page for each app there is and can be
//! given something, that comes and goes with the app while Settings is
//! open. Chat and an invented app stand in for whichever apps there are.

extern crate ui as gpui;

use std::sync::Arc;
use std::time::{Duration, Instant};

use isonomic_app::MemorySettings;
use isonomic_client::Live;
use shell::settings::app_pages::{key, AppPages, InstalledApp};
use shell::settings::engine::SettingsEngine;
use shell::settings::pages::app_page::{part_id, screen};
use shell::settings::{ids, nav, Settings};
use tokio::sync::watch;
use ui::base::test_support::texts;
use ui::test::{TestQueryExt as _, TestWindowExt as _};
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, Role, SharedString,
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
        own_page: None,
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

    fn click_search(&self, cx: &mut TestAppContext) {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            let field = window.find_all_by_role(Role::TextInput)[0].bounds();
            let around = window.find(ids::AREA).bounds();
            window.click_at(ids::AREA, field.center() - around.origin, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    /// How long the quickest of a few frames took.
    fn frame(&self, cx: &mut TestAppContext) -> Duration {
        let one = |cx: &mut TestAppContext| {
            let started = Instant::now();
            cx.update_window(self.window, |_, window, cx| window.render_frame(cx))
                .unwrap();
            started.elapsed()
        };
        (0..5).map(|_| one(cx)).min().expect("a frame")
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
fn what_a_gone_app_held_is_forgotten(cx: &mut TestAppContext) {
    let both = vec![app(CHAT, "Chat", &["web"]), app(NOTES, "Notes", &["web"])];
    let h = open(cx, both);
    h.go(cx, "privacy");
    let count = |cx: &mut TestAppContext| {
        h.view
            .read_with(cx, |view, _| view.privacy_data().remembered().len())
    };
    assert_eq!(count(cx), 2);
    h.change(cx, |apps, cx| apps.remove(NOTES, cx));
    assert_eq!(count(cx), 1);
    // An answer that comes once its app has gone.
    h.view.update(cx, |view, cx| {
        view.read_held(CHAT.into(), cx);
        view.set_apps(vec![], cx);
    });
    cx.run_until_parked();
    assert_eq!(count(cx), 0);
    // And a change that ends then.
    h.view
        .update(cx, |view, cx| view.set_web(CHAT.into(), true, cx));
    cx.run_until_parked();
    assert_eq!(count(cx), 0);
}

#[ui::test]
fn the_sidebar_s_search_finds_a_page_not_read_yet_and_reads_it(cx: &mut TestAppContext) {
    let h = open(cx, vec![app(CHAT, "Chat", &["files", "web"])]);
    h.click_search(cx);
    cx.simulate_input(h.window, "linked folders");
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update_window(h.window, |_, window, cx| window.render_frame(cx))
            .unwrap();
    }
    cx.run_until_parked();
    assert_eq!(h.page(cx), key(CHAT));
    assert!(h.drawn(cx, part_id(CHAT, "folders")));
}

#[ui::test]
fn a_thousand_apps_are_listed_opened_and_searched(cx: &mut TestAppContext) {
    let many = |n: usize| {
        let app = |n| {
            let (id, name) = (format!("com.example.app-{n}"), format!("App {n}"));
            app(&id, &name, &["files", "web"])
        };
        (0..n).map(app).collect::<Vec<_>>()
    };
    let mut took = Vec::new();
    for n in [2, 1000] {
        let h = open(cx, many(n));
        let last = format!("com.example.app-{}", n - 1);
        let general = h.frame(cx);
        h.go(cx, &key(&last));
        assert!(h.drawn(cx, part_id(&last, "folders")));
        h.click_search(cx);
        cx.simulate_input(h.window, &format!("app {}", n - 1));
        let searching = h.frame(cx);
        assert_eq!(h.page(cx), key(&last));
        took.push([general, searching]);
    }
    eprintln!("a frame of General and of a search, 2 then 1,000 apps: {took:?}");
}
