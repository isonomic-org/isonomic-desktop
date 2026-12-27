// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Account's sign-in dialogs: an email and its one-time code, connecting a
//! wallet, signing out on this computer, and the typed confirmations of
//! closing the account and removing a computer. Each draws where its flow
//! stands in the view and goes through the account port.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use ui::base::v_flex;
use ui::component::alert::Alert;
use ui::component::button::ButtonVariants as _;
use ui::component::checkbox::Checkbox;
use ui::component::dialog::DialogFooter;
use ui::component::input::{Input, InputEvent, InputState};
use ui::component::Disableable as _;
use ui::extra::typed_confirm_dialog::{ConfirmEvent, TypedConfirmDialog};
use ui::extra::verification_code_field::{CodeEvent, VerificationCodeField};
use ui::{
    div, App, AppContext as _, Entity, FocusHandle, InteractiveElement as _, IntoElement as _,
    ParentElement as _, SharedString, Styled as _, TestSupportExt as _, WeakEntity, Window,
};

use super::super::account_port::{
    leaving, no_mail, EmailSignedIn, SignInWith, WalletStatus, NO_SIGN_IN,
};
use super::super::data::Loaded;
use super::super::data_account::{well_formed, AccountData, ONE_AT_A_TIME};
use super::super::{ids, only_here, Settings};
use crate::dialog_keys::pressable;

use super::account::{action, closing, leave, line, on, open, Shown, Which};

/// What these dialogs keep between frames.
pub struct Parts {
    pub(super) email: Entity<InputState>,
    pub(super) code: Entity<VerificationCodeField>,
    pub(super) typed: Option<Entity<TypedConfirmDialog>>,
    /// Sign out starts on Cancel.
    pub(super) cancel: FocusHandle,
    /// Close account also deletes this computer's data.
    delete: Arc<AtomicBool>,
    /// What came of the typed confirmation.
    pub(super) confirmed: Arc<Mutex<Option<Typed>>>,
    /// What the code field was last told, so it is told once.
    told: Arc<Mutex<(Option<String>, Option<u32>)>>,
}

impl Parts {
    pub fn new(
        view: &WeakEntity<Settings>,
        which: &Which,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let email = cx.new(|cx| InputState::new(window, cx).placeholder("name@example.com"));
        // Continue follows what is typed.
        cx.subscribe(&email, |_, _: &InputEvent, cx| cx.refresh_windows())
            .detach();
        let code = cx.new(|cx| VerificationCodeField::new(6, cx).groups(vec![3, 3]));
        let codes = view.clone();
        cx.subscribe(&code, move |_, event: &CodeEvent, cx| {
            let _ = codes.update(cx, |view, cx| match event {
                CodeEvent::Complete(code) => view.verify_code(code, cx),
                CodeEvent::Resend => {
                    let email = view.account().email.as_ref().map(|f| f.email.clone());
                    if let Some(email) = email {
                        view.send_code(&email, cx);
                    }
                }
            });
        })
        .detach();
        let (delete, confirmed) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)));
        let typed = match which {
            Which::Close => Some(typed_dialog(
                "Close your account?",
                "CLOSE",
                "Close account",
                Vec::new(),
                window,
                cx,
            )),
            Which::Remove(_) => Some(typed_dialog(
                "Remove this computer from your account?",
                "REMOVE",
                "Remove",
                vec!["It leaves the account and can no longer sign in to it.".into()],
                window,
                cx,
            )),
            _ => None,
        };
        if let Some(typed) = &typed {
            let (view, which) = (view.clone(), which.clone());
            let (delete, confirmed) = (Arc::clone(&delete), Arc::clone(&confirmed));
            cx.subscribe(typed, move |_, event: &ConfirmEvent, cx| {
                let outcome = if *event == ConfirmEvent::Confirm {
                    let started = view.update(cx, |view, cx| match &which {
                        Which::Close => view.close_account(delete.load(Ordering::Relaxed), cx),
                        Which::Remove(id) => view.remove_computer(id.clone(), cx),
                        _ => false,
                    });
                    if matches!(started, Ok(true)) {
                        Typed::Started
                    } else {
                        Typed::Refused
                    }
                } else {
                    Typed::Cancelled
                };
                *confirmed.lock().unwrap() = Some(outcome);
                cx.refresh_windows();
            })
            .detach();
        }
        Self {
            email,
            code,
            typed,
            cancel: cx.focus_handle(),
            delete,
            confirmed,
            told: Arc::default(),
        }
    }
}

