// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The account port over the engine's `account` calls. Signing in with an
//! email is typed in this window: a code is sent, checked, and then this
//! computer's own identity becomes the account, or this computer joins the
//! account the email already has. A phone wallet is paired by QR code, in
//! this window too (`wallet_pairing`). What the engine refuses is said in
//! its own words.
//!
//! The challenge a code belongs to stays in here; neither it, the code nor
//! the email is logged.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use futures::stream::BoxStream;
use futures::StreamExt as _;
use isonomic_client::{AccountCalls, Client, ClientError};
use isonomic_proto::account::{
    self as wire, Anchor, EmailChangeFinish, EmailOutcome, OneTimeCode, PairingPurpose,
    PairingState, WalletCreate,
};
use isonomic_proto::{ErrorCode, WireError};

use super::account_port::{
    AccountComputer, AccountInfo, AccountKind, AccountPort, ChainStatus, EmailSignedIn, Serves,
    WalletStatus, NOT_YET,
};
use super::engine::Answer;
use super::wallet_pairing::{PairFor, Pairing, PairingStep, NO_PHONE_WALLET};
use crate::lifecycle::SIGN_IN_STEP;
use crate::workspace::engine::{connected, said};

/// What is said when a code is checked with none sent, or for another
/// address than it was sent to.
const NO_CODE: &str = "That code has expired. Send a new one.";

/// A sign-in no engine ever began.
const NEVER_BEGUN: &str = "never-begun";

/// Said when the engine won't sign out an account's only computer.
pub const ONLY_COMPUTER: &str =
    "Signing out isn\u{2019}t available yet on the only computer in an account. Nothing was changed.";

/// A code that was sent: the address, and the challenge it answers.
struct Sent {
    email: String,
    challenge: String,
    /// The digits, in a test version on the stand-in, which sends no mail
    /// (none with a hosted test service, which emails them); and, while
    /// changing the account's email, the address it has and its digits.
    shown: Option<String>,
    also: Option<(String, String)>,
}

#[derive(Default)]
struct Offers {
    /// Whether the engine answered at all, so the three below are known.
    known: AtomicBool,
    accounts: AtomicBool,
    /// It pairs phone wallets.
    pairing: AtomicBool,
    /// It makes built-in wallets.
    wallets: AtomicBool,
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
    /// account: account calls at all, built-in wallets and phone wallets.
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

    /// Which ways to sign in this engine serves. It may keep the account
    /// and serve neither, so each is asked something that sends nothing
    /// and changes nothing: about a sign-in that was never begun, or for a
    /// wallet with no way back.
    async fn learn(&self, calls: &AccountCalls) {
        let code = OneTimeCode::new("000000".to_owned());
        if let Some(emails) = knows(&calls.email_verify(NEVER_BEGUN, code).await) {
            self.offers.accounts.store(emails, Ordering::Relaxed);
        }
        // Asked for nothing, it is refused without making anything.
        if let Some(wallets) = knows(&calls.wallet_create(WalletCreate::default()).await) {
            self.offers.wallets.store(wallets, Ordering::Relaxed);
        }
        // An empty session is refused as malformed, by an engine that pairs.
        if let Some(pairing) = knows(&calls.wallet_pair_cancel("").await) {
            self.offers.pairing.store(pairing, Ordering::Relaxed);
        }
    }

    /// The challenge of the code last sent to `email`.
    fn challenge_for(&self, email: &str) -> Option<String> {
        let sent = self.sent.lock().unwrap();
        sent.as_ref()
            .filter(|sent| sent.email == email)
            .map(|sent| sent.challenge.clone())
    }

