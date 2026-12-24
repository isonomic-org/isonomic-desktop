// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Unloading app tabs past the hardware profile's cap, and building an app
//! as the window opens, in a headless window
//! against the SDK testkit. Tiny apps stand in for first-party ones:
//! each draws its name and counts its unloads.

extern crate ui as gpui;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_app::{register, App, AppContext, Capabilities, Manifest, MemorySettings};
use isonomic_client::{Client, Live};
use isonomic_proto::auth::Interface;
use isonomic_proto::{ErrorCode, WireError};
use isonomic_testkit::TestEngine;
use shell::apps::{loaded_cap, AppHost};
use shell::lifecycle::ASK_AGAIN;
use shell::logs::LogSource;
use shell::Shell;
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{
    div, px, size, AnyView, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, FocusHandle,
    IntoElement, ParentElement as _, Point, Render, TestAppContext, Window, WindowBounds,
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

macro_rules! probe {
    ($name:ident, $id:literal, $unloads:ident) => {
        static $unloads: AtomicUsize = AtomicUsize::new(0);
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
            fn build(_: AppContext, window: &mut Window, app: &mut ui::App) -> AnyView {
                // As an app does that is ready to type in.
                app.focus_handle().focus(window, app);
                app.new(|_| $name).into()
            }
            fn on_unload(&mut self) {
                $unloads.fetch_add(1, Ordering::SeqCst);
            }
        }
        impl Render for $name {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child(stringify!($name))
            }
        }
    };
}

probe!(Alpha, "com.isonomic.test-alpha", ALPHA_UNLOADS);
probe!(Beta, "com.isonomic.test-beta", BETA_UNLOADS);
probe!(Delta, "com.isonomic.test-delta", DELTA_UNLOADS);
probe!(Epsilon, "com.isonomic.test-epsilon", EPSILON_UNLOADS);
probe!(Zeta, "com.isonomic.test-zeta", ZETA_UNLOADS);
probe!(Gamma, "com.isonomic.test-gamma", GAMMA_UNLOADS);

const ALPHA: &str = "com.isonomic.test-alpha";
const BETA: &str = "com.isonomic.test-beta";
const GAMMA: &str = "com.isonomic.test-gamma";
const DELTA: &str = "com.isonomic.test-delta";
const EPSILON: &str = "com.isonomic.test-epsilon";
const ZETA: &str = "com.isonomic.test-zeta";

struct Harness {
    engine: TestEngine,
    client: Client,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    runtime: tokio::runtime::Runtime,
}

fn open(cx: &mut TestAppContext) -> Harness {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    let client = engine.client_on(runtime.handle());
    let host = AppHost::new(client.clone(), Arc::new(MemorySettings::default()));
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
                shell.mount(register::<Alpha>(), host.clone(), cx);
                shell.mount(register::<Beta>(), host.clone(), cx);
                shell.mount(register::<Gamma>(), host.clone(), cx);
                shell.mount(register::<Delta>(), host.clone(), cx);
                shell.mount(register::<Epsilon>(), host.clone(), cx);
                shell.mount(register::<Zeta>(), host.clone(), cx);
                shell
            })
        })
        .expect("open test window")
    });
    Harness {
        engine,
        client,
        window,
        shell,
        runtime,
    }
}

impl Harness {
    /// Open the tab of `id` and wait until its app is built.
    fn open_app(&self, cx: &mut TestAppContext, id: &str) {
        let rail = ui::SharedString::from(format!("rail-{id}"));
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.click(rail.clone(), cx);
        })
        .unwrap();
        let tab = self.shell.read_with(cx, |s, _| s.app(id).cloned()).unwrap();
        isonomic_app::testing::wait_until(cx, &tab, |tab| {
            matches!(tab.state(), shell::apps::AppState::Open(_))
        });
    }

    fn loaded(&self, cx: &mut TestAppContext, id: &str) -> bool {
        let tab = self.shell.read_with(cx, |s, _| s.app(id).cloned()).unwrap();
        tab.read_with(cx, |tab, _| tab.is_loaded())
    }

    fn wait_connected(&self, connected: bool) {
        let mut live = self.client.live();
        let changed = live.wait_for(|live| live.connected == connected);
        self.runtime.block_on(changed).unwrap();
    }

    /// Put the keyboard somewhere, as a person typing has it.
    fn type_somewhere(&self, cx: &mut TestAppContext) -> FocusHandle {
        cx.update_window(self.window, |_, window, cx| {
            let typing = cx.focus_handle();
            typing.focus(window, cx);
            typing
        })
        .unwrap()
    }

    fn still_typing(&self, cx: &mut TestAppContext, typing: &FocusHandle) {
        cx.update_window(self.window, |_, window, _| {
            assert!(typing.is_focused(window))
        })
        .unwrap();
    }

    fn grants(&self) -> usize {
        let calls = self.engine.calls();
        calls.iter().filter(|c| c.method == "apps.grant").count()
    }
}

#[test]
fn the_cap_follows_the_supervisor_spec() {
    assert_eq!(loaded_cap("low"), Some(2));
    assert_eq!(loaded_cap("standard"), Some(4));
    assert_eq!(loaded_cap("high"), None);
}

