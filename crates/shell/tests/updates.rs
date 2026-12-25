// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The update button at the foot of the rail, in a real (off-screen)
//! window: when it shows, what it is called, what a click does, and where
//! a failure is said, the first time and every time after.

extern crate ui as gpui;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_app::MemorySettings;
use isonomic_client::Live;
use shell::logs::LogSource;
use shell::updates::{UpdateStage, UpdateStatus, AVAILABLE, PROBLEM_TITLE, RELAUNCH};
use shell::Shell;
use tokio::sync::watch;
use ui::component::WindowExt as _;
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, TestAppContext,
    WindowBounds, WindowOptions,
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

const HEIGHT: f32 = 600.;

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Shell>) {
    let (_, live) = watch::channel(Live::default());
    cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(900.), px(HEIGHT)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| Shell::new(live, Arc::new(NoLogs), cx))
        })
        .expect("open test window")
    })
}

fn shown(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id).is_some_and(|element| element.visible())
    })
    .unwrap()
}

fn click(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

fn set(cx: &mut TestAppContext, shell: &Entity<Shell>, stage: UpdateStage, problem: Option<&str>) {
    said(cx, shell, stage, problem, (problem.is_some() as u64, 0));
}

/// The status with `problem`, after `counts`: how many problems have been
/// said, and how many clicks have failed.
fn said(
    cx: &mut TestAppContext,
    shell: &Entity<Shell>,
    stage: UpdateStage,
    problem: Option<&str>,
    (problems, failed_clicks): (u64, u64),
) {
    let status = UpdateStatus {
        stage,
        version: "0.9.1 (231)".into(),
        problem: problem.map(str::to_string),
        problems,
        failed_clicks,
        // Every click in these tests fails in the same words.
        click_answer: (failed_clicks > 0).then(|| FAILED.to_string()),
        unchecked: false,
    };
    shell.update(cx, |shell, cx| shell.set_update(status, cx));
    cx.run_until_parked();
}

fn label(cx: &mut TestAppContext, shell: &Entity<Shell>) -> Option<&'static str> {
    shell.read_with(cx, |shell, _| shell.update_status().label())
}

#[ui::test]
fn the_button_shows_only_while_there_is_an_update_and_a_click_relaunches(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let clicks = Rc::new(Cell::new(0));
    let counted = Rc::clone(&clicks);
    shell.update(cx, |shell, _| {
        shell.on_relaunch(move |_| counted.set(counted.get() + 1))
    });

    // Up to date: no button.
    assert!(!shown(cx, window, "rail-update"));
    assert_eq!(label(cx, &shell), None);

    // Downloading: the button is there, named, and a click does nothing.
    set(cx, &shell, UpdateStage::Available, None);
    assert!(shown(cx, window, "rail-update"));
    assert_eq!(label(cx, &shell), Some(AVAILABLE));
    assert_eq!(AVAILABLE, "Update available");
    click(cx, window, "rail-button-update");
    assert_eq!(clicks.get(), 0);

    // Verified: named for what a click does, and a click does it.
    set(cx, &shell, UpdateStage::Ready, None);
    assert_eq!(label(cx, &shell), Some(RELAUNCH));
    assert_eq!(RELAUNCH, "Relaunch to update");
    // The name is on the button itself, for a screen reader.
    let named = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let button = window.find("rail-button-update");
            button.label().map(str::to_string)
        })
        .unwrap();
    assert_eq!(named.as_deref(), Some(RELAUNCH));
    click(cx, window, "rail-button-update");
    assert_eq!(clicks.get(), 1);

    // Relaunching: a second click does not start a second relaunch.
    set(cx, &shell, UpdateStage::Relaunching, None);
    assert!(shown(cx, window, "rail-update"));
    click(cx, window, "rail-button-update");
    assert_eq!(clicks.get(), 1);

    // Nothing newer any more: the button goes.
    set(cx, &shell, UpdateStage::None, None);
    assert!(!shown(cx, window, "rail-update"));
}

