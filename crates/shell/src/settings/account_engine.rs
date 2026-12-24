// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The account port over the engine's `account` calls. Signing in with an
//! email is typed in this window: a code is sent, checked, and then this
//! computer's own identity becomes the account, or this computer joins the
//! account the email already has. Connecting a wallet is done on our web
//! page. What the engine refuses is said in its own words.
//!
//! The challenge a code belongs to stays in here; neither it, the code nor
//! the email is logged.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use futures::stream::BoxStream;
use futures::StreamExt as _;
use isonomic_client::{AccountCalls, Client, ClientError};
use isonomic_proto::account::{self as wire, Anchor, EmailOutcome, OneTimeCode, SignInMethod};
use isonomic_proto::{ErrorCode, WireError};

use super::account_port::{
    AccountComputer, AccountInfo, AccountKind, AccountPort, ChainStatus, EmailSignedIn, SignInWith,
    WalletStatus, WebPage, NOT_YET,
};
use super::engine::Answer;
use crate::lifecycle::SIGN_IN_STEP;
use crate::workspace::engine::{connected, said};

/// What is said when a code is checked with none sent, or for another
/// address than it was sent to.
const NO_CODE: &str = "That code has expired. Send a new one.";

/// Said when the engine won't sign out an account's only computer.
pub const ONLY_COMPUTER: &str =
    "Signing out isn\u{2019}t available yet on the only computer in an account. Nothing was changed.";

/// A code that was sent: the address, and the challenge it answers.
struct Sent {
    email: String,
    challenge: String,
}

#[derive(Default)]
struct Offers {
    accounts: AtomicBool,
    pages: AtomicBool,
}

/// Whether an answer shows that the engine knows the call; `None` when it
/// says nothing about that.
fn knows<T>(answer: &Result<T, ClientError>) -> Option<bool> {
    match answer {
        Ok(_) => Some(true),
        Err(ClientError::Engine(wire)) => Some(wire.code != ErrorCode::UnknownMethod),
        Err(_) => None,
    }
}

/// Accounts, as the engine behind `client` keeps them.
#[derive(Clone)]
pub struct EngineAccounts {
    client: Client,
    sent: Arc<Mutex<Option<Sent>>>,
    /// What the engine answered it can do, once it was asked for the
    /// account: account calls at all, and signing in on our page.
    offers: Arc<Offers>,
}

impl EngineAccounts {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            sent: Arc::default(),
            offers: Arc::default(),
        }
    }

    /// `call` once the engine is reachable, its error in words.
    fn ask<T, F>(&self, call: impl FnOnce(Self, AccountCalls) -> F + Send + 'static) -> Answer<T>
    where
        T: Send + 'static,
        F: std::future::Future<Output = Result<T, ClientError>> + Send + 'static,
    {
        let this = self.clone();
        Box::pin(async move {
            connected(&this.client).await;
            let calls = this.client.account();
            call(this, calls).await.map_err(said)
        })
    }
}

/// The account as the pages show it; `None` for this computer's own
/// identity, which is no account.
async fn read(calls: &AccountCalls) -> Result<Option<AccountInfo>, ClientError> {
    let account = calls.get().await?;
    if !account.signed_in() {
        return Ok(None);
    }
    let methods = calls.methods().await?;
    let computers = calls.devices().await?.len();
    Ok(Some(AccountInfo {
        address: account.address,
        kind: match account.kind {
            wire::AccountKind::Wallet => AccountKind::Wallet,
            _ => AccountKind::Device,
        },
        created_at: account.created,
        chain: chain(account.anchor),
        email: methods.email,
        wallet: methods.wallet,
        computers,
    }))
}

fn chain(anchor: Anchor) -> ChainStatus {
    match anchor {
        Anchor::NotAnchored => ChainStatus::NotOnChainYet,
        Anchor::Anchored => ChainStatus::OnChain,
        Anchor::Fork => ChainStatus::ForkFound,
        Anchor::Paused => ChainStatus::Paused,
        // Behind, checking, and what a newer engine says.
        _ => ChainStatus::Checking,
    }
}

