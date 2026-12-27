// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A scripted stand-in for the engine's account calls, so every sign-in
//! dialog can be opened and walked through in tests and in a debug build.
//! Only made-up test data: no real account, kit or identity. Not compiled
//! into a release build.
//!
//! Its script: any email signs in with any code but `000000` (wrong) and
//! `111111` (expired); an address with `offline` in it cannot reach the
//! service, and one that starts with `joined` already has an account. A
//! wallet answers with the statuses it was given, then is done. The web page
//! signs in at once, unless it was told to wait for `web_answers`.

use std::collections::VecDeque;
use std::sync::Mutex;

use futures::channel::oneshot;

use super::account_port::{
    AccountComputer, AccountInfo, AccountKind, AccountPort, ChainStatus, EmailSignedIn, Serves,
    SignInWith, WalletStatus, WebPage,
};
use super::engine::Answer;

/// The test account's address and wallet: made up, never a real one. The
/// address is as long as a real one.
pub const TEST_ADDRESS: &str =
    "test-account-0001-made-up-and-as-long-as-a-real-one-is-long-address";
pub const TEST_WALLET: &str = "test-wallet-0001";
/// The code every page shows.
pub const TEST_CODE: &str = "TEST-CODE";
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
    wallet_attempts: usize,
    calls: Vec<String>,
    /// "Only this device" is on; and whether turning it off is refused.
    only_here: bool,
    only_here_stays: bool,
    /// Reading it is never answered.
    only_here_silent: bool,
    /// Turning it off is done and never answered.
    only_here_lost: bool,
    /// Only an email signs in.
    no_wallet: bool,
    /// Signing in and out is all that is served.
    signing_only: bool,
    /// The account can't be read.
    unreadable: bool,
    /// A right code signs in to nothing.
    unfinished: bool,
    /// A new account by email is a built-in wallet.
    built_in: bool,
    /// The engine hasn't answered yet, so what it serves isn't known.
    silent: bool,
    /// Who waits for the email calls' answers, while those are held.
    email_held: Option<Vec<oneshot::Sender<()>>>,
    /// The web attempts so far; whether they wait to be answered; the page
    /// they open instead of `TEST_PAGE`; and each still open, with how the
    /// person chose to sign in.
    web_attempts: usize,
    web_waits: bool,
    web_page: Option<String>,
    web_open: Vec<WebAttempt>,
}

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

    /// Signed in, on an engine that doesn't list an account's computers.
    pub fn unlisted(self) -> Self {
        if let Some(account) = &mut self.state.lock().unwrap().account {
            account.computers = None;
        }
        self
    }

    /// The wallet answers with `statuses`, one a call, then is done.
    pub fn wallet_answers(self, statuses: Vec<WalletStatus>) -> Self {
        self.state.lock().unwrap().wallet = statuses.into();
        self
    }

    /// Only an email signs in: no wallet is offered.
    pub fn without_wallet(self) -> Self {
        self.state.lock().unwrap().no_wallet = true;
        self
    }

    /// Signing in and out is all that is served, as by an engine from
    /// before the account's other calls.
    pub fn signing_only(self) -> Self {
        self.state.lock().unwrap().signing_only = true;
        self
    }

    /// "Only this device" is on: nothing is sent out until it is off.
    pub fn only_here(self) -> Self {
        self.now_only_here();
        self
    }

    /// The same from now on.
    pub fn now_only_here(&self) {
        self.state.lock().unwrap().only_here = true;
    }

    /// Reading "Only this device" is never answered.
    pub fn only_here_silent(self) -> Self {
        self.state.lock().unwrap().only_here_silent = true;
        self
    }

    /// Turning it off is done, and its answer is lost.
    pub fn only_here_lost(self) -> Self {
        self.state.lock().unwrap().only_here_lost = true;
        self
    }

    /// Whether turning "Only this device" off is refused.
    pub fn only_here_stays(&self, stays: bool) {
        self.state.lock().unwrap().only_here_stays = stays;
    }

    /// Whether "Only this device" is on now.
    pub fn is_only_here(&self) -> bool {
        self.state.lock().unwrap().only_here
    }

    /// Reading the account fails, or works again.
    pub fn unreadable(&self, unreadable: bool) {
        self.state.lock().unwrap().unreadable = unreadable;
    }

    /// The engine hasn't answered yet, until `engine_answers`.
    pub fn engine_silent(self) -> Self {
        self.state.lock().unwrap().silent = true;
        self
    }

    /// The engine answers: signing in is known to be served.
    pub fn engine_answers(&self) {
        self.state.lock().unwrap().silent = false;
    }

    /// A new account by email is a built-in wallet, as where the engine
    /// makes them.
    pub fn built_in(self) -> Self {
        self.state.lock().unwrap().built_in = true;
        self
    }

    /// A right code is taken, and signs in to no account.
    pub fn unfinished(self) -> Self {
        self.state.lock().unwrap().unfinished = true;
        self
    }

    /// The email calls answer only at `email_answers`. What they do is done
    /// at once, as at an engine whose answer is on its way.
    pub fn email_waits(self) -> Self {
        self.hold_email();
        self
    }

    /// The same from now on.
    pub fn hold_email(&self) {
        self.state.lock().unwrap().email_held = Some(Vec::new());
    }

    /// Let the held answers go, and any later one.
    pub fn email_answers(&self) {
        // Dropping what is waited for ends the wait.
        self.state.lock().unwrap().email_held = None;
    }

    fn when_let_go<T: Send + 'static>(&self, answer: Answer<T>) -> Answer<T> {
        let mut state = self.state.lock().unwrap();
        let Some(held) = &mut state.email_held else {
            return answer;
        };
        let (done, wait) = oneshot::channel();
        held.push(done);
        Box::pin(async move {
            let _ = wait.await;
            answer.await
        })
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
            AccountKind::Device | AccountKind::BuiltIn => TEST_ADDRESS.into(),
            AccountKind::Wallet => TEST_WALLET.into(),
        },
        kind,
        created_at: 1_796_256_000,
        chain: ChainStatus::NotOnChainYet,
        email: (kind != AccountKind::Wallet).then(|| "person@example.com".into()),
        wallet: (kind == AccountKind::Wallet).then(|| TEST_WALLET.into()),
        computers: Some(1),
    }
}

