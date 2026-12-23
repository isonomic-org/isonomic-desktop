// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's keys, pressed in a headless window: the open tabs' move
//! between and close the tabs, and leave them alone while something else is
//! in front; the search box and Settings open with theirs.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use isonomic_app::MemorySettings;
use isonomic_client::Live;
use isonomic_testkit::TestEngine;
use shell::apps::{lineup, AppHost, LINEUP};
use shell::install::ModelSource;
use shell::logs::LogSource;
use shell::Shell;
use tokio::sync::watch;
use ui::component::WindowExt as _;
use ui::test::TestWindowExt as _;
use ui::{AnyWindowHandle, AppContext as _, Entity, SharedString, TestAppContext, WindowOptions};

use crate::parts::{
    bind_keys, commands, on_shell_keys, CLOSE_TAB_KEY, FIND_KEY, NEXT_TAB_KEY, PREVIOUS_TAB_KEY,
    QUIT_KEY, SETTINGS_KEY,
};
use crate::window_settings::{ask_to_quit, closed};
use crate::Quit;

struct Idle;

impl LogSource for Idle {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

impl ModelSource for Idle {
    fn installed(&self, _: &str) -> BoxFuture<'static, Result<bool, String>> {
        Box::pin(async { Ok(false) })
    }

    fn download(
        &self,
        _: &str,
    ) -> BoxStream<'static, Result<isonomic_proto::models::DownloadProgress, String>> {
        Box::pin(futures::stream::pending())
    }

    fn cancel_download(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

struct Keys {
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    _engine: TestEngine,
    _runtime: tokio::runtime::Runtime,
}

impl Keys {
    /// A window with Agent and Docs open, Docs on screen.
    fn new(cx: &mut TestAppContext) -> Self {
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
            let (window, shell) = ui::open_window(WindowOptions::default(), cx, |_, cx| {
                cx.new(|cx| {
                    let mut shell = Shell::new(live, Arc::new(Idle), cx);
                    shell.mount_lineup(lineup(&LINEUP, Vec::new()), &host, cx);
                    shell.offer_settings(Arc::new(MemorySettings::default()), cx);
                    shell.offer_commands(commands());
                    shell
                })
            })
            .expect("open test window");
            bind_keys(cx);
            on_shell_keys(window, &shell, cx);
            (window, shell)
        });
        let keys = Self {
            window,
            shell,
            _engine: engine,
            _runtime: runtime,
        };
        for id in ["agent", "docs"] {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.click(SharedString::from(format!("rail-com.isonomic.{id}")), cx);
                window.render_frame(cx);
            })
            .unwrap();
        }
        assert_eq!(keys.now(cx), ("docs".into(), 3));
        keys
    }

    /// Press `key`; the tab on screen after it, and how many are open.
    fn press(&self, cx: &mut TestAppContext, key: &str) -> (String, usize) {
        cx.simulate_keystrokes(self.window, key);
        cx.run_until_parked();
        self.now(cx)
    }

    fn now(&self, cx: &mut TestAppContext) -> (String, usize) {
        self.shell.read_with(cx, |shell, _| {
            let id = shell.selected_tab().trim_start_matches("com.isonomic.");
            (id.to_owned(), shell.open_tabs().len())
        })
    }

    fn nothing_moves(&self, cx: &mut TestAppContext) {
        let before = self.now(cx);
        for key in [NEXT_TAB_KEY, PREVIOUS_TAB_KEY, CLOSE_TAB_KEY] {
            assert_eq!(self.press(cx, key), before, "{key}");
        }
    }
}

#[ui::test]
fn the_keys_go_round_the_tabs_and_close_the_one_on_screen(cx: &mut TestAppContext) {
    let keys = Keys::new(cx);
    assert_eq!(keys.press(cx, NEXT_TAB_KEY), ("home".into(), 3));
    assert_eq!(keys.press(cx, PREVIOUS_TAB_KEY), ("docs".into(), 3));
    assert_eq!(keys.press(cx, PREVIOUS_TAB_KEY), ("agent".into(), 3));
    assert_eq!(keys.press(cx, CLOSE_TAB_KEY), ("docs".into(), 2));
    assert_eq!(keys.press(cx, CLOSE_TAB_KEY), ("home".into(), 1));
    assert_eq!(keys.press(cx, CLOSE_TAB_KEY), ("home".into(), 1));
}

