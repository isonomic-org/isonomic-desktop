// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Several tabs of one app in a headless window against the SDK testkit:
//! the plus opens a new one each time, each builds the app on its own,
//! closing one leaves the others, and all come back in the next window.

extern crate ui as gpui;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_app::{
    register, App, AppContext, Capabilities, Manifest, MemorySettings, Registration, SettingsStore,
};
use isonomic_client::Live;
use isonomic_proto::auth::Interface;
use isonomic_proto::{ErrorCode, WireError};
use isonomic_testkit::TestEngine;
use shell::apps::{lineup, AppHost, AppState, LINEUP};
use shell::logs::LogSource;
use shell::tabs::SettingsTabs;
use shell::Shell;
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{
    div, px, size, AnyView, AnyWindowHandle, AppContext as _, Bounds, Context, Entity,
    InteractiveElement as _, IntoElement, ParentElement as _, Point, Render, SharedString,
    TestAppContext, TestSupportExt as _, Window, WindowBounds, WindowOptions,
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

thread_local! {
    /// How many times the app was built, and unloaded, by this test: each
    /// runs on a thread of its own, and the window builds apps on it.
    static BUILT: AtomicUsize = const { AtomicUsize::new(0) };
    static UNLOADS: AtomicUsize = const { AtomicUsize::new(0) };
}

fn built() -> usize {
    BUILT.with(|n| n.load(Ordering::SeqCst))
}

fn unloads() -> usize {
    UNLOADS.with(|n| n.load(Ordering::SeqCst))
}

/// Each build shows its own number, so two tabs can be told apart.
struct Chatty {
    built: usize,
}

impl App for Chatty {
    fn manifest() -> Manifest {
        Manifest {
            id: CHAT.into(),
            name: "Chatty".into(),
            version: "0.1.0".into(),
            icon: "dot".into(),
            capabilities: Capabilities::default(),
            schemas: vec![],
        }
    }

    fn build(_: AppContext, _: &mut Window, app: &mut ui::App) -> AnyView {
        let built = BUILT.with(|n| n.fetch_add(1, Ordering::SeqCst)) + 1;
        app.new(|_| Chatty { built }).into()
    }

    fn on_unload(&mut self) {
        UNLOADS.with(|n| n.fetch_add(1, Ordering::SeqCst));
    }
}

impl Render for Chatty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id(SharedString::from(format!("built-{}", self.built)))
            .test_support()
            .child("Chatty")
    }
}

/// An app with nothing in it.
struct Docs;

impl App for Docs {
    fn manifest() -> Manifest {
        Manifest {
            id: DOCS.into(),
            name: "Docs".into(),
            version: "0.1.0".into(),
            icon: "dot".into(),
            capabilities: Capabilities::default(),
            schemas: vec![],
        }
    }

    fn build(_: AppContext, _: &mut Window, app: &mut ui::App) -> AnyView {
        app.new(|_| Docs).into()
    }
}

impl Render for Docs {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child("Docs")
    }
}

const CHAT: &str = "com.isonomic.chat";
const DOCS: &str = "com.isonomic.docs";
const VOICE: &str = "com.isonomic.voice";

struct Harness {
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    engine: TestEngine,
    _runtime: tokio::runtime::Runtime,
}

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
        engine,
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

    fn shown(&self, cx: &mut TestAppContext, id: String) -> bool {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window
                .try_find(SharedString::from(id))
                .is_some_and(|found| found.visible())
        })
        .unwrap()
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

    /// Open a new tab from the plus menu.
    fn plus(&self, cx: &mut TestAppContext, id: &str) {
        self.click(cx, "new-tab-button".into());
        cx.run_until_parked();
        self.click(cx, format!("new-tab-{id}"));
        cx.run_until_parked();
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

    /// Wait until the app on screen is built.
    fn built(&self, cx: &mut TestAppContext) {
        let tab = self
            .shell
            .read_with(cx, |s, _| s.app(CHAT).cloned())
            .unwrap();
        isonomic_app::testing::wait_until(cx, &tab, |tab| matches!(tab.state(), AppState::Open(_)));
    }
}

fn settings() -> Arc<dyn SettingsStore> {
    Arc::new(MemorySettings::default())
}

#[ui::test]
fn the_plus_opens_a_new_tab_each_time_and_each_is_its_own(cx: &mut TestAppContext) {
    let before = built();
    let h = open(cx, vec![register::<Chatty>()], &settings());
    h.plus(cx, CHAT);
    h.built(cx);
    h.go(cx, VOICE);
    h.plus(cx, CHAT);
    h.built(cx);
    let second = format!("{CHAT}-2");
    assert_eq!(h.open_tabs(cx), ["home", CHAT, VOICE, &second]);
    assert_eq!(h.selected(cx), second, "the new tab is shown");
    assert_eq!(built() - before, 2, "built once per tab");
    let (one, two) = (
        format!("built-{}", before + 1),
        format!("built-{}", before + 2),
    );
    assert!(h.shown(cx, two.clone()) && !h.shown(cx, one.clone()));
    h.click(cx, format!("tab-{CHAT}"));
    assert!(h.shown(cx, one) && !h.shown(cx, two));
    // Search and links go to the tab of the app shown last.
    h.click(cx, format!("tab-{VOICE}"));
    h.go(cx, CHAT);
    assert_eq!(h.selected(cx), CHAT);
    assert_eq!(h.open_tabs(cx).len(), 4);
}

