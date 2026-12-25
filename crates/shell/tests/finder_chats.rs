// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Chats in the search box, in a headless window against the SDK testkit:
//! asked of the engine when the box opens, found by title, and opened by
//! the link of the app they belong to.

extern crate ui as gpui;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use isonomic_app::{
    register, App, AppContext, Capabilities, Manifest, MemorySettings, Registration, SettingsStore,
};
use isonomic_client::Live;
use isonomic_proto::agents::{CreateSession, PresetId, SessionId};
use isonomic_testkit::{Interface, TestEngine};
use shell::apps::{lineup, AppHost, LINEUP};
use shell::logs::LogSource;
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

/// The links the apps were handed, by any test.
static LINKS: Mutex<Vec<String>> = Mutex::new(Vec::new());

macro_rules! probe {
    ($name:ident, $id:expr) => {
        struct $name;
        impl App for $name {
            fn manifest() -> Manifest {
                Manifest {
                    id: $id.into(),
                    name: stringify!($name).into(),
                    version: "0.1.0".into(),
                    icon: "dot".into(),
                    capabilities: Capabilities {
                        agents: Some(Default::default()),
                        ..Default::default()
                    },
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
        }
        impl Render for $name {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child(stringify!($name))
            }
        }
    };
}

const CHAT: &str = "com.isonomic.chat";
probe!(Chat, CHAT);
probe!(Docs, "com.isonomic.docs");

/// Chat's sessions have links; Docs' have none.
fn link(app: &str, session: &str) -> Option<String> {
    (app == CHAT).then(|| format!("isonomic://chat/s/{session}"))
}

struct Harness {
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    engine: TestEngine,
    runtime: tokio::runtime::Runtime,
}

fn open(cx: &mut TestAppContext) -> Harness {
    cx.executor().allow_parking();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    let kept: Arc<dyn SettingsStore> = Arc::new(MemorySettings::default());
    let client = engine.client_on(runtime.handle());
    let host = AppHost::new(client.clone(), kept);
    let (_, live) = watch::channel(Live::default());
    let (window, shell) = cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(1100.), px(720.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| {
                let mut shell = Shell::new(live, Arc::new(NoLogs), cx);
                let apps: Vec<Registration> = vec![register::<Chat>(), register::<Docs>()];
                shell.mount_lineup(lineup(&LINEUP, apps), &host, cx);
                shell.find_sessions(client.agents(), link);
                shell
            })
        })
        .expect("open test window")
    });
    Harness {
        window,
        shell,
        engine,
        runtime,
    }
}

impl Harness {
    /// A session of `app`, made outside the window.
    fn made<A: App>(&self, title: Option<&str>) -> SessionId {
        let client = self
            .engine
            .app_client_on(self.runtime.handle(), &A::manifest());
        let session = CreateSession {
            preset: PresetId::new("test"),
            title: title.map(str::to_owned),
            location_opt_in: false,
            model: None,
            project: None,
            components: None,
            batch: false,
        };
        self.runtime
            .block_on(client.agents().create_with(session))
            .expect("a session")
    }