impl AccountPort for Scripted {
    fn available(&self) -> bool {
        !self.state.lock().unwrap().silent
    }

    fn known(&self) -> bool {
        !self.state.lock().unwrap().silent
    }

    fn offers_wallet(&self) -> bool {
        !self.state.lock().unwrap().no_wallet
    }

    fn only_this_device(&self) -> Answer<bool> {
        let state = self.state.lock().unwrap();
        if state.only_here_silent {
            return Box::pin(std::future::pending());
        }
        let on = state.only_here;
        Box::pin(async move { Ok(on) })
    }

    fn leave_only_this_device(&self) -> Answer<()> {
        let done = self.answer("leave_only_this_device", |state| {
            if state.only_here_stays {
                return Err("The setting could not be changed.".into());
            }
            state.only_here = false;
            Ok(())
        });
        match self.state.lock().unwrap().only_here_lost {
            true => Box::pin(std::future::pending()),
            false => done,
        }
    }

    fn get(&self) -> Answer<Option<AccountInfo>> {
        self.answer("get", |state| match state.unreadable {
            true => Err("The engine did not answer.".into()),
            false => Ok(state.account.clone()),
        })
    }

    fn devices(&self) -> Answer<Vec<AccountComputer>> {
        self.answer("devices", |state| {
            let Some(account) = &state.account else {
                return Ok(Vec::new());
            };
            let Some(computers) = account.computers else {
                return Err(super::account_port::NOT_YET.into());
            };
            Ok((0..computers.max(1))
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
                account.computers = account.computers.map(|n| n.saturating_sub(1).max(1));
            }
            Ok(())
        })
    }

