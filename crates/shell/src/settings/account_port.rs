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
use super::wallet_pairing::{PairFor, Pairing, PairingStep};

/// The engine reports a durable departure through IdentityUnavailable.
/// This text selects a retry prompt only. The engine checks every retry.
pub const SIGN_OUT_PENDING: &str = "Sign-out is pending on this computer. Account access is blocked. Try signing out again when connected.";

/// What a call this build cannot make says, in plain words.
pub const NOT_YET: &str = "Not available yet: this needs an engine update.";

/// Under the sign-in buttons while they cannot be used.
pub const NO_SIGN_IN: &str = "Sign-in is not available in this build yet.";

/// Under the sign-in buttons while the engine hasn't answered, so it
/// isn't known yet whether this build signs in.
pub const ENGINE_WAITS: &str = concat!(
    "Signing in is offered once Isonomic\u{2019}s engine answers. Until then, Isonomic works on this ",
    computer!(),
    " without an account."
);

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

/// The same, where the test version signs in against a hosted test
/// service, which mails the code to the address given.
pub const HOSTED_TEST_ACCOUNTS: &str =
    "This build signs in to a test service. The code is emailed to the address you give.";

/// Whether the engine signs in against a hosted test service: the test
/// version hands it the service's address and key when it was built for
/// one (`engine_link::test_version`). Never in an ordinary build.
pub fn hosted_test_service() -> bool {
    let set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    cfg!(feature = "test-sign-in")
        && set("ISONOMIC_TEST_SIGN_IN_URL")
        && set("ISONOMIC_TEST_SIGN_IN_KEY")
}

/// What is said under the sign-in buttons where they can be used.
pub fn test_accounts_note() -> &'static str {
    if hosted_test_service() {
        HOSTED_TEST_ACCOUNTS
    } else {
        TEST_ACCOUNTS
    }
}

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
    /// The account's email was changed to this one.
    Changed,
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
            (Self::Changed, _) => {
                "Your email is changed. The new one signs in to this account now."
            }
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

/// Where connecting a phone wallet stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum WalletStatus {
    /// The QR code is up; nothing scanned it yet.
    #[default]
    Waiting,
    /// A wallet connected: its address, and the name it gives for itself,
    /// which is shown as given and never trusted.
    Connected { wallet: String, name: String },
    /// The wallet was asked for its signature.
    Signing,
    /// The person declined in the wallet, or the pairing was cancelled.
    Declined,
    /// The pairing or the signature request ran out.
    NoAnswer,
    /// The engine could not take this wallet: why, in its words.
    Refused(String),
    /// This computer is in the account at this address.
    Done(String),
}

impl WalletStatus {
    /// Whether no later state comes.
    pub fn ended(&self) -> bool {
        !matches!(
            self,
            WalletStatus::Waiting | WalletStatus::Connected { .. } | WalletStatus::Signing
        )
    }
}

/// How a person chose to sign in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInWith {
    Wallet,
    Email,
}

/// What can be done with an account from here, besides signing in and out.
/// A control for what is not served is drawn as not available, so nobody
/// presses it, or answers a question, to be told so.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Serves {
    /// An account without an email, as a wallet's, can add one.
    pub add_email: bool,
    /// A wallet account's email can be changed, with a code to each address.
    pub change_email: bool,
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
        change_email: true,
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
    /// Whether a previous sign-out still needs confirmation from the service.
    fn sign_out_pending(&self) -> bool {
        false
    }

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

    /// Send a code to `email`, the account's new address, and one to the
    /// address it has.
    fn email_change_begin(&self, email: String) -> Answer<()> {
        let _ = email;
        not_yet()
    }

    /// Check both codes: `code` sent to `email`, `old_code` to the address
    /// the account has. Then `email` is the account's.
    fn email_change_finish(&self, email: String, code: String, old_code: String) -> Answer<()> {
        let _ = (email, code, old_code);
        not_yet()
    }

    fn email_remove(&self) -> Answer<()> {
        not_yet()
    }

    /// Begin pairing a phone wallet for `purpose`: the QR code to show.
    fn wallet_begin(&self, purpose: PairFor) -> Answer<Pairing> {
        let _ = purpose;
        not_yet()
    }

    /// The state after step `after` of pairing `id`, or the latest with
    /// `None`. It waits for the next step, as long as the phone takes.
    fn wallet_status(&self, id: String, after: Option<u32>) -> Answer<PairingStep> {
        let _ = (id, after);
        not_yet()
    }

    /// End pairing `id`: a phone that answers later signs nothing in.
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
    fn nothing_is_offered_without_the_calls() {
        let port = Unavailable;
        assert!(!port.available());
        let said = futures::executor::block_on(port.email_begin("a@example.com".into()));
        assert_eq!(said, Err(NOT_YET.to_string()));
        assert!(futures::executor::block_on(port.get()).is_err());
    }
}