    fn find(&self, cx: &mut TestAppContext) {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            self.shell
                .update(cx, |shell, cx| shell.open_finder(window, cx));
            window.render_frame(cx);
        })
        .unwrap();
    }

    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.window, keys);
    }

    /// Go to the tab of `id` shown last, or open one, as search does.
    fn go(&self, cx: &mut TestAppContext, id: &str) {
        cx.update_window(self.window, |_, window, cx| {
            self.shell
                .update(cx, |shell, cx| shell.open_app(id, window, cx));
            window.render_frame(cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    fn click(&self, cx: &mut TestAppContext, id: &str) {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.click(SharedString::from(id.to_owned()), cx);
            window.render_frame(cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    /// The titles listed, whatever their heading.
    fn listed(&self, cx: &mut TestAppContext) -> Vec<String> {
        let finder = self
            .shell
            .read_with(cx, |shell, _| shell.finder().cloned())
            .expect("the box is open");
        let listed = finder.read_with(cx, |finder, _| finder.listed());
        listed.into_iter().flat_map(|(_, titles)| titles).collect()
    }

    fn shows(&self, cx: &mut TestAppContext, id: &'static str) -> bool {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some_and(|found| found.visible())
        })
        .unwrap()
    }

    /// Run the window until `done`: the engine answers on a thread.
    fn until(&self, cx: &mut TestAppContext, done: impl Fn(&Self, &mut TestAppContext) -> bool) {
        for _ in 0..500 {
            cx.run_until_parked();
            if done(self, cx) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("it did not come");
    }

    fn answered(&self, cx: &mut TestAppContext) {
        let finder = self.shell.read_with(cx, |shell, _| shell.finder().cloned());
        let finder = finder.expect("the box is open");
        self.until(cx, |_, cx| {
            finder.read_with(cx, |finder, _| !finder.is_asking())
        });
    }
}

#[ui::test]
fn a_chat_is_found_by_its_title_and_opened_by_its_link(cx: &mut TestAppContext) {
    let h = open(cx);
    let plan = h.made::<Chat>(Some("Launch plan"));
    h.made::<Chat>(None);
    h.made::<Docs>(Some("Launch notes"));
    let gone = h.made::<Chat>(Some("Launch party"));
    let shell_client = h.engine.client_on(h.runtime.handle());
    h.runtime
        .block_on(shell_client.agents().archive(&gone, true))
        .expect("archived");
    h.find(cx);
    h.keys(cx, "l a u");
    h.answered(cx);
    assert_eq!(h.listed(cx), ["Launch plan"]);
    // Chat was not built yet.
    h.keys(cx, "enter");
    let link = format!("isonomic://chat/s/{}", plan.as_str());
    h.until(cx, |_, _| LINKS.lock().unwrap().contains(&link));
    let shown = h
        .shell
        .read_with(cx, |shell, _| shell.selected_tab().to_owned());
    assert_eq!(shown, CHAT);
    // On screen now, so not a recent thing until something else is.
    h.find(cx);
    h.answered(cx);
    assert!(!h.listed(cx).contains(&"Launch plan".to_owned()));
    h.keys(cx, "escape");
    cx.run_until_parked();
    h.click(cx, "tab-home");
    h.find(cx);
    h.answered(cx);
    assert_eq!(h.listed(cx)[0], "Launch plan");
}

#[ui::test]
fn what_an_app_on_screen_may_have_deleted_is_not_shown_from_before(cx: &mut TestAppContext) {
    let h = open(cx);
    h.made::<Chat>(Some("Launch plan"));
    h.find(cx);
    h.answered(cx);
    h.keys(cx, "escape");
    cx.run_until_parked();
    // Asked again, and too slow to answer.
    h.engine.slow(Interface::Agents, Duration::from_secs(20));
    h.find(cx);
    h.keys(cx, "l a u");
    assert_eq!(h.listed(cx), ["Launch plan"], "what it said last");
    h.keys(cx, "escape escape");
    cx.run_until_parked();
    h.go(cx, "com.isonomic.chat");
    h.click(cx, "tab-home");
    h.find(cx);
    h.keys(cx, "l a u");
    assert!(h.listed(cx).is_empty());
    assert!(!h.shows(cx, "finder-nothing"), "nobody knows yet");
}

#[ui::test]
fn an_answer_moves_no_row_under_the_highlight(cx: &mut TestAppContext) {
    let h = open(cx);
    h.made::<Chat>(Some("Do the laundry"));
    h.engine.slow(Interface::Agents, Duration::from_millis(300));
    h.find(cx);
    h.keys(cx, "d");
    let before = h.listed(cx);
    assert_eq!(before, ["Docs", "Design", "Studio"]);
    h.keys(cx, "down");
    h.answered(cx);
    assert_eq!(h.listed(cx), before);
    h.keys(cx, "o");
    assert_eq!(h.listed(cx), ["Docs", "Do the laundry"]);
}

#[ui::test]
fn without_the_engine_the_rest_is_found_and_the_box_says_so(cx: &mut TestAppContext) {
    let h = open(cx);
    h.engine.go_offline();
    h.find(cx);
    h.answered(cx);
    assert!(h.shows(cx, "finder-away"));
    h.keys(cx, "v o i");
    assert_eq!(h.listed(cx), ["Voice"]);
    h.keys(cx, "x");
    assert!(h.shows(cx, "finder-nothing"));
}
