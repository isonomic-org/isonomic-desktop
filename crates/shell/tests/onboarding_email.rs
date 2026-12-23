// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! "Continue with email" in onboarding, over scripted accounts: the address
//! and its six digits are typed in this window and nothing opens in the
//! browser; a refusal is said and can be tried again; and an answer to what
//! was left behind changes nothing the person chose since.

// The scripted account port exists only with debug assertions.
#![cfg(debug_assertions)]

extern crate ui as gpui;

use std::sync::Arc;

use shell::onboarding::backend::{Sample, SAMPLE_ID};
use shell::onboarding::{self, Onboarding};
use shell::settings::account_fake::{Scripted, TEST_ADDRESS};
use ui::test::TestWindowExt as _;
use ui::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};

const PERSON: &str = "person@example.com";

struct Run {
    window: AnyWindowHandle,
    view: Entity<Onboarding>,
    sample: Arc<Sample>,
    accounts: Arc<Scripted>,
}

impl Run {
    /// Onboarding at "Sign in to Isonomic", where only an email signs in.
    fn over(accounts: Scripted, cx: &mut TestAppContext) -> Run {
        let accounts = Arc::new(accounts.without_wallet());
        let sample = Arc::new(Sample::default().with_accounts(accounts.clone()));
        let backend = Arc::clone(&sample);
        let (window, view) = cx.update(|cx| {
            ui::init(cx);
            let options = onboarding::window_options(cx);
            ui::open_window(options, cx, |_, cx| {
                cx.new(|cx| Onboarding::over(backend, cx))
            })
            .expect("open test window")
        });
        let run = Run {
            window,
            view,
            sample,
            accounts,
        };
        run.view.update(cx, |view, cx| view.skip(cx));
        run.click(cx, "onboarding-new-account");
        run.view.update(cx, |view, cx| view.skip_terms(cx));
        run.click(cx, "onboarding-accept");
        run.view.update(cx, |view, cx| view.skip_signing(cx));
        run.view.update(cx, |view, cx| view.skip_sign_in(cx));
        cx.run_until_parked();
        assert!(run.shown(cx, "onboarding-sign-in"));
        run
    }

    /// The same, with `address` typed and Continue pressed.
    fn sent(accounts: Scripted, address: &str, cx: &mut TestAppContext) -> Run {
        let run = Run::over(accounts, cx);
        run.click(cx, "onboarding-email");
        run.keys(cx, address);
        run.click(cx, "onboarding-email-continue");
        run
    }

    fn click(&self, cx: &mut TestAppContext, id: &'static str) {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.click(id, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    /// Type `text` where the focus is.
    fn keys(&self, cx: &mut TestAppContext, text: &str) {
        self.shown(cx, "onboarding-sign-in");
        cx.simulate_input(self.window, text);
        cx.run_until_parked();
    }

    fn shown(&self, cx: &mut TestAppContext, id: &'static str) -> bool {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some_and(|element| element.visible())
        })
        .unwrap()
    }

    fn created(&self, cx: &mut TestAppContext) -> bool {
        self.view.update(cx, |view, cx| view.skip_flow(cx));
        cx.run_until_parked();
        self.shown(cx, "onboarding-created")
    }

    fn id(&self, cx: &mut TestAppContext) -> Option<String> {
        self.view.read_with(cx, |view, _| view.id())
    }

    fn made(&self, call: &str) -> usize {
        let calls = self.accounts.calls();
        calls.iter().filter(|made| *made == call).count()
    }
}

#[ui::test]
fn an_email_and_its_code_sign_in_without_leaving_the_window(cx: &mut TestAppContext) {
    let run = Run::over(Scripted::default(), cx);
    assert!(!run.shown(cx, "onboarding-wallet"));
    assert!(run.shown(cx, "onboarding-sign-in-note"));
    run.click(cx, "onboarding-email");
    assert!(run.shown(cx, "onboarding-email-address"));

    // Not an address yet: nothing is sent.
    run.keys(cx, "person");
    run.click(cx, "onboarding-email-continue");
    assert_eq!(run.made("email_begin"), 0);
    // Enter does what Continue does.
    run.keys(cx, "@example.com");
    cx.simulate_keystrokes(run.window, "enter");
    cx.run_until_parked();
    assert_eq!(run.made("email_begin"), 1);

    // The boxes have the focus: the last digit checks the code.
    assert!(run.shown(cx, "onboarding-email-code"));
    run.keys(cx, "12345");
    assert_eq!(run.made("email_verify"), 0);
    run.keys(cx, "6");
    assert_eq!(run.made("email_verify"), 1);
    assert!(run.created(cx));
    assert_eq!(run.id(cx).as_deref(), Some(TEST_ADDRESS));
    assert_eq!(cx.opened_url(), None);
    assert!(!run.sample.calls().contains(&"create_account".to_owned()));
}