#[ui::test]
fn closing_one_tab_of_an_app_leaves_the_other(cx: &mut TestAppContext) {
    let before = (built(), unloads());
    let h = open(cx, vec![register::<Chatty>()], &settings());
    h.plus(cx, CHAT);
    h.built(cx);
    h.plus(cx, CHAT);
    h.built(cx);
    let second = format!("{CHAT}-2");
    h.click(cx, format!("tab-close-{second}"));
    assert_eq!(h.open_tabs(cx), ["home", CHAT]);
    assert_eq!(h.selected(cx), CHAT, "its neighbour is shown");
    assert_eq!(unloads() - before.1, 1);
    assert!(h.shown(cx, format!("built-{}", before.0 + 1)));
    // A new one takes the free name again, and the first is not rebuilt.
    h.plus(cx, CHAT);
    h.built(cx);
    assert_eq!(h.open_tabs(cx), ["home", CHAT, &second]);
    h.click(cx, format!("tab-close-{CHAT}"));
    assert_eq!(h.open_tabs(cx), ["home", &second]);
    assert!(h.shown(cx, format!("built-{}", before.0 + 3)));
}

#[ui::test]
fn every_tab_of_an_app_comes_back_in_the_next_window(cx: &mut TestAppContext) {
    let kept = settings();
    let built = || vec![register::<Chatty>(), register::<Docs>()];
    let first = open(cx, built(), &kept);
    first.plus(cx, DOCS);
    first.plus(cx, CHAT);
    first.plus(cx, DOCS);
    let second = open(cx, built(), &kept);
    let docs = format!("{DOCS}-2");
    assert_eq!(second.open_tabs(cx), ["home", DOCS, CHAT, &docs]);
}

#[ui::test]
fn tabs_opened_together_share_one_grant(cx: &mut TestAppContext) {
    let h = open(cx, vec![register::<Chatty>()], &settings());
    h.plus(cx, CHAT);
    h.plus(cx, CHAT);
    h.built(cx);
    h.click(cx, format!("tab-{CHAT}"));
    h.built(cx);
    let calls = h.engine.calls();
    let grants = calls.iter().filter(|c| c.method == "apps.grant").count();
    assert_eq!(grants, 1, "the second tab waits for the first one's grant");
}

#[ui::test]
fn the_plus_offers_every_app_and_a_placeholder_opens_once(cx: &mut TestAppContext) {
    let h = open(cx, vec![register::<Chatty>()], &settings());
    h.click(cx, "new-tab-button".into());
    cx.run_until_parked();
    assert!(h.shown(cx, format!("new-tab-{CHAT}")));
    assert!(h.shown(cx, format!("new-tab-{VOICE}")));
    h.click(cx, format!("new-tab-{VOICE}"));
    // Picked again, a placeholder is shown where it is, as Home is.
    h.plus(cx, VOICE);
    assert_eq!(h.open_tabs(cx), ["home", VOICE]);
}

#[ui::test]
fn the_cap_counts_each_tab_of_an_app(cx: &mut TestAppContext) {
    let before = unloads();
    let h = open(cx, vec![register::<Chatty>()], &settings());
    h.shell.update(cx, |s, cx| s.set_loaded_cap(Some(1), cx));
    h.plus(cx, CHAT);
    h.built(cx);
    h.plus(cx, CHAT);
    h.built(cx);
    // Two views of one app are two: the one behind goes.
    assert_eq!(unloads() - before, 1);
    h.click(cx, format!("tab-{CHAT}"));
    h.built(cx);
    assert_eq!(unloads() - before, 2);
}

#[ui::test]
fn a_tab_closed_while_its_grant_is_on_its_way_leaves_the_app_working(cx: &mut TestAppContext) {
    let h = open(cx, vec![register::<Chatty>()], &settings());
    h.plus(cx, CHAT);
    h.plus(cx, CHAT);
    // Both wait for the one grant; the second goes before it arrives.
    h.click(cx, format!("tab-close-{CHAT}-2"));
    h.built(cx);
    h.plus(cx, CHAT);
    h.built(cx);
    let calls = h.engine.calls();
    let grants = calls.iter().filter(|c| c.method == "apps.grant").count();
    assert_eq!(grants, 1, "the first tab still has the grant");
    // With none left to wait, the next tab asks again.
    h.click(cx, format!("tab-close-{CHAT}-2"));
    h.click(cx, format!("tab-close-{CHAT}"));
    h.plus(cx, CHAT);
    h.plus(cx, CHAT);
    h.click(cx, format!("tab-close-{CHAT}"));
    h.click(cx, format!("tab-close-{CHAT}-2"));
    h.plus(cx, CHAT);
    h.built(cx);
    assert_eq!(h.open_tabs(cx), ["home", CHAT]);
}

#[ui::test]
fn a_failed_grant_is_asked_again_by_the_next_tab(cx: &mut TestAppContext) {
    let h = open(cx, vec![register::<Chatty>()], &settings());
    let refused = WireError::new(ErrorCode::Internal, "starting");
    h.engine.fail(Interface::Apps, refused);
    h.plus(cx, CHAT);
    let tab = h.shell.read_with(cx, |s, _| s.app(CHAT).cloned()).unwrap();
    isonomic_app::testing::wait_until(cx, &tab, |tab| matches!(tab.state(), AppState::Failed(_)));
    h.engine.recover(Interface::Apps);
    h.plus(cx, CHAT);
    h.built(cx);
    let calls = h.engine.calls();
    let grants = calls.iter().filter(|c| c.method == "apps.grant").count();
    assert_eq!(grants, 2);
}
