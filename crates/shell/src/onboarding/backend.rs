// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What onboarding asks of the engine and of this Mac: the terms kept as
//! accepted, the Isonomic ID, signing in, the local models and their
//! downloads, and the choices made on the last step.
//!
//! The window's is [`super::engine::EngineBackend`]. [`Sample`] answers
//! with the design's own samples, for tests and for drawing the screens
//! with no engine.
//!
//! Every refusal is plain words, shown to the person as written.

use std::sync::{Arc, Mutex};

use futures::stream::BoxStream;
use futures::StreamExt as _;
use isonomic_proto::connections::{AddConnection, Connection, ConnectionState};
use isonomic_proto::identity::RecoveryWords;
use isonomic_proto::models::{DownloadOutcome, DownloadProgress};

use super::steps;
use crate::settings::account_port::{AccountPort, Unavailable};
pub use crate::workspace::{Answer, Catalog, Memory, Model, Workspace};

/// The person's Isonomic ID, and whether this call made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: String,
    pub created: bool,
}

/// A kit taken back: the person's ID, and the engine's own words about
/// what the restore did (that the old kit no longer works, and anything
/// set aside). Setup says the same in its own words, since the note also
/// asks for a new kit to be saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restored {
    pub id: String,
    pub note: String,
}

/// What the person chose on the way: the models switched on, the
/// connectors switched on (by key), and whether Isonomic starts at
/// login.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    pub models: Vec<String>,
    pub integrations: Vec<String>,
    pub start_at_login: bool,
}

/// `work` on a thread of its own, for what blocks on a file or the system:
/// an answer is polled on the foreground thread, which must never wait,
/// and the shared background threads are busy drawing onboarding's frames.
/// Not for a backend a test runs: a test's scheduler takes no waking from
/// a thread it doesn't know.
pub fn off_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Answer<T> {
    let (done, wait) = futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = done.send(work());
    });
    Box::pin(async move {
        wait.await
            .unwrap_or_else(|_| Err("Isonomic stopped before this was done.".to_owned()))
    })
}

/// Onboarding's own calls; the models and connections are the workspace's.
pub trait Backend: Workspace {
    /// What answers for signing in.
    fn accounts(&self) -> Arc<dyn AccountPort>;
    /// Keep that the terms were accepted, and when.
    fn accept_terms(&self) -> Answer<()>;
    /// The person's ID, made now if this Mac has none.
    fn create_account(&self) -> Answer<Account>;
    /// Take the person's ID back from a saved kit's document and its
    /// words. The engine refuses a kit or words that don't match.
    fn restore_kit(&self, document: String, words: RecoveryWords) -> Answer<Restored>;
    /// Does Isonomic start at login now? `None` where this build can't.
    fn starts_at_login(&self) -> Option<bool>;
    /// Keep the choices and apply the ones this build can.
    fn finish(&self, choices: Choices) -> Answer<()>;
}

/// The ID the design's samples stand in for.
pub const SAMPLE_ID: &str = "isonomic:7Q4K-M2XD-9PLV";
/// The page the samples sign in at, followed by the connection's id.
pub const SIGN_IN_PAGE: &str = "http://127.0.0.1/sign-in/";

/// The design's samples, with nothing behind them. A call named to
/// [`Sample::refuse`] fails until [`Sample::recover`]; every call is
/// noted, for a test to read.
#[derive(Default)]
pub struct Sample {
    refused: Mutex<Vec<(&'static str, String)>>,
    calls: Mutex<Vec<String>>,
    short: Mutex<Option<Memory>>,
    finished: Mutex<Option<Choices>>,
    connected: Mutex<Vec<Connection>>,
    accounts: Option<Arc<dyn AccountPort>>,
    login: Option<bool>,
}

impl Sample {
    /// Starting at login can be set, and is `on` now; without this it
    /// can't be set.
    pub fn with_login(mut self, on: bool) -> Self {
        self.login = Some(on);
        self
    }

    /// Signing in answered by `accounts`; without this it is not offered.
    pub fn with_accounts(mut self, accounts: Arc<dyn AccountPort>) -> Self {
        self.accounts = Some(accounts);
        self
    }

    pub fn refuse(&self, call: &'static str, says: &str) {
        self.refused.lock().unwrap().push((call, says.to_owned()));
    }

    pub fn recover(&self) {
        self.refused.lock().unwrap().clear();
    }

