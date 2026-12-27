// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What Account's sign-in dialogs and setup's sign-in step ask about
//! accounts. This is the window's own seam, not an engine interface: a
//! build answers through `account_engine`, over the engine's calls. Until
//! an engine answers that it has them, the sign-in buttons are drawn
//! disabled with a note. What the engine can't do yet says so.
//!
//! A scripted stand-in (`account_fake`) answers in tests, and in a debug
//! build started with `ISONOMIC_SETTINGS_FAKE_ACCOUNT` set. A release
//! build does not contain it.

use std::sync::Arc;

use futures::stream::BoxStream;

use super::engine::Answer;

/// What a call this build cannot make says, in plain words.
pub const NOT_YET: &str = "Not available yet: this needs an engine update.";

/// Under the sign-in buttons while they cannot be used.
pub const NO_SIGN_IN: &str = "Sign-in is not available in this build yet.";

/// What is said when the page to open is not one of ours to open.
pub const BAD_PAGE: &str =
    "The sign-in page has an address Isonomic won\u{2019}t open. Try again later.";

/// Beside "Connect a wallet" where only that can't be done yet.
pub const NO_WALLET: &str = "Connecting a wallet is not available yet. Use your email for now.";

/// Where an account stands on the chain. Before the network is live it is
/// always `NotOnChainYet`, an ordinary state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainStatus {
    NotOnChainYet,
    OnChain,
    Checking,
    ForkFound,
    /// "Only this device" is on: the chain is not asked.
    Paused,
}

impl ChainStatus {
    /// The words on the badge.
    pub fn words(self) -> &'static str {
        match self {
            Self::NotOnChainYet => "Not on the chain yet",
            Self::OnChain => "On the chain",
            Self::Checking => "Checking",
            Self::ForkFound => "Fork found",
            Self::Paused => "Paused",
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
            Self::Paused => "\u{201c}Only this device\u{201d} is on, so the chain is not asked.",
        }
    }
}

/// What signing out does for `account`: where it is on other computers,
/// they stay; where this is the only one, what gets the person back in.
pub fn leaving(account: Option<&AccountInfo>) -> &'static str {
    let kind = account.map(|account| account.kind);
    match (account.and_then(|account| account.computers), kind) {
        (Some(2..), _) => "This computer leaves your account. Your other computers stay signed in.",
        (_, Some(AccountKind::Device | AccountKind::BuiltIn)) => {
            "This computer leaves your account. Sign in with your email again to come back to it."
        }
        (_, Some(AccountKind::Wallet)) => {
            "This computer leaves your account. Connect your wallet again to come back to it."
        }
        (_, None) => "This computer leaves your account. Sign in again to come back to it.",
    }
}

/// Under the sign-in buttons where they can be used.
pub const TEST_ACCOUNTS: &str =
    "This build is for test accounts only. Sign in with a test address, not your own.";

/// Said in place of "We sent a code", in a build that sends no mail.
pub fn no_mail(email: &str, code: &str) -> String {
    format!("This test version sends no mail. The code for {email} is {code}.")
}

/// How the account was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountKind {
    /// Signed in with email, from a computer's own identity. Shown as
    /// "Email account".
    Device,
    /// At a wallet's own address.
    Wallet,
    /// Isonomic's built-in wallet, made by email: this computer's own key
    /// signs for it, and the email brings it back.
    BuiltIn,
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
    /// How many computers the account has, where the engine says.
    pub computers: Option<usize>,
}

impl AccountInfo {
    /// Whether `email` finds this account, whatever its letters' case.
    pub fn has_email(&self, email: &str) -> bool {
        self.email
            .as_deref()
            .is_some_and(|own| own.eq_ignore_ascii_case(email))
    }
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
    /// One of the two, and it is not known which.
    SignedIn,
    /// The email was added to the account this computer is in.
    Added,
}

impl EmailSignedIn {
    /// What the email step says once done, the account now of `kind`.
    pub fn said(self, kind: Option<AccountKind>) -> &'static str {
        match (self, kind) {
            (Self::NewAccount, Some(AccountKind::BuiltIn)) => {
                "Your Isonomic wallet is ready. Your email brings it back on a new computer."
            }
            (Self::NewAccount, _) => {
                "You\u{2019}re signed in. Your account is not on the chain yet."
            }
            (Self::SignedIn, _) => "You\u{2019}re signed in.",
            (Self::Joined, _) => "You\u{2019}re signed in. This computer is in your account.",
            (Self::Added, _) => "Your email is added. It also signs in to this account now.",
        }
    }

    /// What it did, going by how many computers the account has now.
    pub fn among(computers: Option<usize>) -> Self {
        match computers {
            Some(2..) => Self::Joined,
            Some(_) => Self::NewAccount,
            None => Self::SignedIn,
        }
    }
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
    /// The address is proved, and could not become the account: why.
    Refused(String),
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
    /// A short code the page shows too, so the person can see that it is
    /// the page this window opened. Not a secret, and never typed.
    pub code: Option<String>,
}

/// The address names the attempt, so it is never printed.
impl std::fmt::Debug for WebPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WebPage(..)")
    }
}

impl WebPage {
    /// Only a secure web address is opened: never a file, a script or
    /// another app's link. A build made with `test-sign-in` also opens a
    /// page this computer serves to itself, as the test engine does.
    pub fn is_secure(&self) -> bool {
        let secure = |url: &str| {
            url.strip_prefix("https://")
                .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
        };
        let own = |url: &str| url.strip_prefix("http://127.0.0.1").is_some_and(own_page);
        (secure(&self.url) || (cfg!(feature = "test-sign-in") && own(&self.url)))
            && !self
                .url
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
    }
}

