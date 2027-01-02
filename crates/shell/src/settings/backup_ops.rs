// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Backups' reads and actions, through the engine's backup calls. The page
//! follows the engine's backup while it is shown, progress included. A
//! restore is fetched first and put in place when the engine next starts,
//! so the last step restarts it. Nothing here touches the Capsule's files.

use std::sync::Arc;

use isonomic_proto::ErrorCode;
use ui::{Context, PathPromptOptions, Task};

use super::backup_port::{
    Backup, BackupPort, Every, Refused, RestoreReady, Snapshot, Snapshots, Work,
};
use super::data::Loaded;
use super::pages::backups::PAGE;
use super::Settings;

/// Said when a restore needs the key this computer doesn't hold.
pub const CANT_OPEN: &str =
    "This computer can\u{2019}t open these backups yet. Another computer in your account has to allow it first.";

/// What is under way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    Configuring,
    Picking,
    Saving,
    Listing,
    Fetching,
    Restarting,
}

/// Restoring from a folder the person picked.
#[derive(Debug, Clone, Default)]
pub struct Restoring {
    pub folder: String,
    pub snapshots: Loaded<Snapshots>,
    /// Fetched, waiting for the engine's restart.
    pub ready: Option<RestoreReady>,
}

/// What Backups shows.
#[derive(Clone, Default)]
pub struct BackupData {
    /// Asked once each time the page is shown.
    pub asked: bool,
    pub backup: Loaded<Backup>,
    /// This Capsule's snapshots at its destination.
    pub snapshots: Loaded<Snapshots>,
    pub doing: Option<Doing>,
    /// Why the last save or setting failed, in the engine's words.
    pub failed: Option<String>,
    /// Why the last step of a restore failed.
    pub restore_failed: Option<String>,
    /// Another computer's snapshot, saved there since this one's last.
    pub conflict: Option<Snapshot>,
    pub restoring: Option<Restoring>,
    port: Option<Arc<dyn BackupPort>>,
    following: Option<Arc<Task<()>>>,
}

/// What a refusal says on the page.
pub fn words(refused: &Refused) -> String {
    match refused.code {
        Some(ErrorCode::BackupKeyMissing) => CANT_OPEN.to_owned(),
        _ => refused.message.clone(),
    }
}

/// The interval's name, as the page offers it.
pub fn every_key(every: Every) -> &'static str {
    match every {
        Every::Hourly => "hourly",
        Every::Weekly => "weekly",
        _ => "daily",
    }
}

pub fn every_from(key: &str) -> Every {
    match key {
        "hourly" => Every::Hourly,
        "weekly" => Every::Weekly,
        _ => Every::Daily,
    }
}

impl BackupData {
    pub fn busy(&self) -> bool {
        self.doing.is_some()
    }

    /// A restore fetched and waiting for the engine's restart, whether
    /// this page fetched it or the engine says so.
    pub fn fetched(&self) -> bool {
        let here = self.restoring.as_ref().is_some_and(|r| r.ready.is_some());
        here || self.backup.ready().is_some_and(|b| b.restore.is_some())
    }

    /// A fetch runs, here or as the engine says.
    pub fn fetching(&self) -> bool {
        let running = self.backup.ready().and_then(|b| b.running.as_ref());
        self.doing == Some(Doing::Fetching) || running.is_some_and(|r| r.what == Work::Fetching)
    }
}

impl Doing {
    /// A step of a restore, whose failure is said under Restore.
    fn restores(self) -> bool {
        matches!(self, Doing::Listing | Doing::Fetching)
    }
}

impl Settings {
    /// What Backups shows.
    pub fn backups(&self) -> &BackupData {
        &self.backups
    }

    fn backup_port(&mut self) -> Option<Arc<dyn BackupPort>> {
        if self.backups.port.is_none() {
            self.backups.port = self.engine.as_ref().map(|engine| engine.backups());
        }
        self.backups.port.clone()
    }