#[ui::test]
fn past_the_cap_the_least_recently_opened_app_is_unloaded(cx: &mut TestAppContext) {
    let h = open(cx);
    h.shell.update(cx, |shell, cx| {
        let low: BoxFuture<'static, Result<String, String>> =
            Box::pin(async { Ok("low".to_string()) });
        shell.follow_profile(low, cx)
    });
    cx.run_until_parked();

    h.open_app(cx, ALPHA);
    h.open_app(cx, BETA);
    assert!(h.loaded(cx, ALPHA) && h.loaded(cx, BETA));
    assert_eq!(ALPHA_UNLOADS.load(Ordering::SeqCst), 0);

    // A third app: Alpha, opened longest ago, is told and unloaded.
    h.open_app(cx, GAMMA);
    assert!(!h.loaded(cx, ALPHA));
    assert!(h.loaded(cx, BETA) && h.loaded(cx, GAMMA));
    assert_eq!(ALPHA_UNLOADS.load(Ordering::SeqCst), 1);

    // Reopening Alpha builds it again without a new grant, and Beta goes.
    h.open_app(cx, ALPHA);
    assert!(!h.loaded(cx, BETA));
    assert!(h.loaded(cx, ALPHA) && h.loaded(cx, GAMMA));
    assert_eq!(BETA_UNLOADS.load(Ordering::SeqCst), 1);
    assert_eq!(GAMMA_UNLOADS.load(Ordering::SeqCst), 0);
    assert_eq!(h.grants(), 3);
}

/// Wait, on the test's clock, until the app with `id` is built.
fn wait_built(h: &Harness, cx: &mut TestAppContext, id: &str) {
    let tab = h.shell.read_with(cx, |s, _| s.app(id).cloned()).unwrap();
    isonomic_app::testing::wait_until(cx, &tab, |tab| {
        matches!(tab.state(), shell::apps::AppState::Open(_))
    });
}

fn load_at_start(h: &Harness, cx: &mut TestAppContext, ids: &[&str]) {
    let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
    cx.update_window(h.window, |_, window, cx| {
        h.shell
            .update(cx, |shell, cx| shell.load_at_start(&ids, window, cx))
    })
    .unwrap();
}

#[ui::test]
fn an_app_is_built_at_the_start_without_its_tab_and_is_the_first_to_go(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let h = open(cx);
    h.shell.update(cx, |s, cx| s.set_loaded_cap(Some(2), cx));
    let before = h.shell.read_with(cx, |s, _| s.selected_tab().to_string());
    let typing = h.type_somewhere(cx);
    load_at_start(&h, cx, &[DELTA, "com.isonomic.not-here"]);
    wait_built(&h, cx, DELTA);
    // The keyboard stays where the person had it, though Delta asked.
    h.still_typing(cx, &typing);
    h.shell.read_with(cx, |s, _| {
        assert_eq!(s.selected_tab(), before);
        assert!(!s.open_tabs().contains(&DELTA));
    });
    assert!(!h.loaded(cx, EPSILON) && !h.loaded(cx, ZETA));

    // It counts towards the cap, as the one opened longest ago.
    h.open_app(cx, EPSILON);
    assert!(h.loaded(cx, DELTA));
    h.open_app(cx, ZETA);
    assert!(!h.loaded(cx, DELTA));

    // Its tab opens as any other's, on the token it has.
    h.open_app(cx, DELTA);
    assert_eq!(h.grants(), 3);
}

#[ui::test]
fn an_app_built_at_the_start_waits_for_the_engine_and_asks_again(cx: &mut TestAppContext) {
    // The connection comes and goes on the client's own thread.
    cx.executor().allow_parking();
    let h = open(cx);
    let refused = WireError::new(ErrorCode::Internal, "starting");
    h.engine.fail(Interface::Apps, refused);
    h.wait_connected(true);
    h.engine.go_offline();
    h.wait_connected(false);
    load_at_start(&h, cx, &[DELTA]);
    cx.run_until_parked();
    assert_eq!(h.grants(), 0);

    // Connected, but the grant fails: said in its tab, and asked again.
    h.engine.go_online();
    let tab = h.shell.read_with(cx, |s, _| s.app(DELTA).cloned()).unwrap();
    isonomic_app::testing::wait_until(cx, &tab, |tab| {
        matches!(tab.state(), shell::apps::AppState::Failed(_))
    });
    // Its tab opened and closed meanwhile: it is built all the same, and
    // still counted.
    h.shell.update(cx, |s, cx| s.set_loaded_cap(Some(2), cx));
    cx.update_window(h.window, |_, window, cx| {
        h.shell.update(cx, |shell, cx| {
            shell.open_app(DELTA, window, cx);
            assert!(shell.close_tab(DELTA, window, cx));
        })
    })
    .unwrap();
    let typing = h.type_somewhere(cx);
    h.engine.recover(Interface::Apps);
    cx.executor().advance_clock(ASK_AGAIN);
    wait_built(&h, cx, DELTA);
    h.still_typing(cx, &typing);
    h.open_app(cx, EPSILON);
    h.open_app(cx, ZETA);
    assert!(!h.loaded(cx, DELTA));
}
