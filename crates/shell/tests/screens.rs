// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's screens with Isonomic UI's QA-passed components: reachable
//! by keyboard, drawn in both themes, and the checks QA could not cover
//! (scrolling a focused control into view).

extern crate ui as gpui;

use std::sync::Arc;

use isonomic_app::{register, App, AppContext, Capabilities, Manifest, MemorySettings};
use isonomic_client::Live;
use isonomic_testkit::TestEngine;
use shell::apps::AppHost;
use shell::state::ReportState;
use shell::tabs::NO_TABS;
use shell::Shell;
use tokio::sync::watch;
use ui::component::theme::{Theme, ThemeMode};
use ui::component::WindowExt as _;
use ui::test::TestWindowExt as _;
use ui::{
    div, px, size, AnyView, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, IntoElement,
    ParentElement as _, Point, Render, TestAppContext, Window, WindowBounds, WindowOptions,
};

macro_rules! probe {
    ($name:ident, $id:literal) => {
        struct $name;
        impl App for $name {
            fn manifest() -> Manifest {
                Manifest {
                    id: $id.into(),
                    name: stringify!($name).into(),
                    version: "0.1.0".into(),
                    icon: "cpu".into(),
                    capabilities: Capabilities::default(),
                    schemas: vec![],
                }
            }
            fn build(_: AppContext, _: &mut Window, app: &mut ui::App) -> AnyView {
                app.new(|_| $name).into()
            }
        }
        impl Render for $name {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child(stringify!($name))
            }
        }
    };
}

probe!(Alpha, "com.isonomic.test-alpha");
probe!(Beta, "com.isonomic.test-beta");
probe!(Gamma, "com.isonomic.test-gamma");
probe!(Delta, "com.isonomic.test-delta");
probe!(Epsilon, "com.isonomic.test-epsilon");
probe!(Zeta, "com.isonomic.test-zeta");

struct Harness {
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    _engine: TestEngine,
    _runtime: tokio::runtime::Runtime,
}

/// The shell with `apps` copies of the probe app, in a window `height` tall.
fn open(cx: &mut TestAppContext, apps: usize, height: f32) -> Harness {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    let host = AppHost::for_fixture(
        engine.client_on(runtime.handle()),
        Arc::new(MemorySettings::default()),
    );
    let (_, live) = watch::channel(Live::default());
    // Opening an app grants its token on the client's own thread.
    cx.executor().allow_parking();
    let (window, shell) = cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(900.), px(height)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| {
                let mut shell = Shell::new(live, cx);
                let all = [
                    register::<Alpha>(),
                    register::<Beta>(),
                    register::<Gamma>(),
                    register::<Delta>(),
                    register::<Epsilon>(),
                    register::<Zeta>(),
                ];
                for app in all.into_iter().take(apps) {
                    shell.mount(app, host.clone(), cx);
                }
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

/// Real key presses, down then up, as a person types them, starting from
/// the focus the window gives the tab on screen when it opens.
fn press(cx: &mut TestAppContext, h: &Harness, keys: &'static str) {
    let mut visual = ui::VisualTestContext::from_window(h.window, cx);
    let shell = h.shell.clone();
    visual.update(|window, cx| {
        window.activate_window();
        window.draw(cx).clear(cx);
        if window.focused(cx).is_none() {
            shell.update(cx, |s, cx| s.focus_start(window, cx));
        }
    });
    for key in keys.split_whitespace() {
        let keystroke = ui::Keystroke::parse(key).unwrap();
        visual.simulate_event(ui::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        visual.simulate_event(ui::KeyUpEvent { keystroke });
        visual.update(|window, cx| window.draw(cx).clear(cx));
    }
    visual.run_until_parked();
}

#[ui::test]
fn the_bar_is_reachable_by_keyboard(cx: &mut TestAppContext) {
    let h = open(cx, 1, 600.);
    // From the tab on screen, Tab goes round the bar's controls: past the
    // tabs to the plus, whose menu Enter opens.
    press(cx, &h, "tab tab tab enter");
    let open = cx
        .update_window(h.window, |_, window, cx| {
            window.render_frame(cx);
            window.try_find("new-tab-com.isonomic.test-alpha").is_some()
        })
        .unwrap();
    assert!(open, "the plus's menu lists the app");
    // The menu is worked by keyboard too: the first app opens in a new tab.
    press(cx, &h, "down enter");
    let tabs = h
        .shell
        .read_with(cx, |shell, _| shell.open_tabs().join(" "));
    assert_eq!(tabs, "com.isonomic.test-alpha");
}

#[ui::test]
fn every_screen_draws_in_both_themes(cx: &mut TestAppContext) {
    let h = open(cx, 1, 600.);
    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        cx.update(|cx| Theme::change(mode, None, cx));
        cx.update_window(h.window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        let shown = cx
            .update_window(h.window, |_, window, cx| {
                window.render_frame(cx);
                window.try_find(NO_TABS).map(|e| e.visible())
            })
            .unwrap();
        assert_eq!(shown, Some(true), "{mode:?}");
    }
}

/// Settings stands in the tabs' place once it is offered and asked for,
/// and choosing a tab puts it away.
#[ui::test]
fn settings_stands_in_until_a_tab_is_chosen(cx: &mut TestAppContext) {
    let h = open(cx, 1, 600.);
    let finds = |cx: &mut TestAppContext, id: &'static str| {
        cx.update_window(h.window, |_, window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some_and(|found| found.visible())
        })
        .unwrap()
    };
    assert!(!finds(cx, "bar-settings"), "no gear until it is offered");
    h.shell.update(cx, |shell, cx| {
        shell.offer_settings(Arc::new(MemorySettings::default()), cx)
    });
    assert!(finds(cx, "bar-settings"));
    cx.update_window(h.window, |_, window, cx| {
        h.shell.update(cx, |shell, cx| {
            assert!(shell.open_app("com.isonomic.test-alpha", window, cx));
            shell.show_settings(window, cx)
        })
    })
    .unwrap();
    assert!(finds(cx, "settings.general"));
    // Choose a tab.
    cx.update_window(h.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-com.isonomic.test-alpha", cx);
    })
    .unwrap();
    assert!(h.shell.read_with(cx, |shell, _| shell.settings().is_none()));
    assert!(!finds(cx, "settings.general"));
}

