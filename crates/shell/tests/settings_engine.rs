// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Engine page against the SDK's in-memory engine over the real
//! client: services shown live, Retry on a degraded one, each service's
//! log following its status, Restart asking the engine to stop in order,
//! and the recovery kit's row when the engine goes away while it is still
//! being asked.
//!
//! The engine and client run on their own Tokio
//! runtime and the test relays what the client sees to the window, since
//! GPUI's test scheduler refuses wakeups from other threads.

extern crate ui as gpui;

use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use isonomic_app::MemorySettings;
use isonomic_client::{Client, Live};
use isonomic_proto::identity::KitStatus;
use isonomic_proto::ServiceState;
use isonomic_testkit::TestEngine;
use shell::logs::{LogSource, LINES};
use shell::settings::engine::SettingsEngine;
use shell::settings::ids;
use shell::settings::pages::account::KitRow;
use shell::settings::pages::engine::{self as page, service_id};
use shell::settings::Settings;
use tokio::runtime::{Handle, Runtime};
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, SharedString,
    TestAppContext, WindowBounds, WindowOptions,
};

/// Calls over the real client on the engine's runtime, handed to GPUI
/// finished. The kit's status waits until the test answers it.
struct Relayed {
    client: Client,
    runtime: Handle,
    live: watch::Receiver<Live>,
    kit: watch::Receiver<Option<KitStatus>>,
}

impl LogSource for Relayed {
    fn last_lines(&self, service: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        let lines = self
            .runtime
            .block_on(self.client.logs(service, Some(LINES)))
            .map_err(|error| error.to_string());
        Box::pin(async move { lines })
    }

    fn retry(&self, service: &str) -> BoxFuture<'static, Result<(), String>> {
        let sent = self
            .runtime
            .block_on(self.client.retry(service))
            .map_err(|error| error.to_string());
        Box::pin(async move { sent })
    }
}

impl SettingsEngine for Relayed {
    fn live(&self) -> watch::Receiver<Live> {
        self.live.clone()
    }

    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>> {
        let mut kit = self.kit.clone();
        Box::pin(async move {
            let answer = kit.wait_for(Option::is_some).await;
            answer
                .map(|kit| kit.clone().unwrap_or_default())
                .map_err(|_| "gone".to_string())
        })
    }

    fn shutdown(&self) -> BoxFuture<'static, Result<(), String>> {
        let stopped = self
            .runtime
            .block_on(self.client.shutdown())
            .map_err(|error| error.to_string());
        Box::pin(async move { stopped })
    }
}

struct Harness {
    engine: TestEngine,
    window: AnyWindowHandle,
    view: Entity<Settings>,
    client_live: watch::Receiver<Live>,
    relay: watch::Sender<Live>,
    /// Answers the kit's status; nothing is answered until it is.
    _kit: watch::Sender<Option<KitStatus>>,
    runtime: Runtime,
}

fn open(cx: &mut TestAppContext) -> Harness {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = TestEngine::new();
    engine.set_logs("postgres", &["ready to accept connections"]);
    let client = {
        let _inside = runtime.enter();
        engine.client()
    };
    let client_live = client.live();
    let (relay, live) = watch::channel(Live::default());
    let (answer, kit) = watch::channel(None);
    let source: Arc<dyn SettingsEngine> = Arc::new(Relayed {
        client,
        runtime: runtime.handle().clone(),
        live,
        kit,
    });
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
            cx.new(|cx| Settings::new(Arc::new(MemorySettings::default()), Some(source), cx))
        })
        .expect("open test window")
    });
    let h = Harness {
        engine,
        window,
        view,
        client_live,
        relay,
        _kit: answer,
        runtime,
    };
    h.settle(cx);
    assert!(h.view.update(cx, |view, cx| view.open(page::PAGE, cx)));
    cx.run_until_parked();
    h
}

