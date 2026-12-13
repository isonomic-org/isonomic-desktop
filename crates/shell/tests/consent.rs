// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What an app asks for, shown before it is let in, in a headless window
//! against the in-memory engine: nothing reaches the engine until the
//! person allows it; Not now gives the app nothing and can be looked at
//! again; a yes is kept, so the next window opens the app straight away,
//! until the app asks for more.

extern crate ui as gpui;

use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_app::testing::wait_until;
use isonomic_app::{register, App, AppContext, Manifest, MemorySettings, SettingsStore};
use isonomic_client::Live;
use isonomic_proto::manifest::{AgentsAccess, ModelAccess};
use isonomic_proto::Capabilities;
use isonomic_testkit::TestEngine;
use shell::apps::{asks, AppHost, AppState, AppTab};
use shell::logs::LogSource;
use shell::Shell;
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{
    div, px, size, AnyView, AnyWindowHandle, AppContext as _, Bounds, Context, Entity,
    InteractiveElement as _, IntoElement, Point, Render, Styled as _, TestAppContext,
    TestSupportExt as _, Window, WindowBounds, WindowOptions,
};

const ASKING: &str = "com.isonomic.consent-check";

struct Asking;

impl Render for Asking {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().id("asking-app").test_support().size_full()
    }
}

impl App for Asking {
    fn manifest() -> Manifest {
        Manifest {
            id: ASKING.into(),
            name: "Consent check".into(),
            version: "0.3.0".into(),
            icon: "chat".into(),
            capabilities: Capabilities {
                models: Some(ModelAccess {
                    any: true,
                    ..Default::default()
                }),
                agents: Some(AgentsAccess {
                    kits: vec!["files".into(), "web".into()],
                }),
                ..Default::default()
            },
            schemas: vec![],
        }
    }

    fn build(_: AppContext, _: &mut Window, app: &mut ui::App) -> AnyView {
        app.new(|_| Asking).into()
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
    runtime: tokio::runtime::Runtime,
}

fn engine() -> Engine {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    Engine { engine, runtime }
}

impl Engine {
    fn host(&self, settings: Arc<MemorySettings>) -> AppHost {
        AppHost::new(self.engine.client_on(self.runtime.handle()), settings).asking_first()
    }

    fn grants(&self) -> usize {
        let calls = self.engine.calls();
        calls.iter().filter(|c| c.method == "apps.grant").count()
    }
}

fn open(cx: &mut TestAppContext, host: AppHost) -> (AnyWindowHandle, Entity<AppTab>) {
    let (_, live) = watch::channel(Live::default());
    let (window, shell) = cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(900.), px(700.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| {
                let mut shell = Shell::new(live, Arc::new(NoLogs), cx);
                shell.mount(register::<Asking>(), host, cx);
                shell
            })
        })
        .expect("open test window")
    });
    let shell: Entity<Shell> = shell;
    // The engine answers on its own runtime's threads.
    cx.executor().allow_parking();
    click(cx, window, &format!("rail-{ASKING}"));
    let tab = shell.read_with(cx, |s, _| s.app(ASKING).cloned()).unwrap();
    (window, tab)
}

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

#[ui::test]
fn an_app_is_let_in_only_after_the_person_allows_what_it_asks_for(cx: &mut TestAppContext) {
    let engine = engine();
    let settings = Arc::new(MemorySettings::default());
    let (window, tab) = open(cx, engine.host(Arc::clone(&settings)));
    cx.run_until_parked();

    // The manifest, line by line; the engine has not been asked.
    assert!(tab.read_with(cx, |t, _| t.state().is_asking()));
    assert!(shown(cx, window, "app-asks"));
    for ask in ["models", "agents", "kit-files", "kit-web"] {
        assert!(shown(cx, window, &format!("app-ask-{ask}")), "{ask}");
    }
    assert!(!shown(cx, window, "asking-app"));
    assert_eq!(engine.grants(), 0);

    // Not now: still nothing granted, and the person can look again.
    click(cx, window, "app-asks-decline");
    cx.run_until_parked();
    assert!(shown(cx, window, "app-declined"));
    assert_eq!(engine.grants(), 0);
    // Choosing the tab again does not grant it either.
    cx.update_window(window, |_, window, cx| {
        tab.update(cx, |tab, cx| tab.activate(window, cx))
    })
    .unwrap();
    assert!(shown(cx, window, "app-declined"));
    assert_eq!(engine.grants(), 0);
    click(cx, window, "app-asks-review");
    assert!(shown(cx, window, "app-asks"));

    // Allow: granted once, opened, and the yes is kept.
    click(cx, window, "app-asks-allow");
    wait_until(cx, &tab, |tab| matches!(tab.state(), AppState::Open(_)));
    assert!(shown(cx, window, "asking-app"));
    assert_eq!(engine.grants(), 1);
    assert!(asks::approved(settings.as_ref(), &Asking::manifest()));
}

#[ui::test]
fn a_kept_yes_opens_the_app_straight_away(cx: &mut TestAppContext) {
    let engine = engine();
    let settings = Arc::new(MemorySettings::default());
    asks::remember(settings.as_ref(), &Asking::manifest());
    let (window, tab) = open(cx, engine.host(settings));
    wait_until(cx, &tab, |tab| matches!(tab.state(), AppState::Open(_)));
    assert!(!shown(cx, window, "app-asks"));
    assert_eq!(engine.grants(), 1);
}

#[ui::test]
fn an_app_that_asks_for_more_is_asked_about_again(cx: &mut TestAppContext) {
    let engine = engine();
    let settings = Arc::new(MemorySettings::default());
    // The person once let in a version that asked only for models.
    let mut earlier = Asking::manifest();
    earlier.capabilities.agents = None;
    asks::remember(settings.as_ref(), &earlier);
    let kept = settings.get(asks::WINDOW_SETTINGS, &format!("approved.{ASKING}"));
    assert!(kept.is_some());
    let (window, tab) = open(cx, engine.host(settings));
    cx.run_until_parked();
    assert!(tab.read_with(cx, |t, _| t.state().is_asking()));
    assert!(shown(cx, window, "app-ask-kit-web"));
    assert_eq!(engine.grants(), 0);
}

#[ui::test]
fn an_app_that_asks_for_less_opens_straight_away(cx: &mut TestAppContext) {
    let engine = engine();
    let settings = Arc::new(MemorySettings::default());
    // The person once let in a version that also asked for the mail tools.
    let mut earlier = Asking::manifest();
    if let Some(agents) = earlier.capabilities.agents.as_mut() {
        agents.kits.push("mail".into());
    }
    asks::remember(settings.as_ref(), &earlier);
    let (window, tab) = open(cx, engine.host(settings));
    wait_until(cx, &tab, |tab| matches!(tab.state(), AppState::Open(_)));
    assert!(!shown(cx, window, "app-asks"));
    assert_eq!(engine.grants(), 1);
}
