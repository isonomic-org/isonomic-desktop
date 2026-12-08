// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The joins between the updater and the window, in a real (off-screen)
//! window: what a click leads to when the install was replaced and when
//! it was not, and that the rail's button follows the updater's state.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_client::Live;
use reports::guard::LaunchGuard;
use shell::logs::LogSource;
use shell::updates::{UpdateStage, UpdateStatus};
use shell::Shell;
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, WindowOptions};
use updates::{Stage, State};

use super::{join, relaunch};

struct NoLogs;

impl LogSource for NoLogs {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

const BUTTON: &str = "rail-button-update";

/// A launch that has been counted and has not yet lasted: `1` in the
/// guard's file until something calls it a good one.
fn counted_launch(capsule: &std::path::Path) -> (Arc<LaunchGuard>, impl Fn() -> String) {
    let guard = LaunchGuard::in_capsule(capsule);
    assert_eq!(guard.begin(), 0);
    let file = capsule.join("reports").join("launches");
    (Arc::new(guard), move || {
        std::fs::read_to_string(&file).unwrap()
    })
}

/// One click's relaunch, with `replaced` as what became of the install:
/// how many times the window quit.
fn clicked(
    cx: &mut TestAppContext,
    guard: &Arc<LaunchGuard>,
    replaced: Result<(), String>,
) -> usize {
    let quits = Rc::new(Cell::new(0));
    let quit = {
        let quits = Rc::clone(&quits);
        move |_: &mut ui::App| quits.set(quits.get() + 1)
    };
    let pending = Arc::new(std::sync::atomic::AtomicBool::new(false));
    cx.update(|cx| relaunch(move || replaced, Arc::clone(guard), quit, pending, cx));
    cx.run_until_parked();
    quits.get()
}

#[ui::test]
fn a_click_quits_only_once_the_install_was_replaced(cx: &mut TestAppContext) {
    let capsule = tempfile::tempdir().unwrap();
    let (guard, launches) = counted_launch(capsule.path());

    // The install could not be replaced: the window goes on running, and
    // this launch is not counted a good one because of the click.
    assert_eq!(clicked(cx, &guard, Err("it broke".into())), 0);
    assert_eq!(launches(), "1");

    // Replaced: a good launch, then the quit, once.
    assert_eq!(clicked(cx, &guard, Ok(())), 1);
    assert_eq!(launches(), "0");
}

#[ui::test]
fn a_double_click_is_one_relaunch(cx: &mut TestAppContext) {
    let capsule = tempfile::tempdir().unwrap();
    let (guard, _) = counted_launch(capsule.path());
    let pending = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let tries = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let click = |cx: &mut TestAppContext| {
        let tries = Arc::clone(&tries);
        let replace = move || {
            tries.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Err("it broke".to_string())
        };
        let (guard, pending) = (Arc::clone(&guard), Arc::clone(&pending));
        cx.update(|cx| relaunch(replace, guard, |_| {}, pending, cx));
    };
    // Two clicks before the first has been answered: one try.
    click(cx);
    click(cx);
    cx.run_until_parked();
    assert_eq!(tries.load(std::sync::atomic::Ordering::SeqCst), 1);
    // Answered, and failed: the next click tries again.
    click(cx);
    cx.run_until_parked();
    assert_eq!(tries.load(std::sync::atomic::Ordering::SeqCst), 2);
}

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Shell>) {
    let (_, live) = watch::channel(Live::default());
    cx.update(|cx| {
        ui::init(cx);
        ui::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| Shell::new(live, Arc::new(NoLogs), cx))
        })
        .expect("open test window")
    })
}

fn click_button(cx: &mut TestAppContext, window: AnyWindowHandle) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        if window.try_find(BUTTON).is_some() {
            window.click(BUTTON, cx);
        }
    })
    .unwrap();
    cx.run_until_parked();
}

#[ui::test]
fn the_rail_follows_the_updater_and_its_button_is_the_click(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let (updater, states) = watch::channel(State::default());
    let clicks = Rc::new(Cell::new(0));
    let click = {
        let clicks = Rc::clone(&clicks);
        move |_: &mut ui::App| clicks.set(clicks.get() + 1)
    };
    let joined = shell.update(cx, |_, cx| {
        cx.spawn(async move |shell, cx| join(states, click, shell, cx).await)
    });
    let shown = |cx: &mut TestAppContext| -> UpdateStatus {
        cx.run_until_parked();
        shell.read_with(cx, |shell, _| shell.update_status().clone())
    };

    // Up to date: no button, and nothing to click.
    assert_eq!(shown(cx), UpdateStatus::default());
    click_button(cx, window);
    assert_eq!(clicks.get(), 0);

    // Each state the updater sends is the one on show.
    let version = "0.9.1 (231)".to_string();
    let state = |stage| State {
        stage,
        version: version.clone(),
        ..State::default()
    };
    updater.send(state(Stage::Downloading)).unwrap();
    assert_eq!(shown(cx).stage, UpdateStage::Available);
    click_button(cx, window);
    assert_eq!(clicks.get(), 0);

    updater.send(state(Stage::Ready)).unwrap();
    let ready = shown(cx);
    assert_eq!(ready.stage, UpdateStage::Ready);
    assert_eq!(ready.version, version);
    click_button(cx, window);
    assert_eq!(clicks.get(), 1);

    // A failed click's answer arrives whole, with its counts.
    let failed = State {
        problem: Some("it broke".into()),
        about: "0.9.1 (231)".into(),
        problems: 1,
        failed_clicks: 1,
        ..state(Stage::Ready)
    };
    updater.send(failed).unwrap();
    let told = shown(cx);
    assert_eq!(told.problem.as_deref(), Some("it broke"));
    assert_eq!((told.problems, told.failed_clicks), (1, 1));
    // And a problem that no longer holds goes from the window too.
    updater.send(State::default()).unwrap();
    assert_eq!(shown(cx), UpdateStatus::default());

    // The updater gone, the join ends; what was on show stays.
    drop(updater);
    cx.run_until_parked();
    assert!(joined.is_ready());
}
