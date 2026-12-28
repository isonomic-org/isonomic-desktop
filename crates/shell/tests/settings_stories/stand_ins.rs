// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What stands in for the rest of the window's surroundings: the account
//! service, the store that keeps the window's settings, and the login item.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use futures::channel::mpsc::{unbounded, UnboundedReceiver, UnboundedSender};
use shell::settings::model::SaveFailed;

use isonomic_app::{MemorySettings, SettingsStore};
use serde_json::{json, Value};
use shell::menubar::LoginToggle;
use shell::settings::account_fake::{Scripted, TEST_WALLET};
use shell::settings::account_port::{
    AccountComputer, AccountInfo, AccountKind, AccountPort, ChainStatus, EmailSignedIn, Serves,
    WalletStatus,
};
use shell::settings::engine::Answer;
use shell::settings::wallet_pairing::{PairFor, Pairing, PairingStep};

use crate::script::Script;
use crate::story::only;

/// The account service: the window's own scripted one, with calls that a
/// story can hold or refuse.
pub struct Account {
    pub script: Script,
    inner: Arc<Scripted>,
    computers: Mutex<Option<Vec<AccountComputer>>>,
    linked: Mutex<Option<String>>,
}

fn chain(name: &str) -> Result<ChainStatus, String> {
    Ok(match name {
        "not-on-the-chain-yet" => ChainStatus::NotOnChainYet,
        "on-the-chain" => ChainStatus::OnChain,
        "checking" => ChainStatus::Checking,
        "fork-found" => ChainStatus::ForkFound,
        "paused" => ChainStatus::Paused,
        other => return Err(format!("no chain status {other:?}")),
    })
}

fn wallet(name: &str) -> Result<WalletStatus, String> {
    Ok(match name {
        "waiting" => WalletStatus::Waiting,
        "connected" => WalletStatus::Connected {
            wallet: TEST_WALLET.into(),
            name: "Test Wallet".into(),
        },
        "signing" => WalletStatus::Signing,
        "declined" => WalletStatus::Declined,
        "no-answer" => WalletStatus::NoAnswer,
        "refused" => {
            WalletStatus::Refused("This wallet\u{2019}s account is on another computer.".into())
        }
        "done" => WalletStatus::Done(TEST_WALLET.into()),
        other => return Err(format!("no wallet status {other:?}")),
    })
}

impl Account {
    /// The service as a fixture's `account` writes it: `signed_in` is
    /// `email`, `wallet`, `built-in` or absent, with `chain`, `wallet` (the answers a
    /// wallet gives, or `none` where no wallet is offered), `computers`
    /// (or `none` where the engine doesn't list them), `linked_wallet` for
    /// an email account that a wallet also signs in to, `email` for a
    /// wallet account that added one,
    /// `only_this_device` where that setting is on, and `signing_only`
    /// where signing in and out is all the engine serves.
    pub fn new(has: &Value) -> Result<Arc<Self>, String> {
        let known = [
            "signed_in",
            "chain",
            "wallet",
            "computers",
            "linked_wallet",
            "email",
            "only_this_device",
            "signing_only",
        ];
        only(has, "account", &known)?;
        let stands = chain(has["chain"].as_str().unwrap_or("not-on-the-chain-yet"))?;
        let inner = match has["signed_in"].as_str() {
            Some("email") => Scripted::signed_in_with(AccountKind::Device, stands),
            Some("wallet") => Scripted::signed_in_with(AccountKind::Wallet, stands),
            Some("built-in") => Scripted::signed_in_with(AccountKind::BuiltIn, stands),
            None => Scripted::default(),
            Some(other) => return Err(format!("no account {other:?}")),
        };
        let inner = match has["email"].as_str() {
            Some(email) => inner.with_email(email),
            None => inner,
        };
        let inner = match has["only_this_device"].as_bool() {
            Some(true) => inner.only_here(),
            _ => inner,
        };
        let inner = match has["signing_only"].as_bool() {
            Some(true) => inner.signing_only(),
            _ => inner,
        };
        let inner = match has["computers"].as_str() {
            Some("none") => inner.unlisted(),
            _ => inner,
        };
        let answers: Vec<WalletStatus> = has["wallet"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(wallet)
            .collect::<Result<_, _>>()?;
        let computers = has["computers"].as_array().map(|list| {
            list.iter()
                .map(|one| AccountComputer {
                    id: one["id"].as_str().unwrap_or_default().into(),
                    name: one["name"].as_str().unwrap_or_default().into(),
                    kind: one["kind"].as_str().unwrap_or("Laptop").into(),
                    added_at: one["added_at"].as_u64(),
                    fingerprint: one["fingerprint"].as_str().map(str::to_string),
                    this: one["this"].as_bool().unwrap_or(false),
                    waiting: one["waiting"].as_bool().unwrap_or(false),
                })
                .collect()
        });
        Ok(Arc::new(Self {
            script: Script::default(),
            inner: Arc::new(match has["wallet"].as_str() {
                Some("none") => inner.without_wallet(),
                _ => inner.wallet_answers(answers),
            }),
            computers: Mutex::new(computers),
            linked: Mutex::new(has["linked_wallet"].as_str().map(str::to_string)),
        }))
    }

    fn call<T: Send + 'static>(
        &self,
        name: &str,
        with: Value,
        act: impl FnOnce(&Scripted) -> Answer<T> + Send + 'static,
    ) -> Answer<T> {
        let inner = Arc::clone(&self.inner);
        // The scripted service answers at once, so its answer is ready
        // when it is first looked at.
        self.script.answer(name, with, move || {
            futures::FutureExt::now_or_never(act(&inner)).expect("the service answers at once")
        })
    }
}

