// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Every app of this build in the window, headless, on the SDK's test
//! engine: each opens in its own tab, answers a link, and closes and opens
//! again. Here that is Chat alone; `cargo xtask with-apps` leaves this test
//! as it is, so there it tries the added apps too.

extern crate ui as gpui;

use std::collections::BTreeSet;
use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_app::{MemorySettings, Registration, SettingsStore};
use isonomic_client::Live;
use isonomic_testkit::TestEngine;
use shell::apps::{lineup, link_segment, AppHost, AppState, LINEUP};
use shell::logs::LogSource;
use shell::tabs::SettingsTabs;
use shell::Shell;
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, SharedString,
    TestAppContext, WindowBounds, WindowOptions,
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

struct Harness {
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    _engine: TestEngine,
    _runtime: tokio::runtime::Runtime,
}

fn open(cx: &mut TestAppContext) -> Harness {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    let kept: Arc<dyn SettingsStore> = Arc::new(MemorySettings::default());
    let host = AppHost::new(engine.client_on(runtime.handle()), Arc::clone(&kept));
    let (_, live) = watch::channel(Live::default());
    cx.executor().allow_parking();
    let (window, shell) = cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(1440.), px(900.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| {
                let mut shell = Shell::new(live, Arc::new(NoLogs), cx);
                shell.mount_lineup(lineup(&LINEUP, all()), &host, cx);
                shell.keep_tabs_in(Arc::new(SettingsTabs(kept)), cx);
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

fn all() -> Vec<Registration> {
    let mut apps = vec![isonomic_app::register::<isonomic_chat::Chat>()];
    apps.extend(more_apps::apps());
    apps
}

/// Their ids, in the order they were added.
fn ids() -> Vec<String> {
    all().iter().map(|app| app.manifest().id.clone()).collect()
}

impl Harness {
    fn click(&self, cx: &mut TestAppContext, id: String) {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.click(SharedString::from(id), cx);
            window.render_frame(cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    /// Open a new tab of `app` from the plus, as a person does.
    fn plus(&self, cx: &mut TestAppContext, app: &str) {
        self.click(cx, "new-tab-button".into());
        self.click(cx, format!("new-tab-{app}"));
    }

    fn built(&self, cx: &mut TestAppContext, app: &str) {
        let tab = self
            .shell
            .read_with(cx, |s, _| s.app(app).cloned())
            .unwrap_or_else(|| panic!("{app} is not mounted"));
        isonomic_app::testing::wait_until(cx, &tab, |tab| match tab.state() {
            AppState::Open(_) => true,
            AppState::Failed(error) => panic!("{error}"),
            _ => false,
        });
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            cx.run_until_parked();
            cx.update_window(self.window, |_, window, cx| window.render_frame(cx))
                .unwrap();
        }
    }
}

#[ui::test]
fn every_app_opens_closes_and_opens_again(cx: &mut TestAppContext) {
    let h = open(cx);
    let apps = ids();
    let open_tabs =
        |cx: &mut TestAppContext| h.shell.read_with(cx, |s, _| s.open_tabs()[1..].join(" "));
    for app in &apps {
        h.plus(cx, app);
        h.built(cx, app);
    }
    assert_eq!(open_tabs(cx), apps.join(" "));
    for app in &apps {
        h.click(cx, format!("tab-close-{app}"));
    }
    assert_eq!(open_tabs(cx), "");
    for app in &apps {
        h.plus(cx, app);
        h.built(cx, app);
    }
}

#[ui::test]
fn the_apps_for_the_start_are_built_with_no_tab_open(cx: &mut TestAppContext) {
    let h = open(cx);
    let first = more_apps::at_start();
    cx.update_window(h.window, |_, window, cx| {
        h.shell
            .update(cx, |shell, cx| shell.load_at_start(&first, window, cx))
    })
    .unwrap();
    for app in &first {
        h.built(cx, app);
    }
    h.shell
        .read_with(cx, |s, _| assert_eq!(s.open_tabs().len(), 1));
    for app in ids() {
        h.plus(cx, &app);
        h.built(cx, &app);
    }
}

#[ui::test]
fn a_link_opens_the_app_it_names(cx: &mut TestAppContext) {
    let h = open(cx);
    for app in ids() {
        let link = format!("isonomic://{}/x", link_segment(&app));
        let opened = cx.update_window(h.window, |_, window, cx| {
            h.shell
                .update(cx, |shell, cx| shell.open_link(&link, window, cx))
        });
        assert!(opened.unwrap(), "{app}");
        h.built(cx, &app);
        let selected = h.shell.read_with(cx, |s, _| s.selected_tab().to_owned());
        assert_eq!(selected, app);
    }
}

#[test]
fn a_crash_in_each_added_app_is_blamed_on_it() {
    let crates = more_apps::app_crates();
    let named: Vec<String> = crates.iter().map(|c| c.id.clone()).collect();
    assert_eq!(named, ids()[1..]);
    let own: BTreeSet<_> = crates.iter().map(|c| c.prefix.to_string()).collect();
    assert_eq!(own.len(), crates.len());
}
