// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The words of onboarding's fourth screen and its later steps. The ID and
//! the models shown are the backend's; the samples kept here
//! (`MODEL_LIST`) are what `backend::Sample` answers with, for tests and
//! drawings.

use crate::settings::account_port::{AccountInfo, EmailSignedIn};

/// A step: what the stepper says for it, what its panel is headed, and
/// its two footer buttons.
pub struct Step {
    pub id: &'static str,
    pub label: &'static str,
    pub name: &'static str,
    pub about: &'static str,
    /// How many of the stepper's bars are filled.
    pub bars: usize,
    pub heading: &'static str,
    pub lead: &'static str,
    /// Is the heading set off from the body by a rule?
    pub ruled: bool,
    pub forward: &'static str,
}

pub const CREATED: usize = 0;
pub const MODELS: usize = 1;
pub const LINKS: usize = 2;
pub const FINISH: usize = 3;

const ACCOUNT: (&str, &str, &str, usize) = (
    "STEP 2",
    "Sign in",
    "Choose how you want to sign in, or use Isonomic without an account.",
    2,
);

/// The last step's words on where the app lives once the window closes:
/// macOS has the menu bar icon; elsewhere the window only minimises and
/// the quit key stops it.
#[cfg(target_os = "macos")]
const FINISH_HEADING: &str = concat!(app_name!(), " lives in your menu bar");
#[cfg(target_os = "macos")]
const FINISH_LEAD: &str = concat!(
    "Closing the window keeps ",
    app_name!(),
    " running, so downloads can finish. To stop it, choose Quit from its menu bar icon."
);
#[cfg(not(target_os = "macos"))]
const FINISH_HEADING: &str = concat!(app_name!(), " keeps running");
#[cfg(not(target_os = "macos"))]
const FINISH_LEAD: &str = concat!(
    "Closing the window keeps ",
    app_name!(),
    " running, so downloads can finish. To stop it, press Ctrl+Q."
);

