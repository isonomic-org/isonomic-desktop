// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Home's search in a headless window: typed into the field, answered by
//! the loaded apps, and a hit opened in its app. The SDK's smallest app
//! crate answers, against the in-memory engine.

extern crate ui as gpui;

use std::sync::Arc;

use futures::future::BoxFuture;
use hello_app::{Hello, Phase};
use isonomic_app::testing::wait_until;
use isonomic_app::{register, MemorySettings};
use isonomic_client::Live;
use isonomic_testkit::TestEngine;
use shell::apps::{AppHost, AppState};
use shell::logs::LogSource;
use shell::Shell;
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, ElementId, Entity, Point, TestAppContext,
    WindowBounds, WindowOptions,
};

const HELLO: &str = "com.isonomic.hello";

struct NoLogs;

impl LogSource for NoLogs {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

fn open(
    cx: &mut TestAppContext,
) -> (
    tokio::runtime::Runtime,
    TestEngine,
    AnyWindowHandle,
    Entity<Shell>,
) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    let host = AppHost::new(
        engine.client_on(runtime.handle()),
        Arc::new(MemorySettings::default()),
    );
    let (_, live) = watch::channel(Live::default());
    let (window, shell) = cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(900.), px(600.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| {
                let mut shell = Shell::new(live, Arc::new(NoLogs), cx);
                shell.mount(register::<Hello>(), host, cx);
                shell
            })
        })
        .expect("open test window")
    });
    (runtime, engine, window, shell)
}

fn shown(cx: &mut TestAppContext, window: AnyWindowHandle, id: impl Into<ElementId>) -> bool {
    let id = id.into();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id).map(|e| e.visible()).unwrap_or(false)
    })
    .unwrap()
}

fn click(cx: &mut TestAppContext, window: AnyWindowHandle, id: impl Into<ElementId>) {
    let id = id.into();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

fn hit(i: u64) -> ElementId {
    ElementId::NamedInteger("search-hit".into(), i)
}

#[ui::test]
fn home_search_finds_in_loaded_apps_and_opens_the_hit(cx: &mut TestAppContext) {
    let (_runtime, _engine, window, shell) = open(cx);
    let search = shell
        .read_with(cx, |s, cx| s.home().read(cx).search().cloned())
        .expect("Home has a search field");

    // Typed before any app is loaded: nothing answers.
    assert!(shown(cx, window, "home-search"));
    click(cx, window, "home-search");
    cx.simulate_input(window, "chat");
    cx.run_until_parked();
    assert_eq!(search.read_with(cx, |s, _| s.asked().to_string()), "chat");
    assert!(shown(cx, window, "search-none"));

    // Hello loaded meanwhile: back on Home, the same words find its hit
    // without anything typed again.
    click(cx, window, "rail-com.isonomic.hello");
    let tab = shell.read_with(cx, |s, _| s.app(HELLO).cloned()).unwrap();
    wait_until(cx, &tab, |tab| matches!(tab.state(), AppState::Open(_)));
    let hello = tab.read_with(cx, |tab, _| match tab.state() {
        AppState::Open(app) => app.view().downcast::<Hello>().ok(),
        _ => None,
    });
    let hello = hello.expect("the tab draws Hello's root view");
    wait_until(cx, &hello, |hello| *hello.phase() == Phase::Done);
    click(cx, window, "rail-home");
    assert_eq!(
        shell.read_with(cx, |s, _| s.selected_tab().to_string()),
        "home"
    );
    assert!(shown(cx, window, hit(0)), "the hit is listed");
    assert!(!shown(cx, window, hit(1)), "only one model matches");
    assert!(!shown(cx, window, "search-none"));

    // Picking it opens the hit in its app.
    click(cx, window, hit(0));
    assert_eq!(
        shell.read_with(cx, |s, _| s.selected_tab().to_string()),
        HELLO
    );
    assert_eq!(
        hello.read_with(cx, |h, _| h.opened().to_vec()),
        ["isonomic://hello/models/chat-small"]
    );

    // Back on Home, the field emptied by hand lists nothing.
    click(cx, window, "rail-home");
    assert!(shown(cx, window, hit(0)));
    click(cx, window, "home-search");
    cx.simulate_keystrokes(window, "backspace backspace backspace backspace");
    cx.run_until_parked();
    assert_eq!(search.read_with(cx, |s, _| s.asked().to_string()), "");
    assert!(!shown(cx, window, hit(0)) && !shown(cx, window, "search-none"));
}
