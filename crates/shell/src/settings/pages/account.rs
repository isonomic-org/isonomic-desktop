// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Account. Signed out, the page is this computer's own identity: a
//! profile kept on this computer and the local ID (`identity.get`). An
//! account is local only, or an account on the chain reached through a
//! wallet or a managed email sign-in; signing in goes through the account
//! port, and with an engine that has no account calls the sign-in buttons
//! are drawn disabled with a note. Signed in, the
//! account's own rows replace the sign-in card (`account_signed_in`).
//! Dates are the day in UTC.

use std::rc::Rc;

use ui::base::h_flex;
use ui::component::avatar::Avatar;
use ui::component::button::{Button, ButtonVariants as _};
use ui::component::copy_button::CopyButton;
use ui::component::setting::{SettingField, SettingItem};
use ui::component::{Disableable as _, Sizable as _};
use ui::{App, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window};

use super::super::account_port::{
    test_accounts_note, ENGINE_WAITS, NO_SIGN_IN, NO_WALLET, SIGN_OUT_PENDING,
};
use super::super::account_sign_in::{DISPLAY_NAME, PICTURE};
use super::super::data::Loaded;
use super::super::data_account::AccountData;
use super::super::dialogs::account::{self, Which};
use super::super::model::SettingsModel;
use super::super::{icons, ids, states};
use super::{account_signed_in, PageInputs};

/// The page.
pub const PAGE: &str = "account";

/// Under the note about passwords, without an account.
pub const NO_PASSWORD_LOCAL: &str =
    "There is no password. Without an account, this ID can\u{2019}t be recovered if you lose this computer.";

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
    if account.sign_out_pending {
        return Some(SIGN_OUT_PENDING);
    }
    match (account.sign_in, account.by_wallet) {
        (false, _) if account.sign_in_unknown => Some(ENGINE_WAITS),
        (false, _) => Some(NO_SIGN_IN),
        (true, false) => Some(NO_WALLET),
        (true, true) => None,
    }
}

/// Signed out: a row for each way in, and why one is off.
fn sign_in(inputs: &PageInputs) -> Vec<SettingItem> {
    if inputs.account.sign_out_pending {
        let retry = opens(
            inputs,
            "sign-out.retry",
            "Retry sign-out",
            inputs.account.busy.is_none(),
            Which::SignOut,
        );
        return vec![SettingItem::new(
            "Sign-out pending",
            SettingField::render(move |_, _, _| retry()),
        )
        .description(SIGN_OUT_PENDING)];
    }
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
        .then(test_accounts_note)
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

/// The note about passwords: how a person gets back in.
fn no_password(inputs: &PageInputs) -> SettingItem {
    let says = match inputs.account.signed_in() {
        Some(_) => NO_PASSWORD,
        None if inputs.account.sign_out_pending => SIGN_OUT_PENDING,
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
/// erasing the identity.
fn this_computer(inputs: &PageInputs) -> Vec<SettingItem> {
    let mut rows = vec![local_id(inputs), no_password(inputs)];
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
}
