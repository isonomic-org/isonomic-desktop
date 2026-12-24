// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A window that quits leaves no engine: its link starts none behind the
//! one that stops, and one that is still starting is told to stop.

use std::io;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use engine_link::problems::Problems;
use engine_link::starts::Starts;
use engine_link::{launching_connector, EngineLink, Launcher};
use isonomic_client::Options;
use isonomic_testkit::TestEngine;

/// Counts what it is asked for.
#[derive(Default)]
struct Counted {
    launches: AtomicU32,
    stops: AtomicU32,
}

impl Launcher for Counted {
    fn launch(&self) -> io::Result<()> {
        self.launches.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn stop(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn no_engine_is_started_behind_the_one_that_stops() {
    let engine = TestEngine::new();
    let counted = Arc::new(Counted::default());
    let starts = Arc::new(Starts::new(Arc::clone(&counted) as Arc<dyn Launcher>));
    let connector = launching_connector(
        engine.connector(),
        None,
        Arc::clone(&starts) as Arc<dyn Launcher>,
        Duration::ZERO,
        Problems::default(),
    );
    let options = Options::new("test")
        .with_reconnect_min(Duration::from_millis(5))
        .with_reconnect_max(Duration::from_millis(10));
    let link = EngineLink::with_connector(connector, options).unwrap();
    let mut live = link.client().live();
    live.wait_for(|view| view.connected).await.unwrap();

    starts.no_more();
    engine.go_offline();
    live.wait_for(|view| !view.connected).await.unwrap();
    // Many tries to connect again, each of which would start one.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(counted.launches.load(Ordering::SeqCst), 0);

    starts.stop_started();
    assert_eq!(counted.stops.load(Ordering::SeqCst), 1);
}

#[test]
fn an_engine_is_started_until_the_window_quits() {
    let counted = Arc::new(Counted::default());
    let starts = Starts::new(Arc::clone(&counted) as Arc<dyn Launcher>);
    starts.launch().unwrap();
    starts.stop_started();
    assert!(starts.launch().is_err());
    assert_eq!(counted.launches.load(Ordering::SeqCst), 1);
}

#[cfg(unix)]
#[test]
fn an_engine_that_is_still_starting_takes_the_signal_to_stop() {
    use std::os::unix::fs::PermissionsExt as _;
    use std::time::Instant;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("engine");
    let (up, stopped) = (dir.path().join("up"), dir.path().join("stopped"));
    let script = format!(
        "#!/bin/sh\ntrap 'touch {}; exit 0' TERM\ntouch {}\nwhile :; do sleep 0.05; done\n",
        stopped.display(),
        up.display()
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let engine = engine_link::EngineBinary {
        path,
        log: None,
        problems: Problems::default(),
        running: Arc::default(),
    };
    let comes = |what: &std::path::Path| {
        let asked = Instant::now();
        while !what.exists() {
            assert!(asked.elapsed() < Duration::from_secs(20), "{what:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    engine.launch().unwrap();
    comes(&up);
    engine.stop();
    comes(&stopped);
    // Once it has ended there is nothing to signal.
    let asked = Instant::now();
    while !engine.running.lock().unwrap().is_empty() {
        assert!(asked.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(10));
    }
    engine.stop();
}
