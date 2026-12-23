// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The words of onboarding's fourth screen and its later steps. The ID and
//! the models shown are the backend's; the samples kept here
//! (`MODEL_LIST`) are what `backend::Sample` answers with, for tests and
//! drawings.

use crate::settings::account_port::AccountInfo;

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
/// There only for a person who signed in.
pub const PASSKEY: usize = 1;
pub const MODELS: usize = 2;
pub const LINKS: usize = 3;
pub const FINISH: usize = 4;

const ACCOUNT: (&str, &str, &str, usize) = (
    "STEP 2",
    "Sign in",
    "An account is optional: Isonomic works on this Mac without one.",
    2,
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

pub const STEPS: [Step; 5] = [
    // Its heading and its lead are `created`'s: they say what was chosen.
    step("onboarding-created", ACCOUNT, "", "", false, "Continue"),
    step(
        "onboarding-passkey",
        (
            "STEP 2 \u{b7} OPTIONAL",
            "Add a passkey",
            "Sign in with Touch ID next time. You can skip this.",
            2,
        ),
        "Add a passkey",
        "Next time, sign in to your account with Touch ID instead of a code or your wallet.",
        false,
        "Continue",
    ),
    step(
        "onboarding-models",
        (
            "STEP 3 \u{b7} OPTIONAL",
            "Local AI models",
            "Choose which models run on this machine. You can change this any time.",
            3,
        ),
        "Turn on local AI models",
        "Models run on this machine and start only when an app needs them.",
        true,
        "Next step",
    ),
    step(
        "onboarding-links",
        (
            "STEP 4 \u{b7} OPTIONAL",
            "Add integrations",
            "Supercharge your workflow and connect the tools you use every day to your account.",
            4,
        ),
        "Integrations and connected apps",
        "Supercharge your workflow and connect the tool you use every day.",
        true,
        "Next step",
    ),
    step(
        "onboarding-finish",
        (
            "STEP 5",
            "Finish",
            "Set autostart and menu bar options, then launch.",
            5,
        ),
        "Isonomic lives in your menu bar",
        "Closing a window hides it \u{2014} your node keeps running. Only Quit from the menu bar shuts the stack down, in reverse dependency order.",
        false,
        "Finish setup",
    ),
];

/// The words of "Sign in to Isonomic": each way's name, what it means, and
/// its button.
pub mod sign_in {
    use super::{short, AccountInfo};

    pub const TITLE: &str = "Sign in to Isonomic";
    pub const LEAD: &str = "Use your wallet or your email, or stay local. Isonomic works on this Mac either way, and you can sign in later in Settings.";
    pub const LOCAL_LEAD: &str =
        "This build can\u{2019}t sign in yet. Isonomic works on this Mac without an account.";
    pub const RESTORED_LOCAL_LEAD: &str = "Your recovery kit brought your Isonomic ID back to this Mac. This build can\u{2019}t sign in yet, so carry on without an account.";
    pub const RESTORED_LEAD: &str = "Your recovery kit brought your Isonomic ID back to this Mac. Sign in with your wallet or your email, or carry on without.";
    pub const WALLET: (&str, &str, &str) = (
        "Wallet",
        "Your wallet\u{2019}s address becomes your account. It asks you to sign once, with no fee.",
        "Connect wallet",
    );
    pub const EMAIL: (&str, &str, &str) = (
        "Email",
        "You get a six-digit code. There is no password.",
        "Continue with email",
    );
    pub const LOCAL: (&str, &str, &str) = (
        "This Mac only",
        "No account. Your Isonomic ID stays on this Mac.",
        "Stay local",
    );
    pub const NOTE: (&str, &str) = (
        "Signing in happens in your browser",
        "Isonomic opens its sign-in page there, and this window carries on by itself when you are done. Signing in sends none of your chats or files.",
    );
    pub const STAY_FOR_NOW: &str =
        "Stay local for now: everything on this Mac works without an account.";
    pub const OPENING: (&str, &str) = ("Opening your browser", "This takes a moment.");
    pub const WALLET_WAITS: (&str, &str) = (
        "Connect your wallet in your browser",
        "This window carries on by itself when you are done there.",
    );
    pub const EMAIL_WAITS: (&str, &str) = (
        "Sign in with your email in your browser",
        "This window carries on by itself when you are done there.",
    );
    pub const DONE: &str = "You\u{2019}re signed in";

    /// What the person signed in with, for a line of small print.
    pub fn signed_in_with(account: &AccountInfo) -> String {
        match (&account.email, &account.wallet) {
            (Some(email), _) => format!("With {email}"),
            (None, Some(wallet)) => format!("With wallet {}", short(wallet)),
            (None, None) => short(&account.address),
        }
    }
}

/// The words of "Add a passkey".
pub mod passkey {
    pub const OFFER: (&str, &str) = (
        "Passkey",
        "Your browser opens and your Mac asks for Touch ID. The key is kept with your passwords; Isonomic never sees it.",
    );
    pub const ADD: &str = "Add passkey";
    pub const SKIP: &str = "Skip";
    pub const WAITS: (&str, &str) = (
        "Add your passkey in your browser",
        "This window comes back by itself when you are done there.",
    );
    pub const ADDED: (&str, &str) = (
        "Passkey added",
        "You can sign in to your account with it from now on.",
    );
    pub const NOTE: (&str, &str) = (
        "A passkey is optional",
        "It is one more way in to the account you already have, and never makes a new one. You can add or remove it later in Settings under Account.",
    );
}

/// What the step after "Sign in to Isonomic" says: its heading, its lead,
/// the caption over the address, and the note under it.
pub struct Created {
    pub heading: &'static str,
    pub lead: &'static str,
    pub caption: &'static str,
    pub note: &'static str,
}

pub const SIGNED_IN: Created = Created {
    heading: "You\u{2019}re signed in.",
    lead: "This is your account\u{2019}s address. It is the same on every computer you sign in on.",
    caption: "ACCOUNT ADDRESS",
    note: "You can see your account, and sign out, in Settings under Account.",
};
/// Signed in after bringing an ID back from its kit.
pub const SIGNED_IN_RESTORED: Created = Created {
    note: "The kit you used no longer works. This Mac holds the only copy of your keys until you save a new one.",
    ..SIGNED_IN
};
/// Staying local where signing in is not offered at all.
pub const LOCAL_ONLY: Created = Created {
    lead: "This ID is yours in every Isonomic app on this Mac.",
    ..LOCAL
};
pub const LOCAL: Created = Created {
    heading: "Your Isonomic ID",
    lead: "You\u{2019}re staying local: this ID is yours in every Isonomic app on this Mac. You can sign in later in Settings.",
    caption: "ISONOMIC ID \u{b7} MADE ON THIS MAC",
    note: "Its keys are in this Mac\u{2019}s key store, and nowhere else until you save a recovery kit.",
};
pub const RESTORED: Created = Created {
    heading: "Your Isonomic ID is back.",
    lead: "Your recovery kit brought it to this Mac. It is yours in every Isonomic app, as before.",
    caption: "ISONOMIC ID \u{b7} RECOVERED ON THIS MAC",
    note: "The kit you used no longer works. This Mac holds the only copy of your keys until you save a new one.",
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
        "It fits in this Mac\u{2019}s 16 GB of memory, with room for your apps."
    } else {
        "It needs about 24 GB of memory, and this Mac has 16 GB."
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

pub const RESIDENCY: [(&str, &str, bool); 3] = [
    (
        "Start Isonomic at login",
        "Boots minimised to the menu bar. Tier 0\u{2013}1 services start, no windows open, the node begins heartbeating.",
        true,
    ),
    (
        "Allow AI web access",
        "Off means prompts never leave this machine \u{2014} the router hard-stops at local-only. You can flip this from the menu bar at any time.",
        false,
    ),
    (
        "Nightly encrypted snapshots",
        "pg_dump of each app database into the system-backups bucket, encrypted with your workspace key.",
        true,
    ),
];
pub const AFTER: (&str, &str) = (
    "What happens when you finish",
    "Caddy and SQLite come up first, then Postgres, Valkey and SeaweedFS in parallel. Target is all healthy in under 10 seconds. You land on the launcher with an empty apps grid and a link to the store.",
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
}
