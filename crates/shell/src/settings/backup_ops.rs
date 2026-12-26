// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Backups' reads and actions, through the engine's backup calls. The page
//! follows the engine's backup while it is shown, progress included. A
//! restore is fetched first and put in place when the engine next starts,
//! so the last step restarts it. Nothing here touches the Capsule's files.

use std::sync::Arc;

use isonomic_proto::ErrorCode;
use ui::{Context, PathPromptOptions, Task};

use super::backup_port::{Backup, BackupPort, Every, Refused, RestoreReady, Snapshot, Snapshots};
use super::data::Loaded;
use super::pages::backups::PAGE;
use super::Settings;

/// Said when a restore needs the key this computer doesn't hold.
pub const NEEDS_KIT: &str =
    "Backups are encrypted. To restore on another computer you need your recovery kit.";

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
    /// Why the last action failed, in the engine's words.
    pub failed: Option<String>,
    /// Another computer's snapshot, saved there since this one's last.
    pub conflict: Option<Snapshot>,
    pub restoring: Option<Restoring>,
    port: Option<Arc<dyn BackupPort>>,
    following: Option<Arc<Task<()>>>,
}

/// What a refusal says on the page.
pub fn words(refused: &Refused) -> String {
    match refused.code {
        Some(ErrorCode::BackupKeyMissing) => NEEDS_KIT.to_owned(),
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

    /// The backup and the snapshots at its destination.
    fn read_backup(&mut self, cx: &mut Context<Self>) {
        let Some(port) = self.backup_port() else {
            return;
        };
        let (got, listed) = (port.get(), port.snapshots(None));
        cx.spawn(async move |view, cx| {
            let got = got.await.map_err(|r| words(&r));
            let listed = listed.await.map_err(|r| words(&r));
            let _ = view.update(cx, |view, cx| {
                view.backups.backup = Loaded::from(got);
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
        self.backups.failed = None;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let answer = answer.await;
            let _ = view.update(cx, |view, cx| {
                view.backups.doing = None;
                if let Err(refused) = &answer {
                    view.backups.failed = Some(words(refused));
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
        let fetched = self
            .backups
            .restoring
            .take()
            .and_then(|r| r.ready)
            .is_some();
        let fetching = self.backups.doing == Some(Doing::Fetching);
        cx.notify();
        if !(fetched || fetching) {
            return;
        }
        if let Some(port) = self.backup_port() {
            let cancelled = port.restore_cancel();
            cx.spawn(async move |view, cx| {
                if let Err(refused) = cancelled.await {
                    let _ = view.update(cx, |view, cx| {
                        view.backups.failed = Some(words(&refused));
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }

    /// The last step: the engine puts the restore in place as it starts.
    pub fn finish_restore(&mut self, cx: &mut Context<Self>) {
        let ready = self
            .backups
            .restoring
            .as_ref()
            .is_some_and(|r| r.ready.is_some());
        let Some(engine) = self
            .engine
            .clone()
            .filter(|_| ready && !self.backups.busy())
        else {
            return;
        };
        self.backups.doing = Some(Doing::Restarting);
        cx.notify();
        let stopped = engine.shutdown();
        cx.spawn(async move |view, cx| {
            let stopped = stopped.await;
            let _ = view.update(cx, |view, cx| {
                view.backups.doing = None;
                match stopped {
                    Ok(()) => {
                        view.backups.restoring = None;
                        view.backups.asked = false;
                    }
                    Err(why) => view.backups.failed = Some(why),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