fn computer(device: wire::Device) -> AccountComputer {
    AccountComputer {
        kind: match device.kind {
            wire::DeviceKind::Laptop => "Laptop",
            wire::DeviceKind::Desktop => "Desktop",
            _ => "Computer",
        }
        .into(),
        id: device.id,
        name: device.name,
        added_at: Some(device.added),
        fingerprint: Some(device.fingerprint),
        this: device.this,
        waiting: device.pending,
    }
}

impl AccountPort for EngineAccounts {
    fn available(&self) -> bool {
        self.offers.accounts.load(Ordering::Relaxed)
    }

    fn offers_wallet(&self) -> bool {
        self.available() && self.offers.pages.load(Ordering::Relaxed)
    }

    fn only_this_device(&self) -> Answer<bool> {
        let client = self.client.clone();
        Box::pin(async move {
            connected(&client).await;
            client.models().remote().await.map(|on| !on).map_err(said)
        })
    }

    fn leave_only_this_device(&self) -> Answer<()> {
        let client = self.client.clone();
        Box::pin(async move {
            connected(&client).await;
            client.models().set_remote(true).await.map_err(said)
        })
    }

    /// Also finds out what this engine can do. An engine older than its
    /// account calls is one that can't sign in, not a failure.
    fn get(&self) -> Answer<Option<AccountInfo>> {
        let this = self.clone();
        Box::pin(async move {
            connected(&this.client).await;
            let calls = this.client.account();
            let read = read(&calls).await;
            if let Some(known) = knows(&read) {
                this.offers.accounts.store(known, Ordering::Relaxed);
                if !known {
                    return Err(NOT_YET.to_owned());
                }
                // It reads the account and changes nothing, and came with
                // signing in on our page.
                if let Some(pages) = knows(&calls.passkey().await) {
                    this.offers.pages.store(pages, Ordering::Relaxed);
                }
            }
            read.map_err(said)
        })
    }

    fn devices(&self) -> Answer<Vec<AccountComputer>> {
        self.ask(|_, calls| async move {
            let devices = calls.devices().await?;
            Ok(devices.into_iter().map(computer).collect())
        })
    }

