// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The backup port over the engine's `backup.*` calls.

use isonomic_client::{BackupCalls, Client, ClientError};
use isonomic_proto::backup::Destination;
use isonomic_proto::ErrorCode;
use tokio::sync::watch;

use super::backup_port::{
    Asked, Backup, BackupPort, Every, Refused, RestoreReady, Snapshot, Snapshots,
};
use crate::workspace::engine::{connected, said};

pub struct EngineBackups {
    client: Client,
}

impl EngineBackups {
    pub fn new(client: Client) -> Self {
        Self { client }
    }

    /// `call` once the engine is reachable, with its refusal kept whole.
    fn ask<T, F>(&self, call: impl FnOnce(BackupCalls) -> F + Send + 'static) -> Asked<T>
    where
        T: Send + 'static,
        F: std::future::Future<Output = Result<T, ClientError>> + Send + 'static,
    {
        let client = self.client.clone();
        Box::pin(async move {
            connected(&client).await;
            call(client.backup()).await.map_err(refused)
        })
    }
}

/// An engine's refusal with its code; anything else in the window's words.
pub fn refused(error: ClientError) -> Refused {
    match error {
        ClientError::Engine(wire) if wire.code != ErrorCode::UnknownMethod => Refused {
            code: Some(wire.code),
            snapshot: wire.snapshot.map(|snapshot| *snapshot),
            message: wire.message,
        },
        other => Refused::said(said(other)),
    }
}

impl BackupPort for EngineBackups {
    fn get(&self) -> Asked<Backup> {
        self.ask(|calls| async move { calls.get().await })
    }

    fn set_folder(&self, path: String) -> Asked<Backup> {
        self.ask(|calls| async move { calls.set_folder(path).await })
    }

    fn set_automatic(&self, on: bool, every: Every) -> Asked<Backup> {
        self.ask(move |calls| async move { calls.set_automatic(on, every).await })
    }

    fn now(&self, after: Option<u64>) -> Asked<Snapshot> {
        self.ask(move |calls| async move { calls.now(after).await })
    }

    fn snapshots(&self, folder: Option<String>) -> Asked<Snapshots> {
        let place = folder.map(|path| Destination::Folder { path });
        self.ask(|calls| async move { calls.snapshots(place.as_ref()).await })
    }

    fn restore(&self, folder: String, snapshot: Snapshot) -> Asked<RestoreReady> {
        let place = Destination::Folder { path: folder };
        self.ask(|calls| async move { calls.restore(&place, &snapshot).await })
    }

    fn restore_cancel(&self) -> Asked<()> {
        self.ask(|calls| async move { calls.restore_cancel().await })
    }

    fn changes(&self) -> Option<watch::Receiver<Option<Backup>>> {
        Some(self.client.backup().changes())
    }
}