/// What Close account lists before it is typed.
pub const CLOSE_SAYS: [&str; 5] = [
    "The email address is deleted from the sign-in service and no longer finds the account.",
    "Every computer is signed out.",
    "The address and the dates its keys changed stay on the chain. A chain cannot erase them. \
     They carry no name, no email and no content.",
    "Data on this computer is not touched unless you choose to delete it below.",
    "For a wallet account: the wallet keeps its address. Closing ends its use as an Isonomic Account.",
];

fn typed_dialog(
    title: &'static str,
    word: &'static str,
    action: &'static str,
    says: Vec<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<TypedConfirmDialog> {
    cx.new(|cx| {
        let mut dialog = TypedConfirmDialog::new(title, word, action, window, cx);
        dialog.set_consequences(says, cx);
        dialog
    })
}

/// Said at the code itself when it did not sign the person in.
const CODE_FAILED: &str = "You weren\u{2019}t signed in.";
const NOT_ADDED: &str = "Your email wasn\u{2019}t added.";
/// Said where signing out can't delete the data on this computer.
pub const KEEPS_DATA: &str = "Deleting the data on this computer isn\u{2019}t available yet.";

const EMAIL_TITLE: &str = "Sign in with email";
const WALLET_TITLE: &str = "Connect a wallet";
const ADD_TITLE: &str = "Add an email";

/// The email step's title: its flow's, or before one starts (while "Only
/// this device" is asked), whether signed in.
pub fn email_title(data: &AccountData) -> &'static str {
    let adding = match &data.email {
        Some(flow) => flow.adding,
        None => data.signed_in().is_some(),
    };
    if adding {
        ADD_TITLE
    } else {
        EMAIL_TITLE
    }
}

/// The body of the dialog `which`.
pub fn body(
    which: &Which,
    view: &WeakEntity<Settings>,
    data: &AccountData,
    parts: &Parts,
    cx: &mut App,
) -> Shown {
    if let Some(only) = &data.only_here {
        match which {
            Which::Email => return only_here::body(which, email_title(data).into(), view, only),
            Which::Wallet => return only_here::body(which, WALLET_TITLE.into(), view, only),
            _ => {}
        }
    }
    match which {
        Which::Email => email(view, data, parts, cx),
        Which::Wallet => wallet(view, data),
        Which::SignOut => sign_out(view, data, parts, cx),
        _ => typed(which, view, data, parts, cx),
    }
}

fn email(view: &WeakEntity<Settings>, data: &AccountData, parts: &Parts, cx: &mut App) -> Shown {
    let id = Which::Email.id();
    let title: SharedString = email_title(data).into();
    let Some(flow) = &data.email else {
        return (
            title,
            line(ids::part(&id, "not-available"), NO_SIGN_IN),
            closing(view, &id),
        );
    };
    if let Some(done) = flow.done {
        let said = match done {
            EmailSignedIn::NewAccount => {
                "You\u{2019}re signed in. Your account is not on the chain yet."
            }
            EmailSignedIn::SignedIn => "You\u{2019}re signed in.",
            EmailSignedIn::Joined => "You\u{2019}re signed in. This computer is in your account.",
            EmailSignedIn::Added => "Your email is added. It also signs in to this account now.",
        };
        return (
            title,
            line(ids::part(&id, "signed-in"), said),
            closing(view, &id),
        );
    }
    let mut body = v_flex().gap_3().w_full();
    if let Some(why) = &flow.error {
        body = body.child(
            div()
                .id(ids::part(&id, "error"))
                .test_support()
                .child(Alert::error("alert", why.clone())),
        );
    }
    let Some(_) = flow.sent else {
        let typed = parts.email.read(cx).value().to_string();
        let ok = well_formed(&typed);
        body = body.child(Input::new(&parts.email));
        // A code went out moments ago: the next one waits its turn.
        let wait = flow.resend_in(Instant::now());
        if wait > 0 {
            body = body.child(line(
                ids::part(&id, "wait"),
                format!("You can send another code in {wait} seconds."),
            ));
        }
        let footer = DialogFooter::new().child(closing_button(view, &id)).child(
            action(
                &id,
                "continue",
                if flow.error.is_some() {
                    "Try again"
                } else {
                    "Continue"
                },
                {
                    let email = parts.email.clone();
                    let view = view.clone();
                    move |_, cx| {
                        let typed = email.read(cx).value().to_string();
                        let _ = view.update(cx, |v, cx| v.send_code(&typed, cx));
                    }
                },
            )
            .primary()
            .disabled(!ok || flow.busy || wait > 0),
        );
        return (title, body.into_any_element(), footer);
    };
    // Tell the code field what changed, once each.
    let resend = flow.resend_in(Instant::now()) as u32;
    let mut told = parts.told.lock().unwrap();
    if told.0 != flow.code_error {
        told.0 = flow.code_error.clone();
        // The field has one line and cuts a longer reason off: the whole
        // of it is said below.
        let failed = if flow.adding { NOT_ADDED } else { CODE_FAILED };
        let error = flow.code_error.as_ref().map(|_| failed.into());
        parts
            .code
            .update(cx, |field, cx| field.set_error(error, cx));
    }
    if told.1 != Some(resend) {
        told.1 = Some(resend);
        parts
            .code
            .update(cx, |field, cx| field.set_resend_in(Some(resend), cx));
    }
    parts
        .code
        .update(cx, |field, cx| field.set_checking(flow.busy, cx));
    body = body
        .child(line(
            ids::part(&id, "code-sent"),
            match &flow.shown {
                Some(code) => no_mail(&flow.email, code),
                None => format!("We sent a 6-digit code to {}.", flow.email),
            },
        ))
        .child(
            div()
                .id(ids::part(&id, "code"))
                .test_support()
                .child(parts.code.clone()),
        );
    if let Some(why) = &flow.code_error {
        body = body.child(line(ids::part(&id, "code-error"), why.clone()));
    }
    let footer = DialogFooter::new()
        .child(closing_button(view, &id).disabled(flow.checking))
        .child(
            action(
                &id,
                "different",
                "Use a different email",
                on(view, |v, cx| v.email_back(cx)),
            )
            .disabled(flow.checking),
        );
    (title, body.into_any_element(), footer)
}

