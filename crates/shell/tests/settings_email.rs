// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Signing in with an email in Settings, over the scripted account port:
//! a code being checked can't be taken back, so the dialog stays until it
//! is answered, and an answer lost on its way is settled by the account.

// The scripted account port exists only with debug assertions.
#![cfg(debug_assertions)]

extern crate ui as gpui;

use std::sync::Arc;
use std::time::Duration;

use isonomic_app::MemorySettings;
use shell::settings::account_fake::Scripted;
use shell::settings::account_port::{AccountKind, AccountPort as _, ChainStatus, EmailSignedIn};
use shell::settings::data_account::EmailFor;
use shell::settings::dialogs::account::{self, Which};
use shell::settings::dialogs::sign_in;
use shell::settings::Settings;
use ui::test::TestWindowExt as _;
use ui::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, WindowOptions};

const RIGHT: &str = "123456";
const CANCEL: &str = "settings.account.email-dialog.cancel";
const DIFFERENT: &str = "settings.account.email-dialog.different";

/// Settings with the email dialog open and a code sent.
fn at_the_code(
    cx: &mut TestAppContext,
    port: &Arc<Scripted>,
) -> (AnyWindowHandle, Entity<Settings>) {
    let (window, view) = cx.update(|cx| {
        ui::init(cx);
        ui::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| Settings::new(Arc::new(MemorySettings::default()), None, cx))
        })
        .expect("open test window")
    });
    view.update(cx, |view, cx| view.set_account_port(port.clone(), cx));
    cx.run_until_parked();
    let shown = view.downgrade();
    cx.update_window(window, |_, window, cx| {
        account::open(shown, Which::Email, window, cx)
    })
    .unwrap();
    cx.run_until_parked();
    view.update(cx, |v, cx| v.send_code("person@example.com", cx));
    cx.run_until_parked();
    (window, view)
}

fn click(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

/// The dialog's title.
fn title(cx: &mut TestAppContext, view: &Entity<Settings>) -> &'static str {
    view.read_with(cx, |v, _| sign_in::email_title(v.account()))
}

/// What the dialog's sign-in came to; `None` once it is let go.
fn done(cx: &mut TestAppContext, view: &Entity<Settings>) -> Option<Option<EmailSignedIn>> {
    view.read_with(cx, |v, _| v.account().email.as_ref().map(|flow| flow.done))
}

#[ui::test]
fn a_code_being_checked_is_not_left_behind(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default());
    let (window, view) = at_the_code(cx, &port);
    port.hold_email();
    view.update(cx, |v, cx| v.verify_code(RIGHT, cx));
    cx.run_until_parked();
    for way in [CANCEL, DIFFERENT] {
        click(cx, window, way);
        let sent = view.read_with(cx, |v, _| {
            v.account().email.as_ref().is_some_and(|f| f.sent.is_some())
        });
        assert!(sent, "{way}");
    }
    cx.simulate_keystrokes(window, "escape");
    cx.run_until_parked();
    assert_eq!(done(cx, &view), Some(None));
    port.email_answers();
    cx.run_until_parked();
    assert_eq!(done(cx, &view), Some(Some(EmailSignedIn::NewAccount)));
}

#[ui::test]
fn a_code_can_be_left_before_it_is_checked(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default());
    let (window, view) = at_the_code(cx, &port);
    click(cx, window, CANCEL);
    assert_eq!(done(cx, &view), None);
    assert!(!port.calls().contains(&"email_verify".to_string()));
}

#[ui::test]
fn a_lost_answer_is_settled_by_the_account(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default());
    let (_, view) = at_the_code(cx, &port);
    port.hold_email();
    view.update(cx, |v, cx| v.verify_code(RIGHT, cx));
    cx.executor().advance_clock(Duration::from_secs(31));
    cx.run_until_parked();
    assert_eq!(done(cx, &view), Some(Some(EmailSignedIn::NewAccount)));
    assert!(view.read_with(cx, |v, _| v.account().signed_in().is_some()));
}

#[ui::test]
fn a_sign_in_that_ends_after_its_failure_was_said_is_shown(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default());
    let (_, view) = at_the_code(cx, &port);
    view.update(cx, |v, cx| v.verify_code("000000", cx));
    cx.run_until_parked();
    assert_eq!(done(cx, &view), Some(None));
    // The engine finishes on its own, and tells of the change.
    drop(port.email_verify("person@example.com".into(), RIGHT.into()));
    view.update(cx, |v, cx| v.load_account(cx));
    cx.run_until_parked();
    assert_eq!(done(cx, &view), Some(Some(EmailSignedIn::NewAccount)));
}

