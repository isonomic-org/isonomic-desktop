// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Account. Signed out, the page is this computer's own identity: a
//! profile kept on this computer, the local ID (`identity.get`), and the
//! recovery kit, saved and restored over the engine's identity calls. An
//! account is local only, or an account on the chain reached through a
//! wallet or a managed email sign-in; signing in goes through the account
//! port, and with an engine that has no account calls the sign-in buttons
//! are drawn disabled with a note. Signed in, the
//! account's own rows replace the sign-in card (`account_signed_in`).
//!
//! The kit's status row says whether the current kit was saved and when
//! (`identity.kit_status`). Settings asks each time
//! it is shown, without blocking the window; the row says "Checking" until
//! the engine answers, and why not if it can't: at once while the engine is
//! not running, asking again once it is back. Dates are the day in UTC.

use std::rc::Rc;
use std::sync::Arc;

use isonomic_proto::identity::KitStatus;

use ui::base::h_flex;
use ui::component::avatar::Avatar;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::copy_button::CopyButton;
use ui::component::setting::{SettingField, SettingItem};
use ui::component::{Disableable as _, Sizable as _};
use ui::extra::common::Tone;
use ui::{App, Context, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window};

use super::super::account_port::{ENGINE_WAITS, NO_SIGN_IN, NO_WALLET, TEST_ACCOUNTS};
use super::super::account_sign_in::{DISPLAY_NAME, PICTURE};
use super::super::data::Loaded;
use super::super::data_account::AccountData;
use super::super::dialogs::account::{self, Which};
use super::super::engine::SettingsEngine;
use super::super::model::SettingsModel;
use super::super::{icons, ids, states, Settings};
use super::{account_signed_in, PageInputs};

/// The page and section the kit's row is in.
pub const PAGE: &str = "account";
pub const SECTION: &str = "Recovery kit";

/// The row's title.
pub const ROW: &str = "Recovery kit";

/// What the row shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KitRow {
    Checking,
    Known(KitStatus),
    Failed(String),
}

impl KitRow {
    /// The line under the row's title.
    pub fn about(&self) -> String {
        match self {
            Self::Checking => "Checking with the engine".into(),
            Self::Known(KitStatus {
                saved_at: Some(at), ..
            }) => format!("Saved {}", day(*at)),
            Self::Known(KitStatus {
                exported_at: Some(at),
                ..
            }) => format!("Shown {}; not yet confirmed as saved", day(*at)),
            Self::Known(_) => "Not saved yet".into(),
            Self::Failed(why) => format!("Could not check: {why}"),
        }
    }

    /// The row's status word.
    pub fn status(&self) -> &'static str {
        match self {
            Self::Checking => "Checking",
            Self::Known(KitStatus {
                saved_at: Some(_), ..
            }) => "Saved",
            Self::Known(_) => "Not saved",
            Self::Failed(_) => "Unknown",
        }
    }
}

impl KitRow {
    /// How the status reads at a glance; never by colour alone, the word
    /// is beside it.
    pub fn tone(&self) -> Tone {
        match self {
            Self::Known(KitStatus {
                saved_at: Some(_), ..
            }) => Tone::Success,
            Self::Known(_) => Tone::Warning,
            Self::Checking | Self::Failed(_) => Tone::Neutral,
        }
    }
}

impl Settings {
    /// Ask the engine for the kit's status now, and show it in its row. A
    /// known status stays on show until the new answer comes; an ask still
    /// waiting is dropped, so an older answer never replaces a newer one.
    ///
    /// While the engine is not running nothing is asked: the row says so
    /// at once, and Settings asks again when the engine is back.
    pub fn follow_kit(&mut self, engine: Arc<dyn SettingsEngine>, cx: &mut Context<Self>) {
        if self.offline() {
            self.kit_ask = None;
            if !matches!(self.kit, Some(KitRow::Known(_))) {
                self.kit = Some(KitRow::Failed("the engine is not running".into()));
            }
            cx.notify();
            return;
        }
        if !matches!(self.kit, Some(KitRow::Known(_))) {
            self.kit = Some(KitRow::Checking);
            cx.notify();
        }
        let asked = engine.kit_status();
        self.kit_ask = Some(cx.spawn(async move |view, cx| {
            let row = match asked.await {
                Ok(status) => KitRow::Known(status),
                Err(why) => KitRow::Failed(why),
            };
            let _ = view.update(cx, |view, cx| {
                view.kit = Some(row);
                cx.notify();
            });
        }));
    }

