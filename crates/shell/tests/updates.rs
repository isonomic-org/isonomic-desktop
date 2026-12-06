// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The update button at the foot of the rail, in a real (off-screen)
//! window: when it shows, what it is called, what a click does, and where
//! a failure is said.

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
    let status = UpdateStatus {
        stage,
        version: "0.9.1 (231)".into(),
        problem: problem.map(str::to_string),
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
    let said = "Isonomic 0.9.1 (231) was downloaded but not installed: the download's \
                SHA-256 is not the one the release lists. Isonomic will try again later.";
    set(cx, &shell, UpdateStage::None, Some(said));
    assert!(shown(cx, window, "home-notice"));
    let notices = shell.read_with(cx, |shell, cx| shell.home().read(cx).notices().to_vec());
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].0.as_ref(), PROBLEM_TITLE);
    assert_eq!(notices[0].1, said);
    // The window is as usable as before: no dialog, the rail still works.
    assert!(shown(cx, window, "rail-home"));
    assert!(!shown(cx, window, "rail-update"));

    // The same failure at the next check is not said twice; the retry
    // that works brings the button.
    set(cx, &shell, UpdateStage::Available, Some(said));
    set(cx, &shell, UpdateStage::Ready, Some(said));
    let count = shell.read_with(cx, |shell, cx| shell.home().read(cx).notices().len());
    assert_eq!(count, 1);
    assert!(shown(cx, window, "rail-update"));
}