    fn web_sign_in_begin(&self, with: SignInWith) -> Answer<WebPage> {
        self.answer(&format!("web_begin {with:?}"), |state| {
            state.web_attempts += 1;
            let id = format!("attempt-{}", state.web_attempts);
            state.web_open.push(WebAttempt {
                id: id.clone(),
                with,
                done: None,
            });
            let url = match &state.web_page {
                Some(url) => url.clone(),
                None => format!("{TEST_PAGE}{id}"),
            };
            Ok(WebPage {
                id,
                url,
                code: Some(TEST_CODE.into()),
            })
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
            state.web_open.retain(|open| open.id != id);
            Ok(())
        })
    }

    fn email_begin(&self, email: String) -> Answer<()> {
        let answer = self.answer("email_begin", move |_| {
            if email.contains("offline") {
                Err("The sign-in service can't be reached.".into())
            } else {
                Ok(())
            }
        });
        self.when_let_go(answer)
    }

    fn email_add_begin(&self, email: String) -> Answer<()> {
        let answer = self.answer("email_add_begin", move |_| {
            if email.contains("offline") {
                Err("The sign-in service can't be reached.".into())
            } else {
                Ok(())
            }
        });
        self.when_let_go(answer)
    }

    fn email_add_finish(&self, email: String, code: String) -> Answer<()> {
        self.answer("email_add_finish", move |state| match code.as_str() {
            "000000" => Err("That code is not right.".into()),
            _ => {
                if let Some(account) = &mut state.account {
                    account.email = Some(email.clone());
                }
                Ok(())
            }
        })
    }

    fn email_verify(&self, email: String, code: String) -> Answer<EmailSignedIn> {
        let answer = self.answer("email_verify", move |state| match code.as_str() {
            "000000" => Err("That code is not right.".into()),
            "111111" => Err("That code has expired.".into()),
            _ => {
                let kind = match state.built_in {
                    true => AccountKind::BuiltIn,
                    false => AccountKind::Device,
                };
                let mut account = account(kind);
                account.email = Some(email.clone());
                let joined = email.starts_with("joined");
                if joined {
                    account.computers = Some(2);
                }
                state.account = (!state.unfinished).then_some(account);
                Ok(if joined {
                    EmailSignedIn::Joined
                } else {
                    EmailSignedIn::NewAccount
                })
            }
        });
        self.when_let_go(answer)
    }

    fn email_remove(&self) -> Answer<()> {
        self.answer("email_remove", |state| {
            if let Some(account) = &mut state.account {
                account.email = None;
            }
            Ok(())
        })
    }

    fn wallet_begin(&self) -> Answer<WebPage> {
        let answer = self.answer("wallet_begin", |state| {
            state.wallet_attempts += 1;
            let id = format!("wallet-{}", state.wallet_attempts);
            let url = state.web_page.clone();
            Ok(WebPage {
                url: url.unwrap_or_else(|| format!("{TEST_PAGE}{id}")),
                id,
                code: Some(TEST_CODE.into()),
            })
        });
        self.when_let_go(answer)
    }

    fn wallet_cancel(&self, id: String) -> Answer<()> {
        self.answer(&format!("wallet_cancel {id}"), |_| Ok(()))
    }

    fn wallet_status(&self, id: String) -> Answer<WalletStatus> {
        self.answer(&format!("wallet_status {id}"), |state| {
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
            Ok(())
        })
    }

    fn serves(&self) -> Serves {
        match self.state.lock().unwrap().signing_only {
            true => Serves::default(),
            false => Serves::ALL,
        }
    }

    fn close(&self, delete_data: bool) -> Answer<()> {
        self.answer(&format!("close delete={delete_data}"), |state| {
            state.account = None;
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