const fn step(
    id: &'static str,
    (label, name, about, bars): (&'static str, &'static str, &'static str, usize),
    heading: &'static str,
    lead: &'static str,
    ruled: bool,
    forward: &'static str,
) -> Step {
    Step {
        id,
        label,
        name,
        about,
        bars,
        heading,
        lead,
        ruled,
        forward,
    }
}

pub const STEPS: [Step; 4] = [
    // Its heading and its lead are `created`'s: they say what was chosen.
    step("onboarding-created", ACCOUNT, "", "", false, "Continue"),
    step(
        "onboarding-models",
        (
            "STEP 3 \u{b7} OPTIONAL",
            "Local AI models",
            "Choose which models to download. You can change this in Settings.",
            3,
        ),
        "Choose your AI models",
        concat!(
            "They run on this ",
            computer!(),
            ". What you turn on downloads in the background."
        ),
        true,
        "Next step",
    ),
    step(
        "onboarding-links",
        (
            "STEP 4 \u{b7} OPTIONAL",
            "Add integrations",
            "Connect the tools you use every day. You can also do this later in Settings.",
            4,
        ),
        "Integrations and connected apps",
        "Connect the tools you use every day. Chat can use them when you ask.",
        true,
        "Next step",
    ),
    step(
        "onboarding-finish",
        (
            "STEP 5",
            "Finish",
            concat!(
                "Choose if Isonomic starts with your ",
                computer!(),
                ", then open it."
            ),
            5,
        ),
        FINISH_HEADING,
        FINISH_LEAD,
        false,
        "Finish setup",
    ),
];

/// The words of "Sign in to Isonomic": each way's name, what it means, and
/// its button.
pub mod sign_in {
    use super::{short, AccountInfo, EmailSignedIn};
    use crate::settings::account_port::AccountKind;

    pub const TITLE: &str = "Sign in to Isonomic";
    /// The lead while an email can be typed.
    pub const LEAD: &str = "Enter your email and we send you a 6-digit code. There is no password.";
    pub const RESTORED_EMAIL_LEAD: &str = concat!(
        "Your recovery kit brought your Isonomic ID back to this ",
        computer!(),
        ". Sign in with your email, or carry on without."
    );
    pub const LOCAL_LEAD: &str = concat!(
        "This build can\u{2019}t sign in yet. Isonomic works on this ",
        computer!(),
        " without an account."
    );
    /// While the engine hasn't answered, so it isn't known yet whether
    /// this build signs in.
    pub const ENGINE_WAITS_LEAD: &str = concat!(
        "Signing in is offered once Isonomic\u{2019}s engine answers. Until then, Isonomic works on this ",
        computer!(),
        " without an account."
    );
    pub const RESTORED_LOCAL_LEAD: &str = concat!(
        "Your recovery kit brought your Isonomic ID back to this ",
        computer!(),
        ". This build can\u{2019}t sign in yet, so carry on without an account."
    );
    pub const RESTORED_LEAD: &str = concat!(
        "Your recovery kit brought your Isonomic ID back to this ",
        computer!(),
        ". Sign in with your wallet or your email, or carry on without."
    );
    /// The field for the address, what it holds as an example, and what
    /// is said of an address that can't be one.
    pub const ADDRESS: (&str, &str, &str) = (
        "Email",
        "you@example.com",
        "Enter a full email address, such as you@example.com.",
    );
    /// The button under it all that sends the code.
    pub const SEND: &str = "Continue with email";
    pub const WALLET: (&str, &str) = (
        "Connect wallet",
        "Use a wallet you already have. One signature, no fee.",
    );
    pub const LOCAL: (&str, &str) = (
        "Stay local",
        concat!(
            "Use Isonomic without an account. Everything stays on this ",
            computer!(),
            ", and you can sign in later."
        ),
    );
    pub const NOTE: &str = "This build is for test accounts only.";
    /// The screen once a code is sent.
    pub const CODE_TITLE: &str = "Enter the code";
    pub fn code_sent_to(email: &str) -> String {
        format!("We sent a 6-digit code to {email}.")
    }
    pub const ANOTHER_EMAIL: &str = "Use another email";
    pub const STAY_FOR_NOW: &str = concat!(
        "Stay local for now: everything on this ",
        computer!(),
        " works without an account."
    );
    pub const OPENING: (&str, &str) = ("Opening your browser", "This takes a moment.");
    pub const WALLET_WAITS: &str = "Connect your wallet in your browser";

    /// What to do while the browser has the page, which shows `code`.
    pub fn waits_for(code: Option<&str>) -> String {
        let carries_on = "This window carries on by itself when you are done there.";
        match code {
            Some(code) => format!("Check that the page shows {code}. {carries_on}"),
            None => carries_on.to_owned(),
        }
    }
    /// A code was checked, and then the account could not be read.
    pub const NOT_READ: &str = "Isonomic can\u{2019}t tell yet whether you\u{2019}re signed in. Choose Continue with email to look again.";
    /// It could, and this Mac is in none.
    pub const NOT_FINISHED: &str =
        "Signing in didn\u{2019}t finish. Choose Continue with email to start again.";
    pub const DONE: &str = "You are signed in";
    /// The same, where the new account is a built-in wallet.
    pub const NEW_WALLET: (&str, &str) = (
        "Your Isonomic wallet is ready",
        "No account had this address yet, so a new one was made: a wallet this computer signs for. Your email brings it back on a new computer. If you meant to join your account, check the address: you can sign out in Settings and sign in again.",
    );
    /// Signed in by email to an account nobody had before: said, so a
    /// mistyped address is noticed by someone who meant to join theirs.
    pub const NEW_ACCOUNT: (&str, &str) = (
        "You made a new account",
        "No account had this address yet, so a new one was made. If you meant to join your account, check the address: you can sign out in Settings and sign in again.",
    );

    /// The signed-in screen's heading and lead. A new account just made by
    /// email, as its code's check answered, is told apart.
    pub fn signed_in_says(
        account: &AccountInfo,
        made: Option<EmailSignedIn>,
    ) -> (&'static str, &'static str) {
        if made == Some(EmailSignedIn::NewAccount) && account.kind == AccountKind::BuiltIn {
            NEW_WALLET
        } else if made == Some(EmailSignedIn::NewAccount) {
            NEW_ACCOUNT
        } else {
            (DONE, signed_in_with(account).0)
        }
    }
    pub const DONE_BADGE: &str = "Signed in";

    /// What the signed-in screen says, and its row's name and line: the
    /// email or the wallet signed in with.
    pub fn signed_in_with(account: &AccountInfo) -> (&'static str, &'static str, String) {
        match (&account.email, &account.wallet) {
            (Some(email), _) => (
                "You are using Isonomic with this email.",
                "Email",
                email.clone(),
            ),
            (None, Some(wallet)) => (
                "You are using Isonomic with this wallet.",
                "Wallet",
                short(wallet),
            ),
            (None, None) => (
                "You are using Isonomic with this account.",
                "Account",
                short(&account.address),
            ),
        }
    }
}

/// What the step after "Sign in to Isonomic" says: its heading, its lead,
/// the caption over the address, and the note under it.
pub struct Created {
    pub heading: &'static str,
    pub lead: &'static str,
    pub caption: &'static str,
    pub note: &'static str,
}

/// Signed in after bringing an ID back from its kit.
pub const SIGNED_IN_RESTORED: Created = Created {
    heading: "You\u{2019}re signed in.",
    lead: "This is your account\u{2019}s address. It is the same on every computer you sign in on.",
    caption: "ACCOUNT ADDRESS",
    note: concat!(
        "The kit you used no longer works. This ",
        computer!(),
        " now holds the only copy of your keys."
    ),
};
/// Staying local where signing in is not offered at all.
pub const LOCAL_ONLY: Created = Created {
    lead: concat!(
        "This ID is yours in every Isonomic app on this ",
        computer!(),
        "."
    ),
    ..LOCAL
};
pub const LOCAL: Created = Created {
    heading: "Your Isonomic ID",
    lead: concat!(
        "You\u{2019}re staying local: this ID is yours in every Isonomic app on this ",
        computer!(),
        ". You can sign in later in Settings."
    ),
    caption: concat!("ISONOMIC ID \u{b7} MADE ON THIS ", computer!(caps)),
    note: concat!(
        "Its keys are in this ",
        computer!(),
        "\u{2019}s key store, and nowhere else."
    ),
};
pub const RESTORED: Created = Created {
    heading: "Your Isonomic ID is back.",
    lead: concat!(
        "Your recovery kit brought it to this ",
        computer!(),
        ". It is yours in every Isonomic app, as before."
    ),
    caption: concat!("ISONOMIC ID \u{b7} RECOVERED ON THIS ", computer!(caps)),
    note: concat!(
        "The kit you used no longer works. This ",
        computer!(),
        " now holds the only copy of your keys."
    ),
};

/// Each sample model: its name, its publisher, what it is for, its
/// kind, whether the engine would start with it, and whether it fits
/// this Mac.
#[rustfmt::skip]
pub const MODEL_LIST: [(&str, &str, &str, &str, bool, bool); 8] = [
    ("Qwen3.5 4B", "Qwen", "Default chat model on every tier.", "Chat", true, true),
    ("Mistral Small 4", "Mistral AI", "Chat model for the Mac Studio tier.", "Chat", false, true),
    ("Gemma 4 E4B", "Google", "It can also take images and audio later.", "Multimodal", false, true),
    ("Phi-4-mini", "Microsoft", "Small MIT-licensed fallback.", "Utility", false, true),
    ("SmolLM3 3B", "Hugging Face", "Fully open, training data included.", "Utility", false, true),
    ("Qwen3.5 0.8B", "Qwen", "Tiny utility model for titles, routing and summaries.", "Utility", true, true),
    ("gpt-oss-20b", "OpenAI", "Reasoning and tool use on Apple Silicon.", "Reasoning", false, true),
    ("Qwen3.6 35B-A3B", "Qwen", "The flagship for Apple Silicon with 32 GB or more.", "Chat", false, false),
];

/// What a sample model's pill says when its "i" is pointed at.
pub fn fit_reason(fits: bool) -> &'static str {
    if fits {
        concat!(
            "It fits in this ",
            computer!(),
            "\u{2019}s 16 GB of memory, with room for your apps."
        )
    } else {
        concat!(
            "It needs about 24 GB of memory, and this ",
            computer!(),
            " has 16 GB."
        )
    }
}

