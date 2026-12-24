// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! An engine left running by an older Isonomic.
//!
//! The window has a socket of its own, and an engine from before it listens
//! only on the one for apps. While such an engine runs, a new one can't
//! start, so it is asked to stop, in order, as Quit asks it to. An engine
//! of today may do that on the apps' socket too, so the window tries its own
//! socket once more before it asks here.

use std::time::Duration;

use isonomic_client::{Client, ClientError, Connector, Options};
use isonomic_proto::ErrorCode;

/// How long an older engine has to answer. The client gives a whole
/// attempt to connect five seconds, this included.
const ANSWERS_WITHIN: Duration = Duration::from_secs(3);

/// Said when an older engine runs and doesn't do as it is asked.
pub const STUCK: &str =
    "An older version of Isonomic\u{2019}s engine is still running. Restart your computer to finish updating.";

/// Said when an engine takes connections and has answered none for a while.
pub const SILENT: &str =
    "Isonomic\u{2019}s engine doesn\u{2019}t answer. If this stays, restart your computer.";

/// Said when the engine this window itself started is an older one: stopping
/// it would only start it again.
pub const MISMATCHED: &str =
    "This copy of Isonomic\u{2019}s engine is older than its window. Reinstall Isonomic.";

/// What was found on the apps' socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Older {
    /// Nothing answers, or the engine there is not an older one.
    Absent,
    /// An older engine, not asked to stop.
    Running,
    /// An older engine, now stopping.
    Stopping,
    /// An older engine that won't stop.
    Stuck,
    /// Something takes connections there and answers none: an engine that
    /// is still starting does, and so does one that hangs.
    Silent,
}

/// What answers on `apps`, asked to do nothing. An engine that refuses to
/// say there how it is, is not an older one.
pub async fn look(apps: &Connector) -> Older {
    if apps().await.is_err() {
        return Older::Absent;
    }
    let client = on(apps);
    let asked = async {
        let mut live = client.live();
        let _ = live.wait_for(|live| live.connected).await;
        client.status().await
    };
    match tokio::time::timeout(ANSWERS_WITHIN, asked).await {
        Ok(Ok(_)) => Older::Running,
        Ok(Err(ClientError::Engine(_))) => Older::Absent,
        // It went, or it says nothing.
        _ if apps().await.is_err() => Older::Absent,
        _ => Older::Silent,
    }
}

fn on(apps: &Connector) -> Client {
    let options = Options::for_app("isonomic-desktop");
    Client::start(&tokio::runtime::Handle::current(), apps.clone(), options)
}

/// Ask an older engine on `apps`, the apps' socket, to stop, if one is there.
pub async fn stop(apps: &Connector) -> Older {
    if apps().await.is_err() {
        return Older::Absent;
    }
    let client = on(apps);
    let asked = async {
        let mut live = client.live();
        let _ = live.wait_for(|live| live.connected).await;
        client.shutdown().await
    };
    match tokio::time::timeout(ANSWERS_WITHIN, asked).await {
        Ok(Ok(())) => Older::Stopping,
        Ok(Err(ClientError::Engine(error))) if error.code == ErrorCode::CapabilityDenied => {
            Older::Absent
        }
        // It went as it was asked, before it answered.
        _ if apps().await.is_err() => Older::Stopping,
        Ok(Err(ClientError::Engine(_))) => Older::Stuck,
        _ => Older::Silent,
    }
}
