// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Linked folders in a headless window, against the in-memory engine: an
//! app offered the files kit gets the folders bar; the person links a
//! folder through the system picker (read, and change after asking first)
//! and unlinks it; a cancelled picker links nothing; what the engine
//! refuses, and a list that failed, are said, with Try again; presses in
//! the bar and the drawer never reach the app. An app not offered the kit
//! has no bar.

extern crate ui as gpui;

use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use hello_app::Hello;
use isonomic_app::testing::wait_until;
use isonomic_app::{register, App, AppContext, Manifest, MemorySettings};
use isonomic_client::Live;
use isonomic_proto::auth::Interface;
use isonomic_proto::manifest::AgentsAccess;
use isonomic_proto::permissions::{FolderAccess, FILES_KIT};
use isonomic_proto::{Capabilities, ErrorCode, WireError};
use isonomic_testkit::TestEngine;
use shell::apps::{AppHost, AppState};
use shell::folders::Folders;
use shell::logs::LogSource;
use shell::state::ReportState as _;
use shell::Shell;
use tokio::sync::watch;
use ui::component::WindowExt as _;
use ui::test::TestWindowExt as _;
use ui::{
    div, px, size, AnyView, AnyWindowHandle, AppContext as _, Bounds, Context, Entity,
    InteractiveElement as _, IntoElement, Point, Render, Styled as _, TestAppContext,
    TestSupportExt as _, Window, WindowBounds, WindowOptions,
};

const FILES_APP: &str = "com.isonomic.folders-check";

thread_local! {
    /// Mouse presses that reached the app's own view on this test's thread
    /// (each test drives its window on its own): the probe for what the
    /// window lets the app see.
    static PRESSES: Cell<usize> = const { Cell::new(0) };
}