    /// What the kit's row shows, once Settings follows the engine.
    pub fn kit(&self) -> Option<&KitRow> {
        self.kit.as_ref()
    }
}

/// Under the note about passwords, without an account.
pub const NO_PASSWORD_LOCAL: &str =
    "There is no password. Without an account, this ID can\u{2019}t be recovered if you lose this computer.";

/// The same where a recovery kit can be saved.
pub const NO_PASSWORD_KIT: &str =
    "There is no password. Without an account, only your recovery kit brings this ID to another computer. If you lose this computer and the kit, the ID cannot be recovered.";

/// The same, signed in.
pub const NO_PASSWORD: &str =
    "There is no password. On a new computer, the email or the wallet you sign in with finds your account.";

/// The section with this computer's own identity, signing out and erasing.
pub const THIS_COMPUTER: &str = "This computer";

/// The rows of the section `title`, or `None` when it is not this page's.
/// A section with no rows in the current state is left out.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let signed_in = inputs.account.signed_in().is_some();
    Some(match title {
        "Sign in" if signed_in => Vec::new(),
        "Sign in" => sign_in(inputs),
        "Profile" => vec![picture(inputs), display_name(inputs)],
        THIS_COMPUTER => this_computer(inputs),
        SECTION if !inputs.left_out => Vec::new(),
        SECTION => recovery_kit(inputs),
        other => account_signed_in::items(other, inputs)?,
    })
}

/// A small button on a row: `act` runs on press when `enabled`.
pub(super) fn button(
    id: SharedString,
    label: impl Into<SharedString>,
    enabled: bool,
    act: impl Fn(&mut Window, &mut App) + 'static,
) -> Make {
    let (act, label) = (Rc::new(act), label.into());
    Rc::new(move || {
        let act = Rc::clone(&act);
        Button::new(id.clone())
            .label(label.clone())
            .small()
            .disabled(!enabled)
            .on_click(move |_, window, cx| act(window, cx))
    })
}

/// Makes a row's button, each frame.
pub(super) type Make = Rc<dyn Fn() -> Button>;

/// A button that opens one of Account's dialogs.
pub(super) fn opens(
    inputs: &PageInputs,
    name: &str,
    label: &'static str,
    enabled: bool,
    which: Which,
) -> Make {
    opens_id(inputs, ids::control(PAGE, name), label, enabled, which)
}

/// The same, under the id `id`.
pub(super) fn opens_id(
    inputs: &PageInputs,
    id: SharedString,
    label: &'static str,
    enabled: bool,
    which: Which,
) -> Make {
    let view = inputs.view.clone();
    button(id, label, enabled, move |window, cx| {
        account::open(view.clone(), which.clone(), window, cx)
    })
}

/// Why a way to sign in is off, if one is.
pub fn sign_in_note(account: &AccountData) -> Option<&'static str> {
    match (account.sign_in, account.by_wallet) {
        (false, _) if account.sign_in_unknown => Some(ENGINE_WAITS),
        (false, _) => Some(NO_SIGN_IN),
        (true, false) => Some(NO_WALLET),
        (true, true) => None,
    }
}

/// Signed out: a row for each way in, and why one is off.
fn sign_in(inputs: &PageInputs) -> Vec<SettingItem> {
    let usable = inputs.account.sign_in;
    let email = opens(
        inputs,
        "sign-in.email",
        "Continue with email",
        usable,
        Which::Email,
    );
    let wallet = opens(
        inputs,
        "sign-in.wallet",
        "Connect a wallet",
        usable && inputs.account.by_wallet,
        Which::Wallet,
    );
    let note = sign_in_note(&inputs.account);
    let mut rows = vec![
        SettingItem::new(
            "Email",
            SettingField::render(move |_, _, _| {
                states::findable(ids::control(PAGE, "sign-in"), email().primary())
            }),
        )
        .icon(icons::icon("email"))
        .description("The same identity on your other computers, and a way back in.")
        .keywords(["Sign in", "email", "Account"]),
        SettingItem::new("Wallet", SettingField::render(move |_, _, _| wallet()))
            .icon(icons::icon("keychain"))
            .description("Sign in with a wallet you already have.")
            .keywords(["Sign in", "wallet", "Account"]),
    ];
    let notes: Vec<&'static str> = usable
        .then_some(TEST_ACCOUNTS)
        .into_iter()
        .chain(note)
        .collect();
    if !notes.is_empty() {
        let says = notes.join(" ");
        rows.push(SettingItem::render(move |_, _, _| {
            states::findable(
                ids::control(PAGE, "sign-in.note"),
                states::note("note", says.clone()),
            )
        }));
    }
    rows
}

