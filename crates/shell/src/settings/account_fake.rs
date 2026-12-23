// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A scripted stand-in for the account calls the engine does not have
//! yet, so every sign-in dialog can be opened and walked through in tests
//! and in a debug build. Only made-up test data: no real account, kit or
//! identity. Not compiled into a release build.
//!
//! Its script: any email signs in with any code but `000000` (wrong) and
//! `111111` (expired); an address with `offline` in it cannot reach the
//! service, and one that starts with `joined` already has an account. A
//! wallet answers with the statuses it was given, then is done. The web page
//! signs in, or adds a passkey, at once, unless it was told to wait for
//! `web_answers` or `passkey_answers`.

use std::collections::VecDeque;
use std::sync::Mutex;

use futures::channel::oneshot;

use super::account_port::{
    AccountComputer, AccountInfo, AccountKind, AccountPort, ChainStatus, EmailSignedIn, Passkey,
    SignInWith, WalletStatus, WebPage,
};
use super::engine::Answer;

/// The test account's address and wallet: made up, never a real one.
pub const TEST_ADDRESS: &str = "test-account-0001";
pub const TEST_WALLET: &str = "test-wallet-0001";
/// The page signing in opens, followed by the attempt's id.
pub const TEST_PAGE: &str = "https://sign-in.invalid/";

#[derive(Default)]
pub struct Scripted {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    account: Option<AccountInfo>,
    wallet: VecDeque<WalletStatus>,
    calls: Vec<String>,
    /// The web attempts so far; whether they wait to be answered; the page
    /// they open instead of `TEST_PAGE`; and each still open, with how the
    /// person chose to sign in.
    web_attempts: usize,
    web_waits: bool,
    web_page: Option<String>,
    web_open: Vec<WebAttempt>,
    passkeys: Vec<Passkey>,
    /// The passkey pages still open, and who waits for each one's end.
    passkey_open: Vec<(String, Option<PasskeyEnd>)>,
    /// Whether `web_cancel` comes too late to stop anything.
    cancels_late: bool,
}

type PasskeyEnd = oneshot::Sender<Result<Passkey, String>>;

struct WebAttempt {
    id: String,
    with: SignInWith,
    done: Option<oneshot::Sender<Result<AccountInfo, String>>>,
}

impl Scripted {
    /// Signed in to an email account on this computer alone.
    pub fn signed_in() -> Self {
        Self::signed_in_with(AccountKind::Device, ChainStatus::NotOnChainYet)
    }

    /// Signed in to an account of `kind`, standing at `chain`.
    pub fn signed_in_with(kind: AccountKind, chain: ChainStatus) -> Self {
        let scripted = Self::default();
        let mut account = account(kind);
        account.chain = chain;
        scripted.state.lock().unwrap().account = Some(account);
        scripted
    }

    /// The account has a passkey already.
    pub fn with_passkey(self) -> Self {
        self.state.lock().unwrap().add_passkey();
        self
    }

    /// The wallet answers with `statuses`, one a call, then is done.
    pub fn wallet_answers(self, statuses: Vec<WalletStatus>) -> Self {
        self.state.lock().unwrap().wallet = statuses.into();
        self
    }

    /// The web page stays open until `web_answers`.
    pub fn web_waits(self) -> Self {
        self.state.lock().unwrap().web_waits = true;
        self
    }

    /// Signing in opens `url` instead of the test page.
    pub fn web_opens(self, url: &str) -> Self {
        self.state.lock().unwrap().web_page = Some(url.into());
        self
    }

    /// The person is done on the latest page still open: signed in, or not
    /// and why. Whether one was being waited for.
    pub fn web_answers(&self, refused: Option<&str>) -> bool {
        let mut state = self.state.lock().unwrap();
        let Some(mut open) = state.web_open.pop() else {
            return false;
        };
        let answer = match refused {
            Some(said) => Err(said.to_string()),
            None => Ok(state.sign_in(open.with)),
        };
        open.done
            .take()
            .is_some_and(|done| done.send(answer).is_ok())
    }

    /// Giving up a page comes too late: what was done there still counts.
    pub fn cancels_late(self) -> Self {
        self.state.lock().unwrap().cancels_late = true;
        self
    }

