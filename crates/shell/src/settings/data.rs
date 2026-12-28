// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What Models and Connectors show from the engine, as the view last read
//! it: each list is waiting for its first answer, failed with the engine's
//! words, or known. Actions under way and how the last ones went sit
//! beside the lists, so a control waits for its answer and a failure is
//! shown on the row it came from.

use std::collections::{BTreeMap, BTreeSet};

use isonomic_proto::connections::{Connection, ConnectionTool};
use isonomic_proto::models::{CatalogueEntry, ModelState};
use isonomic_proto::providers::{ModelProvider, ProviderState};
use isonomic_proto::usage::ModelUsage;
use isonomic_proto::HardwareProfile;

/// One answer from the engine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Loaded<T> {
    /// Not answered yet.
    #[default]
    Waiting,
    /// The call failed; the engine's words as it gave them.
    Failed(String),
    Ready(T),
}

impl<T> Loaded<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Loaded::Ready(value) => Some(value),
            _ => None,
        }
    }
}

impl<T> From<Result<T, String>> for Loaded<T> {
    fn from(answer: Result<T, String>) -> Self {
        match answer {
            Ok(value) => Loaded::Ready(value),
            Err(why) => Loaded::Failed(why),
        }
    }
}

/// A download under way: bytes in, and the size when the engine knows it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    pub received: u64,
    pub total: Option<u64>,
}

impl Progress {
    /// How far along, 0 to 100, when the size is known.
    pub fn percent(&self) -> Option<f32> {
        let total = self.total.filter(|total| *total > 0)?;
        Some((self.received.min(total) as f64 * 100.0 / total as f64) as f32)
    }
}

/// The Models page's data.
#[derive(Debug, Clone, Default)]
pub struct ModelsData {
    /// Asked for since the page was last shown.
    pub asked: bool,
    /// How many times the catalogue and the providers were asked for: an
    /// answer to an older ask is dropped.
    pub catalogue_ask: u64,
    pub providers_ask: u64,
    pub catalogue: Loaded<Vec<CatalogueEntry>>,
    pub providers: Loaded<Vec<ModelProvider>>,
    pub profile: Loaded<HardwareProfile>,
    /// Whether "Only this device" is on; how many times it was read or
    /// changed; and why the last change failed.
    pub only_here: Loaded<bool>,
    pub only_here_ask: u64,
    /// Counts what was asked of the setting: only the last says how it went.
    pub only_here_set: u64,
    pub only_here_failed: Option<String>,
    /// Downloads this window follows, by model id.
    pub downloads: BTreeMap<String, Progress>,
    /// Downloads that failed, with the engine's reason, by model id.
    pub download_failed: BTreeMap<String, String>,
    /// Models and providers being removed, by id.
    pub removing: BTreeSet<String>,
    /// The last removal the engine refused: the id and its words.
    pub remove_failed: Option<(String, String)>,
    /// Downloads whose Cancel is waiting for the engine's answer.
    pub cancelling: BTreeSet<String>,
    /// The last Cancel the engine refused: the model and its words.
    pub cancel_failed: Option<(String, String)>,
    /// What remote models used, as last read, and how many times it was
    /// asked for.
    pub usage: Loaded<Vec<ModelUsage>>,
    pub usage_ask: u64,
    /// Providers whose Test connection waits for the engine's answer.
    pub testing: BTreeSet<String>,
    /// How each provider's last Test connection went, by id.
    pub tested: BTreeMap<String, Tested>,
    /// What is typed in Available's search.
    pub search: String,
    /// Available's tag filter; empty for every tag.
    pub tag: String,
}

/// How a Test connection went: the provider listed its models, or not,
/// in the engine's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tested {
    Passed,
    Failed(String),
}

