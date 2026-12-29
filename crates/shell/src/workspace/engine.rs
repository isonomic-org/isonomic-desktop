// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The workspace over the shell's client: `models.catalogue`,
//! `models.download` and `models.remove`; and `connections.*`, with its
//! changes from the status subscription.
//!
//! A call waits for the engine to be connected: it may still be starting.

use futures::stream::BoxStream;
use futures::StreamExt as _;
use isonomic_client::{Client, ClientError};
use isonomic_proto::connections::{AddConnection, Connection};
use isonomic_proto::models::{
    CatalogueEntry, DownloadProgress, LogoPermission, MemoryRefusal, ModelDetail, ModelState,
};
use isonomic_proto::ErrorCode;

use super::{has_memory, Answer, Catalog, MakerMark, Memory, Model, Workspace};

#[derive(Clone)]
pub struct EngineWorkspace {
    client: Client,
}

impl EngineWorkspace {
    pub fn new(client: Client) -> Self {
        Self { client }
    }
}

/// Said when the engine doesn't know a call.
pub const OLDER_ENGINE: &str =
    "This copy of Isonomic\u{2019}s engine is older than its window. Update Isonomic and try again.";

/// An error in the words the person reads. The engine's own are shown as
/// written.
pub fn said(error: ClientError) -> String {
    match error {
        ClientError::Engine(wire) if wire.code == ErrorCode::UnknownMethod => {
            OLDER_ENGINE.to_owned()
        }
        ClientError::Engine(wire) => wire.message,
        ClientError::Disconnected => {
            "Isonomic\u{2019}s engine isn\u{2019}t running. Try again in a moment.".to_owned()
        }
        other => format!("Isonomic\u{2019}s engine didn\u{2019}t answer as expected ({other})."),
    }
}

pub async fn connected(client: &Client) {
    let mut live = client.live();
    let _ = live.wait_for(|live| live.connected).await;
}

/// The tab a model is under, from what it can do.
fn kind(detail: &ModelDetail) -> &'static str {
    let can = |what: &str| detail.info.supports(what);
    if can("vision") || can("audio") || can("image") {
        "Multimodal"
    } else if can("reasoning") {
        "Reasoning"
    } else if can("chat") {
        "Chat"
    } else if can("embeddings") || can("embed") {
        "Embeddings"
    } else {
        "Utility"
    }
}

/// A model's name without its quantisation tag, as Chat names it.
fn conversation_name(name: &str) -> String {
    name.split(" (").next().unwrap_or(name).trim().to_owned()
}

fn row(entry: CatalogueEntry, makers: &[MakerMark]) -> Model {
    let licence = entry
        .facts
        .licence_terms
        .as_ref()
        .and_then(super::licence::limits);
    let maker = entry.facts.maker.as_deref();
    let maker = maker
        .and_then(|id| makers.iter().find(|m| m.id == id))
        .cloned();
    let detail = entry.detail;
    let state = detail.state;
    Model {
        kind: kind(&detail).to_owned(),
        name: conversation_name(&detail.info.name),
        publisher: entry.publisher,
        about: entry
            .about
            .or_else(|| detail.license.clone())
            .unwrap_or_default(),
        size_bytes: detail.size_bytes,
        first: detail.info.recommended,
        installed: !matches!(state, ModelState::NotInstalled | ModelState::Downloading),
        downloading: state == ModelState::Downloading,
        fits: entry.fits,
        fit_reason: entry.fit_reason,
        id: detail.info.id,
        maker,
        licence,
    }
}

/// Each maker the entries name, asked once. One the engine can't say
/// (unknown, or an engine without the call) is left out, so its models
/// show their publisher's letter.
async fn makers(models: &isonomic_client::Models, entries: &[CatalogueEntry]) -> Vec<MakerMark> {
    let mut ids: Vec<&str> = entries
        .iter()
        .filter_map(|e| e.facts.maker.as_deref())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let asked = ids.into_iter().map(|id| models.maker(id));
    futures::future::join_all(asked)
        .await
        .into_iter()
        .filter_map(Result::ok)
        .map(|maker| MakerMark {
            granted: maker
                .logo
                .is_some_and(|logo| logo.permission == LogoPermission::Granted),
            id: maker.id,
            name: maker.name,
        })
        .collect()
}

