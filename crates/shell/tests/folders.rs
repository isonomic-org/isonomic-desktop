// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Linked folders in a headless window, against the in-memory engine: an
//! app offered the files kit opens with nothing of the window's below it
//! and no list read on its behalf, since folders are linked and unlinked
//! on its page in Settings, which search finds.

extern crate ui as gpui;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use hello_app::Hello;
use isonomic_app::testing::wait_until;
use isonomic_app::{register, App, AppContext, Manifest, MemorySettings};
use isonomic_client::Live;
use isonomic_proto::manifest::AgentsAccess;
use isonomic_proto::permissions::FILES_KIT;
use isonomic_proto::Capabilities;
use isonomic_testkit::TestEngine;
use shell::apps::{AppHost, AppState};
use shell::state::ReportState as _;
use shell::Shell;
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{
    div, px, size, AnyView, AnyWindowHandle, AppContext as _, Bounds, Context, Entity,
    InteractiveElement as _, IntoElement, Point, Render, Styled as _, TestAppContext,
    TestSupportExt as _, Window, WindowBounds, WindowOptions,
};

#[path = "support/going.rs"]
mod going;
use going::go;

const FILES_APP: &str = "com.isonomic.folders-check";

thread_local! {
    /// Mouse presses that reached the app's own view on this test's thread
    /// (each test drives its window on its own): the probe for what the
    /// window lets the app see.
    static PRESSES: AtomicUsize = const { AtomicUsize::new(0) };
}

fn presses() -> usize {
    PRESSES.with(|n| n.load(Ordering::Relaxed))
}

/// The smallest app offered the files kit: a view that fills its tab and
/// counts every mouse press dispatched through it.
struct FilesApp;

impl Render for FilesApp {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("files-app")
            .test_support()
            .size_full()
            .capture_any_mouse_down(|_, _, _| {
                PRESSES.with(|n| n.fetch_add(1, Ordering::Relaxed));
            })
    }
}

impl App for FilesApp {
    fn manifest() -> Manifest {
        Manifest {
            id: FILES_APP.into(),
            name: "Folders check".into(),
            version: "0.1.0".into(),
            icon: "dot".into(),
            capabilities: Capabilities {
                agents: Some(AgentsAccess {
                    kits: vec![FILES_KIT.into()],
                    ..Default::default()
                }),
                ..Default::default()
            },
            schemas: vec![],
        }
    }

    fn build(_: AppContext, _: &mut Window, app: &mut ui::App) -> AnyView {
        app.new(|_| FilesApp).into()
    }
}

struct Engine {
    engine: TestEngine,
    host: AppHost,
    _runtime: tokio::runtime::Runtime,
}

fn engine() -> Engine {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    let client = engine.client_on(runtime.handle());
    let host = AppHost::new(client, Arc::new(MemorySettings::default()));
    Engine {
        engine,
        host,
        _runtime: runtime,
    }
}

fn open(cx: &mut TestAppContext, host: AppHost) -> (AnyWindowHandle, Entity<Shell>) {
    let (_, live) = watch::channel(Live::default());
    cx.update(|cx| {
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
                let mut shell = Shell::new(live, cx);
                shell.offer_settings(Arc::new(MemorySettings::default()), cx);
                shell.mount(register::<FilesApp>(), host.clone(), cx);
                shell.mount(register::<Hello>(), host, cx);
                shell
            })
        })
        .expect("open test window")
    })
}

/// An element id for the window's lookups, which keep it.
fn kept(id: &str) -> &'static str {
    Box::leak(id.to_string().into_boxed_str())
}

fn shown(cx: &mut TestAppContext, window: AnyWindowHandle, id: &str) -> bool {
    let id = kept(id);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id).map(|e| e.visible()).unwrap_or(false)
    })
    .unwrap()
}

fn click(cx: &mut TestAppContext, window: AnyWindowHandle, id: &str) {
    let id = kept(id);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .unwrap();
}

fn shell_calls(engine: &Engine, method: &str) -> usize {
    let calls = engine.engine.calls();
    calls
        .iter()
        .filter(|c| c.app.is_none() && c.method == method)
        .count()
}

#[ui::test]
fn an_app_offered_the_files_kit_opens_without_a_folders_bar(cx: &mut TestAppContext) {
    let engine = engine();
    let (window, shell) = open(cx, engine.host.clone());
    go(cx, window, &shell, FILES_APP);
    let tab = shell
        .read_with(cx, |s, _| s.app(FILES_APP).cloned())
        .unwrap();
    wait_until(cx, &tab, |tab| matches!(tab.state(), AppState::Open(_)));
    assert!(shown(cx, window, "files-app"));
    assert!(!shown(cx, window, "folders-bar"));
    assert!(!shown(cx, window, "folders-open"));
    assert_eq!(shell_calls(&engine, "permissions.list"), 0);

    // A press in the app's tab is the app's: nothing of the window's is
    // drawn over it.
    let before = presses();
    click(cx, window, "files-app");
    assert_eq!(presses(), before + 1);
}

#[ui::test]
fn the_app_s_settings_page_is_found_and_opened_by_search(cx: &mut TestAppContext) {
    let engine = engine();
    let (window, shell) = open(cx, engine.host.clone());
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        shell.update(cx, |shell, cx| shell.open_finder(window, cx));
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.simulate_keystrokes(window, "f o l d e r s space c h e c k space s");
    cx.run_until_parked();
    let listed = shell.read_with(cx, |shell, cx| shell.finder().unwrap().read(cx).listed());
    let titles: Vec<String> = listed.into_iter().flat_map(|(_, titles)| titles).collect();
    assert_eq!(titles[0], "Folders check settings");
    // Hello can be given nothing, so it has no page.
    assert!(!titles.iter().any(|title| title == "Hello settings"));
    cx.simulate_keystrokes(window, "enter");
    cx.run_until_parked();
    let route = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            Shell::report_state(&shell, window, cx).route
        })
        .unwrap();
    assert_eq!(route, format!("settings/app/{FILES_APP}"));
}
