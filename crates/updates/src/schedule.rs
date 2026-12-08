// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! When the checks run: shortly after the window opens, then every
//! [`CHECK_EVERY`] by the clock on the wall.
//!
//! A timer does not run while the computer sleeps, so one long timer
//! would make "every six hours" six hours awake: a laptop opened for an
//! hour a day would check once a week. The loop looks at the clock every
//! [`LOOK_EVERY`] instead, which also makes a check due soon after the
//! lid opens on a window that slept past its time.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::Updater;

/// How long after the window starts the first check runs.
pub const FIRST_CHECK_AFTER: Duration = Duration::from_secs(10);
/// How long between checks while the window stays open.
pub const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);
/// How often the clock is looked at between checks.
pub const LOOK_EVERY: Duration = Duration::from_secs(60);

/// When the next check is due, counted from the last one.
#[derive(Debug, Clone, Copy)]
pub struct Due {
    /// The clock at the last check.
    checked: SystemTime,
    /// Time spent awake since.
    awake: Duration,
}

impl Due {
    /// A check ran at `now`.
    pub fn after_check(now: SystemTime) -> Self {
        Self {
            checked: now,
            awake: Duration::ZERO,
        }
    }

    /// `time` more was spent awake.
    pub fn waited(&mut self, time: Duration) {
        self.awake += time;
    }

    /// Whether a check is due at `now`: [`CHECK_EVERY`] has gone by on
    /// the clock, asleep or not. A clock that was set back cannot put a
    /// check off: that long awake is enough too.
    pub fn is_due(&self, now: SystemTime) -> bool {
        let by_the_clock = now
            .duration_since(self.checked)
            .is_ok_and(|since| since >= CHECK_EVERY);
        by_the_clock || self.awake >= CHECK_EVERY
    }
}

impl Updater {
    /// Check shortly after the start and every [`CHECK_EVERY`] after, on
    /// a thread of its own, for as long as the window runs.
    pub fn run(self: &Arc<Self>) -> std::io::Result<()> {
        let updater = Arc::clone(self);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        std::thread::Builder::new()
            .name("isonomic-updates".into())
            .spawn(move || {
                updater.install.clean(&updater.current);
                runtime.block_on(async {
                    tokio::time::sleep(FIRST_CHECK_AFTER).await;
                    loop {
                        updater.round().await;
                        let mut due = Due::after_check(SystemTime::now());
                        while !due.is_due(SystemTime::now()) {
                            tokio::time::sleep(LOOK_EVERY).await;
                            due.waited(LOOK_EVERY);
                        }
                    }
                })
            })
            .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    #[test]
    fn a_check_is_due_by_the_clock_whether_the_computer_slept_or_not() {
        let checked = SystemTime::UNIX_EPOCH + 1000 * HOUR;
        let mut due = Due::after_check(checked);
        assert!(!due.is_due(checked));
        assert!(!due.is_due(checked + 5 * HOUR));
        // Awake for a minute, asleep for the rest of six hours: due.
        due.waited(LOOK_EVERY);
        assert!(due.is_due(checked + CHECK_EVERY));
        assert!(due.is_due(checked + 48 * HOUR));
        // The next one is counted from the check that just ran.
        let again = Due::after_check(checked + 48 * HOUR);
        assert!(!again.is_due(checked + 49 * HOUR));
    }

    #[test]
    fn a_clock_set_back_does_not_put_the_check_off() {
        let checked = SystemTime::UNIX_EPOCH + 1000 * HOUR;
        let mut due = Due::after_check(checked);
        let set_back = checked - 24 * HOUR;
        assert!(!due.is_due(set_back));
        for _ in 0..6 * 60 - 1 {
            due.waited(LOOK_EVERY);
        }
        assert!(!due.is_due(set_back));
        due.waited(LOOK_EVERY);
        assert!(due.is_due(set_back));
    }
}