#[ui::test]
fn a_wrong_code_and_no_network_are_said_and_can_be_tried_again(cx: &mut TestAppContext) {
    let run = Run::sent(Scripted::default(), "offline@example.com", cx);
    assert!(run.shown(cx, "onboarding-email-error"));
    assert!(run.shown(cx, "onboarding-email-address"));
    // No code went out, so another try need not wait.
    run.click(cx, "onboarding-email-continue");
    assert_eq!(run.made("email_begin"), 2);

    let run = Run::sent(Scripted::default(), PERSON, cx);
    run.keys(cx, "000000");
    assert!(run.shown(cx, "onboarding-email-code"));
    assert_eq!(run.id(cx), None);
    // The boxes are empty again: six more digits are a new try.
    run.keys(cx, "123456");
    assert_eq!(run.made("email_verify"), 2);
    assert!(run.created(cx));
}

#[ui::test]
fn a_code_for_an_address_left_behind_is_not_waited_for(cx: &mut TestAppContext) {
    let run = Run::sent(Scripted::default().email_waits(), PERSON, cx);
    run.click(cx, "onboarding-email-cancel");
    assert!(!run.shown(cx, "onboarding-email-address"));
    run.accounts.email_answers();
    cx.run_until_parked();
    assert!(!run.shown(cx, "onboarding-email-code"));

    // It did go out, so the next one waits its turn.
    run.click(cx, "onboarding-email");
    run.keys(cx, PERSON);
    run.click(cx, "onboarding-email-continue");
    assert_eq!(run.made("email_begin"), 1);

    // Nothing was signed in, and staying local is still offered.
    run.click(cx, "onboarding-email-cancel");
    run.click(cx, "onboarding-local");
    assert!(run.created(cx));
    assert_eq!(run.id(cx).as_deref(), Some(SAMPLE_ID));
}

#[ui::test]
fn another_address_can_be_used_after_a_code_was_sent(cx: &mut TestAppContext) {
    let run = Run::sent(Scripted::default(), PERSON, cx);
    run.keys(cx, "123");
    run.click(cx, "onboarding-email-different");
    assert!(run.shown(cx, "onboarding-email-address"));
    // The address stays typed and has the focus.
    run.keys(cx, "x");
    run.click(cx, "onboarding-email-continue");
    assert_eq!(run.made("email_begin"), 1, "the next code waits its turn");
}

#[ui::test]
fn a_code_being_checked_is_not_left_behind(cx: &mut TestAppContext) {
    let run = Run::sent(Scripted::default(), PERSON, cx);
    run.accounts.hold_email();
    run.keys(cx, "123456");
    // It may sign this Mac in, so there is no way round its answer.
    run.click(cx, "onboarding-email-cancel");
    run.click(cx, "onboarding-email-different");
    run.click(cx, "onboarding-previous");
    assert!(run.shown(cx, "onboarding-email-code"));
    run.accounts.email_answers();
    cx.run_until_parked();
    assert!(run.created(cx));
    assert_eq!(run.id(cx).as_deref(), Some(TEST_ADDRESS));
}

#[ui::test]
fn an_account_that_cannot_be_read_is_not_taken_for_staying_local(cx: &mut TestAppContext) {
    let run = Run::sent(Scripted::default(), PERSON, cx);
    run.accounts.unreadable(true);
    run.keys(cx, "123456");
    let said = run.view.read_with(cx, |view, _| view.trouble()).unwrap();
    assert!(said.contains("signed in"), "{said}");
    run.click(cx, "onboarding-local");
    assert!(!run.sample.calls().contains(&"create_account".to_owned()));

    // Trying again reads it, and asks for no other code.
    run.accounts.unreadable(false);
    run.click(cx, "onboarding-email");
    assert_eq!(run.made("email_begin"), 1);
    assert!(run.created(cx));
    assert_eq!(run.id(cx).as_deref(), Some(TEST_ADDRESS));
}

#[ui::test]
fn leaving_the_screen_closes_the_email(cx: &mut TestAppContext) {
    let run = Run::sent(Scripted::default(), PERSON, cx);
    run.click(cx, "onboarding-previous");
    run.view.update(cx, |view, cx| view.skip_rewind(cx));
    assert!(run.shown(cx, "onboarding-terms"));
    run.click(cx, "onboarding-accept");
    run.view.update(cx, |view, cx| view.skip_signing(cx));
    run.view.update(cx, |view, cx| view.skip_sign_in(cx));
    cx.run_until_parked();
    assert!(!run.shown(cx, "onboarding-email-code") && run.shown(cx, "onboarding-local"));
}
