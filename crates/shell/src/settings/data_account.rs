// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What Account and Devices & sync show, as the view last read it, and
//! where each of Account's dialogs stands. The recovery words are held
//! only while their dialog is open and only to draw them; nothing here is
//! logged (`RecoveryWords` prints only a count).

use std::time::Instant;

use isonomic_proto::identity::{Identity, RecoveryKit};
use isonomic_proto::HardwareProfile;

use super::account_port::{AccountComputer, AccountInfo, EmailSignedIn, Serves};
use super::data::Loaded;
use super::only_here::OnlyHere;
pub use super::wallet_pairing::WalletFlow;

/// How long before a code can be sent again.
pub const RESEND_AFTER: u64 = 30;
/// Said when an account change waits for another to end.
pub const ONE_AT_A_TIME: &str =
    "Another account change is still under way. Nothing was changed; try again when it ends.";

/// Account's and Devices & sync's data.
#[derive(Debug, Clone, Default)]
pub struct AccountData {
    /// Asked for since the page was last shown.
    pub asked: bool,
    /// How many times the page was read: an answer to an older read is
    /// dropped.
    pub ask: u64,
    pub identity: Loaded<Identity>,
    pub profile: Loaded<HardwareProfile>,
    /// The account this computer is in, `None` when it is in none.
    pub account: Loaded<Option<AccountInfo>>,
    pub computers: Loaded<Vec<AccountComputer>>,
    /// Whether this build can sign in at all.
    pub sign_in: bool,
    /// The engine hasn't answered yet, so whether this build signs in
    /// isn't known: `sign_in` is not an answer.
    pub sign_in_unknown: bool,
    /// Whether it can sign in with a wallet too.
    pub by_wallet: bool,
    /// What else can be done with an account from here.
    pub serves: Serves,
    /// An account action under way, by name.
    pub busy: Option<&'static str>,
    /// The last account action that failed, by name, and why in its own
    /// words. Only the row or dialog it was started from says so.
    pub failed: Option<(&'static str, String)>,
    /// Where an export went.
    pub exported: Option<String>,
    pub kit: Option<KitFlow>,
    /// How many times a kit was asked for: an answer to an older ask is
    /// dropped, so the words on show never change under the person.
    pub kit_ask: u64,
    /// How many times a restore or email dialog was opened or let go: an
    /// answer meant for an earlier one is dropped.
    pub flow_ask: u64,
    /// A restore worked and its dialog moved on to saving the new kit.
    pub restored: bool,
    /// When the last email code was sent, kept across the email dialog
    /// opening again, so Resend still waits.
    pub code_sent: Option<std::time::Instant>,
    pub restore: Option<RestoreFlow>,
    /// A way to sign in was chosen, and "Only this device" is being read
    /// or asked about first.
    pub only_here: Option<OnlyHere>,
    pub email: Option<EmailFlow>,
    pub wallet: Option<WalletFlow>,
    pub sign_out: Option<SignOutFlow>,
}

impl AccountData {
    /// Signed in, as last read.
    pub fn signed_in(&self) -> Option<&AccountInfo> {
        self.account.ready().and_then(Option::as_ref)
    }

    /// Why `action` failed, if it was the last one and did.
    pub fn why_failed(&self, action: &str) -> Option<&str> {
        let (failed, why) = self.failed.as_ref()?;
        (*failed == action).then_some(why)
    }
}

/// Saving the recovery kit (and the save step after a restore).
#[derive(Debug, Clone, Default)]
pub struct KitFlow {
    /// The kit, once the engine made it.
    pub kit: Loaded<RecoveryKit>,
    /// Where the kit file was saved, or why it was not.
    pub file: Option<Result<String, String>>,
    /// "I wrote the words down and saved the file."
    pub ticked: bool,
    /// Done was pressed and the engine not yet told.
    pub finishing: bool,
    /// The engine refused to record the kit as saved.
    pub refused: Option<String>,
    /// The engine's note after a restore, shown as written.
    pub note: Option<String>,
    /// Close was pressed before Done: asking whether to leave.
    pub leaving: bool,
}

/// Bringing an identity to this computer from its kit. Its `Debug`
/// prints only the size of the kit file: a person can pick the wrong file,
/// and it may be the words written out.
#[derive(Clone, Default)]
pub struct RestoreFlow {
    /// The kit file's name and its text, once chosen.
    pub file: Option<(String, String)>,
    /// What is wrong with the file or the words, by position.
    pub problem: Option<String>,
    /// Asking before this computer's unused ID is set aside.
    pub confirming: bool,
    pub busy: bool,
    /// The engine refused, in its words.
    pub refused: Option<String>,
}

impl std::fmt::Debug for RestoreFlow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RestoreFlow")
            .field(
                "file",
                &self
                    .file
                    .as_ref()
                    .map(|(_, text)| format!("<{} bytes redacted>", text.len())),
            )
            .field("problem", &self.problem)
            .field("confirming", &self.confirming)
            .field("busy", &self.busy)
            .field("refused", &self.refused)
            .finish()
    }
}