    /// Keep the code just sent to `email`, and in a test build the code too.
    /// Keep the challenge of a code sent to `email`, and, where the test
    /// version shows codes, the one sent to `also` with it.
    async fn keep_sent(&self, email: String, challenge: String, also: Option<String>) {
        #[cfg(feature = "test-sign-in")]
        let (shown, also) = {
            let shown = super::test_code::sent_to(&email).await;
            let also = match also {
                Some(other) => super::test_code::sent_to(&other)
                    .await
                    .map(|code| (other, code)),
                None => None,
            };
            (shown, also)
        };
        #[cfg(not(feature = "test-sign-in"))]
        let (shown, also) = {
            let _ = also;
            (None, None)
        };
        *self.sent.lock().unwrap() = Some(Sent {
            email,
            challenge,
            shown,
            also,
        });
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
            call(this, calls).await.map_err(|error| match error {
                // It keeps accounts, and does not do this with them yet.
                ClientError::Engine(wire) if wire.code == ErrorCode::UnknownMethod => {
                    NOT_YET.to_owned()
                }
                other => said(other),
            })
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
    // Not listed yet, or not this time: the person is signed in either way,
    // and the list itself says why.
    let computers = calls.devices().await.ok().map(|devices| devices.len());
    Ok(Some(AccountInfo {
        address: account.address,
        kind: match account.kind {
            wire::AccountKind::Wallet => AccountKind::Wallet,
            wire::AccountKind::IsonomicWallet => AccountKind::BuiltIn,
            _ => AccountKind::Device,
        },
        created_at: account.created,
        chain: chain(account.anchor),
        email: methods.email,
        wallet: methods.wallet,
        computers,
    }))
}

/// No relay to carry the phone's answers, at the start or mid-pairing:
/// none set up in this version, or none reached. Said plainly.
fn no_relay(error: ClientError) -> ClientError {
    match error {
        ClientError::Engine(wire) if wire.code == ErrorCode::ServiceUnreachable => {
            ClientError::Engine(WireError::new(wire.code, NO_PHONE_WALLET))
        }
        error => error,
    }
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

    fn known(&self) -> bool {
        self.offers.known.load(Ordering::Relaxed)
    }

    fn offers_wallet(&self) -> bool {
        self.available() && self.offers.pairing.load(Ordering::Relaxed)
    }

    /// What the engine at `CAPSULE_REF` serves: adding an email, and
    /// changing or removing a wallet account's; none of the rest. Most can't be asked about without doing it, so turn each
    /// on here with the pin that brings it.
    fn serves(&self) -> Serves {
        Serves {
            add_email: true,
            change_email: true,
            remove_email: true,
            ..Serves::default()
        }
    }

    fn only_this_device(&self) -> Answer<bool> {
        let client = self.client.clone();
        Box::pin(async move {
            connected(&client).await;
            match client.models().remote().await {
                Ok(remote) => Ok(!remote),
                // It has no such setting to turn off. One started that way
                // refuses to sign in, and says why.
                Err(ClientError::Engine(wire)) if wire.code == ErrorCode::UnknownMethod => {
                    Ok(false)
                }
                Err(error) => Err(said(error)),
            }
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
            match knows(&read) {
                Some(true) => this.learn(&calls).await,
                Some(false) => {
                    this.offers.accounts.store(false, Ordering::Relaxed);
                    this.offers.known.store(true, Ordering::Relaxed);
                    return Err(NOT_YET.to_owned());
                }
                None => {}
            }
            if knows(&read).is_some() {
                this.offers.known.store(true, Ordering::Relaxed);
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

    fn email_begin(&self, email: String) -> Answer<()> {
        self.ask(move |this, calls| async move {
            let challenge = calls.email_begin(&email).await?.challenge;
            this.keep_sent(email, challenge, None).await;
            Ok(())
        })
    }

    fn code_to_show(&self, email: &str) -> Option<String> {
        let sent = self.sent.lock().unwrap();
        let sent = sent.as_ref()?;
        match &sent.also {
            Some((other, code)) if other == email => Some(code.clone()),
            _ => sent.shown.clone().filter(|_| sent.email == email),
        }
    }

    fn email_verify(&self, email: String, code: String) -> Answer<EmailSignedIn> {
        let Some(challenge) = self.challenge_for(&email) else {
            return Box::pin(async { Err(NO_CODE.to_owned()) });
        };
        self.ask(move |this, _| async move {
            let calls = this.client.with_call_timeout(Some(SIGN_IN_STEP)).account();
            let checked = calls
                .email_verify(&challenge, OneTimeCode::new(code))
                .await?;
            let done = match checked.outcome {
                // Where the engine makes them, a new account is a built-in
                // wallet, the email its way back.
                EmailOutcome::New if this.offers.wallets.load(Ordering::Relaxed) => {
                    let email_challenge = Some(checked.challenge);
                    let create = WalletCreate {
                        email_challenge,
                        ..WalletCreate::default()
                    };
                    calls.wallet_create(create).await?;
                    EmailSignedIn::NewAccount
                }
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

    fn email_add_begin(&self, email: String) -> Answer<()> {
        self.ask(move |this, calls| async move {
            let challenge = calls.email_add_begin(&email).await?.challenge;
            this.keep_sent(email, challenge, None).await;
            Ok(())
        })
    }

    fn email_add_finish(&self, email: String, code: String) -> Answer<()> {
        let Some(challenge) = self.challenge_for(&email) else {
            return Box::pin(async { Err(NO_CODE.to_owned()) });
        };
        self.ask(move |this, calls| async move {
            calls
                .email_add_finish(&challenge, OneTimeCode::new(code))
                .await?;
            *this.sent.lock().unwrap() = None;
            Ok(())
        })
    }

    fn email_change_begin(&self, email: String) -> Answer<()> {
        self.ask(move |this, calls| async move {
            let challenge = calls.email_change_begin(&email).await?.challenge;
            // The code to the address the account has, where it is shown.
            let current = match cfg!(feature = "test-sign-in") {
                true => calls.methods().await.ok().and_then(|methods| methods.email),
                false => None,
            };
            this.keep_sent(email, challenge, current).await;
            Ok(())
        })
    }

    fn email_change_finish(&self, email: String, code: String, old_code: String) -> Answer<()> {
        let Some(challenge) = self.challenge_for(&email) else {
            return Box::pin(async { Err(NO_CODE.to_owned()) });
        };
        self.ask(move |this, calls| async move {
            let finish = EmailChangeFinish {
                challenge,
                code: OneTimeCode::new(code),
                old_code: OneTimeCode::new(old_code),
            };
            calls.email_change_finish(finish).await?;
            *this.sent.lock().unwrap() = None;
            Ok(())
        })
    }

    fn wallet_begin(&self, purpose: PairFor) -> Answer<Pairing> {
        self.ask(move |_, calls| async move {
            let purpose = match purpose {
                PairFor::NewAccount => PairingPurpose::SignUp,
                PairFor::Join => PairingPurpose::Join,
            };
            let pairing = calls.wallet_pair_begin(purpose).await.map_err(no_relay)?;
            Ok(Pairing {
                id: pairing.session,
                uri: pairing.uri,
                computer_name: pairing.computer_name,
                fingerprint: pairing.fingerprint,
            })
        })
    }

    fn wallet_status(&self, id: String, after: Option<u32>) -> Answer<PairingStep> {
        self.ask(move |_, calls| async move {
            let now = calls
                .wallet_pair_status(&id, after)
                .await
                .map_err(no_relay)?;
            let status = match now.state {
                PairingState::Connected {
                    wallet,
                    wallet_name,
                } => WalletStatus::Connected {
                    wallet,
                    name: wallet_name,
                },
                PairingState::Signing => WalletStatus::Signing,
                PairingState::Done { account, .. } => WalletStatus::Done(account.address),
                PairingState::Declined => WalletStatus::Declined,
                PairingState::Expired => WalletStatus::NoAnswer,
                PairingState::Refused { why } => WalletStatus::Refused(why),
                // Waiting, and what a newer engine says: keep following.
                _ => WalletStatus::Waiting,
            };
            Ok(PairingStep {
                step: now.step,
                status,
            })
        })
    }

    fn wallet_cancel(&self, id: String) -> Answer<()> {
        self.ask(move |_, calls| async move { calls.wallet_pair_cancel(&id).await })
    }

    fn sign_out(&self, delete_data: bool) -> Answer<()> {
        self.ask(move |_, calls| async move {
            let refused = match calls.sign_out(!delete_data).await {
                Err(ClientError::Engine(wire)) if wire.code == ErrorCode::AccountRefused => wire,
                done => return done.map(drop),
            };
            // An email account's only computer may be refused by an older
            // engine, which wants a recovery kit that the window no longer
            // has. Deleting the data is refused for reasons of its own.
            let only = !delete_data
                && matches!(read(&calls).await, Ok(Some(account)) if account.computers.is_some_and(|n| n <= 1));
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