impl AccountPort for Account {
    fn available(&self) -> bool {
        true
    }

    fn offers_wallet(&self) -> bool {
        self.inner.offers_wallet()
    }

    fn only_this_device(&self) -> Answer<bool> {
        self.inner.only_this_device()
    }

    fn leave_only_this_device(&self) -> Answer<()> {
        self.call("account.leave_only_this_device", Value::Null, |a| {
            a.leave_only_this_device()
        })
    }

    fn get(&self) -> Answer<Option<AccountInfo>> {
        let count = self.computers.lock().unwrap().as_ref().map(Vec::len);
        let linked = self.linked.lock().unwrap().clone();
        self.call("account.get", Value::Null, move |a| {
            let held = a.get();
            Box::pin(async move {
                let mut account = held.await?;
                if let Some(account) = &mut account {
                    account.computers = count.or(account.computers);
                    account.wallet = account.wallet.take().or(linked);
                }
                Ok(account)
            })
        })
    }

    fn devices(&self) -> Answer<Vec<AccountComputer>> {
        let listed = self.computers.lock().unwrap().clone();
        self.call("account.devices", Value::Null, |a| match listed {
            Some(listed) => Box::pin(async move { Ok(listed) }),
            None => a.devices(),
        })
    }

    fn remove_device(&self, id: String) -> Answer<()> {
        if let Some(listed) = self.computers.lock().unwrap().as_mut() {
            listed.retain(|one| one.id != id);
        }
        self.call("account.device_remove", json!({"id": id}), |a| {
            a.remove_device(id)
        })
    }

    fn email_begin(&self, email: String) -> Answer<()> {
        self.call("account.email_begin", json!({"email": email}), |a| {
            a.email_begin(email)
        })
    }

    fn email_verify(&self, email: String, code: String) -> Answer<EmailSignedIn> {
        let with = json!({"email": email, "code": code});
        self.call("account.email_verify", with, |a| {
            a.email_verify(email, code)
        })
    }

    fn email_change_begin(&self, email: String) -> Answer<()> {
        self.call("account.email_change_begin", json!({"email": email}), |a| {
            a.email_change_begin(email)
        })
    }

    fn email_change_finish(&self, email: String, code: String, old_code: String) -> Answer<()> {
        let with = json!({"email": email, "code": code, "old_code": old_code});
        self.call("account.email_change_finish", with, |a| {
            a.email_change_finish(email, code, old_code)
        })
    }

    fn email_remove(&self) -> Answer<()> {
        self.call("account.email_remove", Value::Null, |a| a.email_remove())
    }

    fn wallet_begin(&self, purpose: PairFor) -> Answer<Pairing> {
        let what = json!({"purpose": format!("{purpose:?}")});
        self.call("account.wallet_begin", what, move |a| {
            a.wallet_begin(purpose)
        })
    }

    fn wallet_cancel(&self, id: String) -> Answer<()> {
        self.call("account.wallet_cancel", json!({"id": id}), |a| {
            a.wallet_cancel(id)
        })
    }

