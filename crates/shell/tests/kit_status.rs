// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The recovery kit's row in Settings › Account, filled from the engine's
//! kit status, in a headless window.

extern crate ui as gpui;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use isonomic_app::MemorySettings;
use isonomic_client::Live;
use isonomic_proto::identity::KitStatus;
use shell::settings::engine::SettingsEngine;
use shell::settings::pages::account::KitRow;
use shell::settings::Settings;
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, TestAppContext,
    WindowBounds, WindowOptions,
};

type Answer = Box<dyn Fn() -> BoxFuture<'static, Result<KitStatus, String>> + Send + Sync>;

/// Answers for the engine as `answer` says, with the engine reachable.
struct Engine {
    live: watch::Receiver<Live>,
    _tell: watch::Sender<Live>,
    answer: Answer,
}

impl Engine {
    fn new(answer: Answer) -> Arc<Engine> {
        let (tell, live) = watch::channel(Live {
            connected: true,
            ..Live::default()
        });
        Arc::new(Engine {
            live,
            _tell: tell,
            answer,
        })
    }

    fn answering(answer: Result<KitStatus, String>) -> Arc<Engine> {
        Engine::new(Box::new(move || {
            let answer = answer.clone();
            Box::pin(async move { answer })
        }))
    }
}

impl SettingsEngine for Engine {
    fn live(&self) -> watch::Receiver<Live> {
        self.live.clone()
    }

    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>> {
        (self.answer)()
    }

    fn shutdown(&self) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

impl shell::logs::LogSource for Engine {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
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
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| Settings::new(Arc::new(MemorySettings::default()), None, cx))
        })
        .expect("open test window")
    });
    view.update(cx, |view, cx| view.open("account", cx));
    (window, view)
}

/// Draw a frame, then what the kit's row shows: its line and its status.
fn row(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    view: &Entity<Settings>,
) -> Option<(String, String)> {
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    view.read_with(cx, |v, _| {
        v.kit().map(|row| (row.about(), row.status().to_string()))
    })
}

#[ui::test]
fn the_kit_row_says_when_the_kit_was_saved(cx: &mut TestAppContext) {
    let (window, view) = open(cx);
    // Before the engine is asked, the row says nothing of its own.
    assert_eq!(row(cx, window, &view), None);
    assert_eq!(view.read_with(cx, |v, cx| v.page(cx)), "account");

    let saved = Engine::answering(Ok(KitStatus {
        saved_at: Some(1_796_256_000), // 2026-12-03
        exported_at: Some(1_796_255_000),
    }));
    view.update(cx, |view, cx| view.follow_kit(saved, cx));
    assert_eq!(row(cx, window, &view).unwrap().1, "Checking");
    cx.run_until_parked();
    assert_eq!(
        row(cx, window, &view),
        Some(("Saved Dec 3, 2026".to_string(), "Saved".to_string()))
    );
}

#[ui::test]
fn the_kit_row_says_it_is_not_saved_or_why_it_cannot_tell(cx: &mut TestAppContext) {
    let (window, view) = open(cx);
    let never = Engine::answering(Ok(KitStatus::default()));
    view.update(cx, |view, cx| view.follow_kit(never, cx));
    cx.run_until_parked();
    assert_eq!(
        row(cx, window, &view),
        Some(("Not saved yet".to_string(), "Not saved".to_string()))
    );

    let down = Engine::answering(Err("the engine is not running".into()));
    view.update(cx, |view, cx| view.follow_kit(down, cx));
    cx.run_until_parked();
    assert!(matches!(
        view.read_with(cx, |v, _| v.kit().cloned()),
        Some(KitRow::Failed(_))
    ));
    let (line, status) = row(cx, window, &view).unwrap();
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

#[ui::test]
fn the_window_asks_each_time_settings_shows(cx: &mut TestAppContext) {
    let asks = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&asks);
    let engine = Engine::new(Box::new(move || {
        counted.fetch_add(1, Ordering::Relaxed);
        Box::pin(async { Ok(KitStatus::default()) })
    }));
    let (_, live) = watch::channel(Live::default());
    let (window, shell) = cx.update(|cx| {
        ui::init(cx);
        ui::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| {
                let mut shell = shell::Shell::new(live, Arc::new(NoLogs), cx);
                shell.offer_settings(Arc::new(MemorySettings::default()), cx);
                shell.offer_settings_engine(engine);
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
    assert_eq!(asks.load(Ordering::Relaxed), 2);
}

#[ui::test]
fn an_older_answer_never_replaces_a_newer_one(cx: &mut TestAppContext) {
    let (window, view) = open(cx);
    let (tell, answer) = futures::channel::oneshot::channel();
    let answer = Mutex::new(Some(answer));
    let slow = Engine::new(Box::new(move || {
        let answer = answer.lock().unwrap().take().expect("asked once");
        Box::pin(async move { answer.await.map_err(|_| "dropped".to_string()) })
    }));
    view.update(cx, |view, cx| view.follow_kit(slow, cx));
    let saved = Engine::answering(Ok(KitStatus {
        saved_at: Some(1_796_256_000),
        exported_at: None,
    }));
    view.update(cx, |view, cx| view.follow_kit(saved, cx));
    cx.run_until_parked();
    // The first ask's answer comes last, and is not shown.
    let _ = tell.send(KitStatus::default());
    cx.run_until_parked();
    assert_eq!(
        row(cx, window, &view),
        Some(("Saved Dec 3, 2026".to_string(), "Saved".to_string()))
    );
}