    /// The person is done on the first passkey page still open: added, or
    /// not and why. Whether it was being waited for.
    pub fn passkey_answers(&self, refused: Option<&str>) -> bool {
        let mut state = self.state.lock().unwrap();
        if state.passkey_open.is_empty() {
            return false;
        }
        let (_, Some(done)) = state.passkey_open.remove(0) else {
            return false;
        };
        let answer = match refused {
            Some(said) => Err(said.to_string()),
            None => Ok(state.add_passkey()),
        };
        done.send(answer).is_ok()
    }

    /// The calls made so far, by name.
    pub fn calls(&self) -> Vec<String> {
        self.state.lock().unwrap().calls.clone()
    }

    fn answer<T: Send + 'static>(
        &self,
        call: &str,
        act: impl FnOnce(&mut State) -> Result<T, String>,
    ) -> Answer<T> {
        let mut state = self.state.lock().unwrap();
        state.calls.push(call.to_string());
        let answer = act(&mut state);
        Box::pin(async move { answer })
    }
}

impl State {
    fn add_passkey(&mut self) -> Passkey {
        let n = self.passkeys.len() + 1;
        let passkey = Passkey {
            id: format!("test-passkey-{n}"),
            name: format!("Test passkey {n}"),
            added_at: 1_796_256_000,
        };
        self.passkeys.push(passkey.clone());
        passkey
    }

    fn open_page(&mut self) -> WebPage {
        self.web_attempts += 1;
        let id = format!("attempt-{}", self.web_attempts);
        let url = match &self.web_page {
            Some(url) => url.clone(),
            None => format!("{TEST_PAGE}{id}"),
        };
        WebPage { id, url }
    }

    fn sign_in(&mut self, with: SignInWith) -> AccountInfo {
        let account = account(match with {
            SignInWith::Wallet => AccountKind::Wallet,
            SignInWith::Email => AccountKind::Device,
        });
        self.account = Some(account.clone());
        account
    }
}

fn account(kind: AccountKind) -> AccountInfo {
    AccountInfo {
        address: match kind {
            AccountKind::Device => TEST_ADDRESS.into(),
            AccountKind::Wallet => TEST_WALLET.into(),
        },
        kind,
        created_at: 1_796_256_000,
        chain: ChainStatus::NotOnChainYet,
        email: (kind == AccountKind::Device).then(|| "person@example.com".into()),
        wallet: (kind == AccountKind::Wallet).then(|| TEST_WALLET.into()),
        computers: 1,
    }
}

impl AccountPort for Scripted {
    fn available(&self) -> bool {
        true
    }

    fn get(&self) -> Answer<Option<AccountInfo>> {
        self.answer("get", |state| Ok(state.account.clone()))
    }

    fn devices(&self) -> Answer<Vec<AccountComputer>> {
        self.answer("devices", |state| {
            let Some(account) = &state.account else {
                return Ok(Vec::new());
            };
            Ok((0..account.computers.max(1))
                .map(|n| AccountComputer {
                    id: format!("test-computer-{n}"),
                    name: format!("Test computer {}", n + 1),
                    kind: "Laptop".into(),
                    added_at: Some(1_796_256_000),
                    fingerprint: Some(format!("TEST-{n:04}")),
                    this: n == 0,
                    waiting: false,
                })
                .collect())
        })
    }

    fn remove_device(&self, id: String) -> Answer<()> {
        self.answer(&format!("remove_device {id}"), |state| {
            if let Some(account) = &mut state.account {
                account.computers = account.computers.saturating_sub(1).max(1);
            }
            Ok(())
        })
    }

    fn web_sign_in_begin(&self, with: SignInWith) -> Answer<WebPage> {
        self.answer(&format!("web_begin {with:?}"), |state| {
            let page = state.open_page();
            state.web_open.push(WebAttempt {
                id: page.id.clone(),
                with,
                done: None,
            });
            Ok(page)
        })
    }

    fn passkeys(&self) -> Answer<Vec<Passkey>> {
        self.answer("passkeys", |state| Ok(state.passkeys.clone()))
    }

    fn passkey_begin(&self) -> Answer<WebPage> {
        self.answer("passkey_begin", |state| {
            if state.account.is_none() {
                return Err("Sign in before adding a passkey.".into());
            }
            let page = state.open_page();
            state.passkey_open.push((page.id.clone(), None));
            Ok(page)
        })
    }

