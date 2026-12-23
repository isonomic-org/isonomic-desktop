// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The open tabs in a headless window against the SDK testkit: the apps'
//! places on the rail, a placeholder giving way to its app, opening,
//! switching and closing, and the tabs coming back in the next window.

extern crate ui as gpui;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use isonomic_app::{
    register, App, AppContext, Capabilities, Manifest, MemorySettings, Registration, SearchHit,
    SettingsStore,
};
use isonomic_client::Live;
use isonomic_testkit::TestEngine;
use shell::apps::{lineup, AppHost, AppState, Entry, LINEUP};
use shell::logs::LogSource;
use shell::tabs::{SettingsTabs, TABS_KEY};
use shell::Shell;
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{
    div, px, size, AnyView, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, IntoElement,
    ParentElement as _, Point, Render, SharedString, TestAppContext, Window, WindowBounds,
    WindowOptions,
};

struct NoLogs;

impl LogSource for NoLogs {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

/// Counted per app: `Chatty` in one test only, `Extra` in none.
static UNLOADS: AtomicUsize = AtomicUsize::new(0);

/// The links the apps were handed, by any test.
static LINKS: Mutex<Vec<String>> = Mutex::new(Vec::new());

macro_rules! probe {
    ($name:ident, $id:literal, $unloads:expr) => {
        struct $name;
        impl App for $name {
            fn manifest() -> Manifest {
                Manifest {
                    id: $id.into(),
                    name: stringify!($name).into(),
                    version: "0.1.0".into(),
                    icon: "dot".into(),
                    capabilities: Capabilities::default(),
                    schemas: vec![],
                }
            }
            fn build(_: AppContext, _: &mut Window, app: &mut ui::App) -> AnyView {
                app.new(|_| $name).into()
            }
            fn open_link(&mut self, url: &str) -> bool {
                LINKS.lock().unwrap().push(url.to_owned());
                true
            }
            fn search(&mut self, q: &str) -> Vec<SearchHit> {
                let name = stringify!($name);
                vec![SearchHit {
                    title: format!("{name}: {q}"),
                    detail: None,
                    link: format!("isonomic://{}/{q}", $id.rsplit('.').next().unwrap()),
                }]
            }
            fn on_unload(&mut self) {
                $unloads
            }
        }
        impl Render for $name {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child(stringify!($name))
            }
        }
    };
}

probe!(Chatty, "com.isonomic.chat", {
    UNLOADS.fetch_add(1, Ordering::SeqCst);
});
probe!(Docs, "com.isonomic.docs", {});
probe!(Extra, "com.isonomic.test-extra", {});
probe!(Voice, "com.isonomic.voice", {});

const CHAT: &str = "com.isonomic.chat";
const AGENT: &str = "com.isonomic.agent";
const DOCS: &str = "com.isonomic.docs";
const VOICE: &str = "com.isonomic.voice";
const EXTRA: &str = "com.isonomic.test-extra";

struct Harness {
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    _engine: TestEngine,
    _runtime: tokio::runtime::Runtime,
}

/// A window with the lineup, `built` compiled in and its tabs kept in
/// `kept`.
fn open(
    cx: &mut TestAppContext,
    built: Vec<Registration>,
    kept: &Arc<dyn SettingsStore>,
) -> Harness {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    let host = AppHost::new(engine.client_on(runtime.handle()), Arc::clone(kept));
    let (_, live) = watch::channel(Live::default());
    cx.executor().allow_parking();
    let (window, shell) = cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(1100.), px(600.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| {
                let mut shell = Shell::new(live, Arc::new(NoLogs), cx);
                shell.mount_lineup(lineup(&LINEUP, built), &host, cx);
                shell.keep_tabs_in(Arc::new(SettingsTabs(Arc::clone(kept))), cx);
                shell
            })
        })
        .expect("open test window")
    });
    Harness {
        window,
        shell,
        _engine: engine,
        _runtime: runtime,
    }
}

impl Harness {
    fn click(&self, cx: &mut TestAppContext, id: String) {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.click(SharedString::from(id), cx);
            window.render_frame(cx);
        })
        .unwrap();
    }

    fn rail(&self, cx: &mut TestAppContext, id: &str) {
        self.click(cx, format!("rail-{id}"));
    }

    fn shown(&self, cx: &mut TestAppContext, id: String) -> bool {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window
                .try_find(SharedString::from(id))
                .is_some_and(|found| found.visible())
        })
        .unwrap()
    }

    fn open_tabs(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.shell.read_with(cx, |shell, _| {
            shell.open_tabs().into_iter().map(str::to_owned).collect()
        })
    }

    fn selected(&self, cx: &mut TestAppContext) -> String {
        self.shell
            .read_with(cx, |shell, _| shell.selected_tab().to_owned())
    }

    fn built(&self, cx: &mut TestAppContext, id: &str) {
        let tab = self.shell.read_with(cx, |s, _| s.app(id).cloned()).unwrap();
        isonomic_app::testing::wait_until(cx, &tab, |tab| matches!(tab.state(), AppState::Open(_)));
    }

    fn step(&self, cx: &mut TestAppContext, back: bool) -> String {
        cx.update_window(self.window, |_, window, cx| {
            self.shell
                .update(cx, |shell, cx| shell.step_tab(back, window, cx))
        })
        .unwrap();
        self.selected(cx)
    }
}