/// What an email flow is for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EmailFor {
    #[default]
    SignIn,
    /// Adding one to the account this computer is in, which has none.
    Add,
    /// Changing the account's address to this one.
    Change,
}

/// Signing in with an email address, or adding or changing the account's.
#[derive(Debug, Clone, Default)]
pub struct EmailFlow {
    pub purpose: EmailFor,
    pub email: String,
    /// Changing: the code sent to the new address, typed, while the one
    /// sent to the address the account has is asked for.
    pub new_code: Option<String>,
    /// The code was sent, when; `None` again on "Use a different email".
    pub sent: Option<Instant>,
    /// When a code was last sent to any address: Resend waits from it.
    pub last_sent: Option<Instant>,
    /// The code itself, in a build that sends no mail; and, changing, the
    /// one sent to the address the account has.
    pub shown: Option<String>,
    pub shown_too: Option<String>,
    pub busy: bool,
    /// A code is being checked. It can't be taken back, so the dialog stays
    /// until it is answered.
    pub checking: bool,
    /// The service's words about the address or the network.
    pub error: Option<String>,
    /// Why the code was not taken.
    pub code_error: Option<String>,
    pub done: Option<EmailSignedIn>,
}

impl EmailFlow {
    /// Seconds until Resend works; 0 once it does.
    pub fn resend_in(&self, now: Instant) -> u64 {
        self.last_sent.map_or(0, |sent| {
            RESEND_AFTER.saturating_sub(now.saturating_duration_since(sent).as_secs())
        })
    }
}

/// Signing out on this computer.
#[derive(Debug, Clone, Default)]
pub struct SignOutFlow {
    /// Delete all Isonomic data on this computer as well.
    pub delete_data: bool,
    /// Sign out was pressed while another account change was under way.
    pub blocked: bool,
}

/// Whether `email` looks like an address: something, one `@`, and a
/// domain with a dot, without spaces.
pub fn well_formed(email: &str) -> bool {
    let email = email.trim();
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.contains('@')
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !email.chars().any(char::is_whitespace)
}

/// The 24 words as typed, checked against the list. What is wrong names a
/// position, never a word.
pub fn checked_words(typed: &str) -> Result<Vec<String>, String> {
    let words: Vec<String> = typed.split_whitespace().map(str::to_lowercase).collect();
    match isonomic_words::check(&words) {
        Ok(()) => Ok(words),
        Err(isonomic_words::Problem::Count(n)) => {
            Err(format!("{n} of {} words.", isonomic_words::KIT_WORDS))
        }
        Err(isonomic_words::Problem::NotAWord { position }) => {
            Err(format!("Word {} is not on the list.", position + 1))
        }
        Err(isonomic_words::Problem::Checksum) => {
            Err("The words don\u{2019}t add up: one is wrong or out of place.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_checked_as_typed() {
        assert!(well_formed("person@example.com"));
        assert!(well_formed(" person@example.com "));
        for bad in [
            "",
            "person",
            "@example.com",
            "person@example",
            "a b@c.d",
            "a@@c.d",
        ] {
            assert!(!well_formed(bad), "{bad}");
        }
    }

    #[test]
    fn word_problems_name_a_position() {
        // The standard's public all-zero test vector: no real kit.
        let good = format!("{} art", "abandon ".repeat(23));
        assert_eq!(checked_words(&good).unwrap().len(), 24);
        assert_eq!(checked_words("abandon"), Err("1 of 24 words.".into()));
        let odd = good.replacen("abandon", "abandonn", 1);
        assert_eq!(
            checked_words(&odd),
            Err("Word 1 is not on the list.".into())
        );
        let sum = format!("{} abandon", "abandon ".repeat(23));
        assert!(checked_words(&sum).unwrap_err().contains("add up"));
    }

    #[test]
    fn resend_waits_thirty_seconds() {
        let now = Instant::now();
        let flow = EmailFlow {
            last_sent: Some(now),
            ..Default::default()
        };
        assert_eq!(flow.resend_in(now), 30);
        assert_eq!(EmailFlow::default().resend_in(now), 0);
    }
}

#[cfg(test)]
mod redacted {
    use super::*;

    #[test]
    fn a_kit_file_is_never_printed() {
        let flow = RestoreFlow {
            file: Some(("kit.json".into(), "secret text".into())),
            ..Default::default()
        };
        let printed = format!("{flow:?}");
        assert!(!printed.contains("secret") && printed.contains("11 bytes"));
    }
}