#[ui::test]
fn the_button_sits_at_the_bottom_left_above_the_gear(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    shell.update(cx, |shell, cx| {
        shell.offer_settings(Arc::new(MemorySettings::default()), cx)
    });
    set(cx, &shell, UpdateStage::Ready, None);
    let (update, gear, home, rail) = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let bounds = |id: &'static str| window.find(id).bounds();
            (
                bounds("rail-update"),
                bounds("rail-settings"),
                bounds("rail-home"),
                bounds("rail"),
            )
        })
        .unwrap();
    // On the rail, which is the window's left edge.
    assert!(update.left() >= rail.left() && update.right() <= rail.right());
    assert_eq!(rail.left(), px(0.));
    // At its foot: far below the tabs, just above the gear, near the bottom.
    assert!(update.top() > home.bottom() + px(200.));
    assert!(update.bottom() <= gear.top());
    assert!(gear.top() - update.bottom() < px(16.));
    assert!(px(HEIGHT) - update.bottom() < px(64.));
}

#[ui::test]
fn a_failure_is_a_notice_on_home_and_blocks_nothing(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let said = "Isonomic 0.9.1 (231) was not installed: the download's \
                SHA-256 is not the one the release lists. Isonomic will try again later.";
    set(cx, &shell, UpdateStage::None, Some(said));
    assert!(shown(cx, window, "home-notice"));
    let on_home = shell.read_with(cx, |shell, cx| shell.home().read(cx).notices().to_vec());
    assert_eq!(on_home.len(), 1);
    assert_eq!(on_home[0].0.as_ref(), PROBLEM_TITLE);
    assert_eq!(on_home[0].1, said);
    // The window is as usable as before: no dialog, the rail still works.
    assert!(shown(cx, window, "rail-home"));
    assert!(!shown(cx, window, "rail-update"));

    // The same failure at the next check is not said twice.
    set(cx, &shell, UpdateStage::Available, Some(said));
    set(cx, &shell, UpdateStage::None, Some(said));
    assert_eq!(notices(cx, &shell), [said]);
    // Nobody clicked: nothing passes over the window.
    assert_eq!(passing(cx, window), 0);

    // The retry that works brings the button, and the notice goes: it
    // would no longer be true.
    set(cx, &shell, UpdateStage::Ready, None);
    assert!(notices(cx, &shell).is_empty());
    assert!(!shown(cx, window, "home-notice"));
    assert!(shown(cx, window, "rail-update"));
}

/// The texts of the update notices on Home.
fn notices(cx: &mut TestAppContext, shell: &Entity<Shell>) -> Vec<String> {
    shell.read_with(cx, |shell, cx| {
        let notices = shell.home().read(cx).notices();
        let ours = notices.iter().filter(|(t, _)| t.as_ref() == PROBLEM_TITLE);
        ours.map(|(_, text)| text.clone()).collect()
    })
}

/// How many passing messages are over the window.
fn passing(cx: &mut TestAppContext, window: AnyWindowHandle) -> usize {
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| window.notifications(cx).len())
        .unwrap()
}

const FAILED: &str = "Isonomic could not relaunch into 0.9.1 (231): the installed copy could \
                      not be replaced (permission denied). It is still running the version it \
                      started with.";
const BACKGROUND: &str = "Isonomic 0.9.2 (240) was not installed: the download could not be \
                          unpacked. Isonomic will try again later.";

