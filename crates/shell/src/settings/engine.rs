// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What Settings asks the engine, all through the SDK's client and nothing
//! else. Pages take an `Arc<dyn SettingsEngine>`, so tests answer for the
//! engine. Only calls the client has are here; what it does not have yet
//! is drawn "Not available yet" on its page, never guessed at.

use futures::future::BoxFuture;
use isonomic_client::{Client, Live};
use isonomic_proto::identity::KitStatus;
use tokio::sync::watch;

use crate::logs::LogSource;

/// What Settings asks the engine. A service's last lines and Retry come
/// with it (`LogSource`), so the Engine page shares the log view Home uses.
pub trait SettingsEngine: LogSource {
    /// Whether the engine is reachable, and what it says about its
    /// services: a watch the client keeps, so a page follows it without
    /// asking.
    fn live(&self) -> watch::Receiver<Live>;

    /// Whether the recovery kit was saved, and when (`identity.kit_status`).
    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>>;

    /// Stop the engine in order (`system.shutdown`). The window's link
    /// starts it again when it finds nothing listening.
    fn shutdown(&self) -> BoxFuture<'static, Result<(), String>>;
}

impl SettingsEngine for Client {
    fn live(&self) -> watch::Receiver<Live> {
        Client::live(self)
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
}
