// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Account's rows when this computer is signed in: the account's address
//! and where it stands on the chain, its sign-in methods, its computers,
//! exporting its record, and signing out or closing it. Each comes from
//! the account port, so none is reached in a build without it.

use std::rc::Rc;

use ui::base::h_flex;
use ui::component::alert::Alert;
use ui::component::copy_button::CopyButton;
use ui::component::setting::{SettingField, SettingItem};
use ui::extra::common::Tone;
use ui::extra::explained_tooltip::ExplainedTooltip;
use ui::{ParentElement as _, SharedString, Styled as _};

use super::super::account_port::{leaving, AccountInfo, AccountKind, ChainStatus, NOT_YET};
use super::super::dialogs::{account::Which, confirm};
use super::super::{icons, ids, states};
use super::account::{button, day, opens, PAGE};
use super::PageInputs;

/// The section with the account's address and where it stands.
pub const YOUR_ACCOUNT: &str = "Your account";

/// Why a wallet account has no Unlink.
pub const OWN_WALLET: &str =
    "This account lives at this wallet's address, so it can't be unlinked.";

/// What the built-in wallet is.
pub const BUILT_IN: &str =
    "Isonomic\u{2019}s built-in wallet. This computer\u{2019}s own key signs for it.";

/// The rows of the signed-in sections; `None` when `title` is not one.
pub fn items(title: &str, inputs: &PageInputs) -> Option<Vec<SettingItem>> {
    let Some(account) = inputs.account.signed_in().cloned() else {
        return matches!(
            title,
            YOUR_ACCOUNT | "Sign-in methods" | "Computers" | "Your data"
        )
        .then(Vec::new);
    };
    Some(match title {
        YOUR_ACCOUNT => account_rows(&account),
        "Sign-in methods" => methods(&account, inputs),
        "Computers" => vec![computers(&account, inputs)],
        "Your data" => your_data(inputs),
        _ => return None,
    })
}

fn account_rows(account: &AccountInfo) -> Vec<SettingItem> {
    let address = account.address.clone();
    let id = ids::control(PAGE, "address");
    let address_row = SettingItem::new(
        "Account address",
        SettingField::render(move |_, _, _| {
            h_flex()
                .gap_2()
                .child(states::findable(
                    id.clone(),
                    ui::div().child(crate::first_run::shortened(&address)),
                ))
                .child(
                    CopyButton::new(ids::part(&id, "copy"))
                        .value(address.clone())
                        .tooltip("Copy"),
                )
        }),
    )
    .icon(icons::icon("account"))
    .keywords(["Account address", "Account"]);
    let chain = account.chain;
    let tone = match chain {
        ChainStatus::OnChain => Tone::Success,
        ChainStatus::ForkFound => Tone::Danger,
        ChainStatus::NotOnChainYet | ChainStatus::Checking | ChainStatus::Paused => Tone::Neutral,
    };
    let status = SettingItem::new(
        "Status",
        SettingField::render(move |_, _, cx| {
            let badge = states::badge("badge", chain.words(), tone, cx);
            let tooltip =
                ExplainedTooltip::new("tooltip", badge, chain.words()).body(chain.explained());
            states::findable(ids::control(PAGE, "chain-status"), tooltip)
        }),
    )
    .keywords(["Status", "chain", "Account"]);
    let kind = match account.kind {
        AccountKind::Device => "Email account",
        AccountKind::Wallet => "Wallet account",
        AccountKind::BuiltIn => "Isonomic wallet",
    };
    let kind_line = format!("{kind}, created {}", day(account.created_at));
    let kind_row = SettingItem::new(
        "Kind",
        SettingField::render(move |_, _, _| {
            states::findable(
                ids::control(PAGE, "kind"),
                ui::div().child(kind_line.clone()),
            )
        }),
    )
    .keywords(["Kind", "Account"]);
    let mut rows = Vec::new();
    if chain == ChainStatus::ForkFound {
        rows.push(SettingItem::render(move |_, _, _| {
            states::findable(
                ids::control(PAGE, "fork-found"),
                Alert::error("alert", ChainStatus::ForkFound.explained()),
            )
        }));
    }
    rows.extend([address_row, status, kind_row]);
    rows
}

