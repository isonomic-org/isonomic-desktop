// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The link against the in-memory engine: it starts an engine that is not
//! running, does not start it twice, and finds the socket where the engine
//! binds it.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use engine_link::problems::Problems;
use engine_link::{launching_connector, EngineLink, LinkConfig, LinkError};
use isonomic_client::{Connector, Options};
use isonomic_testkit::TestEngine;

fn fast() -> Options {
    let mut options = Options::new("test");
    options.reconnect_min = Duration::from_millis(5);
    options.reconnect_max = Duration::from_millis(10);
    options
}

async fn connected(link: &EngineLink) {
    let mut live = link.client().live();
    tokio::time::timeout(
        Duration::from_secs(5),
        live.wait_for(|view| view.connected && view.system.is_some()),
    )
    .await
    .expect("never connected")
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn it_starts_an_engine_that_is_not_running_and_only_once() {
    let engine = TestEngine::new();
    engine.go_offline();
    let launches = Arc::new(AtomicU32::new(0));
    let launcher = {
        let (engine, launches) = (engine.clone(), Arc::clone(&launches));
        move || {
            launches.fetch_add(1, Ordering::SeqCst);
            engine.go_online();
            Ok(())
        }
    };
    let connector = launching_connector(
        engine.connector(),
        None,
        Arc::new(launcher),
        Duration::from_secs(3600),
        Problems::default(),
    );
    let link = EngineLink::with_connector(connector, fast()).unwrap();
    connected(&link).await;
    assert_eq!(launches.load(Ordering::SeqCst), 1);

    // The engine dies and comes back by itself: the link reconnects without
    // launching a second one inside the relaunch window.
    engine.go_offline();
    let mut live = link.client().live();
    live.wait_for(|view| !view.connected).await.unwrap();
    engine.go_online();
    connected(&link).await;
    assert_eq!(launches.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_running_engine_is_never_launched() {
    let engine = TestEngine::new();
    let launches = Arc::new(AtomicU32::new(0));
    let counter = Arc::clone(&launches);
    let launcher = move || {
        counter.fetch_add(1, Ordering::SeqCst);
        Ok(())
    };
    let connector = launching_connector(
        engine.connector(),
        None,
        Arc::new(launcher),
        Duration::ZERO,
        Problems::default(),
    );
    let link = EngineLink::with_connector(connector, fast()).unwrap();
    connected(&link).await;
    assert_eq!(launches.load(Ordering::SeqCst), 0);
}

/// A link to `engine`'s window socket, with `apps` on the apps' socket and
/// a launcher that counts its launches and brings `engine` up.
fn link_beside(
    engine: &TestEngine,
    apps: Connector,
    problems: &Problems,
) -> (EngineLink, Arc<AtomicU32>) {
    let launches = Arc::new(AtomicU32::new(0));
    let launcher = {
        let (engine, launches) = (engine.clone(), Arc::clone(&launches));
        move || {
            launches.fetch_add(1, Ordering::SeqCst);
            engine.go_online();
            Ok(())
        }
    };
    let connector = launching_connector(
        engine.connector(),
        Some(apps),
        Arc::new(launcher),
        Duration::from_secs(3600),
        problems.clone(),
    );
    let link = EngineLink::with_connector(connector, fast()).unwrap();
    (link, launches)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_engine_is_stopped_before_a_new_one_starts() {
    let engine = TestEngine::new();
    engine.go_offline();
    // An older engine takes the window's calls on the apps' socket.
    let older = TestEngine::new();
    let (link, launches) = link_beside(&engine, older.connector(), &Problems::default());
    tokio::time::timeout(Duration::from_secs(5), async {
        while !older.shutdown_requested() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the older engine was not asked to stop");
    // Until it has stopped, a new one could not start.
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(launches.load(Ordering::SeqCst), 0);
    older.go_offline();
    connected(&link).await;
    assert_eq!(launches.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_of_today_is_not_stopped_from_the_apps_socket() {
    let engine = TestEngine::new();
    engine.go_offline();
    // It listens for apps already, and for the window in a moment.
    let starting = TestEngine::new();
    let (link, launches) = link_beside(&engine, starting.app_connector(), &Problems::default());
    connected(&link).await;
    assert!(!starting.shutdown_requested());
    assert_eq!(launches.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_seen_between_its_two_sockets_is_not_stopped() {
    // It takes the window's calls on either socket, and opens the window's
    // just after the first attempt.
    let engine = TestEngine::new();
    let (window, attempts) = (engine.connector(), Arc::new(AtomicU32::new(0)));
    let opening: Connector = {
        let attempts = Arc::clone(&attempts);
        Arc::new(move || {
            if attempts.fetch_add(1, Ordering::SeqCst) == 0 {
                return Box::pin(async { Err(io::ErrorKind::NotFound.into()) });
            }
            window()
        })
    };
    let launches = Arc::new(AtomicU32::new(0));
    let launcher = {
        let launches = Arc::clone(&launches);
        move || {
            launches.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    };
    let connector = launching_connector(
        opening,
        Some(engine.connector()),
        Arc::new(launcher),
        Duration::from_secs(3600),
        Problems::default(),
    );
    let link = EngineLink::with_connector(connector, fast()).unwrap();
    connected(&link).await;
    assert!(!engine.shutdown_requested());
    assert_eq!(launches.load(Ordering::SeqCst), 0);
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_of_today_that_is_slow_to_listen_for_the_window_is_not_called_older() {
    let window = TestEngine::new();
    window.go_offline();
    let apps = TestEngine::new();
    let launches = Arc::new(AtomicU32::new(0));
    let launcher = {
        let launches = Arc::clone(&launches);
        move || {
            launches.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    };
    let problems = Problems::default();
    let connector = launching_connector(
        window.connector(),
        Some(apps.app_connector()),
        Arc::new(launcher),
        Duration::from_millis(20),
        problems.clone(),
    );
    let _link = EngineLink::with_connector(connector, fast()).unwrap();
    // Looked at again and again since the first start.
    let looked = async {
        while launches.load(Ordering::SeqCst) < 3 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), looked)
        .await
        .unwrap();
    assert_eq!(problems.current(), None);
    assert!(!apps.shutdown_requested());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_older_than_its_own_window_is_not_started_and_stopped_for_ever() {
    let window = TestEngine::new();
    window.go_offline();
    // The one this copy starts listens for apps only.
    let older = TestEngine::new();
    older.go_offline();
    let launches = Arc::new(AtomicU32::new(0));
    let launcher = {
        let (older, launches) = (older.clone(), Arc::clone(&launches));
        move || {
            launches.fetch_add(1, Ordering::SeqCst);
            older.go_online();
            Ok(())
        }
    };
    let problems = Problems::default();
    let connector = launching_connector(
        window.connector(),
        Some(older.connector()),
        Arc::new(launcher),
        Duration::from_millis(50),
        problems.clone(),
    );
    let _link = EngineLink::with_connector(connector, fast()).unwrap();
    let mut said = problems.watch();
    tokio::time::timeout(Duration::from_secs(5), said.wait_for(|said| said.is_some()))
        .await
        .expect("nothing was said")
        .unwrap();
    assert_eq!(
        problems.current().as_deref(),
        Some(engine_link::older::MISMATCHED)
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!older.shutdown_requested());
    assert_eq!(launches.load(Ordering::SeqCst), 1);
}

/// An apps' socket that takes connections and answers none.
fn silent() -> Connector {
    let kept = Arc::new(std::sync::Mutex::new(Vec::new()));
    Arc::new(move || {
        let (ours, theirs) = tokio::io::duplex(1024);
        kept.lock().unwrap().push(theirs);
        Box::pin(async move { Ok(Box::new(ours) as _) })
    })
}

/// `silent()`, there only once the launcher has run, or from the start.
fn over_a_silent_one(
    from_the_start: bool,
    wait: Duration,
) -> (EngineLink, Problems, Arc<AtomicU32>) {
    let window = TestEngine::new();
    window.go_offline();
    let launches = Arc::new(AtomicU32::new(0));
    let there = {
        let (launches, silent) = (Arc::clone(&launches), silent());
        Arc::new(move || {
            if !from_the_start && launches.load(Ordering::SeqCst) == 0 {
                return Box::pin(async { Err(std::io::ErrorKind::ConnectionRefused.into()) }) as _;
            }
            silent()
        })
    };
    let launcher = {
        let launches = Arc::clone(&launches);
        move || {
            launches.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    };
    let problems = Problems::default();
    let connector = launching_connector(
        window.connector(),
        Some(there),
        Arc::new(launcher),
        wait,
        problems.clone(),
    );
    let link = EngineLink::with_connector(connector, fast()).unwrap();
    (link, problems, launches)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_that_never_answers_is_said_whoever_started_it() {
    let short = Duration::from_millis(20);
    let runs = [
        (over_a_silent_one(true, short), 0),
        (over_a_silent_one(false, short), 1),
    ];
    for ((_link, problems, launches), started) in runs {
        let mut said = problems.watch();
        let said = said.wait_for(|said| said.is_some());
        tokio::time::timeout(Duration::from_secs(12), said)
            .await
            .expect("nothing was said")
            .unwrap();
        let said = problems.current();
        assert_eq!(said.as_deref(), Some(engine_link::older::SILENT));
        // And no other is started beside it.
        assert_eq!(launches.load(Ordering::SeqCst), started);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_engine_slow_to_start_is_waited_for() {
    // Longer than an engine is asked, twice over, and nothing is said.
    let (_link, problems, launches) = over_a_silent_one(false, Duration::from_secs(5));
    tokio::time::sleep(Duration::from_secs(7)).await;
    assert_eq!(problems.current(), None);
    assert_eq!(launches.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_engine_found_once_the_window_was_answered_is_stopped() {
    let engine = TestEngine::new();
    engine.go_offline();
    let older = TestEngine::new();
    older.go_offline();
    let launcher = {
        let engine = engine.clone();
        move || {
            engine.go_online();
            Ok(())
        }
    };
    let problems = Problems::default();
    let connector = launching_connector(
        engine.connector(),
        Some(older.connector()),
        Arc::new(launcher),
        Duration::from_secs(3600),
        problems.clone(),
    );
    let link = EngineLink::with_connector(connector, fast()).unwrap();
    connected(&link).await;
    // The one started here goes, and an older copy's takes its place.
    older.go_online();
    engine.go_offline();
    let stopped = async {
        while !older.shutdown_requested() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), stopped)
        .await
        .expect("it was not asked to stop");
    assert_eq!(problems.current(), None);
}

/// An absolute path on this system: Windows wants a drive before the root.
fn absolute(path: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(format!("C:{path}"))
    } else {
        PathBuf::from(path)
    }
}

#[test]
fn the_socket_and_the_engine_binary_come_from_plain_inputs() {
    let config = LinkConfig::resolve(
        Some(absolute("/data/capsule").into()),
        Some(absolute("/home/u")),
        None,
        Some(absolute(
            "/Applications/Isonomic.app/Contents/MacOS/isonomic-desktop",
        )),
        501,
    )
    .unwrap();
    assert_eq!(config.root, absolute("/data/capsule"));
    assert_eq!(config.socket, absolute("/data/capsule/run/window.sock"));
    assert_eq!(
        config.engine,
        Some(absolute(
            "/Applications/Isonomic.app/Contents/Helpers/Isonomic Engine.app/Contents/MacOS/isonomic-capsule"
        ))
    );
    // Where both were built, the engine is beside the window.
    let built = LinkConfig::resolve(
        Some(absolute("/c").into()),
        None,
        None,
        Some(absolute("/w/target/release/isonomic-desktop")),
        501,
    )
    .unwrap();
    let beside = absolute("/w/target/release/isonomic-capsule");
    assert_eq!(built.engine, Some(beside));

    let overridden = LinkConfig::resolve(
        Some(absolute("/c").into()),
        None,
        Some(PathBuf::from("/opt/engine")),
        None,
        501,
    )
    .unwrap();
    assert_eq!(overridden.engine, Some(PathBuf::from("/opt/engine")));
    assert!(matches!(
        LinkConfig::resolve(None, None, None, None, 501),
        Err(LinkError::NoCapsuleDir)
    ));
    // A Capsule directory that is not absolute is no Capsule directory.
    assert!(matches!(
        LinkConfig::resolve(Some("capsule".into()), None, None, None, 501),
        Err(LinkError::NoCapsuleDir)
    ));
}

#[test]
fn an_engine_that_is_missing_or_dies_on_start_says_why() {
    use engine_link::{EngineBinary, Launcher as _};
    let dir = tempfile::tempdir().unwrap();
    let problems = Problems::default();
    let missing = EngineBinary {
        path: dir.path().join("no-such-engine"),
        log: None,
        problems: problems.clone(),
        running: Arc::default(),
    };
    assert!(missing.launch().is_err());
    let said = problems.current().unwrap();
    assert!(said.contains("isn't installed"), "{said}");

    // An engine that writes its reason and exits 3: a shell script, or on
    // Windows a command script.
    #[cfg(unix)]
    let script = {
        use std::os::unix::fs::PermissionsExt as _;
        let script = dir.path().join("engine");
        std::fs::write(
            &script,
            "#!/bin/sh\necho 'fatal: the database would not start' >&2\nexit 3\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        script
    };
    #[cfg(windows)]
    let script = {
        let script = dir.path().join("engine.cmd");
        std::fs::write(
            &script,
            "@echo off\r\n>&2 echo fatal: the database would not start\r\nexit 3\r\n",
        )
        .unwrap();
        script
    };
    let log = dir.path().join("logs/engine.stderr");
    let dies = EngineBinary {
        path: script,
        log: Some(log.clone()),
        problems: problems.clone(),
        running: Arc::default(),
    };
    let mut watch = problems.watch();
    watch.mark_unchanged();
    dies.launch().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(10), watch.changed())
            .await
            .expect("the exit is reported")
            .unwrap();
    });
    let said = problems.current().unwrap();
    assert!(said.contains("exit code 3"), "{said}");
    assert!(said.contains("the database would not start"), "{said}");
    assert!(said.contains("engine.stderr"), "{said}");

    problems.clear();
    assert_eq!(problems.current(), None);
}

#[test]
fn a_translocated_app_is_recognised() {
    use engine_link::translocated;
    let moved = PathBuf::from("/Applications/Isonomic.app/Contents/MacOS/isonomic-desktop");
    let random = PathBuf::from(
        "/private/var/folders/x/T/AppTranslocation/1A2B/d/Isonomic.app/Contents/MacOS/isonomic-desktop",
    );
    assert!(!translocated(&moved));
    assert!(translocated(&random));
}
