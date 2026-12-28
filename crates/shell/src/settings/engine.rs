// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What Settings asks the engine, all through the SDK's client and nothing
//! else. Pages take an `Arc<dyn SettingsEngine>`, so tests answer for the
//! engine. Only calls the client has are here; what it does not have yet
//! is drawn "Not available yet" on its page, never guessed at.

use std::sync::Arc;

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use isonomic_client::{Client, ConnectionStates, Live};
use isonomic_proto::connections::{AddConnection, Connection, ConnectionTool};
use isonomic_proto::identity::{Identity, KitRestore, KitRestored, KitStatus, RecoveryKit};
use isonomic_proto::models::{CatalogueEntry, DownloadProgress};
use isonomic_proto::permissions::{GrantPermission, Permissions, Revocable};
use isonomic_proto::providers::{AddProvider, ModelProvider};
use isonomic_proto::usage::ModelUsage;
use isonomic_proto::HardwareProfile;
use tokio::sync::watch;

use super::account_engine::EngineAccounts;
use super::account_port::{AccountPort, Unavailable};
use super::backup_engine::EngineBackups;
use super::backup_port::{BackupPort, NoBackups};
use crate::logs::LogSource;

/// An answer that comes later, or the engine's words when it fails.
pub type Answer<T> = BoxFuture<'static, Result<T, String>>;

/// What an engine that cannot answer a call says, in plain words.
pub const NEEDS_UPDATE: &str = "This needs an engine update.";

fn unanswered<T: Send + 'static>() -> Answer<T> {
    Box::pin(async { Err(NEEDS_UPDATE.to_string()) })
}

/// What Settings asks the engine. A service's last lines and Retry come
/// with it (`LogSource`), so the Engine page opens the log view with it.
pub trait SettingsEngine: LogSource {
    /// Whether the engine is reachable, and what it says about its
    /// services: a watch the client keeps, so a page follows it without
    /// asking.
    fn live(&self) -> watch::Receiver<Live>;

    /// What answers for accounts.
    fn accounts(&self) -> Arc<dyn AccountPort> {
        Arc::new(Unavailable)
    }

    /// What answers for backups.
    fn backups(&self) -> Arc<dyn BackupPort> {
        Arc::new(NoBackups)
    }

    /// Whether the recovery kit was saved, and when (`identity.kit_status`).
    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>>;

    /// This computer's own identity, made on the engine's first run
    /// (`identity.get`).
    fn identity(&self) -> Answer<Identity> {
        unanswered()
    }

    /// Make the recovery kit and show it once (`identity.kit_export`).
    /// Asked only from Save recovery kit, so the person asked for it. The
    /// words and the kit are never logged.
    fn kit_export(&self) -> Answer<RecoveryKit> {
        unanswered()
    }

    /// The person says the kit is written down and saved
    /// (`identity.kit_saved`).
    fn kit_saved(&self) -> Answer<()> {
        unanswered()
    }

    /// Bring an identity to this computer from its kit and words
    /// (`identity.kit_restore`). The old kit is spent: the answer holds a
    /// new one.
    fn kit_restore(&self, restore: KitRestore) -> Answer<KitRestored> {
        let _ = restore;
        unanswered()
    }

    /// Stop the engine in order (`system.shutdown`). The window's link
    /// starts it again when it finds nothing listening.
    fn shutdown(&self) -> BoxFuture<'static, Result<(), String>>;

    /// Whether online models may be used (`models.remote_state`): "Only
    /// this device" is on while they may not.
    fn remote(&self) -> Answer<bool> {
        unanswered()
    }

    fn set_remote(&self, on: bool) -> Answer<()> {
        let _ = on;
        unanswered()
    }

    /// Every model the engine offers, installed or not (`models.catalogue`).
    fn catalogue(&self) -> Answer<Vec<CatalogueEntry>> {
        unanswered()
    }

