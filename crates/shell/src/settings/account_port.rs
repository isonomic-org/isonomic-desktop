// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What Account's sign-in dialogs need and the engine does not offer yet.
//! This is the window's own seam, not an engine interface: the engine has
//! the identity calls and nothing for accounts, and no call is made up
//! here. Every real build answers through `Unavailable`, so the sign-in
//! buttons are drawn disabled with a note. When the engine gains the
//! calls, an implementation over its client replaces `Unavailable` and
//! the names marked provisional below take the engine's names; the
//! dialogs do not change.
//!
//! A scripted stand-in (`account_fake`) answers in tests, and in a debug
//! build started with `ISONOMIC_SETTINGS_FAKE_ACCOUNT` set. A release
//! build does not contain it.

use std::sync::Arc;

use super::engine::Answer;

/// What a call this build cannot make says, in plain words.
pub const NOT_YET: &str = "Not available yet: this needs an engine update.";

/// Under the sign-in buttons while they cannot be used.
pub const NO_SIGN_IN: &str = "Sign-in is not available in this build yet.";

/// Where an account stands on the chain. Before the network is live it is
/// always `NotOnChainYet`, an ordinary state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainStatus {
    NotOnChainYet,
    OnChain,
    Checking,
    ForkFound,
}

impl ChainStatus {
    /// The words on the badge.
    pub fn words(self) -> &'static str {
        match self {
            Self::NotOnChainYet => "Not on the chain yet",
            Self::OnChain => "On the chain",
            Self::Checking => "Checking",
            Self::ForkFound => "Fork found",
        }
    }

    /// What a hover over the badge explains.
    pub fn explained(self) -> &'static str {
        match self {
            Self::NotOnChainYet => {
                "The network is not live yet. Your account works on your computers."
            }
            Self::OnChain => "Your account's address and keys are recorded on the chain.",
            Self::Checking => "Asking the chain where your account stands.",
            Self::ForkFound => "Two different changes to your account were found on the chain.",
        }
    }
}

/// How the account was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountKind {
    /// From a computer's own identity, with an email sign-in.
    Device,
    /// At a wallet's own address.
    Wallet,
}

/// The account this computer is signed in to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountInfo {
    pub address: String,
    pub kind: AccountKind,
    pub created_at: u64,
    pub chain: ChainStatus,
    pub email: Option<String>,
    pub wallet: Option<String>,
    /// How many computers the account has.
    pub computers: usize,
}

/// A computer in the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountComputer {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub added_at: Option<u64>,
    pub fingerprint: Option<String>,
    pub this: bool,
    /// A change to it is waiting to reach the chain.
    pub waiting: bool,
}

/// What a right email code did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailSignedIn {
    /// A new account, made from this computer's identity.
    NewAccount,
    /// The email already had an account; this computer joined it.
    Joined,
}

/// Where connecting a wallet stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WalletStatus {
    /// Waiting for the wallet to answer.
    Waiting,
    /// The person declined in the wallet.
    Declined,
    /// The wallet did not answer in time.
    NoAnswer,
    /// The address is proved, and could not become the account.
    Refused,
    /// The account is the wallet's address.
    Done(String),
}

/// How a person signs in on our web page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInWith {
    Wallet,
    Email,
}

/// A page of ours to open in the browser, and what the engine calls the
/// attempt it is for. The page returns nothing to the window: the engine
/// knows when the person is done there.
#[derive(Clone, PartialEq, Eq)]
pub struct WebPage {
    pub id: String,
    pub url: String,
}

/// The address names the attempt, so it is never printed.
impl std::fmt::Debug for WebPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WebPage(..)")
    }
}

impl WebPage {
    /// Only a secure web address is opened: never a file, a script or
    /// another app's link.
    pub fn is_secure(&self) -> bool {
        self.url
            .strip_prefix("https://")
            .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
            && !self
                .url
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
    }
}

/// What is said when the page to open is not one of ours to open.
pub const BAD_PAGE: &str = "That page has an address Isonomic won\u{2019}t open. Try again later.";

/// A passkey of the account. It is one more way in to an account that is
/// already there, and never makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passkey {
    pub id: String,
    /// What it is called: the computer or the password manager it is on.
    pub name: String,
    pub added_at: u64,
}

/// What Account's dialogs ask for. Every method answers "not available
/// yet" unless an implementation says otherwise.
pub trait AccountPort: Send + Sync {
    /// Whether signing in can be offered at all.
    fn available(&self) -> bool {
        false
    }

    /// The account this computer is in; `None` when it is in none.
    fn get(&self) -> Answer<Option<AccountInfo>> {
        not_yet()
    }

    /// The computers in the account.
    fn devices(&self) -> Answer<Vec<AccountComputer>> {
        not_yet()
    }

