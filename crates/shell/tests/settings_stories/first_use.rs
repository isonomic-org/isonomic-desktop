// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What answers the first-use window in a story: the design's samples, each
//! call through the story's script, so that it can be held, refused and
//! counted, and the story's own account service.

use std::sync::Arc;

use futures::stream::BoxStream;
use futures::{FutureExt as _, StreamExt as _};
use isonomic_proto::connections::{AddConnection, Connection};
use isonomic_proto::identity::RecoveryWords;
use isonomic_proto::models::DownloadProgress;
use serde_json::{json, Value};
use shell::onboarding::backend::{self, Backend, Choices, Restored, Sample};
use shell::onboarding::Onboarding;
use shell::settings::account_port::{AccountPort, Unavailable};
use shell::workspace::{Answer, Catalog, Memory, Workspace};
use ui::Context;

use crate::script::Script;
use crate::stand_ins::Account;
use crate::story::only;

/// Too little memory for any model.
const SHORT: Memory = Memory::Short {
    has: 4_000_000_000,
    needs: 8_000_000_000,
};

pub struct FirstUse {
    pub script: Script,
    samples: Arc<Sample>,
    login: Option<bool>,
    accounts: Arc<dyn AccountPort>,
}

impl FirstUse {
    /// As a fixture's `first_use` writes it: `memory` is `enough` or
    /// `short`, a computer with too little for any model; `login` is
    /// `none` where starting at login can't be set.
    pub fn new(has: &Value, accounts: Option<Arc<Account>>) -> Result<Arc<Self>, String> {
        only(has, "first_use", &["memory", "login"])?;
        let login = match has["login"].as_str() {
            None if has["login"].is_null() => Some(false),
            Some("none") => None,
            _ => return Err(format!("no login {}", has["login"])),
        };
        let samples = Arc::new(Sample::default());
        match has["memory"].as_str() {
            None | Some("enough") => {}
            Some("short") => samples.with_memory(SHORT),
            Some(other) => return Err(format!("no memory {other:?}")),
        }
        Ok(Arc::new(Self {
            script: Script::default(),
            samples,
            login,
            accounts: match accounts {
                Some(accounts) => accounts,
                None => Arc::new(Unavailable),
            },
        }))
    }

    fn call<T: Send + 'static>(
        &self,
        name: &str,
        with: Value,
        act: impl FnOnce(&Sample) -> Answer<T> + Send + 'static,
    ) -> Answer<T> {
        let samples = Arc::clone(&self.samples);
        self.script.answer(name, with, move || {
            act(&samples).now_or_never().expect("a sample is at hand")
        })
    }
}

impl Backend for FirstUse {
    fn accounts(&self) -> Arc<dyn AccountPort> {
        Arc::clone(&self.accounts)
    }

    fn accept_terms(&self) -> Answer<()> {
        self.call("setup.accept_terms", Value::Null, |s| s.accept_terms())
    }

    fn create_account(&self) -> Answer<backend::Account> {
        self.call("setup.create_id", Value::Null, |s| s.create_account())
    }

    fn restore_kit(&self, document: String, words: RecoveryWords) -> Answer<Restored> {
        self.call("setup.restore_kit", Value::Null, |s| {
            s.restore_kit(document, words)
        })
    }

    fn starts_at_login(&self) -> Option<bool> {
        self.login
    }

    fn finish(&self, choices: Choices) -> Answer<()> {
        let with = backend::kept(&choices);
        self.call("setup.finish", with, |s| s.finish(choices))
    }
}

impl Workspace for FirstUse {
    fn catalogue(&self) -> Answer<Catalog> {
        self.call("setup.models", Value::Null, |s| s.catalogue())
    }

    fn download(&self, model: &str) -> BoxStream<'static, Result<DownloadProgress, String>> {
        let samples = Arc::clone(&self.samples);
        let name = model.to_string();
        let begun = self
            .script
            .answer("setup.download", json!({"id": model}), move || {
                Ok(samples.download(&name))
            });
        let events = async move {
            match begun.await {
                Ok(events) => events,
                Err(why) => futures::stream::once(async { Err(why) }).boxed(),
            }
        };
        // Half of it is there at once; the rest is the story's to give.
        let half = DownloadProgress {
            model: model.to_string(),
            received_bytes: 1_000_000_000,
            total_bytes: Some(2_000_000_000),
            outcome: None,
            error: None,
        };
        let half = futures::stream::once(async { Ok(half) });
        half.chain(events.flatten_stream()).boxed()
    }

    fn remove_model(&self, model: &str) -> Answer<()> {
        let id = model.to_string();
        self.call("setup.remove_model", json!({"id": model}), move |s| {
            s.remove_model(&id)
        })
    }

    fn connections(&self) -> Answer<Vec<Connection>> {
        self.call("setup.connections", Value::Null, |s| s.connections())
    }

    fn connect(&self, add: AddConnection) -> Answer<Connection> {
        let with = json!({"key": add.key, "name": add.name, "secret": add.secret.is_some()});
        self.call("setup.connect", with, |s| s.connect(add))
    }

    fn sign_in(&self, id: &str) -> Answer<String> {
        let own = id.to_string();
        self.call("setup.sign_in", json!({"id": id}), move |s| s.sign_in(&own))
    }

    fn disconnect(&self, id: &str) -> Answer<()> {
        let own = id.to_string();
        self.call("setup.disconnect", json!({"id": id}), move |s| {
            s.disconnect(&own)
        })
    }

    fn changes(&self) -> BoxStream<'static, Connection> {
        self.samples.changes()
    }
}

/// Take the first-use window to the end of whatever moves in it: its
/// motion runs on the system's clock, which a story does not wait for.
pub fn play_out(view: &mut Onboarding, cx: &mut Context<Onboarding>) {
    if !view.settled() {
        view.skip(cx);
    }
    view.skip_rewind(cx);
    view.skip_terms(cx);
    view.skip_signing(cx);
    view.skip_sign_in(cx);
    // The last screen is only played: `skip_flow` would hand the window over
    // whether or not its button or its setup did.
    if !view.skip_setting_up(cx) {
        view.skip_flow(cx);
    }
}