/// Cancel, which changes nothing.
fn closing_button(
    view: &WeakEntity<Settings>,
    dialog: &SharedString,
) -> ui::component::button::Button {
    action(dialog, "cancel", "Cancel", leave(view))
}

fn wallet(view: &WeakEntity<Settings>, data: &AccountData) -> Shown {
    let id = Which::Wallet.id();
    let title: SharedString = WALLET_TITLE.into();
    let Some(flow) = &data.wallet else {
        return (
            title,
            line(ids::part(&id, "not-available"), NO_SIGN_IN),
            closing(view, &id),
        );
    };
    let again = || {
        DialogFooter::new().child(closing_button(view, &id)).child(
            action(
                &id,
                "again",
                "Try again",
                on(view, |v, cx| v.ask_to_sign_in(SignInWith::Wallet, cx)),
            )
            .primary(),
        )
    };
    let code = match &flow.page {
        Loaded::Ready(page) => page.code.as_ref(),
        Loaded::Waiting => {
            return (
                title,
                line(ids::part(&id, "starting"), "Starting\u{2026}"),
                closing(view, &id),
            );
        }
        Loaded::Failed(why) => {
            return (title, line(ids::part(&id, "failed"), why.clone()), again())
        }
    };
    let (name, said, footer) = match &flow.status {
        WalletStatus::Waiting => (
            "waiting",
            format!(
                "Connect your wallet in your browser.{} It will ask you to prove its address is \
                 yours. Your Isonomic Account will be as safe as this wallet. Whoever controls \
                 the wallet controls the account.",
                code.map_or_else(String::new, |code| format!(
                    " Check that the page shows {code}."
                ))
            ),
            DialogFooter::new()
                .child(closing_button(view, &id))
                .child(action(
                    &id,
                    "page-again",
                    "Open the page again",
                    on(view, |v, cx| v.open_wallet_page(cx)),
                )),
        ),
        WalletStatus::Declined => ("declined", "You declined in your wallet.".into(), again()),
        WalletStatus::NoAnswer => ("no-answer", "No answer from the wallet.".into(), again()),
        WalletStatus::Refused(why) => ("refused", why.clone(), closing(view, &id)),
        WalletStatus::Done(address) => (
            "done",
            format!("You\u{2019}re signed in. Your account is {address}."),
            closing(view, &id),
        ),
    };
    (title, line(ids::part(&id, name), said), footer)
}

