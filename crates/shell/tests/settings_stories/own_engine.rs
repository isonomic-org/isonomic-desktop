// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The engine a running app starts for its Capsule, looked at from outside:
//! that it answers before a story begins, and that it is gone after.

use std::future::Future;
use std::path::Path;
use std::time::Duration;

use engine_link::{EngineLink, LinkConfig};
use tokio::runtime::{Builder, Runtime};
use tokio::time::timeout;

/// How long an engine may take from its start to its first answer.
const ANSWERS_IN: Duration = Duration::from_secs(90);
/// How long after its app it may still take connections.
const LETS_GO_IN: Duration = Duration::from_secs(20);
/// How long it may take after that to stop its services.
const ENDS_IN: Duration = Duration::from_secs(90);
/// Held in the engine's run folder for as long as it lives.
const LOCK: &str = "engine.lock";
/// Between two tries to reach it.
const TRY_AGAIN: Duration = Duration::from_millis(100);

/// A connection of the test's own to the engine of one Capsule. It never
/// starts one.
pub struct OwnEngine {
    config: LinkConfig,
    runtime: Runtime,
}

impl OwnEngine {
    pub fn of(capsule: &Path) -> Result<Self, String> {
        let surroundings = LinkConfig::from_environment().map_err(|e| e.to_string())?;
        let config =
            LinkConfig::resolve(Some(capsule.into()), None, None, None, surroundings.user_id);
        let runtime = Builder::new_current_thread().enable_all().build();
        Ok(Self {
            config: config.map_err(|e| e.to_string())?,
            runtime: runtime.map_err(|e| e.to_string())?,
        })
    }

    /// The email of the account it says this computer is signed in to. Only
    /// the test version signs in.
    #[allow(dead_code)]
    pub fn account(&self) -> Result<Option<String>, String> {
        let link = self.link()?;
        let account = link.client().account();
        let methods = async { account.methods().await };
        self.runtime
            .block_on(async { timeout(ANSWERS_IN, methods).await })
            .map_err(|_| "the app's engine did not say who is signed in".to_owned())?
            .map(|methods| methods.email)
            .map_err(|e| e.to_string())
    }

    /// Wait until it answers a connection.
    pub fn answers(&self) -> Result<(), String> {
        let link = self.link()?;
        let mut live = link.client().live();
        let answered = async { live.wait_for(|live| live.connected).await.map(drop) };
        match self
            .runtime
            .block_on(async { timeout(ANSWERS_IN, answered).await })
        {
            Ok(Ok(())) => Ok(()),
            _ => Err(format!(
                "the app's engine did not answer in {} s",
                ANSWERS_IN.as_secs()
            )),
        }
    }

    /// Wait until it has ended, with every service it ran. An app that quits
    /// before it has reached its engine leaves it running: then it is
    /// stopped from here, and that is what the error says.
    pub fn ends(&self) -> Result<(), String> {
        let left = !self.within(LETS_GO_IN, async {
            let connect = self.config.engine_connector();
            while connect().await.is_ok() {
                tokio::time::sleep(TRY_AGAIN).await;
            }
        });
        if left {
            let link = self.link()?;
            self.within(LETS_GO_IN, async {
                let mut live = link.client().live();
                let _ = live.wait_for(|live| live.connected).await;
                let _ = link.client().shutdown().await;
            });
        }
        // It stops listening first, and holds its lock until the last of
        // its services has ended.
        let ended = self.within(ENDS_IN, async {
            while self.locked() {
                tokio::time::sleep(TRY_AGAIN).await;
            }
        });
        match (ended, left) {
            (false, _) => Err("the app's engine still runs".into()),
            (_, true) => Err("the app quit and left its engine running".into()),
            _ => Ok(()),
        }
    }

    /// Watch for `long` that no engine answers here: one that was still
    /// starting as its app quit would come up only now.
    #[allow(dead_code)]
    pub fn stays_away(&self, long: Duration) -> Result<(), String> {
        let came = self.within(long, async {
            let connect = self.config.engine_connector();
            while connect().await.is_err() {
                tokio::time::sleep(TRY_AGAIN).await;
            }
        });
        // Stops the one that came, and says so.
        self.ends()?;
        match came {
            true => Err("an engine came up after its app had quit".into()),
            false => Ok(()),
        }
    }

    /// Whether an engine holds this Capsule. One that was killed does not.
    fn locked(&self) -> bool {
        let lock = self.config.socket.with_file_name(LOCK);
        std::fs::File::open(lock).is_ok_and(|lock| lock.try_lock().is_err())
    }

    /// Whether `done` came within `limit`.
    fn within(&self, limit: Duration, done: impl Future<Output = ()>) -> bool {
        self.runtime
            .block_on(async { timeout(limit, done).await })
            .is_ok()
    }

    fn link(&self) -> Result<EngineLink, String> {
        EngineLink::start(self.config.clone(), None).map_err(|e| e.to_string())
    }
}
