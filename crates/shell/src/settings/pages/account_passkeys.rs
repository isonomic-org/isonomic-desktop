// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The passkeys among Account's sign-in methods, when signed in: a row for
//! each with Remove, and one to add another. The system asks for the
//! fingerprint or the face on our web page, never this window.

use std::rc::Rc;

use ui::base::h_flex;
use ui::component::setting::{SettingField, SettingItem};
use ui::{Context, ParentElement as _, SharedString, Styled as _};

use super::super::account_passkey::ADD;
use super::super::account_port::Passkey;
use super::super::data::Loaded;
use super::super::dialogs::confirm;
use super::super::{ids, states, Settings};
use super::account::{button, day, PAGE};
use super::{slug, PageInputs};

/// Under "Passkey" while there is nothing else to say.
pub const ABOUT: &str = "Sign in with your fingerprint or your face. \
     A passkey is optional: it is one more way in to this account, and never makes a new one.";
const WAITS: &str = "Add your passkey in your browser. This page follows when you are done there.";

/// What a press does.
type Act = fn(&mut Settings, &mut Context<Settings>);

/// The passkeys' rows.
pub fn items(inputs: &PageInputs) -> Vec<SettingItem> {
    let passkeys = inputs.account.passkeys.ready();
    passkeys
        .into_iter()
        .flatten()
        .map(|passkey| one(passkey, inputs))
        .chain([add(inputs)])
        .collect()
}

fn one(passkey: &Passkey, inputs: &PageInputs) -> SettingItem {
    let view = inputs.view.clone();
    let id = passkey.id.clone();
    let remove = button(
        ids::control(PAGE, &format!("passkeys.{}.remove", slug(&id))),
        "Remove",
        inputs.account.busy.is_none(),
        move |window, cx| {
            let (view, id) = (view.clone(), id.clone());
            confirm::open(
                ids::control(PAGE, "passkey.remove-dialog"),
                "Remove this passkey?",
                "It will no longer sign in to your account. \
                 Your browser or password manager may keep its own copy, which you can delete there.",
                "Remove",
                Rc::new(move |_, cx| {
                    let _ = view.update(cx, |view, cx| view.remove_passkey(id.clone(), cx));
                }),
                window,
                cx,
            )
        },
    );
    SettingItem::new(
        SharedString::from(passkey.name.clone()),
        SettingField::render(move |_, _, _| remove()),
    )
    .description(SharedString::from(format!(
        "Passkey, added {}",
        day(passkey.added_at)
    )))
    .keywords(["Passkey", "Sign-in methods", "Account"])
}

fn add(inputs: &PageInputs) -> SettingItem {
    let account = &inputs.account;
    let waiting = account.busy == Some(ADD);
    let says: SharedString = match (&account.passkey_said, &account.passkeys) {
        _ if waiting => WAITS.into(),
        (Some(why), _) => why.clone().into(),
        (None, Loaded::Failed(why)) => format!("Your passkeys could not be read. {why}").into(),
        (None, _) => ABOUT.into(),
    };
    let press = |name: &str, label, enabled, act: Act| {
        let view = inputs.view.clone();
        button(ids::control(PAGE, name), label, enabled, move |_, cx| {
            let _ = view.update(cx, act);
        })
    };
    let field = if waiting {
        let open = account.passkey_page.is_some();
        let again = press("passkey.again", "Open the page again", open, |view, cx| {
            view.open_passkey_page(cx)
        });
        let cancel = press("passkey.cancel", "Cancel", true, |view, cx| {
            view.cancel_passkey(cx)
        });
        SettingField::render(move |_, _, _| {
            states::findable(
                ids::control(PAGE, "passkey.waiting"),
                h_flex().gap_2().child(again()).child(cancel()),
            )
        })
    } else {
        let add = press(
            "passkey.add",
            "Add a passkey",
            account.busy.is_none(),
            |view, cx| view.add_passkey(cx),
        );
        SettingField::render(move |_, _, _| add())
    };
    SettingItem::new("Passkey", field)
        .description(says)
        .keywords(["Passkey", "fingerprint", "Sign-in methods", "Account"])
}