    /// Start adding this computer from another one: the code to type.
    fn add_device_begin(&self) -> Answer<String> {
        not_yet()
    }

    fn add_device_finish(&self, code: String) -> Answer<()> {
        let _ = code;
        not_yet()
    }

    fn remove_device(&self, id: String) -> Answer<()> {
        let _ = id;
        not_yet()
    }

    // Provisional names, to be replaced by the engine's names.

    /// Start signing in on our web page: the page to open.
    fn web_sign_in_begin(&self, with: SignInWith) -> Answer<WebPage> {
        let _ = with;
        not_yet()
    }

    /// Wait until the person is done on the page of attempt `id`, however
    /// long that takes: the account this computer is then signed in to, or
    /// why it is not.
    fn web_sign_in_finish(&self, id: String) -> Answer<AccountInfo> {
        let _ = id;
        not_yet()
    }

    /// The passkeys of the account this computer is in.
    fn passkeys(&self) -> Answer<Vec<Passkey>> {
        not_yet()
    }

    /// Start adding a passkey on our web page: the page to open. Refused
    /// while this computer is in no account.
    fn passkey_begin(&self) -> Answer<WebPage> {
        not_yet()
    }

    /// Wait until the person is done on the page of attempt `id`, however
    /// long that takes: the passkey, or why there is none.
    fn passkey_finish(&self, id: String) -> Answer<Passkey> {
        let _ = id;
        not_yet()
    }

    fn passkey_remove(&self, id: String) -> Answer<()> {
        let _ = id;
        not_yet()
    }

    /// Forget attempt `id`, of signing in or of adding a passkey:
    /// finishing it in the browser later does nothing.
    fn web_cancel(&self, id: String) -> Answer<()> {
        let _ = id;
        not_yet()
    }

    /// Send a one-time code to `email`.
    fn email_begin(&self, email: String) -> Answer<()> {
        let _ = email;
        not_yet()
    }

    /// Check the code sent to `email`.
    fn email_verify(&self, email: String, code: String) -> Answer<EmailSignedIn> {
        let _ = (email, code);
        not_yet()
    }

    fn email_change(&self, email: String) -> Answer<()> {
        let _ = email;
        not_yet()
    }

    fn email_remove(&self) -> Answer<()> {
        not_yet()
    }

    /// Start connecting a wallet: what the wallet scans or opens.
    fn wallet_begin(&self) -> Answer<String> {
        not_yet()
    }

    fn wallet_status(&self) -> Answer<WalletStatus> {
        not_yet()
    }

    fn wallet_link(&self) -> Answer<()> {
        not_yet()
    }

    fn wallet_unlink(&self) -> Answer<()> {
        not_yet()
    }

    /// This computer leaves the account; `delete_data` also deletes
    /// Isonomic's data on it.
    fn sign_out(&self, delete_data: bool) -> Answer<()> {
        let _ = delete_data;
        not_yet()
    }

    /// Close the account for good.
    fn close(&self, delete_data: bool) -> Answer<()> {
        let _ = delete_data;
        not_yet()
    }

    /// The account record, its key history and its sign-in methods as one
    /// file's text. No chats or files.
    fn export(&self) -> Answer<String> {
        not_yet()
    }
}

fn not_yet<T: Send + 'static>() -> Answer<T> {
    Box::pin(async { Err(NOT_YET.to_string()) })
}

/// Every real build: nothing about accounts can be asked yet.
pub struct Unavailable;

impl AccountPort for Unavailable {}

/// The port this build answers with: the scripted stand-in in a debug
/// build started with `ISONOMIC_SETTINGS_FAKE_ACCOUNT`, `Unavailable`
/// otherwise.
pub fn for_this_build() -> Arc<dyn AccountPort> {
    #[cfg(debug_assertions)]
    if std::env::var_os("ISONOMIC_SETTINGS_FAKE_ACCOUNT").is_some() {
        return Arc::new(super::account_fake::Scripted::default());
    }
    Arc::new(Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_secure_page_is_opened_and_none_is_printed() {
        let page = |url: &str| WebPage {
            id: "a-1".into(),
            url: url.into(),
        };
        assert!(page("https://sign-in.example/a-1").is_secure());
        for other in [
            "",
            "https://",
            "https:///etc",
            "http://sign-in.example",
            "file:///etc/hosts",
            "isonomic://chat",
            "https://sign-in.example/a b",
        ] {
            assert!(!page(other).is_secure(), "{other}");
        }
        assert!(!format!("{:?}", page("https://sign-in.example/a-1")).contains("a-1"));
    }

    #[test]
    fn nothing_is_offered_without_the_calls() {
        let port = Unavailable;
        assert!(!port.available());
        let said = futures::executor::block_on(port.email_begin("a@example.com".into()));
        assert_eq!(said, Err(NOT_YET.to_string()));
        assert!(futures::executor::block_on(port.get()).is_err());
    }
}