fn settings() -> Arc<dyn SettingsStore> {
    Arc::new(MemorySettings::default())
}

#[test]
fn every_place_is_filled_in_order_and_an_app_with_none_comes_last() {
    let entries = lineup(
        &LINEUP,
        vec![
            register::<Extra>(),
            register::<Docs>(),
            register::<Chatty>(),
        ],
    );
    let ids: Vec<(String, bool)> = entries
        .iter()
        .map(|entry| match entry {
            Entry::App(app) => (app.manifest().id.clone(), true),
            Entry::Soon(place) => (place.id.to_owned(), false),
        })
        .collect();
    let mut wanted: Vec<(String, bool)> = LINEUP
        .iter()
        .map(|place| (place.id.to_owned(), [CHAT, DOCS].contains(&place.id)))
        .collect();
    wanted.push(("com.isonomic.test-extra".to_owned(), true));
    assert_eq!(ids, wanted);
}

#[test]
fn every_place_names_an_icon_the_catalog_has() {
    for place in LINEUP {
        let path = format!("icons/{}.svg", place.icon);
        assert!(
            ui::assets::IconName::ALL
                .iter()
                .any(|icon| icon.path().as_ref() == path),
            "{} names no icon: {}",
            place.name,
            place.icon
        );
    }
}

#[ui::test]
fn all_six_open_as_tabs_and_switch(cx: &mut TestAppContext) {
    let h = open(cx, vec![register::<Chatty>()], &settings());
    assert_eq!(h.open_tabs(cx), ["home"], "nothing is open at first");
    assert!(h.shown(cx, "tab-home".into()));
    assert!(!h.shown(cx, format!("tab-{CHAT}")));
    for place in LINEUP {
        h.rail(cx, place.id);
        assert_eq!(h.selected(cx), place.id);
        assert!(h.shown(cx, format!("tab-{}", place.id)), "{}", place.name);
        // Chat is in this build; the others say they are not.
        let soon = h.shown(cx, format!("app-soon-{}", place.id));
        assert_eq!(soon, place.id != CHAT, "{}", place.name);
    }
    h.built(cx, CHAT);
    // A tab on the strip shows itself; its app was built once.
    h.click(cx, format!("tab-{CHAT}"));
    assert_eq!(h.selected(cx), CHAT);
    assert!(h.shown(cx, format!("app-{CHAT}")));
    // The rail opens no second tab of an app.
    h.rail(cx, DOCS);
    assert_eq!(h.open_tabs(cx).len(), 7);
    // Round the strip, both ways.
    assert_eq!(h.step(cx, false), "com.isonomic.design");
    h.click(cx, "tab-home".into());
    assert_eq!(h.step(cx, true), "com.isonomic.studio");
    assert_eq!(h.step(cx, false), "home");
}

#[ui::test]
fn closing_a_tab_unloads_its_app_and_the_rail_opens_it_again(cx: &mut TestAppContext) {
    let h = open(cx, vec![register::<Chatty>()], &settings());
    h.rail(cx, CHAT);
    h.built(cx, CHAT);
    h.rail(cx, AGENT);
    h.rail(cx, DOCS);
    // One in the background: the tab on screen stays.
    h.click(cx, format!("tab-close-{CHAT}"));
    assert_eq!(h.selected(cx), DOCS);
    assert_eq!(h.open_tabs(cx), ["home", AGENT, DOCS]);
    assert_eq!(UNLOADS.load(Ordering::SeqCst), 1);
    let tab = h.shell.read_with(cx, |s, _| s.app(CHAT).cloned()).unwrap();
    assert!(tab.read_with(cx, |tab, _| matches!(tab.state(), AppState::Closed)));
    // The one on screen: the tab that takes its place, or the last.
    h.click(cx, format!("tab-{AGENT}"));
    h.click(cx, format!("tab-close-{AGENT}"));
    assert_eq!(h.selected(cx), DOCS);
    h.click(cx, format!("tab-close-{DOCS}"));
    assert_eq!(h.selected(cx), "home");
    // Home has no close button, and stays when asked.
    assert!(!h.shown(cx, "tab-close-home".into()));
    let closed = cx
        .update_window(h.window, |_, window, cx| {
            h.shell
                .update(cx, |shell, cx| shell.close_tab("home", window, cx))
        })
        .unwrap();
    assert!(!closed);
    h.rail(cx, CHAT);
    h.built(cx, CHAT);
    assert_eq!(h.open_tabs(cx), ["home", CHAT]);
}

