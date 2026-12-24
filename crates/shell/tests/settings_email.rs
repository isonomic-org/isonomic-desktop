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
use shell::settings::account_port::{AccountPort as _, EmailSignedIn};
use shell::settings::dialogs::account::{self, Which};
use shell::settings::Settings;
use ui::test::TestWindowExt as _;
use ui::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, WindowOptions};

const RIGHT: &str = "123456";
const CANCEL: &str = "settings.account.email-dialog.cancel";
const DIFFERENT: &str = "settings.account.email-dialog.different";

fn settings(cx: &mut TestAppContext, port: &Arc<Scripted>) -> (AnyWindowHandle, Entity<Settings>) {
    let (window, view) = cx.update(|cx| {
        ui::init(cx);
        ui::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| Settings::new(Arc::new(MemorySettings::default()), None, cx))
        })
        .expect("open test window")
    });
    view.update(cx, |view, cx| view.set_account_port(port.clone(), cx));
    cx.run_until_parked();
    (window, view)
}

/// Settings with the email dialog open and a code sent.
fn at_the_code(
    cx: &mut TestAppContext,
    port: &Arc<Scripted>,
) -> (AnyWindowHandle, Entity<Settings>) {
    let (window, view) = settings(cx, port);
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
fn computers_the_engine_does_not_list_are_not_counted(cx: &mut TestAppContext) {
    const NOTE: &str = "settings.devices.computers";
    let noted = |cx: &mut TestAppContext, port: Scripted| {
        let (window, view) = settings(cx, &Arc::new(port));
        view.update(cx, |view, cx| view.open("devices", cx));
        cx.run_until_parked();
        let noted = cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.try_find(NOTE).is_some()
            })
            .unwrap();
        cx.run_until_parked();
        noted
    };
    assert!(noted(cx, Scripted::signed_in().unlisted()));
    assert!(!noted(cx, Scripted::signed_in()));
}
