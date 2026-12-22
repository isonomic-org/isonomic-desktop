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
use isonomic_proto::providers::ModelProvider;
use isonomic_proto::HardwareProfile;

/// One answer from the engine.
#[derive(Debug, Clone, Default)]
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
    pub catalogue: Loaded<Vec<CatalogueEntry>>,
    pub providers: Loaded<Vec<ModelProvider>>,
    pub profile: Loaded<HardwareProfile>,
    /// Downloads this window follows, by model id.
    pub downloads: BTreeMap<String, Progress>,
    /// Downloads that failed, with the engine's reason, by model id.
    pub download_failed: BTreeMap<String, String>,
    /// Models and providers being removed, by id.
    pub removing: BTreeSet<String>,
    /// The last removal the engine refused: the id and its words.
    pub remove_failed: Option<(String, String)>,
    /// What is typed in Available's search.
    pub search: String,
    /// Available's tag filter; empty for every tag.
    pub tag: String,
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

    /// Fold what the engine's events say into the list: a connection's
    /// new state replaces the old, a new one is added.
    pub fn fold(&mut self, changes: &BTreeMap<String, Connection>) {
        let Loaded::Ready(list) = &mut self.list else {
            return;
        };
        for (id, changed) in changes {
            match list.iter_mut().find(|c| &c.id == id) {
                Some(known) => *known = changed.clone(),
                None => list.push(changed.clone()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
