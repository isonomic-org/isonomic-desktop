// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! An engine that answers Settings at once with fixed lists, for tests
//! that draw Models and Connectors: every list filled, every list empty,
//! or an engine too old to answer them at all.

use futures::future::BoxFuture;
use isonomic_client::Live;
use isonomic_proto::connections::{Connection, ConnectionTool};
use isonomic_proto::identity::KitStatus;
use isonomic_proto::models::CatalogueEntry;
use isonomic_proto::providers::ModelProvider;
use isonomic_proto::HardwareProfile;
use serde_json::json;
use shell::logs::LogSource;
use shell::settings::engine::{Answer, SettingsEngine};
use tokio::sync::watch;

/// What the fake engine holds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lists {
    /// One of each: an installed model, one to download, a provider, a
    /// connection that needs a sign-in, a tool.
    Filled,
    /// Nothing anywhere.
    Empty,
    /// It answers none of these calls.
    Old,
}

pub struct Fake {
    pub live: watch::Receiver<Live>,
    pub lists: Lists,
}

/// A connected engine's watch: kept alive by the sender it returns.
pub fn connected() -> (watch::Sender<Live>, watch::Receiver<Live>) {
    watch::channel(Live {
        connected: true,
        ..Live::default()
    })
}

pub fn entry(id: &str, installed: bool, fits: bool) -> CatalogueEntry {
    serde_json::from_value(json!({
        "id": id, "name": format!("Model {id}"), "capabilities": ["chat"], "remote": false,
        "recommended": fits, "size_bytes": 2_000_000_000u64, "license": "Open",
        "state": if installed { "ready" } else { "not_installed" },
        "about": "A small model.",
        "fits": fits,
        "fit_reason": if fits { "Fits this computer." } else { "Needs more memory than this computer has." },
    }))
    .expect("a catalogue entry")
}

pub fn provider() -> ModelProvider {
    serde_json::from_value(json!({
        "id": "lab", "name": "Lab", "format": "chat", "url": "https://lab.example/v1",
        "state": "ready", "models": 2,
    }))
    .expect("a provider")
}

pub fn connection(state: &str) -> Connection {
    serde_json::from_value(json!({
        "id": "tracker", "name": "Tracker", "key": "tracker",
        "server": {"kind": "remote", "url": "https://tools.example/mcp"},
        "state": state, "tools": 1,
    }))
    .expect("a connection")
}

fn answer<T: Send + 'static>(lists: Lists, filled: impl FnOnce() -> T, empty: T) -> Answer<T> {
    let answer = match lists {
        Lists::Filled => Ok(filled()),
        Lists::Empty => Ok(empty),
        Lists::Old => Err("This needs an engine update.".to_string()),
    };
    Box::pin(async move { answer })
}

impl SettingsEngine for Fake {
    fn live(&self) -> watch::Receiver<Live> {
        self.live.clone()
    }

    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>> {
        Box::pin(async { Ok(KitStatus::default()) })
    }

    fn shutdown(&self) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn catalogue(&self) -> Answer<Vec<CatalogueEntry>> {
        answer(
            self.lists,
            || vec![entry("small", true, true), entry("large", false, false)],
            Vec::new(),
        )
    }

    fn profile(&self) -> Answer<HardwareProfile> {
        let profile: HardwareProfile = serde_json::from_value(json!({
            "profile": "standard", "total_memory_bytes": 16_000_000_000u64,
            "available_memory_bytes": 9_000_000_000u64,
        }))
        .expect("a profile");
        answer(self.lists, || profile.clone(), profile.clone())
    }

    fn providers(&self) -> Answer<Vec<ModelProvider>> {
        answer(self.lists, || vec![provider()], Vec::new())
    }

    fn connections(&self) -> Answer<Vec<Connection>> {
        answer(self.lists, || vec![connection("needs_sign_in")], Vec::new())
    }

    fn tools(&self, _: &str) -> Answer<Vec<ConnectionTool>> {
        let tool = ConnectionTool {
            name: "list_issues".into(),
            description: "Lists issues.".into(),
        };
        answer(self.lists, || vec![tool], Vec::new())
    }
}

impl LogSource for Fake {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}
