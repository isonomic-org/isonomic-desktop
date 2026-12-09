// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The recovery kit's row in Settings › Keys & recovery, filled from the
//! engine's kit status in place of the page's sample, in a headless window.

extern crate ui as gpui;

use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_app::MemorySettings;
use isonomic_proto::identity::KitStatus;
use shell::settings::kit::{KitRow, KitSource, PAGE, ROW};
use shell::settings::Settings;
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, TestAppContext,
    WindowBounds, WindowOptions,
};

/// Answers as the engine would, or fails.
struct Stub(Result<KitStatus, String>);

impl KitSource for Stub {
    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>> {
        let answer = self.0.clone();
        Box::pin(async move { answer })
    }
}

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Settings>) {
    let (window, view) = cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(1376.), px(968.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |window, cx| {
            cx.new(|cx| Settings::new(Arc::new(MemorySettings::default()), window, cx))
        })
        .expect("open test window")
    });
    view.update(cx, |view, cx| view.go(PAGE, cx));
    (window, view)
}

/// Draw a frame, then what the kit's row shows: its line and its status.
fn row(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    view: &Entity<Settings>,
) -> (String, String) {
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    view.read_with(cx, |v, _| {
        (
            v.kit_about(PAGE, ROW).unwrap_or_default(),
            v.kit_status(PAGE, ROW).unwrap_or_default().to_string(),
        )
    })
}

#[ui::test]
fn the_kit_row_says_when_the_kit_was_saved(cx: &mut TestAppContext) {
    let (window, view) = open(cx);
    // Before the engine is asked, nothing replaces the page's sample.
    assert_eq!(row(cx, window, &view), (String::new(), String::new()));

    let saved = Stub(Ok(KitStatus {
        saved_at: Some(1_796_256_000), // 2026-12-03
        exported_at: Some(1_796_255_000),
    }));
    view.update(cx, |view, cx| view.follow_kit(Arc::new(saved), cx));
    assert_eq!(row(cx, window, &view).1, "Checking");
    cx.run_until_parked();
    assert_eq!(
        row(cx, window, &view),
        ("Saved Dec 3, 2026".to_string(), "Saved".to_string())
    );
    assert_eq!(
        view.read_with(cx, |v, _| v.kit_about(PAGE, "regenerate-recovery-kit")),
        None
    );
}

#[ui::test]
fn the_kit_row_says_it_is_not_saved_or_why_it_cannot_tell(cx: &mut TestAppContext) {
    let (window, view) = open(cx);
    let never = Stub(Ok(KitStatus::default()));
    view.update(cx, |view, cx| view.follow_kit(Arc::new(never), cx));
    cx.run_until_parked();
    assert_eq!(
        row(cx, window, &view),
        ("Not saved yet".to_string(), "Not saved".to_string())
    );

    let down = Stub(Err("the engine is not running".into()));
    view.update(cx, |view, cx| view.follow_kit(Arc::new(down), cx));
    cx.run_until_parked();
    assert!(matches!(
        view.read_with(cx, |v, _| v.kit().cloned()),
        Some(KitRow::Failed(_))
    ));
    let (line, status) = row(cx, window, &view);
    assert!(line.contains("the engine is not running"), "{line}");
    assert_eq!(status, "Unknown");
}

struct NoLogs;

impl shell::logs::LogSource for NoLogs {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

/// Counts the asks, answering "never saved".
struct Counted(Arc<std::sync::atomic::AtomicUsize>);

impl KitSource for Counted {
    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Box::pin(async { Ok(KitStatus::default()) })
    }
}

#[ui::test]
fn the_window_asks_each_time_settings_shows(cx: &mut TestAppContext) {
    let asks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let source = Arc::new(Counted(Arc::clone(&asks)));
    let (_, live) = tokio::sync::watch::channel(isonomic_client::Live::default());
    let (window, shell) = cx.update(|cx| {
        ui::init(cx);
        ui::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| {
                let mut shell = shell::Shell::new(live, Arc::new(NoLogs), cx);
                shell.offer_settings(Arc::new(MemorySettings::default()), cx);
                shell.offer_kit_status(source);
                shell
            })
        })
        .expect("open test window")
    });
    let show = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.show_settings(window, cx))
        })
        .unwrap();
        cx.run_until_parked();
    };
    show(cx);
    let settings = shell
        .read_with(cx, |s, _| s.settings().cloned())
        .expect("Settings is on show");
    assert_eq!(
        settings.read_with(cx, |v, _| v.kit().cloned()),
        Some(KitRow::Known(KitStatus::default()))
    );
    show(cx);
    assert_eq!(asks.load(std::sync::atomic::Ordering::Relaxed), 2);
}

/// Answers only when told to.
struct Later(std::sync::Mutex<Option<futures::channel::oneshot::Receiver<KitStatus>>>);

impl KitSource for Later {
    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>> {
        let answer = self.0.lock().unwrap().take().expect("asked once");
        Box::pin(async move { answer.await.map_err(|_| "dropped".to_string()) })
    }
}

#[ui::test]
fn an_older_answer_never_replaces_a_newer_one(cx: &mut TestAppContext) {
    let (window, view) = open(cx);
    let (tell, answer) = futures::channel::oneshot::channel();
    let slow = Later(std::sync::Mutex::new(Some(answer)));
    view.update(cx, |view, cx| view.follow_kit(Arc::new(slow), cx));
    let saved = Stub(Ok(KitStatus {
        saved_at: Some(1_796_256_000),
        exported_at: None,
    }));
    view.update(cx, |view, cx| view.follow_kit(Arc::new(saved), cx));
    cx.run_until_parked();
    // The first ask's answer comes last, and is not shown.
    let _ = tell.send(KitStatus::default());
    cx.run_until_parked();
    assert_eq!(
        row(cx, window, &view),
        ("Saved Dec 3, 2026".to_string(), "Saved".to_string())
    );
}