fn methods(account: &AccountInfo, inputs: &PageInputs) -> Vec<SettingItem> {
    let view = inputs.view.clone();
    let serves = inputs.account.serves;
    let email = match &account.email {
        Some(address) => {
            // Only a wallet account's email can change or go: an email
            // account's is how it signs in, and the engine can't change it.
            let own = account.kind == AccountKind::Wallet;
            let (changes, removes) = (own && serves.change_email, own && serves.remove_email);
            let change = opens(inputs, "email.change", "Change", changes, Which::Email);
            let remove = button(
                ids::control(PAGE, "email.remove"),
                "Remove",
                removes,
                move |window, cx| {
                    let view = view.clone();
                    confirm::open(
                        ids::control(PAGE, "email.remove-dialog"),
                        "Remove this email?",
                        "It will no longer find your account.",
                        "Remove",
                        Rc::new(move |_, cx| {
                            let _ = view.update(cx, |view, cx| view.remove_email(cx));
                        }),
                        window,
                        cx,
                    )
                },
            );
            SettingItem::new(
                "Email",
                SettingField::render(move |_, _, _| {
                    h_flex().gap_2().child(change()).child(remove())
                }),
            )
            .description(match inputs.account.why_failed("email.remove") {
                Some(why) => SharedString::from(format!("{address}. {why}")),
                None if changes && removes => {
                    format!("{address}. Your wallet signs in without it.").into()
                }
                None if own => format!("{address}. Changing or removing it: {NOT_YET}").into(),
                None => {
                    format!("{address}. It is how this account signs in. Changing it: {NOT_YET}")
                        .into()
                }
            })
        }
        None => {
            let add = opens(
                inputs,
                "email.add",
                "Add an email",
                serves.add_email,
                Which::Email,
            );
            SettingItem::new("Email", SettingField::render(move |_, _, _| add())).description(
                SharedString::from(match serves.add_email {
                    true => "No email finds this account yet. Adding one lets it sign in too."
                        .to_owned(),
                    false => format!("No email finds this account. Adding one: {NOT_YET}"),
                }),
            )
        }
    };
    let view = inputs.view.clone();
    let wallet = match (&account.wallet, account.kind) {
        (Some(address), AccountKind::Wallet) => SettingItem::new(
            "Wallet",
            SettingField::render(|_, _, _| {
                states::findable(
                    ids::control(PAGE, "wallet.unlink"),
                    ui::div().child(OWN_WALLET),
                )
            }),
        )
        .description(SharedString::from(address.clone())),
        // A wallet linked to an email account or a built-in wallet.
        (Some(address), AccountKind::Device | AccountKind::BuiltIn) => {
            let unlink = button(
                ids::control(PAGE, "wallet.unlink"),
                "Unlink",
                serves.unlink_wallet,
                move |window, cx| {
                    let view = view.clone();
                    confirm::open(
                        ids::control(PAGE, "wallet.unlink-dialog"),
                        "Unlink this wallet?",
                        "It will no longer sign in to your account.",
                        "Unlink",
                        Rc::new(move |_, cx| {
                            let _ = view.update(cx, |view, cx| view.unlink_wallet(cx));
                        }),
                        window,
                        cx,
                    )
                },
            );
            SettingItem::new("Wallet", SettingField::render(move |_, _, _| unlink())).description(
                match inputs.account.why_failed("wallet.unlink") {
                    Some(why) => SharedString::from(format!("{address}. {why}")),
                    None if serves.unlink_wallet => address.clone().into(),
                    None => format!("{address}. Unlinking it: {NOT_YET}").into(),
                },
            )
        }
        (None, AccountKind::BuiltIn) => SettingItem::new(
            "Wallet",
            SettingField::render(|_, _, _| {
                states::findable(
                    ids::control(PAGE, "wallet.built-in"),
                    ui::div().child(BUILT_IN),
                )
            }),
        )
        .description(SharedString::from(account.address.clone())),
        (None, _) => {
            // Linking needs `account.wallet_link`, not the sign-in flow.
            let link = opens(inputs, "wallet.link", "Link a wallet", false, Which::Wallet);
            SettingItem::new("Wallet", SettingField::render(move |_, _, _| link())).description(
                SharedString::from(format!(
                    "This links the wallet's address to your account in public, on the chain. {NOT_YET}"
                )),
            )
        }
    };
    vec![
        email
            .icon(icons::icon("email"))
            .keywords(["Email", "Sign-in methods", "Account"]),
        wallet
            .icon(icons::icon("keychain"))
            .keywords(["Wallet", "Sign-in methods", "Account"]),
    ]
}

