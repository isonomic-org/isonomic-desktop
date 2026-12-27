// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's keys, pressed in a headless window: the open tabs' move
//! between and close the tabs, and leave them alone while something else is
//! in front; the search box and Settings open with theirs.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use isonomic_app::{MemorySettings, Registration};
use isonomic_chat::{ChatShell, Route};
use isonomic_client::Live;
use isonomic_testkit::TestEngine;
use shell::apps::{lineup, AppHost, AppState, LINEUP};
use shell::finder::{DIALOG, KEY};
use shell::install::ModelSource;
use shell::logs::LogSource;
use shell::state::ReportState as _;
use shell::Shell;
use tokio::sync::watch;
use ui::component::WindowExt as _;
use ui::test::TestWindowExt as _;
use ui::{
    point, px, AnyWindowHandle, AppContext as _, Entity, Focusable as _, SharedString,
    TestAppContext, WindowOptions,
};

use crate::commands::{
    bind_keys, commands, offer, on_shell_keys, session_link, CLOSE_TAB_KEY, HIDE_KEY, NEXT_TAB_KEY,
    PREVIOUS_TAB_KEY, QUIT_KEY, SETTINGS_KEY,
};
use crate::window_settings::{ask_to_quit, closed};
use crate::{Hide, Quit};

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
    engine: TestEngine,
    runtime: tokio::runtime::Runtime,
}

impl Keys {
    /// A window with Agent and Docs open, Docs on screen.
    fn new(cx: &mut TestAppContext) -> Self {
        Self::with(Vec::new(), cx)
    }

