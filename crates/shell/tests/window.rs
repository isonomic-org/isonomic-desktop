// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Headless window tests: the real shell in a real (off-screen) window. The
//! engine link is replaced by the watch it would publish on, so each step is
//! deterministic.

extern crate ui as gpui;

use isonomic_client::Live;
use isonomic_proto::{ServiceState, ServiceStatus, SystemStatus};
use shell::state::ReportState as _;
use shell::tabs::NO_TABS;
use shell::Shell;
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, TestAppContext,
    WindowBounds, WindowOptions,
};

fn open(cx: &mut TestAppContext, live: watch::Receiver<Live>) -> (AnyWindowHandle, Entity<Shell>) {
    cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(900.), px(600.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| cx.new(|cx| Shell::new(live, cx)))
            .expect("open test window")
    })
}

/// What the engine link publishes for one database in `state`.
fn engine_reports(state: ServiceState, restarts: u32) -> Live {
    Live {
        schema: None,
        connected: true,
        engine: Some("0.0.1".into()),
        system: Some(SystemStatus {
            aggregate: state,
            services: vec![ServiceStatus {
                name: "postgres".into(),
                tier: 1,
                state,
                restart_count: restarts,
                last_healthy_unix: Some(1_700_000_000),
            }],
            cold_start_ms: Some(180),
        }),
    }
}

/// Is `id` on screen, optionally inside the element `scope`?
fn shown(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    scope: Option<&'static str>,
    id: &'static str,
) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let found = match scope {
            Some(scope) => window.within(scope).try_find(id),
            None => window.try_find(id),
        };
        found.map(|element| element.visible()).unwrap_or(false)
    })
    .unwrap()
}

#[ui::test]
fn the_window_says_no_tab_is_open_and_follows_the_engine_untouched(cx: &mut TestAppContext) {
    let (publish, live) = watch::channel(Live::default());
    let (window, shell) = open(cx, live);
    let services = |cx: &mut TestAppContext| {
        let engine = cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                Shell::report_state(&shell, window, cx).engine
            })
            .unwrap();
        let named = engine.services.iter().map(|(n, s)| format!("{n} {s}"));
        (engine.connected, named.collect::<Vec<_>>())
    };

    // Before the engine answers: the bar is there, and no tab is open.
    assert!(shown(cx, window, None, "window-bar"));
    assert!(shown(cx, window, None, NO_TABS));
    assert_eq!(
        shell.read_with(cx, |shell, _| shell.selected_tab().to_string()),
        NO_TABS
    );
    assert_eq!(services(cx), (false, vec![]));

    // The database is reported healthy.
    publish
        .send(engine_reports(ServiceState::Healthy, 0))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(services(cx), (true, vec!["postgres healthy".into()]));

    // It is force-killed: the window follows it restarting, then healthy
    // again, with nobody touching the window.
    publish
        .send(engine_reports(ServiceState::Starting, 0))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(services(cx), (true, vec!["postgres starting".into()]));
    publish
        .send(engine_reports(ServiceState::Healthy, 1))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(services(cx), (true, vec!["postgres healthy".into()]));

    // The engine goes away: no stale services.
    publish.send(Live::default()).unwrap();
    cx.run_until_parked();
    assert_eq!(services(cx), (false, vec![]));
    assert!(shown(cx, window, None, NO_TABS));
}

#[ui::test]
fn clicking_the_shown_tab_keeps_it(cx: &mut TestAppContext) {
    let (_publish, live) = watch::channel(engine_reports(ServiceState::Healthy, 0));
    let (window, shell) = open(cx, live);
    cx.update_window(window, |_, window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open_preview("Plan", shell::preview::SAMPLE, window, cx);
        });
        window.render_frame(cx);
        window.click("tab-preview", cx);
    })
    .unwrap();
    assert_eq!(
        shell.read_with(cx, |shell, _| shell.selected_tab().to_string()),
        shell::preview::PREVIEW_TAB
    );
    assert!(shown(cx, window, None, "preview"));
    assert!(!shown(cx, window, None, NO_TABS));
}