    fn wallet_status(&self, id: String, after: Option<u32>) -> Answer<PairingStep> {
        self.call("account.wallet_status", Value::Null, move |a| {
            a.wallet_status(id, after)
        })
    }

    fn wallet_unlink(&self) -> Answer<()> {
        *self.linked.lock().unwrap() = None;
        self.call("account.wallet_unlink", Value::Null, |a| a.wallet_unlink())
    }

    fn sign_out(&self, delete_data: bool) -> Answer<()> {
        let with = json!({"delete_data": delete_data});
        self.call("account.sign_out", with, move |a| a.sign_out(delete_data))
    }

    fn serves(&self) -> Serves {
        self.inner.serves()
    }

    fn close(&self, delete_data: bool) -> Answer<()> {
        let with = json!({"delete_data": delete_data});
        self.call("account.close", with, move |a| a.close(delete_data))
    }

    fn export(&self) -> Answer<String> {
        self.call("account.export", Value::Null, |a| a.export())
    }
}

/// The window's settings kept in memory, with how often they were written.
#[derive(Default)]
pub struct Store {
    kept: MemorySettings,
    writes: Mutex<VecDeque<Value>>,
    /// The words of the writes to refuse, and whether only the next one.
    refusing: Mutex<Option<(String, bool)>>,
    /// Where a refused write is said, as the Capsule's store says it.
    failures: Mutex<Option<UnboundedSender<SaveFailed>>>,
}

impl Store {
    pub fn holding(values: &Value) -> Arc<Self> {
        let store = Self::default();
        if values.is_object() {
            let (app, key) = (shell::settings::APP, shell::settings::KEY);
            store.kept.set(app, key, values.clone());
        }
        Arc::new(store)
    }

    /// What is kept now: every field by its name.
    pub fn values(&self) -> Value {
        self.kept
            .get(shell::settings::APP, shell::settings::KEY)
            .unwrap_or_else(|| json!({}))
    }

    pub fn writes(&self) -> usize {
        self.writes.lock().unwrap().len()
    }

    /// Refuse the writes from now on, or only the next one, `saying` why:
    /// what was kept stays, and the refusal is said.
    pub fn refuse(&self, saying: &str, once: bool) {
        *self.refusing.lock().unwrap() = Some((saying.to_string(), once));
    }

    /// The refused writes from now on, for a window just opened.
    pub fn failures(&self) -> UnboundedReceiver<SaveFailed> {
        let (tell, told) = unbounded();
        *self.failures.lock().unwrap() = Some(tell);
        told
    }

    /// Whether this write is refused; if so, it is said.
    fn refused(&self, app: &str, key: &str) -> bool {
        let mut refusing = self.refusing.lock().unwrap();
        let Some((saying, once)) = refusing.clone() else {
            return false;
        };
        if once {
            *refusing = None;
        }
        if let Some(tell) = self.failures.lock().unwrap().as_ref() {
            let _ = tell.unbounded_send(SaveFailed {
                restored: self.kept.get(app, key),
                reason: saying,
                still_current: Box::new(|| true),
            });
        }
        true
    }
}

impl SettingsStore for Store {
    fn get(&self, app: &str, key: &str) -> Option<Value> {
        self.kept.get(app, key)
    }

    fn set(&self, app: &str, key: &str, value: Value) {
        if self.refused(app, key) {
            return;
        }
        self.writes.lock().unwrap().push_back(value.clone());
        self.kept.set(app, key, value);
    }

    fn remove(&self, app: &str, key: &str) {
        self.writes.lock().unwrap().push_back(Value::Null);
        self.kept.remove(app, key);
    }
}

/// The login item, which the system may refuse to change.
pub struct Login {
    on: Mutex<bool>,
    refuses: Option<String>,
}

impl Login {
    pub fn new(has: &Value) -> Arc<Self> {
        Arc::new(Self {
            on: Mutex::new(has["on"].as_bool().unwrap_or(false)),
            refuses: has["refuses"].as_str().map(str::to_string),
        })
    }

    pub fn on(&self) -> bool {
        *self.on.lock().unwrap()
    }
}

impl LoginToggle for Login {
    fn enabled(&self) -> bool {
        self.on()
    }

    fn set_enabled(&self, on: bool) -> Result<(), String> {
        if let Some(words) = &self.refuses {
            return Err(words.clone());
        }
        *self.on.lock().unwrap() = on;
        Ok(())
    }
}
