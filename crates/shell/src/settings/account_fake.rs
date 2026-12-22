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
//! wallet answers with the statuses it was given, then is done.

use std::collections::VecDeque;
use std::sync::Mutex;

use super::account_port::{
    AccountComputer, AccountInfo, AccountKind, AccountPort, ChainStatus, EmailSignedIn,
    WalletStatus,
};
use super::engine::Answer;

/// The test account's address and wallet: made up, never a real one.
pub const TEST_ADDRESS: &str = "test-account-0001";
pub const TEST_WALLET: &str = "test-wallet-0001";

#[derive(Default)]
pub struct Scripted {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    account: Option<AccountInfo>,
    wallet: VecDeque<WalletStatus>,
    calls: Vec<String>,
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

    /// The wallet answers with `statuses`, one a call, then is done.
    pub fn wallet_answers(self, statuses: Vec<WalletStatus>) -> Self {
        self.state.lock().unwrap().wallet = statuses.into();
        self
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
            Ok(())
        })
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