#[ui::test]
fn a_dialog_keeps_the_keys_from_the_tabs(cx: &mut TestAppContext) {
    let keys = Keys::new(cx);
    cx.update_window(keys.window, |_, window, cx| {
        window.open_dialog(cx, |dialog, _, _| dialog.title("A question"));
        window.render_frame(cx);
    })
    .unwrap();
    keys.nothing_moves(cx);
    cx.update_window(keys.window, |_, window, cx| window.close_dialog(cx))
        .unwrap();
    assert_eq!(keys.press(cx, CLOSE_TAB_KEY), ("agent".into(), 2));
}

#[ui::test]
fn a_drawer_keeps_the_keys_from_the_tabs(cx: &mut TestAppContext) {
    let keys = Keys::new(cx);
    cx.update_window(keys.window, |_, window, cx| {
        window.open_drawer(cx, |drawer, _, _| drawer.title("Folders"));
        window.render_frame(cx);
    })
    .unwrap();
    keys.nothing_moves(cx);
    cx.update_window(keys.window, |_, window, cx| window.close_drawer(cx))
        .unwrap();
    assert_eq!(keys.press(cx, CLOSE_TAB_KEY), ("agent".into(), 2));
}

#[ui::test]
fn a_model_install_keeps_the_keys_from_the_tabs(cx: &mut TestAppContext) {
    let keys = Keys::new(cx);
    let _answer = keys.shell.update(cx, |shell, cx| {
        shell.install_model("a-model".into(), "Docs".into(), Arc::new(Idle), cx)
    });
    keys.nothing_moves(cx);
}

#[ui::test]
fn the_search_box_opens_by_its_key_and_runs_the_windows_commands(cx: &mut TestAppContext) {
    let keys = Keys::new(cx);
    // A drawer goes first, or the tab would stay.
    cx.update_window(keys.window, |_, window, cx| {
        window.open_drawer(cx, |drawer, _, _| drawer.title("Folders"));
    })
    .unwrap();
    keys.press(cx, FIND_KEY);
    for key in "c l o s e space t h e enter".split(' ') {
        keys.press(cx, key);
    }
    assert_eq!(keys.now(cx), ("agent".into(), 2));
}

#[ui::test]
fn settings_opens_by_its_key(cx: &mut TestAppContext) {
    let keys = Keys::new(cx);
    keys.press(cx, SETTINGS_KEY);
    assert!(keys
        .shell
        .read_with(cx, |shell, _| shell.settings().is_some()));
}

#[ui::test]
fn every_command_has_an_icon(_: &mut TestAppContext) {
    for command in commands() {
        let path = format!("icons/{}.svg", command.icon);
        assert!(
            ui::assets::IconName::ALL
                .iter()
                .any(|icon| icon.path().as_ref() == path),
            "{} names no icon: {}",
            command.name,
            command.icon
        );
    }
}

#[ui::test]
fn the_question_before_quitting_shows_when_a_key_asks_it(cx: &mut TestAppContext) {
    let keys = Keys::new(cx);
    let window = keys.window;
    let quits = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&quits);
    cx.update(|cx| {
        cx.on_action(move |_: &Quit, cx| {
            let count = Arc::clone(&count);
            let quit = move |_: &mut ui::App| {
                count.fetch_add(1, Ordering::SeqCst);
            };
            ask_to_quit(window, quit, cx)
        });
    });
    keys.press(cx, QUIT_KEY);
    let asked = cx.update_window(keys.window, |_, window, cx| window.has_active_dialog(cx));
    assert!(asked.unwrap(), "no question was asked");
    assert_eq!(quits.load(Ordering::SeqCst), 0);
}

#[ui::test]
fn closing_the_window_quits_when_it_is_not_kept_running(cx: &mut TestAppContext) {
    let keys = Keys::new(cx);
    let quits = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&quits);
    cx.update(|cx| {
        cx.on_action(move |_: &Quit, _| {
            count.fetch_add(1, Ordering::SeqCst);
        });
    });
    cx.update_window(keys.window, |_, window, cx| {
        window.activate_window();
        window.on_window_should_close(cx, |_, cx| {
            closed(false, cx);
            false
        });
    })
    .unwrap();
    cx.run_until_parked();
    ui::VisualTestContext::from_window(keys.window, cx).simulate_close();
    cx.run_until_parked();
    assert_eq!(quits.load(Ordering::SeqCst), 1);
}