    /// Download `model`, or follow its running download. The stream ends
    /// after the event that has an outcome.
    fn download(&self, model: &str) -> BoxStream<'static, Result<DownloadProgress, String>> {
        let _ = model;
        Box::pin(futures::stream::once(unanswered()))
    }

    /// Stop `model`'s download (`models.download_cancel`).
    fn cancel_download(&self, model: &str) -> Answer<()> {
        let _ = model;
        unanswered()
    }

    /// Remove `model`'s file (`models.remove`).
    fn remove_model(&self, model: &str) -> Answer<()> {
        let _ = model;
        unanswered()
    }

    /// What this computer has to run models on (`system.profile`).
    fn profile(&self) -> Answer<HardwareProfile> {
        unanswered()
    }

    /// The model providers connected (`models.providers`).
    fn providers(&self) -> Answer<Vec<ModelProvider>> {
        unanswered()
    }

    /// Connect a provider; the engine checks its key first
    /// (`models.provider_add`). The key is never logged.
    fn add_provider(&self, add: AddProvider) -> Answer<ModelProvider> {
        let _ = add;
        unanswered()
    }

    /// Disconnect a provider (`models.provider_remove`).
    fn remove_provider(&self, id: &str) -> Answer<()> {
        let _ = id;
        unanswered()
    }

    /// List a provider's models again with the key the engine keeps; the
    /// provider as the try left it (`models.provider_test`).
    fn test_provider(&self, id: &str) -> Answer<ModelProvider> {
        let _ = id;
        unanswered()
    }

    /// What remote models used, every app's, one row per app, project and
    /// model (`models.usage`).
    fn usage(&self) -> Answer<Vec<ModelUsage>> {
        unanswered()
    }

    /// The connections (`connections.list`).
    fn connections(&self) -> Answer<Vec<Connection>> {
        unanswered()
    }

    /// Each `connection` event, folded by id; `None` when the engine
    /// reports none.
    fn connection_changes(&self) -> Option<watch::Receiver<ConnectionStates>> {
        None
    }

    /// Add a connection (`connections.add`). A secret goes only in its
    /// `secret`, never in an address, and is never logged.
    fn add_connection(&self, add: AddConnection) -> Answer<Connection> {
        let _ = add;
        unanswered()
    }

    /// Start signing in to a connection: the page to open in the browser
    /// (`connections.sign_in`).
    fn sign_in(&self, id: &str) -> Answer<String> {
        let _ = id;
        unanswered()
    }

    /// Remove a connection (`connections.remove`).
    fn remove_connection(&self, id: &str) -> Answer<()> {
        let _ = id;
        unanswered()
    }

    /// A connection's tools (`connections.tools`).
    fn tools(&self, id: &str) -> Answer<Vec<ConnectionTool>> {
        let _ = id;
        unanswered()
    }

    /// What `app` holds: linked folders, kit switches, remembered
    /// approvals (`permissions.list`).
    fn app_permissions(&self, app: &str) -> Answer<Permissions> {
        let _ = app;
        unanswered()
    }

    /// Link a folder to an app or turn a kit on for it, after the person
    /// acted (`permissions.grant`).
    fn grant(&self, grant: GrantPermission) -> Answer<Permissions> {
        let _ = grant;
        unanswered()
    }

    /// End one permission of `app` (`permissions.revoke`).
    fn revoke(&self, app: &str, permission: Revocable) -> Answer<()> {
        let _ = (app, permission);
        unanswered()
    }

    /// Whether this engine can delete everything Isonomic keeps on this
    /// computer. None can yet (G4): no call is on the wire.
    fn can_delete_all_data(&self) -> bool {
        false
    }

    /// Delete everything Isonomic keeps on this computer. Asked only of an
    /// engine that says it can.
    fn delete_all_data(&self) -> Answer<()> {
        unanswered()
    }
}