#[ui::test]
fn a_lost_answer_to_an_added_email_is_settled_by_the_account(cx: &mut TestAppContext) {
    let wallet = Scripted::signed_in_with(AccountKind::Wallet, ChainStatus::NotOnChainYet);
    let port = Arc::new(wallet);
    let (_, view) = at_the_code(cx, &port);
    assert!(
        view.read_with(cx, |v, _| v.account().email.as_ref().unwrap().purpose
            == EmailFor::Add)
    );
    port.hold_email();
    view.update(cx, |v, cx| v.verify_code(RIGHT, cx));
    cx.executor().advance_clock(Duration::from_secs(31));
    cx.run_until_parked();
    assert_eq!(done(cx, &view), Some(Some(EmailSignedIn::Added)));
    let calls = port.calls();
    assert!(!calls.iter().any(|c| c == "email_verify"), "{calls:?}");
}

#[ui::test]
fn the_dialog_keeps_its_title_once_done(cx: &mut TestAppContext) {
    let wallet = Scripted::signed_in_with(AccountKind::Wallet, ChainStatus::NotOnChainYet);
    for (port, said) in [
        (Scripted::default(), "Sign in with email"),
        (wallet, "Add an email"),
    ] {
        let port = Arc::new(port);
        let (_, view) = at_the_code(cx, &port);
        assert_eq!(title(cx, &view), said);
        view.update(cx, |v, cx| v.verify_code(RIGHT, cx));
        cx.run_until_parked();
        assert!(done(cx, &view).is_some_and(|done| done.is_some()), "{said}");
        assert!(view.read_with(cx, |v, _| v.account().signed_in().is_some()));
        assert_eq!(title(cx, &view), said);
    }
}

#[ui::test]
fn a_new_account_by_email_can_be_a_built_in_wallet(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default().built_in());
    let (_, view) = at_the_code(cx, &port);
    view.update(cx, |v, cx| v.verify_code(RIGHT, cx));
    cx.run_until_parked();
    assert_eq!(done(cx, &view), Some(Some(EmailSignedIn::NewAccount)));
    let account = view.read_with(cx, |v, _| v.account().signed_in().cloned());
    let account = account.expect("signed in");
    assert_eq!(account.kind, AccountKind::BuiltIn);
    let said = EmailSignedIn::NewAccount.said(Some(account.kind));
    assert!(said.contains("Isonomic wallet"), "{said}");
}

#[ui::test]
fn a_wallet_account_changes_its_email_with_a_code_to_each_address(cx: &mut TestAppContext) {
    let wallet = Scripted::signed_in_with(AccountKind::Wallet, ChainStatus::NotOnChainYet)
        .with_email("old@example.com")
        .shows_codes();
    let port = Arc::new(wallet);
    // With an email, the email step changes it.
    let (_, view) = at_the_code(cx, &port);
    let purpose = view.read_with(cx, |v, _| v.account().email.as_ref().map(|f| f.purpose));
    assert_eq!(purpose, Some(EmailFor::Change));
    assert_eq!(title(cx, &view), "Change your email");
    let new_code = |cx: &mut TestAppContext| {
        view.read_with(cx, |v, _| {
            v.account().email.as_ref().unwrap().new_code.clone()
        })
    };

    // The new address's code, then the one sent to the address it has.
    view.update(cx, |v, cx| v.verify_code(RIGHT, cx));
    cx.run_until_parked();
    assert_eq!(new_code(cx).as_deref(), Some(RIGHT));
    assert!(!port.calls().iter().any(|c| c == "email_change_finish"));
    // A test version shows the code sent to each address.
    let shown = view.read_with(cx, |v, _| {
        let flow = v.account().email.clone().unwrap();
        (flow.shown, flow.shown_too)
    });
    assert_eq!(shown, (Some("123458".into()), Some("123455".into())));
    view.update(cx, |v, cx| v.verify_code("000000", cx));
    cx.run_until_parked();
    assert_eq!(done(cx, &view), Some(None));
    assert_eq!(new_code(cx), None, "both are asked again");
    // New codes, sent again: both are asked again too.
    view.update(cx, |v, cx| v.verify_code(RIGHT, cx));
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        v.skip_resend_wait(cx);
        v.send_code("person@example.com", cx)
    });
    cx.run_until_parked();
    assert_eq!(new_code(cx), None, "a resend asks for both new codes");

    view.update(cx, |v, cx| v.verify_code(RIGHT, cx));
    cx.run_until_parked();
    view.update(cx, |v, cx| v.verify_code(RIGHT, cx));
    cx.run_until_parked();
    assert_eq!(done(cx, &view), Some(Some(EmailSignedIn::Changed)));
    let email = view.read_with(cx, |v, _| {
        v.account().signed_in().and_then(|a| a.email.clone())
    });
    assert_eq!(email.as_deref(), Some("person@example.com"));
    let calls = port.calls();
    assert!(calls.iter().any(|c| c == "email_change_begin"), "{calls:?}");
    assert!(!calls.iter().any(|c| c == "email_add_begin"), "{calls:?}");
}