#[ui::test]
fn a_click_that_fails_is_said_every_time_even_in_the_same_words(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let clicks = Rc::new(Cell::new(0));
    let counted = Rc::clone(&clicks);
    shell.update(cx, |shell, _| {
        shell.on_relaunch(move |_| counted.set(counted.get() + 1))
    });
    set(cx, &shell, UpdateStage::Ready, None);

    // The click fails: said over the window, and kept on Home.
    click(cx, window, "rail-button-update");
    said(cx, &shell, UpdateStage::Ready, Some(FAILED), (1, 1));
    assert_eq!(passing(cx, window), 1);
    assert_eq!(notices(cx, &shell), [FAILED]);

    // A second click fails the same way, so quickly that the window sees
    // nothing in between but the counts. It is said again, and Home does
    // not show the same notice twice.
    click(cx, window, "rail-button-update");
    assert_eq!(clicks.get(), 2);
    said(cx, &shell, UpdateStage::Ready, Some(FAILED), (2, 2));
    assert_eq!(passing(cx, window), 2);
    assert_eq!(notices(cx, &shell), [FAILED]);

    // A third, this time seen relaunching first, which takes the notice
    // down until the failure is known.
    click(cx, window, "rail-button-update");
    said(cx, &shell, UpdateStage::Relaunching, None, (2, 2));
    assert!(notices(cx, &shell).is_empty());
    assert_eq!(passing(cx, window), 2);
    said(cx, &shell, UpdateStage::Ready, Some(FAILED), (3, 3));
    assert_eq!(passing(cx, window), 3);
    assert_eq!(notices(cx, &shell), [FAILED]);

    // Something going wrong in the background, with no click to answer,
    // changes Home's notice and passes nothing over the window.
    said(cx, &shell, UpdateStage::Ready, Some(BACKGROUND), (4, 3));
    assert_eq!(notices(cx, &shell), [BACKGROUND]);
    assert_eq!(passing(cx, window), 3);
}

#[ui::test]
fn a_failed_click_is_said_even_when_the_button_is_seen_back_before_the_reason(
    cx: &mut TestAppContext,
) {
    let (window, shell) = open(cx);
    shell.update(cx, |shell, _| shell.on_relaunch(|_| {}));
    set(cx, &shell, UpdateStage::Ready, None);

    // The click, the relaunch under way, then the button back with no
    // reason yet, and only then the reason: three states, not two.
    click(cx, window, "rail-button-update");
    said(cx, &shell, UpdateStage::Relaunching, None, (0, 0));
    said(cx, &shell, UpdateStage::Ready, None, (0, 0));
    assert_eq!(passing(cx, window), 0);
    said(cx, &shell, UpdateStage::Ready, Some(FAILED), (1, 1));
    assert_eq!(passing(cx, window), 1);
    assert_eq!(notices(cx, &shell), [FAILED]);
}

#[ui::test]
fn a_click_that_changed_nothing_does_not_claim_a_later_background_problem(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let clicks = Rc::new(Cell::new(0));
    let counted = Rc::clone(&clicks);
    shell.update(cx, |shell, _| {
        shell.on_relaunch(move |_| counted.set(counted.get() + 1))
    });
    set(cx, &shell, UpdateStage::Ready, None);

    // The click finds nothing ready any more (the button was out of
    // date): no state follows it.
    click(cx, window, "rail-button-update");
    assert_eq!(clicks.get(), 1);
    assert_eq!(passing(cx, window), 0);

    // Hours later a check in the background has something to say. It is
    // Home's notice, and nothing passes over the window: no click failed.
    said(cx, &shell, UpdateStage::Ready, Some(BACKGROUND), (1, 0));
    assert_eq!(notices(cx, &shell), [BACKGROUND]);
    assert_eq!(passing(cx, window), 0);
    said(cx, &shell, UpdateStage::None, Some(FAILED), (2, 0));
    assert_eq!(passing(cx, window), 0);

    // A click that does fail after that is still said.
    said(cx, &shell, UpdateStage::Ready, Some(FAILED), (3, 1));
    assert_eq!(passing(cx, window), 1);
}

#[ui::test]
fn a_failed_click_is_said_even_when_a_check_has_changed_the_problem_since(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    shell.update(cx, |shell, _| shell.on_relaunch(|_| {}));
    set(cx, &shell, UpdateStage::Ready, None);

    // The click failed, and before the window saw it a check found the
    // staged release withdrawn (the problem went) or said something of
    // its own: the click is still answered, once each time.
    click(cx, window, "rail-button-update");
    said(cx, &shell, UpdateStage::None, None, (1, 1));
    assert_eq!(passing(cx, window), 1);
    assert!(notices(cx, &shell).is_empty());
    said(cx, &shell, UpdateStage::Ready, Some(BACKGROUND), (3, 2));
    assert_eq!(passing(cx, window), 2);
    assert_eq!(notices(cx, &shell), [BACKGROUND]);
}