    /// The same, with `apps` in place of their placeholders.
    fn with(apps: Vec<Registration>, cx: &mut TestAppContext) -> Self {
        // The engine answers the search box on a thread of its own.
        cx.executor().allow_parking();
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
            let (window, shell) = ui::open_window(WindowOptions::default(), cx, |_, cx| {
                cx.new(|cx| {
                    let mut shell = Shell::new(live, Arc::new(Idle), cx);
                    shell.mount_lineup(lineup(&LINEUP, apps), &host, cx);
                    shell.offer_settings(Arc::new(MemorySettings::default()), cx);
                    shell.find_sessions(client.agents(), session_link);
                    offer(&mut shell);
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
            engine,
            runtime,
        };
        for id in ["agent", "docs"] {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.click("new-tab-button", cx);
                window.render_frame(cx);
                window.click(SharedString::from(format!("new-tab-com.isonomic.{id}")), cx);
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

    /// The name of the dialog on show.
    fn dialog(&self, cx: &mut TestAppContext) -> Option<String> {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            Shell::report_state(&self.shell, window, cx).dialog
        })
        .unwrap()
    }

    /// Open Chat's tab; its shell once it is built.
    fn chat(&self, cx: &mut TestAppContext) -> Entity<ChatShell> {
        cx.executor().allow_parking();
        cx.update_window(self.window, |_, window, cx| {
            self.shell.update(cx, |shell, cx| {
                assert!(shell.open_app("com.isonomic.chat", window, cx));
            });
        })
        .unwrap();
        let tab = self
            .shell
            .read_with(cx, |shell, _| shell.app("com.isonomic.chat").cloned())
            .expect("Chat has a place in the window");
        for _ in 0..500 {
            cx.run_until_parked();
            let view = tab.read_with(cx, |tab, _| match tab.state() {
                AppState::Open(app) => app.view().downcast::<isonomic_chat::Chat>().ok(),
                _ => None,
            });
            if let Some(chat) = view {
                return chat.read_with(cx, |chat, _| chat.shell().clone());
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("Chat did not open");
    }

    /// The box's key opens the window's box, not Chat's own search, and
    /// Escape puts it away.
    fn opens_over_chat(&self, chat: &Entity<ChatShell>, cx: &mut TestAppContext) {
        assert_eq!(self.dialog(cx), None);
        self.press(cx, KEY);
        assert_eq!(self.dialog(cx).as_deref(), Some(DIALOG));
        assert!(!chat.read_with(cx, |chat, _| chat.is_searching()));
        self.press(cx, "escape");
        assert_eq!(self.dialog(cx), None);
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
    keys.press(cx, KEY);
    for key in "c l o s e space t h e enter".split(' ') {
        keys.press(cx, key);
    }
    assert_eq!(keys.now(cx), ("agent".into(), 2));
}

#[ui::test]
fn the_search_boxs_key_closes_it_again(cx: &mut TestAppContext) {
    let keys = Keys::new(cx);
    keys.press(cx, KEY);
    assert_eq!(keys.dialog(cx).as_deref(), Some(DIALOG));
    // A click beside the words leaves the cursor in the field.
    keys.press(cx, "a");
    cx.update_window(keys.window, |_, window, cx| {
        let field = window.focused(cx);
        window.click_at("finder", point(px(12.), px(12.)), cx);
        window.render_frame(cx);
        assert_ne!(window.focused(cx), field);
    })
    .unwrap();
    cx.run_until_parked();
    keys.press(cx, KEY);
    assert_eq!(keys.dialog(cx), None);
    keys.press(cx, KEY);
    assert_eq!(keys.dialog(cx).as_deref(), Some(DIALOG));
    // A question over the box is answered first.
    ask(&keys, cx);
    keys.press(cx, KEY);
    keys.press(cx, "escape");
    assert_eq!(keys.dialog(cx).as_deref(), Some(DIALOG), "the box is under");
    keys.press(cx, KEY);
    assert_eq!(keys.dialog(cx), None);
}

#[ui::test]
fn the_search_boxs_key_does_nothing_over_a_dialog_or_an_install(cx: &mut TestAppContext) {
    let keys = Keys::new(cx);
    ask(&keys, cx);
    keys.press(cx, KEY);
    assert_eq!(keys.dialog(cx).as_deref(), Some("dialog"));
    keys.press(cx, "escape");
    let _answer = keys.shell.update(cx, |shell, cx| {
        shell.install_model("a-model".into(), "Docs".into(), Arc::new(Idle), cx)
    });
    keys.press(cx, KEY);
    assert_eq!(keys.dialog(cx), None);
}

#[ui::test]
fn the_boxs_other_keys_and_the_look_commands_work_from_the_keyboard(cx: &mut TestAppContext) {
    let keys = Keys::new(cx);
    keys.press(cx, KEY);
    for key in "> d a r k".split(' ') {
        keys.press(cx, key);
    }
    let first = if cfg!(target_os = "macos") {
        "cmd-1"
    } else {
        "ctrl-1"
    };
    keys.press(cx, first);
    assert_eq!(keys.dialog(cx), None);
    let mode = keys.shell.read_with(cx, |shell, cx| {
        let model = shell.settings_model().unwrap().read(cx);
        model.text("appearance.mode", "").to_owned()
    });
    assert_eq!(mode, "dark");
    keys.press(cx, KEY);
    for key in "h o t k e y s enter".split(' ') {
        keys.press(cx, key);
    }
    let page = keys.shell.read_with(cx, |shell, cx| {
        shell.settings().map(|s| s.read(cx).page(cx))
    });
    assert_eq!(
        page.map(|page| page.to_string()).as_deref(),
        Some("keyboard-shortcuts")
    );
}

/// Open a dialog with no name, as a question before quitting is.
fn ask(keys: &Keys, cx: &mut TestAppContext) {
    cx.update_window(keys.window, |_, window, cx| {
        window.open_dialog(cx, |dialog, _, _| dialog.title("A question"));
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
}

#[ui::test]
fn the_window_takes_the_search_boxs_key_from_the_app_in_front(cx: &mut TestAppContext) {
    let keys = Keys::with(vec![isonomic_app::register::<isonomic_chat::Chat>()], cx);
    let chat = keys.chat(cx);
    // The cursor in the message box, with half a word typed.
    cx.update_window(keys.window, |_, window, cx| {
        chat.update(cx, |chat, cx| chat.new_chat(window, cx));
    })
    .unwrap();
    for key in "h a l".split(' ') {
        keys.press(cx, key);
    }
    keys.opens_over_chat(&chat, cx);
    keys.press(cx, "f");
    assert_eq!(chat.read_with(cx, |chat, cx| chat.draft(cx)), "half");
    // Then the focus on Chat itself, where its own key is bound.
    cx.update_window(keys.window, |_, window, cx| {
        let focus = chat.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    })
    .unwrap();
    keys.opens_over_chat(&chat, cx);
}

#[ui::test]
fn a_chat_is_opened_by_its_title_and_a_new_one_by_its_command(cx: &mut TestAppContext) {
    use isonomic_app::App as _;
    let keys = Keys::with(vec![isonomic_app::register::<isonomic_chat::Chat>()], cx);
    let made = keys.runtime.block_on(async {
        let client = keys.engine.client_on(keys.runtime.handle());
        let app = client.scoped(keys.engine.grant(&isonomic_chat::Chat::manifest()));
        let made = app.agents().create("test").await.unwrap();
        app.agents().rename(&made, "Launch plan").await.unwrap();
        made
    });
    cx.executor().allow_parking();
    keys.press(cx, KEY);
    for key in "l a u n".split(' ') {
        keys.press(cx, key);
    }
    let finder = keys.shell.read_with(cx, |shell, _| shell.finder().cloned());
    let finder = finder.expect("the box is open");
    until(cx, |cx| {
        finder.read_with(cx, |finder, _| !finder.is_asking())
    });
    keys.press(cx, "enter");
    // Chat was not built before.
    let chat = keys.chat(cx);
    let there = Route::Session(made.as_str().to_owned().into());
    until(cx, |cx| {
        let _ = keys.dialog(cx);
        chat.read_with(cx, |chat, _| *chat.route() == there)
    });
    // Words not sent yet stay with their chat.
    keys.press(cx, "w");
    keys.press(cx, KEY);
    for key in "n e w space c h a t enter".split(' ') {
        keys.press(cx, key);
    }
    until(cx, |cx| {
        let _ = keys.dialog(cx);
        chat.read_with(cx, |chat, _| *chat.route() != there)
    });
    // The cursor is in its composer.
    keys.press(cx, "h");
    assert_eq!(chat.read_with(cx, |chat, cx| chat.draft(cx)), "h");
}

/// Run the window until `done`: the engine answers on a thread.
fn until(cx: &mut TestAppContext, done: impl Fn(&mut TestAppContext) -> bool) {
    for _ in 0..500 {
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("it did not come");
}

#[ui::test]
fn without_chat_there_is_no_new_chat(cx: &mut TestAppContext) {
    let keys = Keys::new(cx);
    keys.press(cx, KEY);
    let finder = keys.shell.read_with(cx, |shell, _| shell.finder().cloned());
    let listed = finder.unwrap().read_with(cx, |finder, _| finder.listed());
    let mut titles = listed.iter().flat_map(|(_, titles)| titles);
    assert!(titles.all(|title| title != "New chat"));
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

/// From the menu, which holds the window: it asks, and only a yes marks the
/// Capsule and quits.
#[cfg(all(unix, feature = "test-sign-in"))]
#[ui::test]
fn starting_over_asks_first_and_then_quits(cx: &mut TestAppContext) {
    use crate::test_version::{serve_start_over, StartOver};

    let keys = Keys::new(cx);
    let capsule = tempfile::tempdir().unwrap();
    let marker = capsule.path().join("start-over");
    let quits = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&quits);
    let open = crate::window_settings::QuitWindow::default();
    *open.borrow_mut() = Some(keys.window);
    let quit = move |_: &mut ui::App| {
        count.fetch_add(1, Ordering::SeqCst);
    };
    cx.update(|cx| serve_start_over(capsule.path(), &open, quit, cx));
    for (button, times) in [("start-over.cancel", 0), ("start-over.confirm", 1)] {
        cx.update_window(keys.window, |_, window, cx| {
            window.activate_window();
            window.dispatch_action(Box::new(StartOver), cx);
        })
        .unwrap();
        cx.run_until_parked();
        let asked = cx.update_window(keys.window, |_, window, cx| {
            window.render_frame(cx);
            window.has_active_dialog(cx)
        });
        assert!(asked.unwrap(), "no question was asked");
        assert!(!marker.exists());
        cx.update_window(keys.window, |_, window, cx| window.click(button, cx))
            .unwrap();
        cx.run_until_parked();
        assert_eq!(quits.load(Ordering::SeqCst), times, "{button}");
        assert_eq!(marker.exists(), times == 1, "{button}");
    }
    // In first use there is no window to ask in yet.
    std::fs::remove_file(&marker).unwrap();
    *open.borrow_mut() = None;
    cx.update_window(keys.window, |_, window, cx| {
        window.dispatch_action(Box::new(StartOver), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(quits.load(Ordering::SeqCst), 2);
    assert!(marker.exists());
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

/// Off the Mac, Hide and Quit are the Ctrl keys Settings lists: Cmd there
/// is the Super key, which the system keeps for itself.
#[ui::test]
fn hide_takes_its_key(cx: &mut TestAppContext) {
    if !cfg!(target_os = "macos") {
        assert_eq!((QUIT_KEY, HIDE_KEY), ("ctrl-q", "ctrl-w"));
    }
    let keys = Keys::new(cx);
    let hides = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&hides);
    cx.update(|cx| {
        cx.on_action(move |_: &Hide, _| {
            count.fetch_add(1, Ordering::SeqCst);
        });
    });
    keys.press(cx, HIDE_KEY);
    assert_eq!(hides.load(Ordering::SeqCst), 1);
}