impl Tested {
    /// What the engine's answer says: the provider as the try left it, or
    /// its refusal.
    pub fn from_answer(answer: Result<ModelProvider, String>) -> Self {
        match answer {
            Ok(provider) if provider.state == ProviderState::Ready => Tested::Passed,
            Ok(provider) => Tested::Failed(
                provider
                    .error
                    .unwrap_or_else(|| "The provider did not answer.".into()),
            ),
            Err(why) => Tested::Failed(why),
        }
    }
}

/// Whether a catalogue entry's file is on this computer.
pub fn installed(entry: &CatalogueEntry) -> bool {
    !entry.detail.info.remote
        && !matches!(
            entry.detail.state,
            ModelState::NotInstalled | ModelState::Downloading
        )
}

impl ModelsData {
    /// The input tokens the provider `id`'s models were sent, every app's
    /// together, as far as usage is read.
    pub fn sent(&self, id: &str) -> Loaded<u64> {
        let rows = match &self.usage {
            Loaded::Ready(rows) => rows,
            Loaded::Waiting => return Loaded::Waiting,
            Loaded::Failed(why) => return Loaded::Failed(why.clone()),
        };
        let prefix = format!("{id}/");
        let mine = rows.iter().filter(|row| row.model.starts_with(&prefix));
        Loaded::Ready(mine.map(|row| row.input_tokens).sum())
    }

    /// Forget what was known of the provider `id` once it is removed: how
    /// its last Test connection went and what its models were sent, so one
    /// added again starts fresh.
    pub fn forget_provider(&mut self, id: &str) {
        self.tested.remove(id);
        if let Loaded::Ready(rows) = &mut self.usage {
            let prefix = format!("{id}/");
            rows.retain(|row| !row.model.starts_with(&prefix));
        }
    }

    /// The installed models.
    pub fn installed(&self) -> Option<Vec<&CatalogueEntry>> {
        let catalogue = self.catalogue.ready()?;
        Some(catalogue.iter().filter(|e| installed(e)).collect())
    }

    /// The models that can be downloaded, as Available's search and tag
    /// filter leave them.
    pub fn available(&self) -> Option<Vec<&CatalogueEntry>> {
        let catalogue = self.catalogue.ready()?;
        let sought = self.search.trim().to_lowercase();
        Some(
            catalogue
                .iter()
                .filter(|e| !e.detail.info.remote && !installed(e))
                .filter(|e| self.tag.is_empty() || e.detail.info.capabilities.contains(&self.tag))
                .filter(|e| {
                    sought.is_empty()
                        || e.detail.info.name.to_lowercase().contains(&sought)
                        || e.about
                            .as_deref()
                            .unwrap_or("")
                            .to_lowercase()
                            .contains(&sought)
                })
                .collect(),
        )
    }

    /// Every tag a downloadable model has, once each, in order.
    pub fn tags(&self) -> Vec<String> {
        let mut tags = BTreeSet::new();
        for entry in self.catalogue.ready().into_iter().flatten() {
            if !entry.detail.info.remote {
                tags.extend(entry.detail.info.capabilities.iter().cloned());
            }
        }
        tags.into_iter().collect()
    }
}

/// The Connectors page's data.
#[derive(Debug, Clone, Default)]
pub struct ConnectorsData {
    /// Asked for since the page was last shown.
    pub asked: bool,
    /// How many times the list was asked for: an answer to an older ask
    /// is dropped.
    pub list_ask: u64,
    pub list: Loaded<Vec<Connection>>,
    /// The connection whose sub-page is open.
    pub open: Option<String>,
    /// The open connection's tools.
    pub tools: Loaded<Vec<ConnectionTool>>,
    /// Connections whose sign-in is being started, by id.
    pub signing_in: BTreeSet<String>,
    /// Catalogue entries being added, by key.
    pub adding: BTreeSet<String>,
    /// Connections being removed, by id.
    pub removing: BTreeSet<String>,
    /// The last action the engine refused: the id or key, and its words.
    pub failed: Option<(String, String)>,
    /// The engine's `connection` events as last folded in, by id.
    pub seen: BTreeMap<String, Connection>,
    /// Connections this window removed: a later event does not bring
    /// them back.
    pub removed: BTreeSet<String>,
    /// What is typed in Catalog's search.
    pub search: String,
    /// Catalog's category; empty for every category.
    pub category: String,
}

