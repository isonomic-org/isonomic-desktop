// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's search box in a headless window: what it lists, opening an
//! app, a Settings page and running a command from it, and closing it.

extern crate ui as gpui;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use isonomic_app::{MemorySettings, SettingsStore};
use isonomic_client::Live;
use isonomic_testkit::TestEngine;
use shell::apps::{lineup, AppHost, LINEUP};
use shell::finder::{Command, SearchStore, DIALOG};
use shell::logs::LogSource;
use shell::state::ReportState;
use shell::Shell;
use tokio::sync::watch;
use ui::component::WindowExt as _;
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Keystroke, Modifiers, Point,
    SharedString, TestAppContext, WindowBounds, WindowOptions,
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
                let ring = |name, in_settings: bool| Command {
                    name,
                    icon: "notification",
                    keys: (!in_settings).then_some("cmd-shift-b"),
                    words: &["chime"],
                    suggested: in_settings,
                    in_settings,
                    action: Box::new(Ring),
                };
                shell.offer_commands(vec![
                    ring("Ring the bell", false),
                    ring("Set the bell", true),
                ]);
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

    /// Press one of the box's own keys, as the window hands it over.
    /// Whether it was the box's.
    fn own(&self, cx: &mut TestAppContext, key: &'static str) -> bool {
        let key = match key.strip_prefix("secondary-") {
            Some(key) => Keystroke {
                modifiers: cx.update(|cx| Modifiers::secondary_key(cx)),
                key: key.into(),
                key_char: None,
            },
            None => Keystroke::parse(key).unwrap(),
        };
        let taken = cx
            .update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                self.shell.update(cx, |shell, cx| {
                    let key = shell.box_key(&key, window, cx);
                    key.map(|key| shell.press_box_key(key, window, cx))
                        .is_some()
                })
            })
            .unwrap();
        cx.run_until_parked();
        taken
    }

    /// The titles listed, under their headings.
    fn listed(&self, cx: &mut TestAppContext) -> Vec<(Option<&'static str>, Vec<String>)> {
        self.shell
            .read_with(cx, |shell, cx| shell.finder().unwrap().read(cx).listed())
    }

    /// The titles of the one list a typed text gives.
    fn best(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.listed(cx).into_iter().flat_map(|(_, t)| t).collect()
    }

    fn type_in(&self, cx: &mut TestAppContext, text: &str) {
        for key in text.chars() {
            let key = if key == ' ' {
                "space".into()
            } else {
                key.to_string()
            };
            self.keys(cx, &key);
        }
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
    h.go(cx, "com.isonomic.docs");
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
    h.go(cx, "com.isonomic.docs");
    let focused = |cx: &mut TestAppContext| {
        cx.update_window(h.window, |_, window, cx| window.focused(cx))
            .unwrap()
    };
    cx.update_window(h.window, |_, window, cx| {
        h.shell
            .update(cx, |shell, cx| shell.focus_start(window, cx))
    })
    .unwrap();
    let before = focused(cx);
    assert!(before.is_some());
    h.find(cx);
    assert_ne!(focused(cx), before);
    h.keys(cx, "v o i c e escape");
    assert_eq!(
        h.state(cx).0.as_deref(),
        Some(DIALOG),
        "the text goes first"
    );
    h.keys(cx, "escape");
    assert_eq!(h.state(cx), (None, "tab/com.isonomic.docs".into()));
    assert_eq!(focused(cx), before);
    h.find(cx);
    assert_eq!(h.listed(cx)[0].0, Some("Apps"), "it opens empty");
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
    h.go(cx, "com.isonomic.docs");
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

#[ui::test]
fn before_anything_is_typed_it_lists_the_apps_and_a_few_commands(cx: &mut TestAppContext) {
    let h = open(cx, true);
    h.find(cx);
    let titles = |titles: &[&str]| titles.iter().map(|t| t.to_string()).collect::<Vec<_>>();
    let apps = titles(&["Home", "Chat", "Agent", "Docs", "Design", "Voice", "Studio"]);
    let suggested = titles(&["Set the bell"]);
    assert_eq!(
        h.listed(cx),
        [(Some("Apps"), apps), (Some("Suggested"), suggested)]
    );
}

#[ui::test]
fn other_names_and_sections_find_a_settings_page(cx: &mut TestAppContext) {
    let h = open(cx, true);
    h.find(cx);
    h.type_in(cx, "dark mode");
    assert_eq!(h.best(cx), ["Appearance"]);
    h.keys(cx, "enter");
    assert_eq!(h.state(cx).1, "settings/appearance");
    // The focus is not left in the app behind Settings.
    let on_home = cx
        .update_window(h.window, |_, window, cx| {
            let shell = h.shell.read(cx);
            shell.app_focus("home").unwrap().is_focused(window)
        })
        .unwrap();
    assert!(!on_home);
    h.find(cx);
    h.type_in(cx, "snapshots");
    h.keys(cx, "enter");
    assert_eq!(h.state(cx).1, "settings/backups");
    // A section of a page with tabs, on its own tab.
    h.find(cx);
    h.type_in(cx, "providers");
    h.keys(cx, "enter");
    assert_eq!(h.state(cx).1, "settings/models/providers");
}

#[ui::test]
fn a_sign_first_lists_commands_only(cx: &mut TestAppContext) {
    let h = open(cx, false);
    h.find(cx);
    h.type_in(cx, ">");
    // The other one needs Settings, which this window lacks.
    let all = (Some("Commands"), vec!["Ring the bell".to_owned()]);
    assert_eq!(h.listed(cx), [all]);
    h.type_in(cx, "docs");
    assert!(h.best(cx).is_empty());
}

#[ui::test]
fn what_is_on_screen_comes_last(cx: &mut TestAppContext) {
    let h = open(cx, true);
    h.go(cx, "com.isonomic.docs");
    h.find(cx);
    h.type_in(cx, "do");
    let found = h.best(cx);
    assert_eq!(found.last().map(String::as_str), Some("Docs"));
    h.keys(cx, "escape");
    h.type_in(cx, "a");
    assert!(h.best(cx).len() <= 9);
}

#[ui::test]
fn its_own_keys_move_open_and_go_no_further(cx: &mut TestAppContext) {
    let h = open(cx, true);
    for key in ["ctrl-n", "tab", "secondary-3"] {
        assert!(!h.own(cx, key), "{key} is the app's while the box is shut");
    }
    // Down twice and up once: the second app.
    h.find(cx);
    assert!(h.own(cx, "ctrl-n") && h.own(cx, "ctrl-n") && h.own(cx, "ctrl-p"));
    assert!(h.own(cx, "tab") && h.own(cx, "shift-tab"));
    assert_eq!(h.state(cx).0.as_deref(), Some(DIALOG));
    assert!(h.own(cx, "secondary-enter"));
    assert_eq!(h.selected(cx), "com.isonomic.chat");
    // Under the one thing opened before, Home.
    h.find(cx);
    assert!(h.own(cx, "secondary-5"));
    assert_eq!(h.selected(cx), "com.isonomic.docs");
    assert_eq!(h.state(cx).0, None);
    // A row that isn't there.
    h.find(cx);
    h.type_in(cx, "studio");
    assert!(h.own(cx, "secondary-9"));
    assert_eq!(h.state(cx).0.as_deref(), Some(DIALOG));
}

#[ui::test]
fn a_letter_and_enter_at_once_open_what_the_letter_found(cx: &mut TestAppContext) {
    let h = open(cx, true);
    h.find(cx);
    cx.simulate_keystrokes(h.window, "v o i enter");
    cx.run_until_parked();
    assert_eq!(h.selected(cx), "com.isonomic.voice");
}

#[ui::test]
fn a_click_beside_the_field_leaves_the_cursor_in_it(cx: &mut TestAppContext) {
    let h = open(cx, true);
    h.find(cx);
    h.type_in(cx, "zeb");
    h.click(cx, "finder-nothing");
    h.type_in(cx, "ra");
    let typed = h.shell.read_with(cx, |shell, cx| {
        shell.finder().unwrap().read(cx).typed().to_owned()
    });
    assert_eq!(typed, "zebra");
}

#[ui::test]
fn it_says_when_nothing_has_that_name(cx: &mut TestAppContext) {
    let h = open(cx, true);
    h.find(cx);
    h.type_in(cx, "zebra");
    assert!(h.listed(cx).is_empty());
    let shown = cx
        .update_window(h.window, |_, window, cx| {
            window.render_frame(cx);
            window.try_find("finder-nothing").is_some()
        })
        .unwrap();
    assert!(shown);
}

/// Keeps the record in memory, and counts the saves.
#[derive(Default)]
struct Kept(Mutex<(Option<serde_json::Value>, usize)>);

impl SearchStore for Kept {
    fn load(&self) -> Option<serde_json::Value> {
        self.0.lock().unwrap().0.clone()
    }

    fn save(&self, value: &serde_json::Value) {
        let mut kept = self.0.lock().unwrap();
        *kept = (Some(value.clone()), kept.1 + 1);
    }
}

impl Kept {
    fn text(&self) -> String {
        self.load().map_or_else(String::new, |v| v.to_string())
    }

    fn saves(&self) -> usize {
        self.0.lock().unwrap().1
    }
}

/// A window whose search box remembers in `kept`.
fn open_with(cx: &mut TestAppContext, kept: &Arc<Kept>) -> Harness {
    let h = open(cx, true);
    h.shell
        .update(cx, |shell, _| shell.keep_search_in(Arc::clone(kept) as _));
    h
}

impl Harness {
    /// What is under `heading`.
    fn under(&self, cx: &mut TestAppContext, heading: &str) -> Vec<String> {
        let listed = self.listed(cx).into_iter();
        let mut listed = listed.filter(|(at, _)| *at == Some(heading));
        listed.next().map(|(_, titles)| titles).unwrap_or_default()
    }
}

fn save_time(cx: &mut TestAppContext) {
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
}

#[ui::test]
fn what_was_opened_last_comes_first_and_survives_a_restart(cx: &mut TestAppContext) {
    let kept = Arc::new(Kept::default());
    let h = open_with(cx, &kept);
    // From a tab, from the box, and a page of Settings opened there.
    h.go(cx, "com.isonomic.docs");
    h.find(cx);
    assert!(h.under(cx, "Recent").is_empty(), "only what is on screen");
    h.type_in(cx, "providers");
    h.keys(cx, "enter");
    h.go(cx, "com.isonomic.voice");
    h.find(cx);
    assert_eq!(h.under(cx, "Recent"), ["Models", "Docs"]);
    save_time(cx);
    let h = open_with(cx, &kept);
    h.find(cx);
    assert_eq!(h.under(cx, "Recent"), ["Voice", "Models", "Docs"]);
    // Neither what was typed nor a title is kept.
    h.type_in(cx, "zq-secret");
    h.keys(cx, "backspace");
    save_time(cx);
    for word in ["secret", "Models", "Docs", "Providers"] {
        assert!(!kept.text().contains(word), "{word} is kept");
    }
}

#[ui::test]
fn the_tab_behind_settings_counts_as_opened_again(cx: &mut TestAppContext) {
    let h = open(cx, true);
    h.go(cx, "com.isonomic.docs");
    h.click(cx, "bar-settings");
    h.go(cx, "com.isonomic.docs");
    h.go(cx, "com.isonomic.voice");
    h.find(cx);
    assert_eq!(h.under(cx, "Recent"), ["Docs", "General"]);
}

#[ui::test]
fn closing_a_tab_does_not_count_its_neighbour_as_opened(cx: &mut TestAppContext) {
    let h = open_with(cx, &Arc::new(Kept::default()));
    h.go(cx, "com.isonomic.docs");
    h.go(cx, "com.isonomic.voice");
    h.click(cx, "tab-close-com.isonomic.voice");
    h.click(cx, "tab-home");
    h.find(cx);
    assert_eq!(h.under(cx, "Recent"), ["Voice", "Docs"]);
}

#[ui::test]
fn what_is_not_there_any_more_is_not_shown(cx: &mut TestAppContext) {
    let kept = Arc::new(Kept::default());
    kept.save(&serde_json::json!({
        "version": 1,
        "recent": [["app", "com.isonomic.gone", 5], ["app", "com.isonomic.chat", 4]],
    }));
    let h = open_with(cx, &kept);
    h.find(cx);
    assert_eq!(h.under(cx, "Recent"), ["Chat"]);
}

#[ui::test]
fn a_choice_comes_first_for_its_text_until_it_is_forgotten(cx: &mut TestAppContext) {
    let kept = Arc::new(Kept::default());
    let h = open_with(cx, &kept);
    h.find(cx);
    h.type_in(cx, "mo");
    let before = h.best(cx);
    h.keys(cx, "down enter");
    h.go(cx, "com.isonomic.docs");
    h.find(cx);
    h.type_in(cx, "mo");
    assert_eq!(h.best(cx)[0], before[1]);
    h.keys(cx, "escape escape");
    h.shell.update(cx, |shell, _| shell.forget_habits());
    // Also after a restart, with nothing waited for.
    let h = open_with(cx, &kept);
    h.find(cx);
    h.type_in(cx, "mo");
    assert_eq!(h.best(cx), before);
}

#[ui::test]
fn a_recent_thing_is_forgotten_by_its_key_with_nothing_typed(cx: &mut TestAppContext) {
    let kept = Arc::new(Kept::default());
    let h = open_with(cx, &kept);
    for app in ["docs", "voice", "studio"] {
        h.go(cx, &format!("com.isonomic.{app}"));
    }
    h.find(cx);
    assert_eq!(h.under(cx, "Recent"), ["Voice", "Docs"]);
    h.type_in(cx, "x");
    assert!(!h.own(cx, "secondary-backspace"), "it is the field's");
    h.keys(cx, "backspace");
    assert!(h.own(cx, "secondary-backspace"));
    assert_eq!(h.under(cx, "Recent"), ["Docs"]);
    assert!(h.own(cx, "secondary-backspace"));
    // The first app is highlighted now, and an app is not forgotten.
    assert!(h.own(cx, "secondary-backspace"));
    assert_eq!(h.under(cx, "Apps").len(), 7);
    h.keys(cx, "escape");
    h.find(cx);
    assert!(h.under(cx, "Recent").is_empty());
}

#[ui::test]
fn changes_are_saved_together_and_a_quit_does_not_lose_them(cx: &mut TestAppContext) {
    let kept = Arc::new(Kept::default());
    let h = open_with(cx, &kept);
    h.go(cx, "com.isonomic.docs");
    h.go(cx, "com.isonomic.voice");
    assert_eq!(kept.saves(), 0);
    h.shell.update(cx, |shell, _| shell.flush_search());
    assert_eq!(kept.saves(), 1);
    assert!(kept.text().contains("com.isonomic.voice"));
    save_time(cx);
    h.shell.update(cx, |shell, _| shell.flush_search());
    assert_eq!(kept.saves(), 1, "nothing new to save");
    h.shell.update(cx, |shell, _| shell.forget_recent());
    assert!(!kept.text().contains("com.isonomic.voice"));
}