fn display_name(inputs: &PageInputs) -> SettingItem {
    let (read, write) = (inputs.model.clone(), inputs.model.clone());
    let field = SettingField::input(
        move |cx| SharedString::from(read.read(cx).text(DISPLAY_NAME, "").to_string()),
        // Kept as it is typed: the field shows what is kept, so a name
        // trimmed here would lose the space before its next word.
        move |name, cx| {
            write.update(cx, |model, cx| {
                model.set(DISPLAY_NAME, name.to_string().into(), cx)
            })
        },
    );
    SettingItem::new("Display name", field)
        .icon(icons::icon("user-avatar"))
        .description("Kept on this computer and never sent.")
        .keywords(["Display name", "Profile", "Account"])
}

fn picture(inputs: &PageInputs) -> SettingItem {
    let model = inputs.model.clone();
    let view = inputs.view.clone();
    let choose = button(
        ids::control(PAGE, "picture.choose"),
        "Choose\u{2026}",
        true,
        move |_, cx| {
            let _ = view.update(cx, |view, cx| view.choose_picture(cx));
        },
    );
    let field = SettingField::render(move |_, _, cx| {
        h_flex()
            .gap_2()
            .child(account_avatar(model.read(cx)))
            .child(choose())
    });
    SettingItem::new("Picture", field)
        .icon(icons::icon("image"))
        .description("Kept on this computer and never sent.")
        .keywords(["Picture", "Profile", "Account"])
}

fn local_id(inputs: &PageInputs) -> SettingItem {
    let id = ids::control(PAGE, "local-id");
    let title = "Local ID";
    if inputs.engine.is_none() {
        return states::not_available(id, title, "This needs the engine.")
            .keywords([title, "Account"]);
    }
    let view = inputs.view.clone();
    let identity = inputs.account.identity.clone();
    let field = SettingField::render(move |_, _, _| match &identity {
        Loaded::Ready(identity) => h_flex()
            .gap_2()
            .child(states::findable(
                id.clone(),
                ui::div().child(crate::first_run::shortened(&identity.id)),
            ))
            .child(
                CopyButton::new(ids::part(&id, "copy"))
                    .value(identity.id.clone())
                    .tooltip("Copy"),
            )
            .into_any_element(),
        Loaded::Waiting => states::loading(id.clone(), "Local ID").into_any_element(),
        Loaded::Failed(why) => {
            let view = view.clone();
            states::failed(
                id.clone(),
                why.clone(),
                Rc::new(move |_, cx| {
                    let _ = view.update(cx, |view, cx| view.load_account(cx));
                }),
            )
            .into_any_element()
        }
    });
    SettingItem::new(title, field)
        .icon(icons::icon("laptop"))
        .description("This computer\u{2019}s own identity. Copy gives the whole of it.")
        .keywords([title, "identity", "Account"])
}

fn recovery_kit(inputs: &PageInputs) -> Vec<SettingItem> {
    let Some(row) = inputs.kit.clone() else {
        // Settings was given no engine to ask.
        return vec![states::not_available(
            ids::section(PAGE, SECTION),
            ROW,
            "This needs the engine.",
        )
        .keywords([ROW, "Account"])];
    };
    let about = row.about();
    let field = SettingField::render(move |_, _, cx| {
        let badge = states::badge("badge", row.status(), row.tone(), cx);
        let id = ids::section(PAGE, SECTION);
        states::findable(
            id.clone(),
            states::findable(ids::part(&id, "status"), badge),
        )
    });
    let usable = !inputs.offline;
    let save = opens(
        inputs,
        "recovery-kit.save",
        "Save recovery kit",
        usable,
        Which::Kit,
    );
    let restore = opens(
        inputs,
        "recovery-kit.restore",
        "Use my recovery kit",
        usable,
        Which::Restore,
    );
    vec![
        SettingItem::new(ROW, field).description(about).keywords([
            "Account",
            "Recovery kit",
            "recovery words",
        ]),
        SettingItem::new(
            "Save recovery kit",
            SettingField::render(move |_, _, _| save()),
        )
        .description("24 words to write down, and a file to keep.")
        .keywords(["Save recovery kit", "Account"]),
        SettingItem::new(
            "I have a recovery kit",
            SettingField::render(move |_, _, _| restore()),
        )
        .description("Bring my account to this computer.")
        .keywords(["I have a recovery kit", "restore", "Account"]),
        states::later(
            ids::control(PAGE, "make-new-kit"),
            "Make a new kit",
            "Comes in a later version.",
        )
        .keywords(["Make a new kit", "Account"]),
        no_password(inputs),
    ]
}