    /// Read the backup when Backups is shown, and follow it while it is.
    pub(super) fn backups_shown(&mut self, page: &str, cx: &mut Context<Self>) {
        if page != PAGE {
            self.backups.asked = false;
            self.backups.following = None;
            return;
        }
        if self.backups.asked || !self.connected {
            return;
        }
        let Some(port) = self.backup_port() else {
            return;
        };
        self.backups.asked = true;
        self.read_backup(cx);
        if let Some(mut changes) = port.changes() {
            let follow = cx.spawn(async move |view, cx| {
                while changes.changed().await.is_ok() {
                    let latest = changes.borrow_and_update().clone();
                    let Some(latest) = latest else { continue };
                    let gone = view.update(cx, |view, cx| {
                        let before = view.backups.backup.ready().and_then(|b| b.last.clone());
                        if latest.last != before {
                            // A save ended, here or on its schedule.
                            view.backups.failed = None;
                            view.read_snapshots(cx);
                        }
                        view.backups.backup = Loaded::Ready(latest);
                        cx.notify();
                    });
                    if gone.is_err() {
                        return;
                    }
                }
            });
            self.backups.following = Some(Arc::new(follow));
        }
    }

    /// The backup and the snapshots at its destination: also Retry.
    pub fn read_backup(&mut self, cx: &mut Context<Self>) {
        let Some(port) = self.backup_port() else {
            return;
        };
        let got = port.get();
        cx.spawn(async move |view, cx| {
            let got = got.await.map_err(|r| words(&r));
            let _ = view.update(cx, |view, cx| {
                view.backups.backup = Loaded::from(got);
                cx.notify();
            });
        })
        .detach();
        self.read_snapshots(cx);
    }

    fn read_snapshots(&mut self, cx: &mut Context<Self>) {
        let Some(port) = self.backup_port() else {
            return;
        };
        let listed = port.snapshots(None);
        cx.spawn(async move |view, cx| {
            let listed = listed.await.map_err(|r| words(&r));
            let _ = view.update(cx, |view, cx| {
                view.backups.snapshots = Loaded::from(listed);
                cx.notify();
            });
        })
        .detach();
    }