/// What may follow this computer's own address: a port, then a path.
fn own_page(rest: &str) -> bool {
    let (port, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let port_is_one = match port.strip_prefix(':') {
        Some(digits) => digits.bytes().all(|b| b.is_ascii_digit()) && digits.parse::<u16>().is_ok(),
        None => port.is_empty(),
    };
    port_is_one && !path.is_empty()
}

/// What can be done with an account from here, besides signing in and out.
/// A control for what is not served is drawn as not available, so nobody
/// presses it, or answers a question, to be told so.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Serves {
    /// An account without an email, as a wallet's, can add one.
    pub add_email: bool,
    pub remove_email: bool,
    pub unlink_wallet: bool,
    pub export: bool,
    /// Signing out can also delete Isonomic's data on this computer.
    pub delete_data: bool,
    pub close: bool,
}

impl Serves {
    pub const ALL: Self = Self {
        add_email: true,
        remove_email: true,
        unlink_wallet: true,
        export: true,
        delete_data: true,
        close: true,
    };
}

/// What Account's dialogs ask for. Every method answers "not available
/// yet" unless an implementation says otherwise.
pub trait AccountPort: Send + Sync {
    /// Whether signing in can be offered at all. It may be known only once
    /// `get` answered, so ask again then; so with `offers_wallet`.
    fn available(&self) -> bool {
        false
    }

    /// Whether `available` is an answer yet. Until the engine answers it
    /// isn't: an engine that is still starting, or not running, may well
    /// serve signing in.
    fn known(&self) -> bool {
        true
    }

    /// Whether connecting a wallet can be offered too.
    fn offers_wallet(&self) -> bool {
        false
    }

    /// What else can be done with an account. Known when `available` is.
    fn serves(&self) -> Serves {
        Serves::default()
    }

    /// Whether "Only this device" is on: the engine then sends nothing out,
    /// and signing in would be refused.
    fn only_this_device(&self) -> Answer<bool> {
        Box::pin(async { Ok(false) })
    }

    /// Turn "Only this device" off. Asked only once the person agreed.
    fn leave_only_this_device(&self) -> Answer<()> {
        not_yet()
    }

    /// The account this computer is in; `None` when it is in none.
    fn get(&self) -> Answer<Option<AccountInfo>> {
        not_yet()
    }

    /// Something about the account changed: read it again.
    fn changes(&self) -> BoxStream<'static, ()> {
        Box::pin(futures::stream::pending())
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

    /// Forget attempt `id`: finishing it in the browser later does nothing.
    fn web_cancel(&self, id: String) -> Answer<()> {
        let _ = id;
        not_yet()
    }

    /// Send a one-time code to `email`.
    fn email_begin(&self, email: String) -> Answer<()> {
        let _ = email;
        not_yet()
    }

    /// The code sent to `email`, where this build has no mail to send it
    /// by: the test version's, once `email_begin` answered.
    fn code_to_show(&self, email: &str) -> Option<String> {
        let _ = email;
        None
    }

    /// Check the code sent to `email`.
    fn email_verify(&self, email: String, code: String) -> Answer<EmailSignedIn> {
        let _ = (email, code);
        not_yet()
    }

    /// Send a code to `email`, to add it to an account that has none.
    fn email_add_begin(&self, email: String) -> Answer<()> {
        let _ = email;
        not_yet()
    }

    /// Check the code sent to `email` and add it to the account.
    fn email_add_finish(&self, email: String, code: String) -> Answer<()> {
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

    /// Start connecting a wallet: the page to open in the browser.
    fn wallet_begin(&self) -> Answer<WebPage> {
        not_yet()
    }

    /// Where attempt `id` stands. It may wait for the person, and answers
    /// `Waiting` when it is to be asked again.
    fn wallet_status(&self, id: String) -> Answer<WalletStatus> {
        let _ = id;
        not_yet()
    }

    /// Forget attempt `id`: finishing it in the browser later does nothing.
    fn wallet_cancel(&self, id: String) -> Answer<()> {
        let _ = id;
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

/// Nothing about accounts can be asked: with no engine, say.
pub struct Unavailable;

impl AccountPort for Unavailable {}

/// The port this build answers with: the scripted stand-in in a debug
/// build started with `ISONOMIC_SETTINGS_FAKE_ACCOUNT`, `real` otherwise.
pub fn for_this_build(real: impl FnOnce() -> Arc<dyn AccountPort>) -> Arc<dyn AccountPort> {
    #[cfg(debug_assertions)]
    if std::env::var_os("ISONOMIC_SETTINGS_FAKE_ACCOUNT").is_some() {
        return Arc::new(super::account_fake::Scripted::default());
    }
    real()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_secure_page_is_opened_and_none_is_printed() {
        let page = |url: &str| WebPage {
            id: "a-1".into(),
            url: url.into(),
            code: None,
        };
        assert!(page("https://sign-in.example/a-1").is_secure());
        for own in ["http://127.0.0.1:4100/a-1", "http://127.0.0.1/a-1"] {
            let test_build = cfg!(feature = "test-sign-in");
            assert_eq!(page(own).is_secure(), test_build, "{own}");
        }
        for other in [
            "",
            "https://",
            "https:///etc",
            "http://sign-in.example",
            "http://127.0.0.1.example/a-1",
            "http://127.0.0.1@sign-in.example/a-1",
            "http://127.0.0.1:80@sign-in.example/a-1",
            "http://127.0.0.1:4100",
            "http://127.0.0.1:+80/a-1",
            "http://127.0.0.1:/a-1",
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
