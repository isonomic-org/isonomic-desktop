// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the Models page asks of the view: reading the catalogue, the
//! providers and this computer's profile; downloading, cancelling and
//! removing a model; adding and removing a provider. Every call goes
//! through the SDK's client off the foreground thread. The engine sends
//! no event when its models or providers change, so each list is read
//! again after an action this window took and after a download ends.

use futures::StreamExt as _;
use isonomic_proto::models::DownloadOutcome;
use isonomic_proto::providers::AddProvider;
use ui::{Context, EventEmitter, Task};

use super::data::{Loaded, Progress};
use super::Settings;

/// A download followed here ended without being cancelled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadEnded {
    pub model: String,
    /// The model's name, as the catalogue has it.
    pub name: String,
    pub failed: bool,
}

impl EventEmitter<DownloadEnded> for Settings {}

impl Settings {
    /// Ask the engine for everything the Models page shows.
    pub fn load_models(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        self.models.asked = true;
        self.read_catalogue(cx);
        self.read_providers(cx);
        self.read_usage(cx);
        self.models.only_here_failed = None;
        self.read_only_here(cx);
        let profile = engine.profile();
        cx.spawn(async move |view, cx| {
            let answer = profile.await;
            let _ = view.update(cx, |view, cx| {
                view.models.profile = Loaded::from(answer);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn read_only_here(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        self.models.only_here_ask += 1;
        let ask = self.models.only_here_ask;
        let online = engine.remote();
        cx.spawn(async move |view, cx| {
            let answer = online.await.map(|online| !online);
            let _ = view.update(cx, |view, cx| {
                if view.models.only_here_ask == ask {
                    let was = view.models.only_here.ready().copied();
                    if answer.as_ref().is_ok_and(|now| was != Some(*now)) {
                        // It turned since: what could not be changed was.
                        view.models.only_here_failed = None;
                    }
                    view.models.only_here = Loaded::from(answer);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Turn "Only this device" on or off. It shows as asked at once, then
    /// as the engine has it.
    pub fn set_only_here(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        self.models.only_here = Loaded::Ready(on);
        self.models.only_here_failed = None;
        // A read under way would show what it was before.
        self.models.only_here_ask += 1;
        self.models.only_here_set += 1;
        let asked = self.models.only_here_set;
        cx.notify();
        let set = engine.set_remote(!on);
        cx.spawn(async move |view, cx| {
            let set = set.await;
            let _ = view.update(cx, |view, cx| {
                if view.models.only_here_set != asked {
                    return;
                }
                if let Err(why) = set {
                    view.models.only_here = Loaded::Ready(!on);
                    view.models.only_here_failed = Some(why);
                }
                view.read_only_here(cx);
            });
        })
        .detach();
    }

    fn read_catalogue(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        self.models.catalogue_ask += 1;
        let ask = self.models.catalogue_ask;
        let catalogue = engine.catalogue();
        cx.spawn(async move |view, cx| {
            let answer = catalogue.await;
            let _ = view.update(cx, |view, cx| {
                if view.models.catalogue_ask == ask {
                    view.models.catalogue = Loaded::from(answer);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn read_providers(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        self.models.providers_ask += 1;
        let ask = self.models.providers_ask;
        let providers = engine.providers();
        cx.spawn(async move |view, cx| {
            let answer = providers.await;
            let _ = view.update(cx, |view, cx| {
                if view.models.providers_ask == ask {
                    view.models.providers = Loaded::from(answer);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Download `model`, following its progress; when it ends, read the
    /// catalogue again. A failure stays on the model's row with the
    /// engine's reason until it is tried again.
    pub fn download_model(&mut self, model: String, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        if self.downloads.contains_key(&model) {
            return;
        }
        self.models.download_failed.remove(&model);
        self.models
            .downloads
            .insert(model.clone(), Progress::default());
        cx.notify();
        let mut events = engine.download(&model);
        let id = model.clone();
        let task = cx.spawn(async move |view, cx| {
            let (mut failed, mut installed) = (None, false);
            while let Some(event) = events.next().await {
                let event = match event {
                    Ok(event) => event,
                    Err(why) => {
                        failed = Some(why);
                        break;
                    }
                };
                if let Some(outcome) = event.outcome {
                    if outcome == DownloadOutcome::Failed {
                        failed = Some(download_failed(event.error.map(|error| error.message)));
                    }
                    installed = outcome == DownloadOutcome::Installed;
                    break;
                }
                let progress = Progress {
                    received: event.received_bytes,
                    total: event.total_bytes,
                };
                let gone = view
                    .update(cx, |view, cx| {
                        if let Some(shown) = view.models.downloads.get_mut(&id) {
                            *shown = progress;
                        }
                        cx.notify();
                    })
                    .is_err();
                if gone {
                    return;
                }
            }
            let _ = view.update(cx, |view, cx| {
                view.downloads.remove(&id);
                view.models.downloads.remove(&id);
                if installed || failed.is_some() {
                    cx.emit(DownloadEnded {
                        name: view.model_name(&id),
                        model: id.clone(),
                        failed: failed.is_some(),
                    });
                }
                if let Some(why) = failed {
                    view.models.download_failed.insert(id.clone(), why);
                }
                view.read_catalogue(cx);
                cx.notify();
            });
        });
        self.downloads.insert(model, task);
    }

    /// What the catalogue calls `model`, or its id while it isn't read.
    fn model_name(&self, model: &str) -> String {
        let entries = match &self.models.catalogue {
            Loaded::Ready(entries) => entries.as_slice(),
            _ => &[],
        };
        let entry = entries.iter().find(|entry| entry.detail.info.id == model);
        entry.map_or_else(|| model.to_string(), |entry| entry.detail.info.name.clone())
    }

    /// Stop `model`'s download. Cancel waits for the engine's answer; a
    /// refusal is shown on the row and the download goes on.
    pub fn cancel_download(&mut self, model: String, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        if !self.models.cancelling.insert(model.clone()) {
            return;
        }
        self.models.cancel_failed = None;
        cx.notify();
        let cancel = engine.cancel_download(&model);
        cx.spawn(async move |view, cx| {
            let answer = cancel.await;
            let _ = view.update(cx, |view, cx| {
                view.models.cancelling.remove(&model);
                match answer {
                    Ok(()) => {
                        view.downloads.remove(&model);
                        view.models.downloads.remove(&model);
                        view.read_catalogue(cx);
                    }
                    Err(why) => view.models.cancel_failed = Some((model, why)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Remove `model`'s file, then read the catalogue again.
    pub fn remove_model(&mut self, model: String, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        if !self.models.removing.insert(model.clone()) {
            return;
        }
        self.models.remove_failed = None;
        cx.notify();
        let remove = engine.remove_model(&model);
        cx.spawn(async move |view, cx| {
            let answer = remove.await;
            let _ = view.update(cx, |view, cx| {
                view.models.removing.remove(&model);
                if let Err(why) = answer {
                    view.models.remove_failed = Some((model, why));
                }
                view.read_catalogue(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Connect a provider. The engine checks the key by listing the
    /// provider's models; its refusal comes back in its words. On success
    /// the providers and the catalogue are read again.
    pub fn add_provider(
        &mut self,
        add: AddProvider,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let Some(engine) = self.engine.clone() else {
            return Task::ready(Err(super::engine::NEEDS_UPDATE.to_string()));
        };
        let added = engine.add_provider(add);
        cx.spawn(async move |view, cx| {
            let answer = added.await.map(|_| ());
            let _ = view.update(cx, |view, cx| {
                if answer.is_ok() {
                    view.read_providers(cx);
                    view.read_catalogue(cx);
                    // The first one turns "Only this device" off.
                    view.read_only_here(cx);
                }
            });
            answer
        })
    }

    /// Disconnect the provider `id`, then read the providers again. What
    /// was known of it goes with it.
    pub fn remove_provider(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        if !self.models.removing.insert(id.clone()) {
            return;
        }
        self.models.remove_failed = None;
        cx.notify();
        let remove = engine.remove_provider(&id);
        cx.spawn(async move |view, cx| {
            let answer = remove.await;
            let _ = view.update(cx, |view, cx| {
                view.models.removing.remove(&id);
                match answer {
                    Ok(()) => view.models.forget_provider(&id),
                    Err(why) => view.models.remove_failed = Some((id, why)),
                }
                view.read_providers(cx);
                view.read_catalogue(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// What Available's search and tag filter hold.
    pub fn filter_models(&mut self, search: Option<String>, tag: Option<String>) {
        if let Some(search) = search {
            self.models.search = search;
        }
        if let Some(tag) = tag {
            self.models.tag = tag;
        }
    }

    /// What the Models page shows, as last read.
    pub fn models_data(&self) -> &super::data::ModelsData {
        &self.models
    }
}

/// What the engine says when a request never reached the server.
const NOT_SENT: &str = "error sending request";

/// Why a download failed, in words for its row. The engine's own reason is
/// kept unless the request never reached the server: the network is then
/// the cause, and the address it quotes means nothing to the person. A
/// server's refusal, such as a missing model, keeps its own reason.
fn download_failed(reason: Option<String>) -> String {
    match reason {
        Some(reason) if !reason.contains(NOT_SENT) => reason,
        Some(_) => {
            "The download couldn't reach the internet. Check the connection and try again.".into()
        }
        None => "The download failed.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::download_failed;

    #[test]
    fn a_failed_download_says_why_without_an_address() {
        let broken =
            "the download stopped: error sending request for url (https://x.example/m.gguf)";
        let said = download_failed(Some(broken.into()));
        assert!(!said.contains("://") && said.contains("internet"));
        assert_eq!(
            download_failed(Some("The disk is full.".into())),
            "The disk is full."
        );
        assert_eq!(download_failed(None), "The download failed.");
    }

    #[test]
    fn a_server_refusal_keeps_its_own_reason() {
        let refused = "HTTP status client error (404 Not Found) for url (https://x.example/m.gguf)";
        assert_eq!(download_failed(Some(refused.into())), refused);
    }
}