    fn changes(&self) -> BoxStream<'static, ()> {
        // "Only this device" turning pauses the account, or wakes it.
        let seen = (self.client.account().changes(), self.client.remote_state());
        futures::stream::unfold(seen, |(mut changes, mut remote)| async move {
            tokio::select! {
                changed = changes.changed() => changed.ok()?,
                turned = remote.changed() => turned.ok()?,
            }
            Some(((), (changes, remote)))
        })
        .boxed()
    }

    fn add_device_begin(&self) -> Answer<String> {
        self.ask(|_, calls| async move {
            let (code, _) = calls.add_device_begin().await?;
            Ok(code.reveal().to_owned())
        })
    }

    fn add_device_finish(&self, code: String) -> Answer<()> {
        self.ask(|_, calls| async move {
            calls.add_device_finish(OneTimeCode::new(code)).await?;
            Ok(())
        })
    }

    fn remove_device(&self, id: String) -> Answer<()> {
        self.ask(|_, calls| async move { calls.remove_device(&id).await.map(drop) })
    }

    fn web_sign_in_begin(&self, with: SignInWith) -> Answer<WebPage> {
        self.ask(move |_, calls| async move {
            let method = match with {
                SignInWith::Wallet => SignInMethod::Wallet,
                SignInWith::Email => SignInMethod::Email,
            };
            let page = calls.sign_in_begin(method).await?;
            Ok(WebPage {
                id: page.session,
                url: page.url,
                code: Some(page.code),
            })
        })
    }

    fn web_sign_in_finish(&self, id: String) -> Answer<AccountInfo> {
        self.ask(move |_, calls| async move {
            let done = calls.sign_in_finish(&id).await?;
            // This computer is signed in: said so even when the rest of
            // the account can't be read now.
            let read = read(&calls).await.ok().flatten();
            Ok(read.unwrap_or_else(|| AccountInfo {
                address: done.account.address,
                kind: match done.method {
                    SignInMethod::Wallet => AccountKind::Wallet,
                    _ => AccountKind::Device,
                },
                created_at: done.account.created,
                chain: chain(done.account.anchor),
                wallet: (done.method == SignInMethod::Wallet).then_some(done.wallet),
                email: done.email,
                computers: 1,
            }))
        })
    }

    fn web_cancel(&self, id: String) -> Answer<()> {
        self.ask(move |_, calls| async move { calls.sign_in_cancel(&id).await })
    }

    fn email_begin(&self, email: String) -> Answer<()> {
        self.ask(move |this, calls| async move {
            let challenge = calls.email_begin(&email).await?.challenge;
            *this.sent.lock().unwrap() = Some(Sent { email, challenge });
            Ok(())
        })
    }

    fn email_verify(&self, email: String, code: String) -> Answer<EmailSignedIn> {
        let sent = {
            let sent = self.sent.lock().unwrap();
            sent.as_ref()
                .filter(|sent| sent.email == email)
                .map(|sent| sent.challenge.clone())
        };
        let Some(challenge) = sent else {
            return Box::pin(async { Err(NO_CODE.to_owned()) });
        };
        self.ask(move |this, _| async move {
            let calls = this.client.with_call_timeout(Some(SIGN_IN_STEP)).account();
            let checked = calls
                .email_verify(&challenge, OneTimeCode::new(code))
                .await?;
            let done = match checked.outcome {
                EmailOutcome::New => {
                    calls.email_create(&checked.challenge).await?;
                    EmailSignedIn::NewAccount
                }
                EmailOutcome::Existing => {
                    calls.email_join(&checked.challenge).await?;
                    EmailSignedIn::Joined
                }
                // Neither made nor joined on a guess.
                _ => return Err(ClientError::UnexpectedReply),
            };
            *this.sent.lock().unwrap() = None;
            Ok(done)
        })
    }

    fn email_remove(&self) -> Answer<()> {
        self.ask(|_, calls| async move { calls.email_remove().await.map(drop) })
    }

    fn wallet_begin(&self) -> Answer<WebPage> {
        self.web_sign_in_begin(SignInWith::Wallet)
    }

    /// Waits until the person is done on the page, so it is asked once.
    fn wallet_status(&self, id: String) -> Answer<WalletStatus> {
        self.ask(move |_, calls| async move {
            match calls.sign_in_finish(&id).await {
                Ok(done) => Ok(WalletStatus::Done(done.account.address)),
                Err(ClientError::Engine(wire)) => match wire.code {
                    ErrorCode::SignInDeclined => Ok(WalletStatus::Declined),
                    ErrorCode::CodeExpired => Ok(WalletStatus::NoAnswer),
                    ErrorCode::AccountRefused => Ok(WalletStatus::Refused(wire.message)),
                    _ => Err(ClientError::Engine(wire)),
                },
                Err(error) => Err(error),
            }
        })
    }

    fn wallet_cancel(&self, id: String) -> Answer<()> {
        self.web_cancel(id)
    }

    fn sign_out(&self, delete_data: bool) -> Answer<()> {
        self.ask(move |_, calls| async move {
            let refused = match calls.sign_out(!delete_data).await {
                Err(ClientError::Engine(wire)) if wire.code == ErrorCode::AccountRefused => wire,
                done => return done.map(drop),
            };
            // An only computer is asked for a recovery kit, which this
            // version leaves out.
            let only = matches!(read(&calls).await, Ok(Some(account)) if account.computers <= 1);
            let message = match only {
                true => ONLY_COMPUTER.to_owned(),
                false => refused.message,
            };
            Err(ClientError::Engine(WireError::new(refused.code, message)))
        })
    }

    fn export(&self) -> Answer<String> {
        self.ask(|_, calls| async move { calls.export().await })
    }
}