#[ui::test]
fn an_app_closed_while_it_opens_stays_closed(cx: &mut TestAppContext) {
    let h = open(cx, vec![register::<Docs>()], &settings());
    h.rail(cx, DOCS);
    let tab = h.shell.read_with(cx, |s, _| s.app(DOCS).cloned()).unwrap();
    assert!(tab.read_with(cx, |tab, _| matches!(tab.state(), AppState::Granting)));
    h.click(cx, format!("tab-close-{DOCS}"));
    // The grant asked for arrives, and builds nothing.
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        cx.run_until_parked();
    }
    assert!(tab.read_with(cx, |tab, _| matches!(tab.state(), AppState::Closed)));
    h.rail(cx, DOCS);
    h.built(cx, DOCS);
}

#[ui::test]
fn the_tabs_come_back_in_the_next_window(cx: &mut TestAppContext) {
    let kept = settings();
    let first = open(cx, vec![], &kept);
    for id in [VOICE, DOCS, AGENT] {
        first.rail(cx, id);
    }
    first.click(cx, format!("tab-close-{DOCS}"));
    // The next build has Docs' app, and the kept list names a stranger.
    let mut value = kept.get("isonomic", TABS_KEY).expect("the tabs are kept");
    value["tabs"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({ "app": "com.isonomic.gone" }));
    kept.set("isonomic", TABS_KEY, value);
    let second = open(cx, vec![register::<Docs>()], &kept);
    assert_eq!(second.open_tabs(cx), ["home", VOICE, AGENT]);
    assert_eq!(second.selected(cx), "home", "the window starts on Home");
    second.click(cx, format!("tab-{VOICE}"));
    assert!(second.shown(cx, format!("app-soon-{VOICE}")));
}

#[ui::test]
fn settings_stays_while_a_tab_behind_it_closes(cx: &mut TestAppContext) {
    let kept = settings();
    let h = open(cx, vec![], &kept);
    h.rail(cx, DOCS);
    h.shell
        .update(cx, |shell, cx| shell.offer_settings(Arc::clone(&kept), cx));
    h.click(cx, "rail-settings".into());
    h.click(cx, format!("tab-close-{DOCS}"));
    assert!(h.shell.read_with(cx, |shell, _| shell.settings().is_some()));
    assert_eq!(h.selected(cx), "home");
    // The tab behind Settings is a click away.
    h.click(cx, "tab-home".into());
    assert!(h.shell.read_with(cx, |shell, _| shell.settings().is_none()));
}

/// A link to the tab behind Settings puts Settings away, or following it
/// would seem to do nothing.
#[ui::test]
fn a_link_to_the_tab_behind_settings_shows_it(cx: &mut TestAppContext) {
    let kept = settings();
    let h = open(cx, vec![register::<Extra>()], &kept);
    h.shell
        .update(cx, |shell, cx| shell.offer_settings(Arc::clone(&kept), cx));
    for (id, link) in [
        (DOCS, "isonomic://docs/1"),
        (EXTRA, "isonomic://test-extra/1"),
    ] {
        h.rail(cx, id);
        h.click(cx, "rail-settings".into());
        let opened = cx.update_window(h.window, |_, window, cx| {
            h.shell
                .update(cx, |shell, cx| shell.open_link(link, window, cx))
        });
        assert!(opened.unwrap());
        assert!(h.shell.read_with(cx, |shell, _| shell.settings().is_none()));
        assert_eq!(h.selected(cx), id);
    }
}

/// An app's link to another app opens that app's tab at the link, whether
/// or not the tab was open; one to an app not in this build opens its
/// placeholder.
#[ui::test]
fn a_link_from_one_app_opens_in_the_others_tab(cx: &mut TestAppContext) {
    let h = open(
        cx,
        vec![register::<Extra>(), register::<Docs>()],
        &settings(),
    );
    let follow = |cx: &mut TestAppContext, url: &str| {
        cx.update_window(h.window, |_, window, cx| {
            h.shell
                .update(cx, |shell, cx| shell.open_link(url, window, cx))
        })
        .unwrap()
    };
    h.rail(cx, EXTRA);
    assert!(follow(cx, "isonomic://docs/page-7"));
    assert_eq!(h.selected(cx), DOCS);
    h.built(cx, DOCS);
    let handed = |url: &str| LINKS.lock().unwrap().iter().any(|link| link == url);
    assert!(handed("isonomic://docs/page-7"));
    // Closed, the app is built again for the next link.
    h.click(cx, format!("tab-close-{DOCS}"));
    assert!(follow(cx, "isonomic://docs/page-8"));
    h.built(cx, DOCS);
    assert!(handed("isonomic://docs/page-8"));
    assert!(follow(cx, "isonomic://voice/note-1"));
    assert_eq!(h.selected(cx), VOICE);
    assert!(h.shown(cx, format!("app-soon-{VOICE}")));
    // Home is no app, and a stranger has no tab.
    assert!(!follow(cx, "isonomic://home"));
    assert!(!follow(cx, "isonomic://gone/1"));
}