/// The note about passwords: how a person gets back in.
fn no_password(inputs: &PageInputs) -> SettingItem {
    let says = match inputs.account.signed_in() {
        Some(_) => NO_PASSWORD,
        None if inputs.left_out => NO_PASSWORD_KIT,
        None => NO_PASSWORD_LOCAL,
    };
    SettingItem::render(move |_, _, _| {
        states::findable(
            ids::control(PAGE, "no-password-note"),
            states::note("alert", says),
        )
    })
    .keywords(["password", "Account"])
}

/// This computer's identity, then signing out, closing the account and
/// erasing the identity. Under the recovery kit, the note on passwords
/// goes with the kit (`show_left_out`).
fn this_computer(inputs: &PageInputs) -> Vec<SettingItem> {
    let mut rows = vec![local_id(inputs)];
    if !inputs.left_out {
        rows.push(no_password(inputs));
    }
    rows.extend(account_signed_in::danger_zone(inputs));
    // `identity.erase` does not exist in the engine yet.
    rows.push(
        states::not_available(
            ids::control(PAGE, "erase-identity"),
            "Erase this identity from this computer",
            "This needs an engine update.",
        )
        .keywords(["Erase this identity", THIS_COMPUTER, "Account"]),
    );
    rows
}

/// "Nov 14, 2026": the UTC day of `secs` after the Unix epoch.
pub fn day(secs: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // Days to a civil date in the proleptic Gregorian calendar, counted in
    // 400-year eras that start on 1 March, so a leap day ends its year.
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{} {d}, {y}", MONTHS[(m - 1) as usize])
}

/// The person's picture and name, as Account keeps them: also the window
/// bar's.
pub(crate) fn account_avatar(model: &SettingsModel) -> Avatar {
    let name = model.text(DISPLAY_NAME, "").trim().to_string();
    let avatar = Avatar::new().name(name);
    match model.value(PICTURE).and_then(|v| v.as_str()) {
        Some(path) => avatar.src(std::path::PathBuf::from(path)),
        None => avatar,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_read_as_the_calendar_does() {
        assert_eq!(day(0), "Jan 1, 1970");
        // 2026-11-14 12:00 UTC.
        assert_eq!(day(1_794_657_600), "Nov 14, 2026");
        // A leap day, and the last second of a year.
        assert_eq!(day(1_709_164_800), "Feb 29, 2024");
        assert_eq!(day(1_798_761_599), "Dec 31, 2026");
    }

    #[test]
    fn the_row_says_what_the_engine_knows() {
        let saved = KitRow::Known(KitStatus {
            saved_at: Some(1_794_657_600),
            exported_at: Some(1_794_650_000),
        });
        assert_eq!(
            (saved.about().as_str(), saved.status()),
            ("Saved Nov 14, 2026", "Saved")
        );
        let shown = KitRow::Known(KitStatus {
            saved_at: None,
            exported_at: Some(1_794_657_600),
        });
        assert_eq!(shown.status(), "Not saved");
        assert!(shown.about().starts_with("Shown Nov 14, 2026"));
        let never = KitRow::Known(KitStatus::default());
        assert_eq!(
            (never.about().as_str(), never.status()),
            ("Not saved yet", "Not saved")
        );
        let failed = KitRow::Failed("the engine is not running".into());
        assert_eq!(failed.status(), "Unknown");
        assert!(failed.about().contains("the engine is not running"));
    }
}
