// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a story tells the stand-ins for the engine and the account service
//! to do with a call: hold it until it is released, refuse it in given
//! words, or not know it at all. Every call is written down with its
//! arguments, so a story can say what was asked and what was not.

use std::collections::HashMap;
use std::sync::Mutex;

use futures::channel::oneshot;
use serde_json::Value;
use shell::settings::engine::{Answer, NEEDS_UPDATE};

/// Every call the stand-ins answer. A story that names another one would
/// wait for, refuse or count a call that never comes.
const CALLS: &[&str] = &[
    "account.close",
    "account.device_remove",
    "account.devices",
    "account.email_begin",
    "account.email_change_begin",
    "account.email_change_finish",
    "account.email_remove",
    "account.email_verify",
    "account.export",
    "account.get",
    "account.leave_only_this_device",
    "account.sign_out",
    "account.wallet_begin",
    "account.wallet_cancel",
    "account.wallet_status",
    "account.wallet_unlink",
    "connections.add",
    "connections.list",
    "connections.remove",
    "connections.sign_in",
    "connections.tools",
    "identity.get",
    "identity.kit_export",
    "identity.kit_restore",
    "identity.kit_saved",
    "identity.kit_status",
    "models.catalogue",
    "models.download",
    "models.download_cancel",
    "models.provider_add",
    "models.provider_remove",
    "models.provider_test",
    "models.providers",
    "models.remote",
    "models.remote_state",
    "models.remove",
    "models.usage",
    "permissions.grant",
    "permissions.list",
    "permissions.revoke",
    "setup.accept_terms",
    "setup.connect",
    "setup.connections",
    "setup.create_id",
    "setup.disconnect",
    "setup.download",
    "setup.finish",
    "setup.models",
    "setup.remove_model",
    "setup.restore_kit",
    "setup.sign_in",
    "system.delete_all_data",
    "system.logs",
    "system.profile",
    "system.retry",
    "system.shutdown",
];

/// Whether `name` is a call at all.
pub fn known(name: &str) -> Result<(), String> {
    CALLS
        .contains(&name)
        .then_some(())
        .ok_or_else(|| format!("there is no call {name:?}"))
}

/// One call as it was made.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub name: String,
    pub with: Value,
}

/// How calls of one name are refused.
struct Refusal {
    words: String,
    once: bool,
}

#[derive(Default)]
struct State {
    calls: Vec<Call>,
    refused: HashMap<String, Refusal>,
    held: HashMap<String, Vec<oneshot::Sender<()>>>,
}

#[derive(Default)]
pub struct Script {
    state: Mutex<State>,
}

impl Script {
    pub fn calls(&self) -> Vec<Call> {
        self.state.lock().unwrap().calls.clone()
    }

    /// Calls named `name` wait until they are released.
    pub fn hold(&self, name: &str) {
        let mut state = self.state.lock().unwrap();
        state.held.entry(name.to_string()).or_default();
    }

    /// Answer the calls named `name` that wait, and any made from now on.
    pub fn release(&self, name: &str) -> Result<(), String> {
        let waiting = self.state.lock().unwrap().held.remove(name);
        for call in waiting.ok_or_else(|| format!("{name} was not held"))? {
            // A call the window gave up on has nobody waiting.
            let _ = call.send(());
        }
        Ok(())
    }

    /// Answer the last of the calls named `name` that wait, and only it.
    pub fn release_newest(&self, name: &str) -> Result<(), String> {
        let mut state = self.state.lock().unwrap();
        let waiting = state.held.get_mut(name).and_then(Vec::pop);
        let _ = waiting.ok_or_else(|| format!("no {name} waits"))?.send(());
        Ok(())
    }

    /// Refuse calls named `name` with `words`, only the next one if `once`.
    pub fn refuse(&self, name: &str, words: &str, once: bool) {
        let refusal = Refusal {
            words: words.to_string(),
            once,
        };
        let mut state = self.state.lock().unwrap();
        state.refused.insert(name.to_string(), refusal);
    }

    /// Answer calls named `name` again.
    pub fn accept(&self, name: &str) {
        self.state.lock().unwrap().refused.remove(name);
    }

    /// Write the call down, wait if it is held, then answer as told: with
    /// a refusal, or with what `act` makes of it.
    pub fn answer<T: Send + 'static>(
        &self,
        name: &str,
        with: Value,
        act: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Answer<T> {
        known(name).expect("it is listed");
        let mut state = self.state.lock().unwrap();
        state.calls.push(Call {
            name: name.to_string(),
            with,
        });
        let refused = match state.refused.get(name) {
            Some(refusal) => {
                let (words, once) = (refusal.words.clone(), refusal.once);
                if once {
                    state.refused.remove(name);
                }
                Some(words)
            }
            None => None,
        };
        let wait = state.held.get_mut(name).map(|waiting| {
            let (tell, told) = oneshot::channel();
            waiting.push(tell);
            told
        });
        Box::pin(async move {
            if let Some(wait) = wait {
                let _ = wait.await;
            }
            match refused {
                Some(words) => Err(words),
                None => act(),
            }
        })
    }
}

/// The words for an engine too old to know a call.
pub const TOO_OLD: &str = NEEDS_UPDATE;