/// Search asks every loaded app, each hit opens in the app it names, and a
/// closed app is not asked.
#[ui::test]
fn search_reaches_across_the_open_apps(cx: &mut TestAppContext) {
    let h = open(
        cx,
        vec![register::<Extra>(), register::<Docs>()],
        &settings(),
    );
    for id in [DOCS, EXTRA, VOICE] {
        h.rail(cx, id);
    }
    h.built(cx, DOCS);
    h.built(cx, EXTRA);
    let search = |cx: &mut TestAppContext| -> Vec<(String, String)> {
        h.shell.update(cx, |shell, cx| {
            shell
                .search("plan", cx)
                .into_iter()
                .map(|(_, hit)| (hit.title, hit.link))
                .collect()
        })
    };
    let hits = search(cx);
    let titles: Vec<&str> = hits.iter().map(|(title, _)| title.as_str()).collect();
    assert_eq!(titles, ["Docs: plan", "Extra: plan"]);
    let opened = cx
        .update_window(h.window, |_, window, cx| {
            h.shell
                .update(cx, |shell, cx| shell.open_link(&hits[0].1, window, cx))
        })
        .unwrap();
    assert!(opened);
    assert_eq!(h.selected(cx), DOCS);
    h.click(cx, format!("tab-close-{DOCS}"));
    assert_eq!(search(cx).len(), 1);
}

/// With two apps kept loaded, closing one to show an unloaded one leaves
/// the third as it was.
#[ui::test]
fn closing_a_tab_leaves_the_other_apps_loaded(cx: &mut TestAppContext) {
    let built = vec![register::<Docs>(), register::<Voice>(), register::<Extra>()];
    let h = open(cx, built, &settings());
    h.shell
        .update(cx, |shell, cx| shell.set_loaded_cap(Some(2), cx));
    let loaded = |cx: &mut TestAppContext, id: &str| {
        let tab = h.shell.read_with(cx, |s, _| s.app(id).cloned()).unwrap();
        tab.read_with(cx, |tab, _| tab.is_loaded())
    };
    // On the strip: Voice, Extra, Docs. Docs is opened first, so it is the
    // one unloaded.
    for id in [DOCS, VOICE, EXTRA] {
        h.rail(cx, id);
        h.built(cx, id);
    }
    assert!(!loaded(cx, DOCS) && loaded(cx, VOICE) && loaded(cx, EXTRA));
    h.click(cx, format!("tab-close-{EXTRA}"));
    // Voice took its place; Docs is next when Voice goes.
    assert_eq!(h.selected(cx), VOICE);
    h.rail(cx, EXTRA);
    h.built(cx, EXTRA);
    h.click(cx, format!("tab-{DOCS}"));
    h.built(cx, DOCS);
    assert!(!loaded(cx, VOICE) && loaded(cx, EXTRA));
    h.click(cx, format!("tab-close-{DOCS}"));
    assert_eq!(h.selected(cx), VOICE);
    h.built(cx, VOICE);
    assert!(loaded(cx, EXTRA), "an app nobody touched was unloaded");
}

/// More tabs than the window is wide: the chosen one is brought into view.
#[ui::test]
fn the_chosen_tab_is_in_view_on_a_long_strip(cx: &mut TestAppContext) {
    let h = open(cx, vec![], &settings());
    let resize = |cx: &mut TestAppContext, width: f32| {
        ui::VisualTestContext::from_window(h.window, cx)
            .simulate_window_resize(h.window, size(px(width), px(600.)));
    };
    resize(cx, 600.);
    let within = |cx: &mut TestAppContext, id: &str| {
        cx.update_window(h.window, |_, window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            let strip = window.find("tab-strip").bounds();
            let tab = window
                .find(SharedString::from(format!("tab-{id}")))
                .bounds();
            strip.left() <= tab.left() && tab.right() <= strip.right()
        })
        .unwrap()
    };
    for place in LINEUP {
        h.rail(cx, place.id);
        assert!(within(cx, place.id), "{} is off the strip", place.name);
    }
    // Round the end, back to Home.
    assert_eq!(h.step(cx, false), "home");
    assert!(within(cx, "home"));
    // A window made narrow under the chosen tab: the rail brings it back.
    resize(cx, 1100.);
    h.rail(cx, "com.isonomic.studio");
    resize(cx, 600.);
    h.rail(cx, "com.isonomic.studio");
    assert!(within(cx, "com.isonomic.studio"));
}
