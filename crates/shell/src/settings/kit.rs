// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The recovery kit's row in Keys & recovery, from the engine: whether the
//! current kit was saved and when (`identity.kit_status`), in place of the
//! page's sample line and status.
//!
//! Settings asks each time it is shown, without blocking the window; the row
//! says "Checking" until the engine answers, and why not if it can't.
//! Dates are the day in UTC.

use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_proto::identity::KitStatus;
use ui::Context;

use super::Settings;

/// The page and row this fills in.
pub const PAGE: &str = "keys-recovery";
pub const ROW: &str = "recovery-kit";

/// Where the kit's status comes from: the engine, through the shell's
/// client.
pub trait KitSource: Send + Sync + 'static {
    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>>;
}

impl KitSource for isonomic_client::Client {
    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>> {
        let client = self.clone();
        Box::pin(async move {
            // Asked while the engine starts or reconnects: wait for it.
            crate::workspace::engine::connected(&client).await;
            client
                .kit_status()
                .await
                .map_err(crate::workspace::engine::said)
        })
    }
}

/// What the row shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KitRow {
    Checking,
    Known(KitStatus),
    Failed(String),
}

impl KitRow {
    /// The line under the row's title.
    pub fn about(&self) -> String {
        match self {
            Self::Checking => "Checking with the engine".into(),
            Self::Known(KitStatus {
                saved_at: Some(at), ..
            }) => format!("Saved {}", day(*at)),
            Self::Known(KitStatus {
                exported_at: Some(at),
                ..
            }) => format!("Shown {}; not yet confirmed as saved", day(*at)),
            Self::Known(_) => "Not saved yet".into(),
            Self::Failed(why) => format!("Could not check: {why}"),
        }
    }

    /// The row's status word.
    pub fn status(&self) -> &'static str {
        match self {
            Self::Checking => "Checking",
            Self::Known(KitStatus {
                saved_at: Some(_), ..
            }) => "Saved",
            Self::Known(_) => "Not saved",
            Self::Failed(_) => "Unknown",
        }
    }
}

impl Settings {
    /// Ask `source` for the kit's status now, and show it in its row. A
    /// known status stays on show until the new answer comes; an ask still
    /// waiting is dropped, so an older answer never replaces a newer one.
    pub fn follow_kit(&mut self, source: Arc<dyn KitSource>, cx: &mut Context<Self>) {
        if !matches!(self.kit, Some(KitRow::Known(_))) {
            self.kit = Some(KitRow::Checking);
            cx.notify();
        }
        let asked = source.kit_status();
        self.kit_ask = Some(cx.spawn(async move |view, cx| {
            let row = match asked.await {
                Ok(status) => KitRow::Known(status),
                Err(why) => KitRow::Failed(why),
            };
            let _ = view.update(cx, |view, cx| {
                view.kit = Some(row);
                cx.notify();
            });
        }));
    }

    /// What the kit's row shows, once Settings follows the engine.
    pub fn kit(&self) -> Option<&KitRow> {
        self.kit.as_ref()
    }

    /// The row's line in place of the sample's, for that row only.
    pub fn kit_about(&self, sid: &str, row: &str) -> Option<String> {
        (sid == PAGE && row == ROW).then(|| self.kit.as_ref().map(KitRow::about))?
    }

    /// The row's status word in place of the sample's.
    pub fn kit_status(&self, sid: &str, row: &str) -> Option<&'static str> {
        (sid == PAGE && row == ROW).then(|| self.kit.as_ref().map(KitRow::status))?
    }
}

/// "Nov 14, 2026": the UTC day of `secs` after the Unix epoch.
pub fn day(secs: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // Days to a civil date in the proleptic Gregorian calendar, counted in
    // 400-year eras that start on 1 March, so a leap day ends its year.
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{} {d}, {y}", MONTHS[(m - 1) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_read_as_the_calendar_does() {
        assert_eq!(day(0), "Jan 1, 1970");
        // 2026-11-14 12:00 UTC.
        assert_eq!(day(1_794_657_600), "Nov 14, 2026");
        // A leap day, and the last second of a year.
        assert_eq!(day(1_709_164_800), "Feb 29, 2024");
        assert_eq!(day(1_798_761_599), "Dec 31, 2026");
    }

    #[test]
    fn the_row_says_what_the_engine_knows() {
        let saved = KitRow::Known(KitStatus {
            saved_at: Some(1_794_657_600),
            exported_at: Some(1_794_650_000),
        });
        assert_eq!(
            (saved.about().as_str(), saved.status()),
            ("Saved Nov 14, 2026", "Saved")
        );
        let shown = KitRow::Known(KitStatus {
            saved_at: None,
            exported_at: Some(1_794_657_600),
        });
        assert_eq!(shown.status(), "Not saved");
        assert!(shown.about().starts_with("Shown Nov 14, 2026"));
        let never = KitRow::Known(KitStatus::default());
        assert_eq!(
            (never.about().as_str(), never.status()),
            ("Not saved yet", "Not saved")
        );
        let failed = KitRow::Failed("the engine is not running".into());
        assert_eq!(failed.status(), "Unknown");
        assert!(failed.about().contains("the engine is not running"));
    }
}