impl ConnectorsData {
    /// The connection `id`, as last read.
    pub fn connection(&self, id: &str) -> Option<&Connection> {
        self.list.ready()?.iter().find(|c| c.id == id)
    }

    /// The connection made from the catalogue entry `key`.
    pub fn from_catalogue(&self, key: &str) -> Option<&Connection> {
        self.list
            .ready()?
            .iter()
            .find(|c| c.key.as_deref() == Some(key))
    }

    /// Fold what the engine's events say into the list: only the
    /// connections whose state changed since the last events, never one
    /// this window removed; a new one is added.
    pub fn fold(&mut self, changes: &BTreeMap<String, Connection>) {
        let changed: Vec<Connection> = changes
            .iter()
            .filter(|(id, c)| self.seen.get(*id) != Some(*c) && !self.removed.contains(*id))
            .map(|(_, c)| c.clone())
            .collect();
        self.seen = changes.clone();
        let Loaded::Ready(list) = &mut self.list else {
            return;
        };
        for changed in changed {
            match list.iter_mut().find(|c| c.id == changed.id) {
                Some(known) => *known = changed,
                None => list.push(changed),
            }
        }
    }

    /// Take a fresh list, with the states the engine's events have said
    /// since laid over it (an event is never older than a list).
    pub fn take_list(&mut self, answer: Result<Vec<Connection>, String>) {
        let mut answer = answer;
        if let Ok(list) = &mut answer {
            list.retain(|c| !self.removed.contains(&c.id));
            for known in list.iter_mut() {
                if let Some(newer) = self.seen.get(&known.id) {
                    *known = newer.clone();
                }
            }
            // One the events told of while the list was being read.
            for (id, newer) in &self.seen {
                if !self.removed.contains(id) && !list.iter().any(|c| &c.id == id) {
                    list.push(newer.clone());
                }
            }
        }
        self.list = Loaded::from(answer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use isonomic_proto::connections::ConnectionState;

    fn connection(id: &str, state: &str) -> Connection {
        serde_json::from_value(serde_json::json!({
            "id": id, "name": id, "server": {"kind": "remote", "url": "https://t.example"},
            "state": state,
        }))
        .unwrap()
    }

    #[test]
    fn a_removed_connection_stays_removed_and_old_events_change_nothing() {
        let mut data = ConnectorsData::default();
        data.take_list(Ok(vec![connection("a", "ready"), connection("b", "ready")]));
        let mut events = BTreeMap::new();
        events.insert("a".to_string(), connection("a", "failed"));
        data.fold(&events);
        assert_eq!(data.connection("a").unwrap().state, ConnectionState::Failed);
        // Removed here, then another connection's event arrives.
        data.removed.insert("a".into());
        if let Loaded::Ready(list) = &mut data.list {
            list.retain(|c| c.id != "a");
        }
        events.insert("b".to_string(), connection("b", "connecting"));
        data.fold(&events);
        assert!(data.connection("a").is_none());
        assert_eq!(
            data.connection("b").unwrap().state,
            ConnectionState::Connecting
        );
        // A list read before the event still shows the event's state.
        data.take_list(Ok(vec![connection("a", "ready"), connection("b", "ready")]));
        assert!(data.connection("a").is_none());
        assert_eq!(
            data.connection("b").unwrap().state,
            ConnectionState::Connecting
        );
    }

    #[test]
    fn progress_is_a_share_only_when_the_size_is_known() {
        let half = Progress {
            received: 5,
            total: Some(10),
        };
        assert_eq!(half.percent(), Some(50.0));
        assert_eq!(Progress::default().percent(), None);
    }
}