#[ui::test]
fn the_window_reports_its_state_for_checks(cx: &mut TestAppContext) {
    let h = open(cx, 1, 600.);
    let report = |cx: &mut TestAppContext| {
        cx.update_window(h.window, |_, window, cx| {
            window.render_frame(cx);
            Shell::report_state(&h.shell, window, cx)
        })
        .unwrap()
    };
    let first = report(cx);
    assert_eq!(first.route, format!("tab/{NO_TABS}"));
    assert_eq!(first.dialog, None);
    assert!(!first.engine.connected);
    assert!(first.downloads.is_empty());
    assert_eq!(first.to_json()["engine"]["connected"], false);

    h.shell.update(cx, |shell, cx| {
        shell.offer_settings(Arc::new(MemorySettings::default()), cx)
    });
    cx.update_window(h.window, |_, window, cx| {
        h.shell.update(cx, |shell, cx| {
            shell.show_settings_page("models", window, cx)
        })
    })
    .unwrap();
    assert_eq!(report(cx).route, "settings/models/installed");

    // A dialog the window named, then one it did not.
    let open_named = |cx: &mut TestAppContext| {
        cx.update_window(h.window, |_, window, cx| {
            h.shell.update(cx, |shell, cx| {
                shell.open_named_dialog("settings.models.remove", window, cx, |dialog, _, _| {
                    dialog.title("Remove")
                })
            })
        })
        .unwrap()
    };
    let close = |cx: &mut TestAppContext| {
        cx.update_window(h.window, |_, window, cx| window.close_all_dialogs(cx))
            .unwrap();
        cx.run_until_parked();
    };
    open_named(cx);
    assert_eq!(report(cx).dialog.as_deref(), Some("settings.models.remove"));
    close(cx);
    assert_eq!(report(cx).dialog, None);
    cx.update_window(h.window, |_, window, cx| {
        window.open_dialog(cx, |dialog, _, _| dialog.title("Other"));
    })
    .unwrap();
    assert_eq!(report(cx).dialog.as_deref(), Some("dialog"));
    close(cx);

    // The name goes with its dialog even when no report runs between
    // the named dialog closing and an unnamed one opening.
    open_named(cx);
    close(cx);
    cx.update_window(h.window, |_, window, cx| {
        window.open_dialog(cx, |dialog, _, _| dialog.title("Other"));
    })
    .unwrap();
    assert_eq!(report(cx).dialog.as_deref(), Some("dialog"));

    // Reading the state twice gives the same answer.
    assert_eq!(report(cx), report(cx));
}

/// Settings on `page`, in a window tall enough for its first controls.
fn settings_on(cx: &mut TestAppContext, page: &str) -> Harness {
    let h = open(cx, 1, 800.);
    h.shell.update(cx, |shell, cx| {
        shell.offer_settings(Arc::new(MemorySettings::default()), cx)
    });
    cx.update_window(h.window, |_, window, cx| {
        h.shell
            .update(cx, |shell, cx| shell.show_settings_page(page, window, cx));
        let settings = h.shell.read(cx).settings().unwrap().clone();
        settings.read(cx).take_focus().focus(window, cx);
        window.render_frame(cx);
    })
    .unwrap();
    h
}