impl Harness {
    fn shown(&self, cx: &mut TestAppContext, id: &str) -> bool {
        let id = SharedString::from(id.to_string());
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.render_frame(cx);
            window.try_find(id).is_some_and(|found| found.visible())
        })
        .unwrap()
    }

    fn click(&self, cx: &mut TestAppContext, id: &str) {
        let id = SharedString::from(id.to_string());
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.click(id, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    /// Wait until the client has seen what the engine did, then show the
    /// window what the client sees.
    fn settle(&self, cx: &mut TestAppContext) {
        let want = self.engine.system();
        let mut live = self.client_live.clone();
        let seen = self.runtime.block_on(async {
            let wait = live.wait_for(|live| live.system.as_ref() == Some(&want));
            tokio::time::timeout(Duration::from_secs(10), wait)
                .await
                .map(|seen| seen.map(|live| live.clone()))
        });
        let seen = seen
            .expect("the client caught up with the engine")
            .expect("the client is running");
        self.relay.send_replace(seen);
        cx.run_until_parked();
    }
}

#[ui::test]
fn services_show_live_and_retry_starts_a_degraded_one(cx: &mut TestAppContext) {
    let h = open(cx);
    assert!(h.shown(cx, &page::services_id()));
    assert!(h.shown(cx, &service_id("postgres", "")));
    assert!(!h.shown(cx, &service_id("postgres", "retry")));
    assert!(!h.shown(cx, &ids::control(page::PAGE, page::VERSIONS)));

    h.engine.set_state("postgres", ServiceState::Degraded);
    h.engine.on_retry("postgres", ServiceState::Healthy);
    h.settle(cx);
    assert!(h.shown(cx, &service_id("postgres", "retry")));

    h.click(cx, &service_id("postgres", "retry"));
    assert_eq!(h.engine.retries(), ["postgres"]);
    h.settle(cx);
    assert!(
        !h.shown(cx, &service_id("postgres", "retry")),
        "healthy again: no Retry"
    );
    assert!(h.view.read_with(cx, |v, _| v.ops().retrying.is_empty()));
}

#[ui::test]
fn a_refused_retry_says_why(cx: &mut TestAppContext) {
    let h = open(cx);
    // The page believes postgres is degraded; the engine knows better.
    h.relay.send_modify(|live| {
        if let Some(system) = live.system.as_mut() {
            for service in &mut system.services {
                service.state = ServiceState::Degraded;
            }
        }
    });
    cx.run_until_parked();
    h.click(cx, &service_id("postgres", "retry"));
    let failed = h.view.read_with(cx, |v, _| v.ops().retry_failed.clone());
    let (service, why) = failed.expect("the refusal is kept");
    assert_eq!(service, "postgres");
    assert!(!why.is_empty());
}

#[ui::test]
fn a_service_s_log_follows_its_status_and_not_a_clock(cx: &mut TestAppContext) {
    let h = open(cx);
    h.click(cx, &service_id("postgres", "log"));
    assert!(h.shown(cx, "logs-title-postgres"));
    assert!(h.shown(cx, "log-line-0"));

    // New lines arrive with the next status event, not before.
    h.engine.set_logs(
        "postgres",
        &["ready to accept connections", "terminated by signal 9"],
    );
    cx.run_until_parked();
    assert!(!h.shown(cx, "log-line-1"), "no polling");
    h.engine.set_state("postgres", ServiceState::Starting);
    h.settle(cx);
    assert!(h.shown(cx, "log-line-1"));

    h.click(
        cx,
        &ids::part(&ids::control(page::PAGE, "log-dialog"), "done"),
    );
    assert!(!h.shown(cx, "log-line-0"));
}

#[ui::test]
fn a_degraded_service_s_log_says_so_and_retry_starts_it_again(cx: &mut TestAppContext) {
    let h = open(cx);
    h.engine.set_logs("postgres", &["too many restarts"]);
    h.engine.set_state("postgres", ServiceState::Degraded);
    h.engine.on_retry("postgres", ServiceState::Healthy);
    h.settle(cx);
    h.click(cx, &service_id("postgres", "log"));
    assert!(h.shown(cx, "logs-degraded"));
    assert!(h.shown(cx, "logs-retry"));

    h.engine
        .set_logs("postgres", &["ready to accept connections"]);
    h.click(cx, "logs-retry");
    assert_eq!(h.engine.retries(), ["postgres"]);
    h.settle(cx);
    assert!(!h.shown(cx, "logs-retry"), "healthy again: no Retry");
    assert!(!h.shown(cx, "logs-degraded"));
    assert!(h.shown(cx, "log-line-0"));
}

#[ui::test]
fn a_retry_refused_in_a_log_says_why(cx: &mut TestAppContext) {
    let h = open(cx);
    // The log believes postgres is degraded; the engine knows better.
    h.relay.send_modify(|live| {
        if let Some(system) = live.system.as_mut() {
            system.services[0].state = ServiceState::Degraded;
        }
    });
    cx.run_until_parked();
    h.click(cx, &service_id("postgres", "log"));
    h.click(cx, "logs-retry");
    assert!(h.shown(cx, "logs-retry-failed"));
}

#[ui::test]
fn restart_asks_first_then_stops_the_engine_in_order(cx: &mut TestAppContext) {
    let h = open(cx);
    h.click(
        cx,
        &ids::part(&ids::control(page::PAGE, page::RESTART), "button"),
    );
    assert!(h.shown(cx, &dialog()));
    assert!(!h.engine.shutdown_requested());
    h.click(cx, &ids::part(&dialog(), "confirm"));
    assert!(h.engine.shutdown_requested());
    assert!(!h.view.read_with(cx, |v, _| v.ops().restarting));
}

#[ui::test]
fn the_engine_going_away_ends_a_kit_ask_still_waiting(cx: &mut TestAppContext) {
    let h = open(cx);
    h.view.update(cx, |view, cx| view.refresh(cx));
    cx.run_until_parked();
    assert_eq!(
        h.view.read_with(cx, |view, _| view.kit().cloned()),
        Some(KitRow::Checking)
    );
    let connected = h.relay.borrow().connected;
    assert!(connected);
    h.relay.send_modify(|live| live.connected = false);
    cx.run_until_parked();
    let row = h.view.read_with(cx, |view, _| view.kit().cloned());
    assert!(
        !matches!(row, Some(KitRow::Checking)),
        "not left checking: {row:?}"
    );
    // The Engine page says the engine is not running.
    assert!(h.shown(cx, &ids::part(&page::services_id(), "offline")));
}

fn dialog() -> ui::SharedString {
    ids::control(page::PAGE, "restart-dialog")
}

#[ui::test]
fn diagnostics_and_words_are_saved_in_the_folder_chosen_on_general(cx: &mut TestAppContext) {
    let h = open(cx);
    let work = tempfile::tempdir().unwrap();
    let opened_in = |cx: &mut TestAppContext| {
        h.view.update(cx, |view, cx| view.collect_diagnostics(cx));
        cx.run_until_parked();
        let seen = std::sync::Mutex::new(None);
        cx.simulate_new_path_selection(|folder| {
            *seen.lock().unwrap() = Some(folder.to_path_buf());
            None
        });
        cx.run_until_parked();
        let seen = seen.into_inner().unwrap();
        seen.expect("a save dialog opened")
    };
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    assert_eq!(Some(opened_in(cx)), home);

    let pick = |cx: &mut TestAppContext, answer: Option<std::path::PathBuf>| {
        h.view.update(cx, |view, cx| view.choose_files_folder(cx));
        cx.simulate_path_prompt_response(|asked| {
            assert!(asked.directories && !asked.files && !asked.multiple);
            answer.map(|path| vec![path])
        });
        cx.run_until_parked();
    };
    pick(cx, Some(work.path().to_path_buf()));
    assert_eq!(opened_in(cx), work.path());
    pick(cx, None);
    assert_eq!(opened_in(cx), work.path(), "cancelling keeps the choice");
    h.view.update(cx, |view, cx| view.export_words(cx));
    cx.run_until_parked();
    cx.simulate_new_path_selection(|folder| {
        assert_eq!(folder, work.path());
        None
    });
    cx.run_until_parked();

    h.view.update(cx, |view, cx| view.reset_all(cx));
    assert_eq!(Some(opened_in(cx)), home);
}