fn sign_out(view: &WeakEntity<Settings>, data: &AccountData, parts: &Parts, cx: &mut App) -> Shown {
    let id = Which::SignOut.id();
    let title: SharedString = "Sign out on this computer".into();
    let Some(flow) = &data.sign_out else {
        let said = match (&data.busy, data.why_failed("sign-out")) {
            (Some(_), _) => "Signing out\u{2026}".to_string(),
            (None, Some(why)) => why.to_string(),
            (None, None) => "This computer is signed out.".to_string(),
        };
        return (
            title,
            line(ids::part(&id, "result"), said),
            closing(view, &id),
        );
    };
    let guard = view.upgrade().is_some_and(|v| v.read(cx).kit_guard());
    let delete = flow.delete_data;
    let choice = |name: &str, label: &'static str, on_delete: bool| {
        let view = view.clone();
        Checkbox::new(ids::part(&id, name))
            .label(label)
            .checked(delete == on_delete)
            .disabled(on_delete && !data.serves.delete_data)
            .on_click(move |_, _, cx| {
                let _ = view.update(cx, |v, cx| v.sign_out_deletes(on_delete, cx));
            })
    };
    let mut body = v_flex()
        .gap_3()
        .w_full()
        .child(leaving(data.signed_in()))
        .child(choice("keep-data", "Keep my data on this computer", false))
        .child(choice(
            "delete-data",
            "Delete all Isonomic data on this computer",
            true,
        ));
    body = body.child(if delete {
        "Everything Isonomic keeps on this computer is deleted."
    } else {
        "Chats, files, memory, models, connectors and backups stay and keep working."
    });
    if !data.serves.delete_data {
        body = body.child(line(ids::part(&id, "keeps-data"), KEEPS_DATA));
    }
    if flow.blocked {
        body = body.child(line(ids::part(&id, "blocked"), ONE_AT_A_TIME));
    }
    let footer = DialogFooter::new().child(closing_button(view, &id).track_focus(&parts.cancel));
    let footer = if guard {
        body = body.child(line(
            ids::part(&id, "kit-guard"),
            "Save your recovery kit first. This is the only computer in your account.",
        ));
        let release = leave(view);
        let view = view.clone();
        footer.child(action(
            &id,
            "save-kit",
            "Save recovery kit",
            move |window, cx| {
                release(window, cx);
                open(view.clone(), Which::Kit, window, cx);
            },
        ))
    } else {
        footer.child(action(&id, "confirm", "Sign out", on(view, |v, cx| v.sign_out(cx))).primary())
    };
    (title, body.into_any_element(), footer)
}

fn typed(
    which: &Which,
    view: &WeakEntity<Settings>,
    data: &AccountData,
    parts: &Parts,
    cx: &mut App,
) -> Shown {
    let id = which.id();
    let title: SharedString = match which {
        Which::Close => "Close account".into(),
        _ => "Remove a computer".into(),
    };
    let confirmed = *parts.confirmed.lock().unwrap();
    match confirmed {
        Some(Typed::Cancelled) => {
            return (
                title,
                line(ids::part(&id, "cancelled"), "Nothing was changed."),
                closing(view, &id),
            )
        }
        Some(Typed::Refused) => {
            return (
                title,
                line(
                    ids::part(&id, "refused"),
                    if data.busy.is_some() {
                        ONE_AT_A_TIME
                    } else {
                        "This computer can\u{2019}t be removed now. Nothing was changed."
                    },
                ),
                closing(view, &id),
            )
        }
        Some(Typed::Started) => {
            let action = match which {
                Which::Close => "close",
                _ => "remove",
            };
            let said = match (&data.busy, data.why_failed(action)) {
                (Some(_), _) => "Working\u{2026}".to_string(),
                (None, Some(why)) => why.to_string(),
                (None, None) => "Done.".to_string(),
            };
            return (
                title,
                line(ids::part(&id, "result"), said),
                closing(view, &id),
            );
        }
        None => {}
    }
    let mut body = v_flex().gap_3().w_full();
    if *which == Which::Close {
        body = body.child(super::what_happens(&CLOSE_SAYS));
    }
    if let Some(typed) = &parts.typed {
        body = body.child(
            div()
                .id(ids::part(&id, "typed"))
                .test_support()
                .child(pressable(typed.clone(), cx)),
        );
    }
    if *which == Which::Close {
        let delete = Arc::clone(&parts.delete);
        body = body.child(
            Checkbox::new(ids::part(&id, "delete-data"))
                .label("Also delete all Isonomic data on this computer")
                .checked(delete.load(Ordering::Relaxed))
                .on_click(move |on, window, _| {
                    delete.store(*on, Ordering::Relaxed);
                    window.refresh();
                }),
        );
    }
    (title, body.into_any_element(), DialogFooter::new())
}

/// What came of a typed confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Typed {
    Cancelled,
    /// Confirmed, but not sent: another account change was under way, or
    /// the change is not allowed.
    Refused,
    Started,
}