    fn passkey_finish(&self, id: String) -> Answer<Passkey> {
        let mut state = self.state.lock().unwrap();
        state.calls.push(format!("passkey_finish {id}"));
        let Some(at) = state.passkey_open.iter().position(|open| open.0 == id) else {
            return Box::pin(async { Err("That page is no longer open.".into()) });
        };
        if !state.web_waits {
            state.passkey_open.remove(at);
            let passkey = state.add_passkey();
            return Box::pin(async move { Ok(passkey) });
        }
        let (done, wait) = oneshot::channel();
        state.passkey_open[at].1 = Some(done);
        Box::pin(async move {
            wait.await
                .unwrap_or_else(|_| Err("Adding a passkey was cancelled.".into()))
        })
    }

    fn passkey_remove(&self, id: String) -> Answer<()> {
        self.answer(&format!("passkey_remove {id}"), |state| {
            state.passkeys.retain(|passkey| passkey.id != id);
            Ok(())
        })
    }

    fn web_sign_in_finish(&self, id: String) -> Answer<AccountInfo> {
        let mut state = self.state.lock().unwrap();
        state.calls.push(format!("web_finish {id}"));
        let Some(at) = state.web_open.iter().position(|open| open.id == id) else {
            return Box::pin(async { Err("That sign-in is no longer open.".into()) });
        };
        if !state.web_waits {
            let with = state.web_open.remove(at).with;
            let account = state.sign_in(with);
            return Box::pin(async move { Ok(account) });
        }
        let (done, wait) = oneshot::channel();
        state.web_open[at].done = Some(done);
        Box::pin(async move {
            wait.await
                .unwrap_or_else(|_| Err("That sign-in was cancelled.".into()))
        })
    }

    fn web_cancel(&self, id: String) -> Answer<()> {
        self.answer(&format!("web_cancel {id}"), |state| {
            if !state.cancels_late {
                state.web_open.retain(|open| open.id != id);
                state.passkey_open.retain(|open| open.0 != id);
            }
            Ok(())
        })
    }

    fn email_begin(&self, email: String) -> Answer<()> {
        self.answer("email_begin", move |_| {
            if email.contains("offline") {
                Err("The sign-in service can't be reached.".into())
            } else {
                Ok(())
            }
        })
    }

    fn email_verify(&self, email: String, code: String) -> Answer<EmailSignedIn> {
        self.answer("email_verify", move |state| match code.as_str() {
            "000000" => Err("That code is not right.".into()),
            "111111" => Err("That code has expired.".into()),
            _ => {
                let mut account = account(AccountKind::Device);
                account.email = Some(email.clone());
                let joined = email.starts_with("joined");
                if joined {
                    account.computers = 2;
                }
                state.account = Some(account);
                Ok(if joined {
                    EmailSignedIn::Joined
                } else {
                    EmailSignedIn::NewAccount
                })
            }
        })
    }

    fn email_remove(&self) -> Answer<()> {
        self.answer("email_remove", |state| {
            if let Some(account) = &mut state.account {
                account.email = None;
            }
            Ok(())
        })
    }

    fn wallet_begin(&self) -> Answer<String> {
        self.answer("wallet_begin", |_| Ok("test-wallet-pairing".into()))
    }

    fn wallet_status(&self) -> Answer<WalletStatus> {
        self.answer("wallet_status", |state| {
            let next = state
                .wallet
                .pop_front()
                .unwrap_or_else(|| WalletStatus::Done(TEST_WALLET.into()));
            if matches!(next, WalletStatus::Done(_)) {
                state.account = Some(account(AccountKind::Wallet));
            }
            Ok(next)
        })
    }

    fn wallet_unlink(&self) -> Answer<()> {
        self.answer("wallet_unlink", |state| {
            if let Some(account) = &mut state.account {
                account.wallet = None;
            }
            Ok(())
        })
    }

    fn sign_out(&self, delete_data: bool) -> Answer<()> {
        self.answer(&format!("sign_out delete={delete_data}"), |state| {
            state.account = None;
            state.passkeys.clear();
            Ok(())
        })
    }

    fn close(&self, delete_data: bool) -> Answer<()> {
        self.answer(&format!("close delete={delete_data}"), |state| {
            state.account = None;
            state.passkeys.clear();
            Ok(())
        })
    }

    fn export(&self) -> Answer<String> {
        self.answer("export", |state| match &state.account {
            Some(account) => Ok(format!("{{\"address\":\"{}\"}}\n", account.address)),
            None => Err("Not signed in.".into()),
        })
    }
}