fn presses() -> usize {
    PRESSES.with(Cell::get)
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
                PRESSES.with(|n| n.set(n.get() + 1));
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

struct NoLogs;

impl LogSource for NoLogs {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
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
                let mut shell = Shell::new(live, Arc::new(NoLogs), cx);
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

/// Go to the tab of `id`, or open one, as search does.
fn go(cx: &mut TestAppContext, window: AnyWindowHandle, shell: &Entity<Shell>, id: &str) {
    cx.update_window(window, |_, window, cx| {
        shell.update(cx, |shell, cx| shell.open_app(id, window, cx));
    })
    .unwrap();
}

fn click(cx: &mut TestAppContext, window: AnyWindowHandle, id: &str) {
    let id = kept(id);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .unwrap();
}

/// Open the folders drawer, let it finish sliding in, and wait for the
/// list it reads on opening.
fn show_drawer(cx: &mut TestAppContext, window: AnyWindowHandle, folders: &Entity<Folders>) {
    click(cx, window, "folders-open");
    // Nothing waits on the engine while the drawer slides in.
    wait_until(cx, folders, |f| !f.is_busy());
    for _ in 0..30 {
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.run_until_parked();
        let _ = cx.update_window(window, |_, window, cx| window.render_frame(cx));
    }
}

/// Open the app's tab and wait for its folders' first list.
fn opened(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    shell: &Entity<Shell>,
) -> Entity<Folders> {
    go(cx, window, shell, FILES_APP);
    let tab = shell
        .read_with(cx, |s, _| s.app(FILES_APP).cloned())
        .unwrap();
    wait_until(cx, &tab, |tab| matches!(tab.state(), AppState::Open(_)));
    let folders = tab.read_with(cx, |tab, _| tab.folders().cloned());
    let folders = folders.expect("an app offered the files kit has linked folders");
    wait_until(cx, &folders, |f| !f.is_busy());
    folders
}

fn shell_calls(engine: &Engine, method: &str) -> usize {
    let calls = engine.engine.calls();
    calls
        .iter()
        .filter(|c| c.app.is_none() && c.method == method)
        .count()
}

#[ui::test]
fn a_folder_is_linked_listed_and_unlinked(cx: &mut TestAppContext) {
    let engine = engine();
    let (window, shell) = open(cx, engine.host.clone());
    let folders = opened(cx, window, &shell);
    assert!(folders.read_with(cx, |f, _| f.listed().is_empty()));
    assert!(shown(cx, window, "folders-bar"));

    // The bar shows the list in a drawer.
    show_drawer(cx, window, &folders);
    assert!(shown(cx, window, "folders-none"));

    // Linked for reading, and for changes that ask first.
    let root = engine.engine.permissions().scratch_root();
    let design = root.join("Design");
    folders.update(cx, |f, cx| f.link(design.clone(), cx));
    wait_until(cx, &folders, |f| !f.is_busy() && f.listed().len() == 1);
    let (folder, error) = folders.read_with(cx, |f, _| {
        (f.listed()[0].clone(), f.error().map(str::to_owned))
    });
    assert_eq!(error, None);
    assert_eq!(folder.access, FolderAccess::ReadWrite);
    assert_eq!(folder.name, "Design");
    assert_eq!(shell_calls(&engine, "permissions.grant"), 1);
    assert!(shown(cx, window, &format!("folder-{}", folder.id)));

    // Unlinked: the engine holds nothing for the app any more.
    click(cx, window, &format!("folder-unlink-{}", folder.id));
    wait_until(cx, &folders, |f| !f.is_busy() && f.listed().is_empty());
    assert_eq!(shell_calls(&engine, "permissions.revoke"), 1);
    assert!(shown(cx, window, "folders-none"));
}

#[ui::test]
fn a_folder_the_engine_will_not_link_is_said(cx: &mut TestAppContext) {
    let engine = engine();
    let (window, shell) = open(cx, engine.host.clone());
    let folders = opened(cx, window, &shell);
    show_drawer(cx, window, &folders);

    // The engine's own scratch root as a whole is never linked: refused,
    // nothing recorded.
    let outside = engine.engine.permissions().scratch_root();
    folders.update(cx, |f, cx| f.link(outside, cx));
    wait_until(cx, &folders, |f| !f.is_busy() && f.error().is_some());
    assert!(folders.read_with(cx, |f, _| f.listed().is_empty()));
    assert!(shown(cx, window, "folders-error"));
}

#[ui::test]
fn an_app_not_offered_the_files_kit_has_no_folders(cx: &mut TestAppContext) {
    let engine = engine();
    let (window, shell) = open(cx, engine.host.clone());
    go(cx, window, &shell, "com.isonomic.hello");
    let tab = shell
        .read_with(cx, |s, _| s.app("com.isonomic.hello").cloned())
        .unwrap();
    wait_until(cx, &tab, |tab| matches!(tab.state(), AppState::Open(_)));
    assert!(tab.read_with(cx, |tab, _| tab.folders().is_none()));
    assert!(!shown(cx, window, "folders-bar"));
    assert_eq!(shell_calls(&engine, "permissions.list"), 0);
}

#[ui::test]
fn the_folders_bar_and_drawer_are_the_windows_not_the_apps(cx: &mut TestAppContext) {
    let engine = engine();
    let (window, shell) = open(cx, engine.host.clone());
    let folders = opened(cx, window, &shell);

    // A press in the app's own view reaches it: the probe works.
    let before = presses();
    click(cx, window, "files-app");
    assert_eq!(presses(), before + 1);

    // The bar and the drawer are outside the app's view, so a press there
    // is never the person acting in the app.
    let before = presses();
    show_drawer(cx, window, &folders);
    click(cx, window, "folders-link");
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    assert_eq!(presses(), before);
    assert!(folders.read_with(cx, |f, _| f.error().is_none()));
}

#[ui::test]
fn a_failed_list_can_be_tried_again(cx: &mut TestAppContext) {
    let engine = engine();
    let down = WireError::new(ErrorCode::Internal, "The engine is busy.");
    engine.engine.fail(Interface::Permissions, down);
    let (window, shell) = open(cx, engine.host.clone());
    let folders = opened(cx, window, &shell);
    assert!(folders.read_with(cx, |f, _| f.error().is_some()));
    show_drawer(cx, window, &folders);
    assert!(shown(cx, window, "folders-list-error"));
    assert!(shown(cx, window, "folders-retry"));
    assert!(!shown(cx, window, "folders-reading"));

    engine.engine.recover(Interface::Permissions);
    click(cx, window, "folders-retry");
    wait_until(cx, &folders, |f| !f.is_busy() && f.error().is_none());
    assert!(shown(cx, window, "folders-none"));
}

#[ui::test]
fn a_folder_picked_in_the_system_picker_is_linked_once(cx: &mut TestAppContext) {
    let engine = engine();
    let (window, shell) = open(cx, engine.host.clone());
    let folders = opened(cx, window, &shell);
    show_drawer(cx, window, &folders);

    // One picker, however often the button is pressed while it is open.
    click(cx, window, "folders-link");
    assert!(cx.did_prompt_for_paths());
    click(cx, window, "folders-link");
    let picked = engine.engine.permissions().scratch_root().join("Picked");
    let answer = picked.clone();
    cx.simulate_path_prompt_response(move |options| {
        assert!(options.directories && !options.files && !options.multiple);
        Some(vec![answer])
    });
    wait_until(cx, &folders, |f| !f.is_busy() && f.listed().len() == 1);
    assert!(!cx.did_prompt_for_paths());
    assert_eq!(shell_calls(&engine, "permissions.grant"), 1);
    assert_eq!(
        folders.read_with(cx, |f, _| f.listed()[0].name.clone()),
        "Picked"
    );
}

#[ui::test]
fn a_cancelled_picker_links_nothing_and_opens_again(cx: &mut TestAppContext) {
    let engine = engine();
    let (window, shell) = open(cx, engine.host.clone());
    let folders = opened(cx, window, &shell);
    show_drawer(cx, window, &folders);

    click(cx, window, "folders-link");
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    // Nothing was started: a grant would have set busy at once.
    assert!(folders.read_with(cx, |f, _| !f.is_busy() && f.error().is_none()));
    assert_eq!(shell_calls(&engine, "permissions.grant"), 0);

    click(cx, window, "folders-link");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
}

#[ui::test]
fn a_folder_picked_during_a_list_is_linked_after_it(cx: &mut TestAppContext) {
    let engine = engine();
    let (window, shell) = open(cx, engine.host.clone());
    let folders = opened(cx, window, &shell);

    // A list is under way when the pick arrives: the folder waits for it.
    let root = engine.engine.permissions().scratch_root();
    folders.update(cx, |f, cx| {
        f.refresh(cx);
        assert!(f.is_busy());
        f.link(root.join("Later"), cx);
    });
    wait_until(cx, &folders, |f| !f.is_busy() && f.listed().len() == 1);
    assert_eq!(shell_calls(&engine, "permissions.grant"), 1);
}

#[ui::test]
fn the_bar_opens_while_the_first_list_is_still_coming(cx: &mut TestAppContext) {
    let engine = engine();
    engine
        .engine
        .slow(Interface::Permissions, Duration::from_millis(300));
    let (window, shell) = open(cx, engine.host.clone());
    go(cx, window, &shell, FILES_APP);
    let tab = shell
        .read_with(cx, |s, _| s.app(FILES_APP).cloned())
        .unwrap();
    wait_until(cx, &tab, |tab| tab.folders().is_some());
    let folders = tab.read_with(cx, |tab, _| tab.folders().cloned()).unwrap();
    assert!(folders.read_with(cx, |f, _| f.is_busy() && f.count().is_none()));

    // No count yet, a spinner beside the button, and the button still opens
    // the drawer.
    assert!(shown(cx, window, "folders-bar-reading"));
    click(cx, window, "folders-open");
    let open = cx
        .update_window(window, |_, window, cx| window.has_active_drawer(cx))
        .unwrap();
    assert!(open);

    wait_until(cx, &folders, |f| !f.is_busy() && f.count() == Some(0));
    assert!(!shown(cx, window, "folders-bar-reading"));
}

#[ui::test]
fn a_folder_linked_in_settings_shows_in_the_bar(cx: &mut TestAppContext) {
    let engine = engine();
    let (window, shell) = open(cx, engine.host.clone());
    let folders = opened(cx, window, &shell);
    cx.update_window(window, |_, window, cx| {
        shell.update(cx, |shell, cx| shell.show_settings(window, cx))
    })
    .unwrap();
    // As the app's page there links one.
    let design = engine.engine.permissions().scratch_root().join("Design");
    let client = engine.engine.client_on(engine._runtime.handle());
    let grant = shell::folders::link_grant(FILES_APP, &design);
    let linked = engine
        ._runtime
        .block_on(async { client.permissions().grant(grant).await });
    linked.expect("linked");
    assert_eq!(folders.read_with(cx, |f, _| f.count()), Some(0));

    go(cx, window, &shell, FILES_APP);
    wait_until(cx, &folders, |f| !f.is_busy() && f.count() == Some(1));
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
