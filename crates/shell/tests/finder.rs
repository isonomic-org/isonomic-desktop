// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's search box in a headless window: what it lists, opening an
//! app, a Settings page and running a command from it, and closing it.

extern crate ui as gpui;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_app::{MemorySettings, SettingsStore};
use isonomic_client::Live;
use isonomic_testkit::TestEngine;
use shell::apps::{lineup, AppHost, LINEUP};
use shell::finder::{Command, DIALOG};
use shell::logs::LogSource;
use shell::state::ReportState;
use shell::Shell;
use tokio::sync::watch;
use ui::component::WindowExt as _;
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Modifiers, Point, SharedString,
    TestAppContext, WindowBounds, WindowOptions,
};

ui::actions!(finder_test, [Ring]);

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

/// A window with the lineup's places, one command, and Settings when
/// `settings`.
fn open(cx: &mut TestAppContext, settings: bool) -> Harness {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    let kept: Arc<dyn SettingsStore> = Arc::new(MemorySettings::default());
    let host = AppHost::new(engine.client_on(runtime.handle()), Arc::clone(&kept));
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
                shell.mount_lineup(lineup(&LINEUP, Vec::new()), &host, cx);
                if settings {
                    shell.offer_settings(kept, cx);
                }
                shell.offer_commands(vec![Command {
                    name: "Ring the bell",
                    icon: "notification",
                    keys: Some("cmd-shift-b"),
                    action: Box::new(Ring),
                }]);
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
    fn find(&self, cx: &mut TestAppContext) {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            self.shell
                .update(cx, |shell, cx| shell.open_finder(window, cx));
            window.render_frame(cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.window, keys);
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

    /// The dialog on show, by its name, and the tab in front.
    fn state(&self, cx: &mut TestAppContext) -> (Option<String>, String) {
        let state = cx
            .update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                Shell::report_state(&self.shell, window, cx)
            })
            .unwrap();
        (state.dialog, state.route)
    }

    fn selected(&self, cx: &mut TestAppContext) -> String {
        self.shell
            .read_with(cx, |shell, _| shell.selected_tab().to_owned())
    }
}

#[ui::test]
fn typing_an_apps_name_and_enter_opens_it(cx: &mut TestAppContext) {
    let h = open(cx, true);
    h.find(cx);
    assert_eq!(h.state(cx).0.as_deref(), Some(DIALOG));
    h.keys(cx, "s t u d i o enter");
    assert_eq!(h.state(cx).0, None, "the box closes");
    assert_eq!(h.selected(cx), "com.isonomic.studio");
}

#[ui::test]
fn a_settings_page_opens_from_an_app_and_an_app_from_settings(cx: &mut TestAppContext) {
    let h = open(cx, true);
    h.click(cx, "rail-com.isonomic.docs");
    h.find(cx);
    h.keys(cx, "n o t i f i c a t i o n s enter");
    assert_eq!(h.state(cx).1, "settings/notifications");
    // The tab behind Settings is a choice like any other.
    h.find(cx);
    h.keys(cx, "d o c s enter");
    assert!(h.shell.read_with(cx, |shell, _| shell.settings().is_none()));
    assert_eq!(h.selected(cx), "com.isonomic.docs");
}

#[ui::test]
fn without_settings_its_pages_are_not_listed(cx: &mut TestAppContext) {
    let h = open(cx, false);
    h.find(cx);
    h.keys(cx, "n o t i f i c a t i o n s enter");
    assert_eq!(h.state(cx).0.as_deref(), Some(DIALOG), "nothing to open");
}

#[ui::test]
fn a_command_runs_once_the_box_is_away(cx: &mut TestAppContext) {
    let h = open(cx, true);
    let rung = Arc::new(AtomicUsize::new(0));
    let bell = Arc::clone(&rung);
    let window = h.window;
    cx.update(|cx| {
        cx.on_action(move |_: &Ring, _| {
            bell.fetch_add(1, Ordering::SeqCst);
        });
    });
    h.find(cx);
    h.keys(cx, "b e l l enter");
    assert_eq!(rung.load(Ordering::SeqCst), 1);
    assert!(!cx
        .update_window(window, |_, window, cx| window.has_active_dialog(cx))
        .unwrap());
}

#[ui::test]
fn escape_and_a_click_outside_close_it_and_focus_goes_back(cx: &mut TestAppContext) {
    let h = open(cx, true);
    h.click(cx, "rail-com.isonomic.docs");
    let focused = |cx: &mut TestAppContext| {
        cx.update_window(h.window, |_, window, cx| window.focused(cx))
            .unwrap()
    };
    cx.update_window(h.window, |_, window, cx| {
        h.shell.update(cx, |shell, cx| shell.focus_rail(window, cx))
    })
    .unwrap();
    let before = focused(cx);
    assert!(before.is_some());
    h.find(cx);
    assert_ne!(focused(cx), before);
    h.keys(cx, "v o i c e escape");
    assert_eq!(h.state(cx), (None, "tab/com.isonomic.docs".into()));
    assert_eq!(focused(cx), before);
    h.find(cx);
    ui::VisualTestContext::from_window(h.window, cx)
        .simulate_click(Point::new(px(20.), px(700.)), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(h.state(cx).0, None);
    assert_eq!(focused(cx), before);
}

#[ui::test]
fn it_waits_for_a_dialog_and_does_not_open_twice(cx: &mut TestAppContext) {
    let h = open(cx, true);
    cx.update_window(h.window, |_, window, cx| {
        window.open_dialog(cx, |dialog, _, _| dialog.title("A question"));
    })
    .unwrap();
    h.find(cx);
    assert_eq!(h.state(cx).0.as_deref(), Some("dialog"));
    h.keys(cx, "escape");
    h.find(cx);
    h.find(cx);
    h.keys(cx, "escape");
    assert_eq!(h.state(cx).0, None, "one box, one Escape");
}

#[ui::test]
fn a_drawer_goes_with_the_screen_it_belongs_to(cx: &mut TestAppContext) {
    let h = open(cx, true);
    h.click(cx, "rail-com.isonomic.docs");
    cx.update_window(h.window, |_, window, cx| {
        window.open_drawer(cx, |drawer, _, _| drawer.title("Folders"));
    })
    .unwrap();
    h.find(cx);
    h.keys(cx, "v o i c e enter");
    assert_eq!(h.selected(cx), "com.isonomic.voice");
    assert!(!cx
        .update_window(h.window, |_, window, cx| window.has_active_drawer(cx))
        .unwrap());
}