/// Real key presses, from wherever the focus is now, even nowhere drawn.
fn keys(cx: &mut TestAppContext, h: &Harness, keys: &'static str) {
    let mut visual = ui::VisualTestContext::from_window(h.window, cx);
    for key in keys.split_whitespace() {
        let keystroke = ui::Keystroke::parse(key).unwrap();
        visual.simulate_event(ui::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        visual.simulate_event(ui::KeyUpEvent { keystroke });
        visual.update(|window, cx| window.draw(cx).clear(cx));
    }
    visual.run_until_parked();
}

/// Whether the focus is on a control that is drawn: inside what the window
/// shows, other than the place the keyboard starts.
fn on_a_drawn_control(cx: &mut TestAppContext, h: &Harness) -> bool {
    cx.update_window(h.window, |_, window, cx| {
        window.render_frame(cx);
        let shell = h.shell.read(cx);
        let host = shell.app_focus(shell.selected_app()).unwrap();
        window.focused(cx).as_ref() != Some(host) && host.contains_focused(window, cx)
    })
    .unwrap()
}

/// A control on a page with the focus, then another page: the control is
/// not drawn any more, as with a switch scrolled out of the page (#308).
#[ui::test]
fn tab_goes_on_when_the_control_with_the_focus_leaves_the_page(cx: &mut TestAppContext) {
    let h = settings_on(cx, "general");
    // Tab past the sidebar to the first control that goes with its page.
    let gone = (0..40).any(|_| {
        keys(cx, &h, "tab");
        let page = cx
            .update_window(h.window, |_, window, cx| {
                h.shell.update(cx, |shell, cx| {
                    shell.show_settings_page("models", window, cx)
                });
                window.render_frame(cx);
            })
            .is_ok();
        let left = page && !on_a_drawn_control(cx, &h);
        if !left {
            cx.update_window(h.window, |_, window, cx| {
                h.shell.update(cx, |shell, cx| {
                    shell.show_settings_page("general", window, cx)
                });
                window.render_frame(cx);
            })
            .unwrap();
        }
        left
    });
    assert!(gone, "a control of General had the focus");
    keys(cx, &h, "tab");
    assert!(on_a_drawn_control(cx, &h));
}

/// A row that opens a page of its own takes its handle with it, as
/// Details on a connection does (#308).
#[ui::test]
fn tab_goes_on_when_a_row_opens_a_page_of_its_own(cx: &mut TestAppContext) {
    let h = settings_on(cx, "about");
    let opened = |cx: &mut TestAppContext| {
        h.shell.read_with(cx, |shell, cx| {
            let settings = shell.settings().unwrap().read(cx);
            !settings.selection().read(cx).sub_pages().is_empty()
        })
    };
    // The k-th stop after the search field, for each k until one opens a
    // page of About's own. The sidebar's rows come first and open pages
    // of their own, so each try starts again on About.
    for k in 1..80 {
        cx.update_window(h.window, |_, window, cx| {
            h.shell.update(cx, |shell, cx| {
                shell.show_settings_page("about", window, cx)
            });
            let settings = h.shell.read(cx).settings().unwrap().clone();
            settings.read(cx).take_focus().focus(window, cx);
            window.render_frame(cx);
        })
        .unwrap();
        for _ in 0..k {
            keys(cx, &h, "tab");
        }
        keys(cx, &h, "enter");
        if opened(cx) {
            break;
        }
    }
    assert!(opened(cx), "a row on About opens a page");
    keys(cx, &h, "tab");
    assert!(on_a_drawn_control(cx, &h));
}

/// A Settings control leaves the screen as the probe app replaces it.
/// Shift-Tab must reach the previous stop from the active tab's host, even
/// though the person has not pressed anything in the newly shown app.
#[ui::test]
fn shift_tab_goes_on_when_an_app_replaces_settings(cx: &mut TestAppContext) {
    let h = settings_on(cx, "general");
    keys(cx, &h, "tab");
    assert!(on_a_drawn_control(cx, &h), "a Settings control has focus");

    cx.update_window(h.window, |_, window, cx| {
        h.shell.update(cx, |shell, cx| {
            assert!(shell.open_app("com.isonomic.test-alpha", window, cx));
        });
        window.render_frame(cx);
        let shell = h.shell.read(cx);
        assert!(shell.settings().is_none());
        assert_eq!(shell.selected_app(), "com.isonomic.test-alpha");
    })
    .unwrap();

    // Unlike press(), keys() never supplies a missing focus.
    keys(cx, &h, "shift-tab");
    cx.update_window(h.window, |_, window, cx| {
        let reached = window.focused(cx).expect("Shift-Tab reached a control");
        // Use the current tab order, independent of which bar buttons are offered.
        h.shell
            .update(cx, |shell, cx| shell.focus_start(window, cx));
        assert!(
            !reached.is_focused(window),
            "the host is only a starting point"
        );
        window.focus_prev(cx);
        assert!(reached.is_focused(window), "the previous stop has focus");
    })
    .unwrap();
}