#[ui::test]
fn a_problem_reaching_the_engine_shows_until_it_connects(cx: &mut TestAppContext) {
    let (publish, live) = watch::channel(Live::default());
    let (window, shell) = open(cx, live);
    let (report, problems) = watch::channel(None::<String>);
    shell.update(cx, |shell, cx| {
        shell
            .no_tabs()
            .update(cx, |no_tabs, cx| no_tabs.follow_problems(problems, cx))
    });
    assert!(!shown(cx, window, None, "engine-problem"));

    report
        .send(Some(
            "The engine stopped as it started (exit code 1).".into(),
        ))
        .unwrap();
    cx.run_until_parked();
    assert!(shown(cx, window, None, "engine-problem"));

    // Connected: the problem is old news, even before the link clears it.
    publish
        .send(engine_reports(ServiceState::Healthy, 0))
        .unwrap();
    cx.run_until_parked();
    assert!(!shown(cx, window, None, "engine-problem"));
}

#[ui::test]
fn a_notice_asks_to_move_the_app_in_plain_words(cx: &mut TestAppContext) {
    let (_publish, live) = watch::channel(Live::default());
    let (window, shell) = open(cx, live);
    assert!(!shown(cx, window, None, "notice-0"));
    shell.update(cx, |shell, cx| {
        shell.no_tabs().update(cx, |no_tabs, cx| {
            no_tabs.add_notice(
                "Move Isonomic to Applications",
                "Move Isonomic to the Applications folder and open it from there.".into(),
                cx,
            )
        })
    });
    cx.run_until_parked();
    // Above "No tabs open".
    assert!(shown(cx, window, None, "notice-0"));
    let (notice, empty) = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let bounds = |id: &'static str| window.find(id).bounds();
            (bounds("notice-0"), bounds(NO_TABS))
        })
        .unwrap();
    assert!(notice.bottom() <= empty.top());
}

/// The headless test window can't read a title back (it keeps none), so
/// this checks what the app opens its window with; the title bar itself is
/// checked on the Mac.
#[ui::test]
fn the_window_opens_titled(cx: &mut TestAppContext) {
    let options = cx.update(|cx| shell::lifecycle::window_options(cx, None));
    let title = options.titlebar.and_then(|bar| bar.title);
    assert_eq!(title.as_deref(), Some(shell::lifecycle::TITLE));
    assert_eq!(options.app_id.as_deref(), Some(shell::APP_ID));
    assert!(options.window_bounds.is_some(), "it opens at a set size");
}

#[ui::test]
fn the_window_can_be_made_no_smaller_than_its_minimum(cx: &mut ui::TestAppContext) {
    let options = cx.update(|cx| shell::lifecycle::window_options(cx, None));
    assert_eq!(options.window_min_size, Some(ui::tokens::window_minimum()));
}

#[ui::test]
fn a_notice_shows_over_a_tab_too(cx: &mut TestAppContext) {
    let (_publish, live) = watch::channel(Live::default());
    let (window, shell) = open(cx, live);
    // A tab is on screen, not "No tabs open".
    cx.update_window(window, |_, window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open_preview("Plan", shell::preview::SAMPLE, window, cx);
        })
    })
    .unwrap();
    cx.run_until_parked();
    assert!(!shown(cx, window, None, NO_TABS));
    shell.update(cx, |shell, cx| {
        shell.no_tabs().update(cx, |no_tabs, cx| {
            no_tabs.add_notice(
                "Move Isonomic to Applications",
                "Move Isonomic to the Applications folder and open it from there.".into(),
                cx,
            )
        })
    });
    cx.run_until_parked();
    assert!(
        shown(cx, window, None, "notice-0"),
        "the tab hides no notice"
    );
    let (notice, tab) = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let bounds = |id: &'static str| window.find(id).bounds();
            (bounds("notice-0"), bounds("tab-host"))
        })
        .unwrap();
    assert!(notice.bottom() <= tab.top(), "it sits above the tab");
}

#[ui::test]
fn a_closed_notice_is_taken_down_and_the_others_stay(cx: &mut TestAppContext) {
    let (_publish, live) = watch::channel(Live::default());
    let (window, shell) = open(cx, live);
    shell.update(cx, |shell, cx| {
        shell.no_tabs().update(cx, |no_tabs, cx| {
            no_tabs.replace_notice("Couldn't update", Some("Try again later.".into()), cx);
            no_tabs.add_notice("Move Isonomic", "Move it to Applications.".into(), cx);
        })
    });
    cx.run_until_parked();
    assert!(shown(cx, window, None, "notice-1"));
    // As its close button does: the kit's button can't be found by a test.
    shell.update(cx, |shell, cx| {
        shell.no_tabs().update(cx, |no_tabs, cx| {
            no_tabs.close_notice("Move Isonomic", "Move it to Applications.", cx)
        })
    });
    cx.run_until_parked();
    assert!(shown(cx, window, None, "notice-0"));
    assert!(!shown(cx, window, None, "notice-1"));
}