fn computers(account: &AccountInfo, inputs: &PageInputs) -> SettingItem {
    let view = inputs.view.clone();
    let open = button(
        ids::control(PAGE, "computers"),
        "Open Devices & sync",
        true,
        move |_, cx| {
            let _ = view.update(cx, |view, cx| view.open("devices", cx));
        },
    );
    let count = match account.computers {
        None => "This computer is in this account".to_string(),
        Some(1) => "1 computer in this account".to_string(),
        Some(n) => format!("{n} computers in this account"),
    };
    SettingItem::new(count, SettingField::render(move |_, _, _| open()))
        .icon(icons::icon("devices"))
        .keywords(["Computers", "devices", "Account"])
}

fn your_data(inputs: &PageInputs) -> Vec<SettingItem> {
    let view = inputs.view.clone();
    let export = button(
        ids::control(PAGE, "export"),
        "Export\u{2026}",
        inputs.account.serves.export && inputs.account.busy.is_none(),
        move |_, cx| {
            let _ = view.update(cx, |view, cx| view.export_account(cx));
        },
    );
    const WHAT: &str = "The account record, its key history and its sign-in methods, as one file. \
                        No chats or files.";
    let said = match (
        inputs.account.why_failed("export"),
        &inputs.account.exported,
    ) {
        (Some(why), _) => why.to_owned(),
        (None, Some(at)) => at.clone(),
        (None, None) if inputs.account.serves.export => WHAT.to_owned(),
        (None, None) => format!("{WHAT} {NOT_YET}"),
    };
    let later = |name: &str, title: &'static str| {
        states::later(ids::control(PAGE, name), title, "Comes in a later version.")
            .keywords([title, "Account"])
    };
    vec![
        SettingItem::new(
            "Export account data",
            SettingField::render(move |_, _, _| export()),
        )
        .icon(icons::icon("export"))
        .description(SharedString::from(said))
        .keywords(["Export account data", "Account"]),
        later("sign-in-with-isonomic", "Sign in with Isonomic"),
        later("guardians", "Guardians"),
        later("verified-status", "Verified status"),
    ]
}

/// Sign out and Close account, when signed in.
pub fn danger_zone(inputs: &PageInputs) -> Vec<SettingItem> {
    let Some(account) = inputs.account.signed_in() else {
        return Vec::new();
    };
    let closes = inputs.account.serves.close;
    let idle = inputs.account.busy.is_none();
    let sign_out = opens(inputs, "sign-out", "Sign out\u{2026}", idle, Which::SignOut);
    let close = opens(
        inputs,
        "close",
        "Close account\u{2026}",
        idle && closes,
        Which::Close,
    );
    // Their dialogs can be closed before the answer, so the rows say why too.
    let failed = |action: &str| {
        let why = inputs.account.why_failed(action)?;
        Some(SharedString::from(why.to_owned()))
    };
    vec![
        SettingItem::new(
            "Sign out on this computer",
            SettingField::render(move |_, _, _| sign_out()),
        )
        .icon(icons::icon("logout"))
        .description(failed("sign-out").unwrap_or_else(|| leaving(Some(account)).into()))
        .keywords(["Sign out", "This computer", "Account"]),
        SettingItem::new(
            "Close account",
            SettingField::render(move |_, _, _| close()),
        )
        .icon(icons::icon("trash-can"))
        .description(failed("close").unwrap_or_else(|| match closes {
            true => "Ends the account on every computer.".into(),
            false => format!("Ends the account on every computer. {NOT_YET}").into(),
        }))
        .keywords(["Close account", "This computer", "Account"]),
    ]
}