/// What the engine's refusal says of this computer's memory. One that is
/// short only by what its system keeps back has enough.
fn floor(refusal: &MemoryRefusal) -> Memory {
    if has_memory(refusal.available_bytes, refusal.required_bytes) {
        return Memory::Enough;
    }
    Memory::Short {
        has: refusal.available_bytes,
        needs: refusal.required_bytes,
    }
}

impl Workspace for EngineWorkspace {
    fn catalogue(&self) -> Answer<Catalog> {
        let client = self.client.clone();
        Box::pin(async move {
            connected(&client).await;
            let models = client.models();
            // Below the engine's floor no local model can run: the
            // recommendation says so, with the memory.
            let memory = match models.recommended(None).await {
                Err(ClientError::Engine(wire)) if wire.code == ErrorCode::InsufficientMemory => {
                    wire.memory.as_ref().map_or(Memory::Enough, floor)
                }
                _ => Memory::Enough,
            };
            let entries = models.catalogue().await.map_err(said)?;
            let makers = makers(&models, &entries).await;
            Ok(Catalog {
                models: entries.into_iter().map(|e| row(e, &makers)).collect(),
                memory,
            })
        })
    }

    fn download(&self, model: &str) -> BoxStream<'static, Result<DownloadProgress, String>> {
        crate::downloads::download(&self.client, model)
    }

    fn remove_model(&self, model: &str) -> Answer<()> {
        let (client, model) = (self.client.clone(), model.to_owned());
        Box::pin(async move {
            connected(&client).await;
            client.models().remove(&model).await.map_err(said)
        })
    }

    fn connections(&self) -> Answer<Vec<Connection>> {
        let client = self.client.clone();
        Box::pin(async move {
            connected(&client).await;
            client.connections().list().await.map_err(said)
        })
    }

    fn connect(&self, add: AddConnection) -> Answer<Connection> {
        let client = self.client.clone();
        Box::pin(async move {
            connected(&client).await;
            client.connections().add(add).await.map_err(said)
        })
    }

    fn sign_in(&self, id: &str) -> Answer<String> {
        let (client, id) = (self.client.clone(), id.to_owned());
        Box::pin(async move {
            connected(&client).await;
            let started = client.connections().sign_in(&id).await.map_err(said)?;
            Ok(started.url)
        })
    }

    fn disconnect(&self, id: &str) -> Answer<()> {
        let (client, id) = (self.client.clone(), id.to_owned());
        Box::pin(async move {
            connected(&client).await;
            client.connections().remove(&id).await.map_err(said)
        })
    }

    fn changes(&self) -> BoxStream<'static, Connection> {
        let mut states = self.client.connections().changes();
        let seen = states.borrow_and_update().clone();
        futures::stream::unfold((states, seen), |(mut states, mut seen)| async move {
            states.changed().await.ok()?;
            let now = states.borrow_and_update().clone();
            let changed: Vec<Connection> = now
                .values()
                .filter(|connection| seen.get(&connection.id) != Some(*connection))
                .cloned()
                .collect();
            seen = now;
            Some((futures::stream::iter(changed), (states, seen)))
        })
        .flatten()
        .boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_loses_its_quantisation_tag() {
        assert_eq!(conversation_name("Chat Small (Q4_K_M)"), "Chat Small");
        assert_eq!(conversation_name("Chat Small"), "Chat Small");
    }

    #[test]
    fn a_little_under_the_engines_floor_is_enough() {
        let refused = |available_bytes| MemoryRefusal {
            required_bytes: 16 << 30,
            available_bytes,
            reason: String::new(),
        };
        assert_eq!(floor(&refused((16 << 30) - (400 << 20))), Memory::Enough);
        assert_eq!(
            floor(&refused(8 << 30)),
            Memory::Short {
                has: 8 << 30,
                needs: 16 << 30
            }
        );
    }
}
