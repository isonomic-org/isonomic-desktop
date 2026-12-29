// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What Backups asks of the engine: where snapshots go and how often, one
//! saved now, the snapshots in a folder, and fetching one to restore. Each
//! refusal keeps the engine's code, since some lead somewhere (a conflict
//! names the other computer's snapshot; a restore without the key needs
//! another computer of the account to allow this one). The key itself never crosses the wire.

use futures::future::BoxFuture;
use isonomic_proto::ErrorCode;
use tokio::sync::watch;

pub use isonomic_proto::backup::{
    Backup, Destination, Every, Problem, RestoreReady, Running, Snapshot, Snapshots, Work,
};

use super::engine::NEEDS_UPDATE;

/// Why the engine did not do what was asked, in its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// The engine's code; `None` when it did not answer at all.
    pub code: Option<ErrorCode>,
    pub message: String,
    /// With `backup_conflict`: the snapshot another computer saved there.
    pub snapshot: Option<Snapshot>,
}

impl Refused {
    /// Said by the window, not the engine.
    pub fn said(message: impl Into<String>) -> Self {
        Self {
            code: None,
            message: message.into(),
            snapshot: None,
        }
    }

    pub fn is(&self, code: ErrorCode) -> bool {
        self.code == Some(code)
    }
}

pub type Asked<T> = BoxFuture<'static, Result<T, Refused>>;

fn needs_update<T: Send + 'static>() -> Asked<T> {
    Box::pin(async { Err(Refused::said(NEEDS_UPDATE)) })
}

/// The engine's backup calls. An engine without them answers each with
/// [`NEEDS_UPDATE`].
pub trait BackupPort: Send + Sync {
    /// Where backups go, how often, the last snapshot and what runs now.
    fn get(&self) -> Asked<Backup> {
        needs_update()
    }

    /// Back up to `path`, a full path the person picked.
    fn set_folder(&self, path: String) -> Asked<Backup> {
        self.set_destination(Destination::folder(path))
    }

    /// Choose a destination without changing the schedule.
    fn set_destination(&self, place: Destination) -> Asked<Backup> {
        let _ = place;
        needs_update()
    }

    /// Turn backups on their own on or off, and how often they run.
    fn set_automatic(&self, on: bool, every: Every) -> Asked<Backup> {
        let _ = (on, every);
        needs_update()
    }

    /// Save one snapshot now. `after` is the other computer's snapshot the
    /// person chose to save on top of.
    fn now(&self, after: Option<u64>) -> Asked<Snapshot> {
        let _ = after;
        needs_update()
    }

    /// This Capsule's snapshots at its destination, or every Capsule's in
    /// `folder`. Newest first.
    fn snapshots(&self, folder: Option<String>) -> Asked<Snapshots> {
        self.snapshots_at(folder.map(Destination::folder))
    }

    /// An explicit place lists all Capsules there. None lists this Capsule only.
    fn snapshots_at(&self, place: Option<Destination>) -> Asked<Snapshots> {
        let _ = place;
        needs_update()
    }

    /// Fetch `snapshot` from `folder`. It is put in place when the engine
    /// next starts.
    fn restore(&self, folder: String, snapshot: Snapshot) -> Asked<RestoreReady> {
        self.restore_from(Destination::folder(folder), snapshot)
    }

    /// Fetch from the selected place even if the configured destination differs.
    fn restore_from(&self, place: Destination, snapshot: Snapshot) -> Asked<RestoreReady> {
        let _ = (place, snapshot);
        needs_update()
    }

    /// Stop a fetch, or throw away a fetched restore not yet in place.
    fn restore_cancel(&self) -> Asked<()> {
        needs_update()
    }

    /// The backup each time it changes, progress included; `None` where
    /// the engine tells nothing.
    fn changes(&self) -> Option<watch::Receiver<Option<Backup>>> {
        None
    }
}

/// No engine to ask.
pub struct NoBackups;

impl BackupPort for NoBackups {}