    /// Answer `models` as a Mac with this memory would.
    pub fn with_memory(&self, memory: Memory) {
        *self.short.lock().unwrap() = Some(memory);
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    /// What `finish` was last given.
    pub fn choices(&self) -> Option<Choices> {
        self.finished.lock().unwrap().clone()
    }

    fn answer<T: Send + 'static>(&self, call: &'static str, with: T) -> Answer<T> {
        self.calls.lock().unwrap().push(call.to_owned());
        let refused = self
            .refused
            .lock()
            .unwrap()
            .iter()
            .find(|(name, _)| *name == call)
            .map(|(_, says)| says.clone());
        Box::pin(async move { refused.map_or(Ok(with), Err) })
    }
}

/// What `choices` is kept as.
pub fn kept(choices: &Choices) -> serde_json::Value {
    serde_json::json!({
        "models": choices.models,
        "integrations": choices.integrations,
        "start_at_login": choices.start_at_login,
    })
}

impl Backend for Sample {
    fn accounts(&self) -> Arc<dyn AccountPort> {
        self.accounts.clone().unwrap_or(Arc::new(Unavailable))
    }

    fn accept_terms(&self) -> Answer<()> {
        self.answer("accept_terms", ())
    }

    fn create_account(&self) -> Answer<Account> {
        let account = Account {
            id: SAMPLE_ID.to_owned(),
            created: true,
        };
        self.answer("create_account", account)
    }

    fn restore_kit(&self, _: String, _: RecoveryWords) -> Answer<Restored> {
        let restored = Restored {
            id: SAMPLE_ID.into(),
            note: "Your old recovery kit no longer works. Save the new one.".into(),
        };
        self.answer("restore_kit", restored)
    }

    fn starts_at_login(&self) -> Option<bool> {
        self.login
    }

    fn finish(&self, choices: Choices) -> Answer<()> {
        *self.finished.lock().unwrap() = Some(choices);
        self.answer("finish", ())
    }
}

impl Workspace for Sample {
    fn catalogue(&self) -> Answer<Catalog> {
        let models = steps::MODEL_LIST
            .iter()
            .map(|&(name, publisher, about, kind, first, fits)| Model {
                id: name.to_lowercase().replace(' ', "-"),
                name: name.to_owned(),
                publisher: Some(publisher.to_owned()),
                about: about.to_owned(),
                kind: kind.to_owned(),
                size_bytes: None,
                first,
                installed: false,
                downloading: false,
                fits,
                fit_reason: Some(steps::fit_reason(fits).to_owned()),
                maker: None,
                licence: None,
            })
            .collect();
        let memory = self.short.lock().unwrap().unwrap_or(Memory::Enough);
        self.answer("catalogue", Catalog { models, memory })
    }

    fn remove_model(&self, model: &str) -> Answer<()> {
        self.calls.lock().unwrap().push(format!("remove {model}"));
        self.answer("remove_model", ())
    }

    fn connections(&self) -> Answer<Vec<Connection>> {
        let held = self.connected.lock().unwrap().clone();
        self.answer("connections", held)
    }

    /// Kept by key, never with its secret: a remote server without one
    /// needs a sign-in.
    fn connect(&self, add: AddConnection) -> Answer<Connection> {
        let key = add.key.clone().unwrap_or_default();
        self.calls.lock().unwrap().push(format!("connect {key}"));
        let mut held = self.connected.lock().unwrap();
        let remote = matches!(
            add.server,
            isonomic_proto::connections::Server::Remote { .. }
        );
        let connection = Connection {
            id: format!("sample-{}", held.len() + 1),
            name: add.name,
            key: add.key,
            server: add.server,
            state: if remote && add.secret.is_none() {
                ConnectionState::NeedsSignIn
            } else {
                ConnectionState::Ready
            },
            error: None,
            tools: 0,
        };
        held.push(connection.clone());
        drop(held);
        self.answer("connect", connection)
    }

    fn sign_in(&self, id: &str) -> Answer<String> {
        self.calls.lock().unwrap().push(format!("sign in {id}"));
        self.answer("sign_in", format!("{SIGN_IN_PAGE}{id}"))
    }

    fn disconnect(&self, id: &str) -> Answer<()> {
        self.connected.lock().unwrap().retain(|held| held.id != id);
        self.answer("disconnect", ())
    }

    fn changes(&self) -> BoxStream<'static, Connection> {
        futures::stream::pending().boxed()
    }

    fn download(&self, model: &str) -> BoxStream<'static, Result<DownloadProgress, String>> {
        self.calls.lock().unwrap().push(format!("download {model}"));
        let refused = self
            .refused
            .lock()
            .unwrap()
            .iter()
            .find(|(name, _)| *name == "download" || *name == format!("download {model}"))
            .map(|(_, says)| says.clone());
        let done = DownloadProgress {
            model: model.to_owned(),
            received_bytes: 1,
            total_bytes: Some(1),
            outcome: Some(DownloadOutcome::Installed),
            error: None,
        };
        futures::stream::once(async move { refused.map_or(Ok(done), Err) }).boxed()
    }
}
