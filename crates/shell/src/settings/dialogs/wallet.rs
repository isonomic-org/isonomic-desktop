// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! "Connect a wallet": a phone wallet paired by its QR code. First the
//! person says whether the wallet already has an Isonomic Account; then
//! the code is shown, with this computer's name and key fingerprint, which
//! the wallet's signature names, and the pairing is followed to its end.
//!
//! [`pairing`] draws the code and where the pairing stands; setup's
//! sign-in step draws the same.

use ui::base::v_flex;
use ui::component::button::ButtonVariants as _;
use ui::component::dialog::DialogFooter;
use ui::component::qr_code::QrCode;
use ui::{AnyElement, IntoElement as _, ParentElement as _, SharedString, Styled as _, WeakEntity};

use super::super::account_port::{SignInWith, WalletStatus, NO_SIGN_IN};
use super::super::data::Loaded;
use super::super::data_account::AccountData;
use super::super::wallet_pairing::{PairFor, WalletFlow};
use super::super::{ids, Settings};
use super::account::{action, closing, leave, line, on, Shown, Which};

pub const TITLE: &str = "Connect a wallet";

/// Asked before a pairing begins.
pub const CHOOSE: &str = "Does this wallet already have an Isonomic Account?";
pub const NEW_ACCOUNT: &str = "No, make one with it";
pub const JOIN: &str = "Yes, sign in to it";

/// Beside the QR code while nothing has scanned it.
pub const SCAN: &str = "Scan this code with your phone\u{2019}s wallet. It will ask you to sign \
     for this computer. Your Isonomic Account will be as safe as this wallet. Whoever controls \
     the wallet controls the account.";
pub const SIGN: &str = "Approve the request in your wallet.";
/// Over the code once a wallet scanned it.
const SCANNED: &str = "Scanned";
pub const DECLINED: &str = "You declined in your wallet.";
pub const NO_ANSWER: &str = "No answer from the wallet.";

/// What the code's accessible name says.
const CODE_NAME: &str = "QR code to connect your phone wallet";

/// The pairing's code and where it stands, while it is open, under the
/// part names `qr`, `computer` and the state's; `None` once it ended or
/// before it began.
pub fn pairing(id: &str, flow: &WalletFlow) -> Option<AnyElement> {
    let shown = flow.pairing.ready()?;
    let (name, said): (&str, SharedString) = match &flow.status {
        WalletStatus::Waiting => ("waiting", SCAN.into()),
        WalletStatus::Connected { name, .. } => (
            "connected",
            format!("\u{201c}{name}\u{201d} connected. {SIGN}").into(),
        ),
        WalletStatus::Signing => ("signing", SIGN.into()),
        _ => return None,
    };
    let mut code =
        QrCode::new(ids::part(id, "qr"), shown.uri.clone()).accessibility_label(CODE_NAME);
    // Scanned: it can't be scanned again by mistake.
    if flow.status != WalletStatus::Waiting {
        code = code.cover(ui::div().child(SCANNED));
    }
    let computer = format!(
        "This computer: {}, key {}",
        shown.computer_name, shown.fingerprint
    );
    Some(
        v_flex()
            .gap_3()
            .w_full()
            .items_center()
            .child(code)
            .child(line(ids::part(id, name), said))
            .child(line(ids::part(id, "computer"), computer))
            .into_any_element(),
    )
}

/// The dialog's title, body and buttons, as the flow stands.
pub fn body(view: &WeakEntity<Settings>, data: &AccountData) -> Shown {
    let id = Which::Wallet.id();
    let title: SharedString = TITLE.into();
    let Some(flow) = &data.wallet else {
        return (
            title,
            line(ids::part(&id, "not-available"), NO_SIGN_IN),
            closing(view, &id),
        );
    };
    let cancel = || action(&id, "cancel", "Cancel", leave(view));
    if flow.purpose.is_none() {
        let pair = |name: &str, label: &'static str, purpose: PairFor| {
            action(
                &id,
                name,
                label,
                on(view, move |v, cx| v.pair_wallet(purpose, cx)),
            )
        };
        let footer = DialogFooter::new()
            .child(cancel())
            .child(pair("join", JOIN, PairFor::Join))
            .child(pair("new", NEW_ACCOUNT, PairFor::NewAccount).primary());
        return (title, line(ids::part(&id, "choose"), CHOOSE), footer);
    }
    // Again through "Only this device", which may be on by now.
    let again = || {
        let retry = on(view, |v, cx| v.ask_to_sign_in(SignInWith::Wallet, cx));
        DialogFooter::new()
            .child(cancel())
            .child(action(&id, "again", "Try again", retry).primary())
    };
    match &flow.pairing {
        Loaded::Waiting => {
            return (
                title,
                line(ids::part(&id, "starting"), "Starting\u{2026}"),
                DialogFooter::new().child(cancel()),
            )
        }
        Loaded::Failed(why) => {
            return (title, line(ids::part(&id, "failed"), why.clone()), again())
        }
        Loaded::Ready(_) => {}
    }
    if let Some(open) = pairing(&id, flow) {
        let mut footer = DialogFooter::new().child(cancel());
        if flow.status == WalletStatus::Waiting {
            let copy = on(view, |v, cx| v.copy_wallet_link(cx));
            footer = footer.child(action(&id, "copy", "Copy link", copy));
        }
        return (title, open, footer);
    }
    let (name, said, footer) = match &flow.status {
        WalletStatus::Declined => ("declined", DECLINED.into(), again()),
        WalletStatus::NoAnswer => ("no-answer", NO_ANSWER.into(), again()),
        WalletStatus::Refused(why) => ("refused", why.clone(), closing(view, &id)),
        WalletStatus::Done(address) => (
            "done",
            format!("You\u{2019}re signed in. Your account is {address}."),
            closing(view, &id),
        ),
        // Open: drawn above.
        _ => ("waiting", String::new(), closing(view, &id)),
    };
    (title, line(ids::part(&id, name), said), footer)
}