/// An ID cut short for a line of small print: its start and its end.
pub fn short(id: &str) -> String {
    let letters: Vec<char> = id.chars().collect();
    if letters.len() <= 28 {
        return id.to_owned();
    }
    let (start, end) = (&letters[..16], &letters[letters.len() - 6..]);
    format!(
        "{}\u{2026}{}",
        start.iter().collect::<String>(),
        end.iter().collect::<String>()
    )
}

/// The last step's one switch. Web access and backups are not offered
/// here: nothing in the engine keeps either promise yet.
pub const AT_LOGIN: (&str, &str) = (
    "Start Isonomic at login",
    concat!(
        "Isonomic\u{2019}s services start quietly when you sign in to this ",
        computer!(),
        ". You can change this in Settings."
    ),
);
pub const AFTER: (&str, &str) = (
    "What happens next",
    "Isonomic starts its engine and opens Chat once your first model is ready. You can also continue while it downloads, and the rest keep downloading in the background.",
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_id_is_cut_short_and_a_short_one_is_not() {
        let long = "did:iso:c6eeabb1d5d2823a365417297615ace4cf5dc74d1ea9f6cfa261b63b77b75353";
        assert_eq!(short(long), "did:iso:c6eeabb1\u{2026}b75353");
        assert_eq!(short("isonomic:7Q4K-M2XD-9PLV"), "isonomic:7Q4K-M2XD-9PLV");
    }

    #[test]
    fn a_new_built_in_wallet_is_told_apart() {
        use crate::settings::account_port::{AccountKind, ChainStatus};
        let mut account = AccountInfo {
            address: "0x1234".into(),
            kind: AccountKind::BuiltIn,
            created_at: 0,
            chain: ChainStatus::NotOnChainYet,
            email: Some("person@example.com".into()),
            wallet: None,
            computers: Some(1),
        };
        let made = Some(EmailSignedIn::NewAccount);
        assert_eq!(sign_in::signed_in_says(&account, made), sign_in::NEW_WALLET);
        account.kind = AccountKind::Device;
        assert_eq!(
            sign_in::signed_in_says(&account, made),
            sign_in::NEW_ACCOUNT
        );
        let joined = Some(EmailSignedIn::Joined);
        assert_eq!(sign_in::signed_in_says(&account, joined).0, sign_in::DONE);
    }

    #[test]
    fn the_last_step_names_a_menu_bar_only_where_there_is_one() {
        let finish = STEPS
            .iter()
            .find(|step| step.id == "onboarding-finish")
            .expect("the last step");
        let words = format!("{} {}", finish.heading, finish.lead);
        assert_eq!(words.contains("menu bar"), cfg!(target_os = "macos"));
        assert!(words.contains(crate::APP_NAME));
    }
}