    /// Run `asked`, marked as `doing`, then `done` with its answer.
    fn backup_do<T: Send + 'static>(
        &mut self,
        doing: Doing,
        asked: impl FnOnce(&dyn BackupPort) -> super::backup_port::Asked<T>,
        done: impl FnOnce(&mut Settings, Result<T, Refused>, &mut Context<Settings>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.backups.busy() {
            return;
        }
        let Some(port) = self.backup_port() else {
            return;
        };
        let answer = asked(port.as_ref());
        self.backups.doing = Some(doing);
        match doing.restores() {
            true => self.backups.restore_failed = None,
            false => self.backups.failed = None,
        }
        cx.notify();
        cx.spawn(async move |view, cx| {
            let answer = answer.await;
            let _ = view.update(cx, |view, cx| {
                view.backups.doing = None;
                match &answer {
                    // Asked for by Cancel: nothing to say.
                    Err(refused) if refused.is(ErrorCode::BackupCancelled) => {}
                    Err(refused) if doing.restores() => {
                        view.backups.restore_failed = Some(words(refused));
                    }
                    Err(refused) => view.backups.failed = Some(words(refused)),
                    Ok(_) => {}
                }
                done(view, answer, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Ask the system for a folder, then `then` with its full path.
    fn pick_backup_folder(
        &mut self,
        then: impl FnOnce(&mut Settings, String, &mut Context<Settings>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.backups.busy() {
            return;
        }
        self.backups.doing = Some(Doing::Picking);
        self.backups.failed = None;
        cx.notify();
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |view, cx| {
            let answer = asked.await;
            let _ = view.update(cx, |view, cx| {
                view.backups.doing = None;
                match answer {
                    Ok(Ok(Some(paths))) => {
                        let path = paths.into_iter().next();
                        if let Some(path) = path.and_then(|p| p.to_str().map(str::to_owned)) {
                            then(view, path, cx);
                        }
                    }
                    Ok(Err(error)) => {
                        view.backups.failed =
                            Some(format!("The folder picker couldn\u{2019}t open ({error})."));
                    }
                    Ok(Ok(None)) | Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Choose the destination folder.
    pub fn choose_backup_folder(&mut self, cx: &mut Context<Self>) {
        self.pick_backup_folder(|view, path, cx| view.set_backup_folder(path, cx), cx);
    }

    pub fn set_backup_folder(&mut self, path: String, cx: &mut Context<Self>) {
        // Another computer's snapshot was in the old folder.
        self.backups.conflict = None;
        self.backup_do(
            Doing::Configuring,
            |port| port.set_folder(path),
            |view, answer, cx| {
                if let Ok(backup) = answer {
                    view.backups.backup = Loaded::Ready(backup);
                    view.read_backup(cx);
                }
            },
            cx,
        );
    }

    /// Back up on a schedule, or stop.
    pub fn set_backup_automatic(&mut self, on: bool, every: Every, cx: &mut Context<Self>) {
        self.backup_do(
            Doing::Configuring,
            move |port| port.set_automatic(on, every),
            |view, answer, _| {
                if let Ok(backup) = answer {
                    view.backups.backup = Loaded::Ready(backup);
                }
            },
            cx,
        );
    }

    /// Save a snapshot now; `after` saves on top of another computer's.
    pub fn back_up_now(&mut self, after: Option<u64>, cx: &mut Context<Self>) {
        self.backups.conflict = None;
        self.backup_do(
            Doing::Saving,
            move |port| port.now(after),
            |view, answer, cx| match answer {
                Ok(_) => view.read_backup(cx),
                Err(refused) if refused.is(ErrorCode::BackupConflict) => {
                    view.backups.conflict = refused.snapshot;
                }
                Err(_) => {}
            },
            cx,
        );
    }

    /// Leave another computer's snapshot as the newest.
    pub fn keep_their_backup(&mut self, cx: &mut Context<Self>) {
        self.backups.conflict = None;
        cx.notify();
    }

    /// Restore: pick the folder a backup is in, and list what it holds.
    pub fn choose_restore_folder(&mut self, cx: &mut Context<Self>) {
        self.pick_backup_folder(|view, path, cx| view.list_restore_folder(path, cx), cx);
    }

    pub fn list_restore_folder(&mut self, folder: String, cx: &mut Context<Self>) {
        self.backups.restoring = Some(Restoring {
            folder: folder.clone(),
            ..Restoring::default()
        });
        self.backup_do(
            Doing::Listing,
            |port| port.snapshots(Some(folder)),
            |view, answer, _| {
                if let Some(restoring) = &mut view.backups.restoring {
                    // A failed listing is said once, as the step's line.
                    if answer.is_err() {
                        view.backups.restore_failed = None;
                    }
                    restoring.snapshots = Loaded::from(answer.map_err(|r| words(&r)));
                }
            },
            cx,
        );
    }

    /// Fetch `snapshot` from the folder being restored from.
    pub fn restore_snapshot(&mut self, snapshot: Snapshot, cx: &mut Context<Self>) {
        let Some(folder) = self.backups.restoring.as_ref().map(|r| r.folder.clone()) else {
            return;
        };
        self.backup_do(
            Doing::Fetching,
            |port| port.restore(folder, snapshot),
            |view, answer, _| {
                if let (Ok(ready), Some(restoring)) = (answer, &mut view.backups.restoring) {
                    restoring.ready = Some(ready);
                }
            },
            cx,
        );
    }

    /// Stop restoring: a fetch under way stops, a fetched one is dropped.
    pub fn cancel_restore(&mut self, cx: &mut Context<Self>) {
        let asks_engine = self.backups.fetched() || self.backups.fetching();
        self.backups.restore_failed = None;
        cx.notify();
        let port = self.backup_port().filter(|_| asks_engine);
        let Some(port) = port else {
            self.backups.restoring = None;
            return;
        };
        let cancelled = port.restore_cancel();
        cx.spawn(async move |view, cx| {
            let cancelled = cancelled.await;
            let _ = view.update(cx, |view, cx| {
                match cancelled {
                    Ok(()) => view.backups.restoring = None,
                    Err(refused) => view.backups.restore_failed = Some(words(&refused)),
                }
                view.read_backup(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The last step: the engine puts the restore in place as it starts,
    /// and the page reads it again once it is back.
    pub fn finish_restore(&mut self, cx: &mut Context<Self>) {
        if !self.backups.fetched() || self.backups.busy() {
            return;
        }
        self.backups.restoring = None;
        self.backups.asked = false;
        self.restart_engine(cx);
    }
}
