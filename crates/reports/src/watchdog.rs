// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Hangs: the window's foreground thread beats every second; a thread here
//! writes a `hang` report when no beat has come for [`LIMIT_SECS`], and adds
//! how long it was stuck once beats resume. Rust cannot read another
//! thread's stack, so a hang report has no backtrace: it has the tab on
//! screen, the log's last lines and the time stuck.
//!
//! A start is not a hang: the first beat comes once the window is up, and
//! on a cold or busy computer that takes longer than a stuck frame may. A
//! start has [`START_SECS`]. Counted as a hang, a slow one opened the
//! problem notice over the new window, and the person's first press went
//! into closing it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::panic::Context;
use crate::{Component, Kind, Report};

/// No beat for this long is a hang.
pub const LIMIT_SECS: u64 = 5;
/// No first beat for this long after the start is a hang too.
pub const START_SECS: u64 = 60;
/// How often the watchdog looks.
pub const LOOK_EVERY: Duration = Duration::from_millis(500);

/// The foreground thread's side: call [`Beat::beat`] every second.
#[derive(Clone)]
pub struct Beat {
    started: Instant,
    /// Milliseconds from the start to the last beat; 0 before the first.
    last: Arc<AtomicU64>,
}

impl Beat {
    fn new(started: Instant) -> Self {
        Self {
            started,
            last: Arc::default(),
        }
    }

    pub fn beat(&self) {
        let now = self.started.elapsed().as_millis() as u64;
        self.last.store(now.max(1), Ordering::SeqCst);
    }

    fn since_last(&self) -> Duration {
        let now = self.started.elapsed().as_millis() as u64;
        Duration::from_millis(now.saturating_sub(self.last.load(Ordering::SeqCst)))
    }

    /// How long it may stay quiet now.
    fn limit(&self) -> Duration {
        match self.last.load(Ordering::SeqCst) {
            0 => Duration::from_secs(START_SECS),
            _ => Duration::from_secs(LIMIT_SECS),
        }
    }
}

/// What the watchdog does after each look. Pure, so tests drive it.
#[derive(Debug, Default)]
pub struct Watch {
    open: Option<(std::path::PathBuf, Duration)>,
}

impl Watch {
    /// Look once, with `quiet` since the last beat.
    pub fn look(&mut self, quiet: Duration, limit: Duration, context: &Context) {
        match (&self.open, quiet >= limit) {
            (None, true) => {
                let report = Report::new(
                    Kind::Hang,
                    Component::Window,
                    format!(
                        "the window stopped responding for at least {} s",
                        limit.as_secs()
                    ),
                );
                if let Ok(path) = context.save(report) {
                    self.open = Some((path, quiet));
                }
            }
            (Some((path, longest)), true) => self.open = Some((path.clone(), quiet.max(*longest))),
            (Some((path, longest)), false) => {
                // It recovered: say for how long it was stuck.
                if let Some(mut doc) = std::fs::read_to_string(path)
                    .ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                {
                    doc["stuck_secs"] = serde_json::json!(longest.as_secs());
                    if let Ok(text) = serde_json::to_string_pretty(&doc) {
                        let _ = std::fs::write(path, text);
                    }
                }
                self.open = None;
            }
            (None, false) => {}
        }
    }
}

/// Start the watchdog thread; beat the returned handle every second.
pub fn start(context: Arc<Context>) -> Beat {
    let beat = Beat::new(Instant::now());
    let watched = beat.clone();
    let _ = std::thread::Builder::new()
        .name("watchdog".into())
        .spawn(move || {
            let mut watch = Watch::default();
            loop {
                std::thread::sleep(LOOK_EVERY);
                // The limit first: a first beat in between only shortens
                // the quiet, and never meets the shorter limit with it.
                let limit = watched.limit();
                watch.look(watched.since_last(), limit, &context);
            }
        });
    beat
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use crate::{Build, System};
    use std::sync::Mutex;

    #[test]
    fn a_slow_start_is_no_hang_and_one_that_never_ends_is() {
        let ago = |secs| Instant::now().checked_sub(Duration::from_secs(secs));
        let hangs = |beat: &Beat| beat.since_last() >= beat.limit();

        let slow = Beat::new(ago(20).unwrap());
        assert!(!hangs(&slow));
        // The window is up: from here on a stuck frame counts.
        slow.beat();
        assert!(!hangs(&slow));
        assert_eq!(slow.limit(), Duration::from_secs(LIMIT_SECS));

        let stuck = Beat::new(ago(20).unwrap());
        stuck.last.store(10_000, Ordering::SeqCst);
        assert!(hangs(&stuck));

        let never = Beat::new(ago(START_SECS + 1).unwrap());
        assert!(hangs(&never));
    }

    #[test]
    fn a_hang_is_reported_once_and_its_length_added_when_it_ends() {
        let capsule = tempfile::tempdir().unwrap();
        let context = Context {
            store: Store::in_capsule(capsule.path()),
            build: Build::default(),
            system: Mutex::new(System::default()),
            home: None,
            apps: vec![],
            tab: Mutex::new(Some("com.isonomic.chat".into())),
            started: Instant::now(),
        };
        let limit = Duration::from_secs(5);
        let mut watch = Watch::default();
        watch.look(Duration::from_secs(1), limit, &context);
        assert!(context.store.pending().is_empty());
        watch.look(Duration::from_secs(5), limit, &context);
        watch.look(Duration::from_secs(9), limit, &context);
        assert_eq!(context.store.pending().len(), 1, "one report per hang");
        watch.look(Duration::from_millis(100), limit, &context);
        let doc = &context.store.pending()[0].document;
        assert_eq!(doc["kind"], "hang");
        assert_eq!(doc["stuck_secs"], 9);
        assert_eq!(doc["tab"], "com.isonomic.chat");
        assert_eq!(doc["backtrace"], serde_json::json!([]));
    }
}