/// `call` on `client` once the engine is reachable, its error in words.
fn ask<T, F>(client: &Client, call: impl FnOnce(Client) -> F + Send + 'static) -> Answer<T>
where
    T: Send + 'static,
    F: std::future::Future<Output = Result<T, isonomic_client::ClientError>> + Send + 'static,
{
    let client = client.clone();
    Box::pin(async move {
        crate::workspace::engine::connected(&client).await;
        call(client).await.map_err(crate::workspace::engine::said)
    })
}

impl SettingsEngine for Client {
    fn live(&self) -> watch::Receiver<Live> {
        Client::live(self)
    }

    fn accounts(&self) -> Arc<dyn AccountPort> {
        Arc::new(EngineAccounts::new(self.clone()))
    }

    fn backups(&self) -> Arc<dyn BackupPort> {
        Arc::new(EngineBackups::new(self.clone()))
    }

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

    fn shutdown(&self) -> BoxFuture<'static, Result<(), String>> {
        let client = self.clone();
        Box::pin(async move {
            client
                .shutdown()
                .await
                .map_err(crate::workspace::engine::said)
        })
    }

    fn remote(&self) -> Answer<bool> {
        ask(self, |c| async move { c.models().remote().await })
    }

    fn set_remote(&self, on: bool) -> Answer<()> {
        ask(
            self,
            move |c| async move { c.models().set_remote(on).await },
        )
    }

    fn identity(&self) -> Answer<Identity> {
        ask(self, |c| async move { c.identity().await })
    }

    fn kit_export(&self) -> Answer<RecoveryKit> {
        ask(self, |c| async move { c.kit_export(true).await })
    }

    fn kit_saved(&self) -> Answer<()> {
        ask(self, |c| async move { c.kit_saved().await })
    }

    fn kit_restore(&self, restore: KitRestore) -> Answer<KitRestored> {
        ask(self, move |c| async move { c.kit_restore(restore).await })
    }

    fn catalogue(&self) -> Answer<Vec<CatalogueEntry>> {
        ask(self, |c| async move { c.models().catalogue().await })
    }

    fn download(&self, model: &str) -> BoxStream<'static, Result<DownloadProgress, String>> {
        use futures::StreamExt as _;
        let (client, model) = (self.clone(), model.to_string());
        let started = async move {
            crate::workspace::engine::connected(&client).await;
            client.models().download(&model).await
        };
        let events = futures::stream::once(started).flat_map(|started| match started {
            Ok(stream) => futures::stream::unfold(stream, |mut stream| async move {
                let next = stream.next().await?;
                Some((next.map_err(crate::workspace::engine::said), stream))
            })
            .boxed(),
            Err(error) => {
                futures::stream::once(async move { Err(crate::workspace::engine::said(error)) })
                    .boxed()
            }
        });
        Box::pin(events)
    }

    fn cancel_download(&self, model: &str) -> Answer<()> {
        let model = model.to_string();
        ask(self, move |c| async move {
            c.models().cancel_download(&model).await
        })
    }

    fn remove_model(&self, model: &str) -> Answer<()> {
        let model = model.to_string();
        ask(
            self,
            move |c| async move { c.models().remove(&model).await },
        )
    }

    fn profile(&self) -> Answer<HardwareProfile> {
        ask(self, |c| async move { c.profile().await })
    }

    fn providers(&self) -> Answer<Vec<ModelProvider>> {
        ask(self, |c| async move { c.models().providers().await })
    }

    fn add_provider(&self, add: AddProvider) -> Answer<ModelProvider> {
        ask(
            self,
            move |c| async move { c.models().add_provider(add).await },
        )
    }

    fn remove_provider(&self, id: &str) -> Answer<()> {
        let id = id.to_string();
        ask(self, move |c| async move {
            c.models().remove_provider(&id).await
        })
    }

    fn test_provider(&self, id: &str) -> Answer<ModelProvider> {
        let id = id.to_string();
        ask(
            self,
            move |c| async move { c.models().test_provider(&id).await },
        )
    }

    fn usage(&self) -> Answer<Vec<ModelUsage>> {
        ask(self, |c| async move { c.models().usage(None).await })
    }

    fn connections(&self) -> Answer<Vec<Connection>> {
        ask(self, |c| async move { c.connections().list().await })
    }

    fn connection_changes(&self) -> Option<watch::Receiver<ConnectionStates>> {
        Some(self.connections().changes())
    }

    fn add_connection(&self, add: AddConnection) -> Answer<Connection> {
        ask(self, move |c| async move { c.connections().add(add).await })
    }

    fn sign_in(&self, id: &str) -> Answer<String> {
        let id = id.to_string();
        ask(self, move |c| async move {
            c.connections()
                .sign_in(&id)
                .await
                .map(|started| started.url)
        })
    }

    fn remove_connection(&self, id: &str) -> Answer<()> {
        let id = id.to_string();
        ask(
            self,
            move |c| async move { c.connections().remove(&id).await },
        )
    }

    fn tools(&self, id: &str) -> Answer<Vec<ConnectionTool>> {
        let id = id.to_string();
        ask(
            self,
            move |c| async move { c.connections().tools(&id).await },
        )
    }

    fn app_permissions(&self, app: &str) -> Answer<Permissions> {
        let app = app.to_string();
        ask(self, move |c| async move {
            c.permissions().list(Some(&app)).await
        })
    }

    fn grant(&self, grant: GrantPermission) -> Answer<Permissions> {
        ask(
            self,
            move |c| async move { c.permissions().grant(grant).await },
        )
    }

    fn revoke(&self, app: &str, permission: Revocable) -> Answer<()> {
        let app = app.to_string();
        ask(self, move |c| async move {
            c.permissions().revoke(&app, permission).await
        })
    }
}
