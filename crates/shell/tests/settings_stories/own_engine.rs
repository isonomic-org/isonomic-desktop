// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The engine a running app starts for its Capsule, looked at from outside:
//! that it answers before a story begins, and that it is gone after.

use std::path::Path;
use std::time::Duration;

use engine_link::{EngineLink, LinkConfig};
use tokio::runtime::{Builder, Runtime};
use tokio::time::timeout;

/// How long an engine may take from its start to its first answer.
const ANSWERS_IN: Duration = Duration::from_secs(90);
/// How long it may take to end after the app that stopped it.
const ENDS_IN: Duration = Duration::from_secs(20);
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

    /// Wait until it is gone; stop it when nothing else has. An app that
    /// quits before it has reached its engine leaves it running.
    pub fn ends(&self) -> Result<(), String> {
        if self.gone() {
            return Ok(());
        }
        let link = self.link()?;
        let stopped = async {
            let mut live = link.client().live();
            let _ = live.wait_for(|live| live.connected).await;
            let _ = link.client().shutdown().await;
        };
        let _ = self
            .runtime
            .block_on(async { timeout(ENDS_IN, stopped).await });
        match self.gone() {
            true => Ok(()),
            false => Err("the app's engine still runs".into()),
        }
    }

    /// Whether nothing accepts a connection any more, soon enough.
    fn gone(&self) -> bool {
        let connect = self.config.engine_connector();
        let gone = async {
            while connect().await.is_ok() {
                tokio::time::sleep(TRY_AGAIN).await;
            }
        };
        self.runtime
            .block_on(async { timeout(ENDS_IN, gone).await })
            .is_ok()
    }

    fn link(&self) -> Result<EngineLink, String> {
        EngineLink::start(self.config.clone(), None).map_err(|e| e.to_string())
    }
}
