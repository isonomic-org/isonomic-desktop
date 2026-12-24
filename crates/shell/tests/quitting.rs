// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Every way the app can be made to quit ends its engine: also the
//! system's, which gives the window no time to wait.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use engine_link::EngineLink;
use isonomic_client::Options;
use isonomic_testkit::TestEngine;
use shell::lifecycle::{self, EngineStarts};
use ui::TestAppContext;

/// What the window told its link.
#[derive(Default)]
struct Told {
    no_more: AtomicBool,
    stop_started: AtomicBool,
}

impl EngineStarts for Told {
    fn no_more(&self) {
        self.no_more.store(true, Ordering::SeqCst);
    }

    fn stop_started(&self) {
        self.stop_started.store(true, Ordering::SeqCst);
    }
}

/// A link to `engine`, and the app told to stop it at its end.
fn linked(cx: &mut TestAppContext, engine: &TestEngine) -> (EngineLink, Arc<Told>) {
    cx.executor().allow_parking();
    let link = EngineLink::with_connector(engine.connector(), Options::new("test")).unwrap();
    let told = Arc::new(Told::default());
    let (client, starts) = (link.client().clone(), Arc::clone(&told));
    cx.update(|cx| lifecycle::stop_engine_at_exit(client, starts, cx));
    (link, told)
}

fn wait_connected(link: &EngineLink) {
    let mut live = link.client().live();
    let connected = live.wait_for(|view| view.connected);
    futures::executor::block_on(connected).unwrap();
}

#[ui::test]
fn the_system_s_quit_asks_the_engine_to_stop(cx: &mut TestAppContext) {
    let engine = TestEngine::new();
    let (link, told) = linked(cx, &engine);
    wait_connected(&link);
    // What the framework does as the system ends the app.
    cx.quit();
    assert!(engine.shutdown_requested());
    assert!(told.no_more.load(Ordering::SeqCst));
    assert!(!told.stop_started.load(Ordering::SeqCst));
}

#[ui::test]
fn an_engine_that_does_not_answer_yet_is_stopped_by_the_link(cx: &mut TestAppContext) {
    let engine = TestEngine::new();
    engine.go_offline();
    let (_link, told) = linked(cx, &engine);
    cx.quit();
    assert!(!engine.shutdown_requested());
    assert!(told.no_more.load(Ordering::SeqCst));
    assert!(told.stop_started.load(Ordering::SeqCst));
}

#[ui::test]
async fn quit_lets_the_link_start_no_other_engine_before_it_asks(cx: &mut TestAppContext) {
    let engine = TestEngine::new();
    let (link, told) = linked(cx, &engine);
    wait_connected(&link);
    let client = link.client().clone();
    cx.update(|cx| {
        lifecycle::quit(client, cx);
        assert!(told.no_more.load(Ordering::SeqCst));
        assert!(!engine.shutdown_requested());
    });
    for _ in 0..200 {
        cx.run_until_parked();
        if engine.shutdown_requested() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the engine was not asked to stop");
}
