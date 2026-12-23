// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! "Sign in to Isonomic" over scripted accounts: each way opens our page in
//! the browser and goes on once the engine says the person is done; a
//! refusal is said and can be tried again; Cancel forgets the attempt; and a
//! build that can't sign in offers only staying local. Then "Add a passkey",
//! which only a person who signed in is offered, and can skip.

extern crate ui as gpui;

use std::sync::Arc;

use shell::onboarding::backend::{Sample, SAMPLE_ID};
use shell::onboarding::{self, Onboarding};
use shell::settings::account_fake::{Scripted, TEST_ADDRESS, TEST_PAGE, TEST_WALLET};
use ui::test::TestWindowExt as _;
use ui::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};

struct Run {
    window: AnyWindowHandle,
    view: Entity<Onboarding>,
    sample: Arc<Sample>,
    accounts: Arc<Scripted>,
}

impl Run {
    /// Onboarding at "Sign in to Isonomic", over `accounts`.
    fn over(accounts: Scripted, cx: &mut TestAppContext) -> Run {
        let accounts = Arc::new(accounts);
        let sample = Sample::default().with_accounts(accounts.clone());
        Self::at_sign_in(sample, accounts, cx)
    }

    fn at_sign_in(sample: Sample, accounts: Arc<Scripted>, cx: &mut TestAppContext) -> Run {
        let sample = Arc::new(sample);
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
        run.accept(cx);
        run
    }

    fn accept(&self, cx: &mut TestAppContext) {
        self.click(cx, "onboarding-accept");
        self.view.update(cx, |view, cx| view.skip_signing(cx));
        self.view.update(cx, |view, cx| view.skip_sign_in(cx));
        cx.run_until_parked();
        assert!(self.shown(cx, "onboarding-sign-in"));
    }

    fn click(&self, cx: &mut TestAppContext, id: &'static str) {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.click(id, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }

    fn shown(&self, cx: &mut TestAppContext, id: &'static str) -> bool {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some_and(|element| element.visible())
        })
        .unwrap()
    }

    fn skip(&self, cx: &mut TestAppContext) {
        self.view.update(cx, |view, cx| view.skip_flow(cx));
        cx.run_until_parked();
    }

    fn id(&self, cx: &mut TestAppContext) -> Option<String> {
        self.view.read_with(cx, |view, _| view.id())
    }

    fn trouble(&self, cx: &mut TestAppContext) -> Option<String> {
        self.view.read_with(cx, |view, _| view.trouble())
    }

    fn began(&self) -> usize {
        let calls = self.accounts.calls();
        calls.iter().filter(|c| c.starts_with("web_begin")).count()
    }

    fn called(&self, call: &str) -> bool {
        self.accounts.calls().iter().any(|made| made == call)
    }
}

#[ui::test]
fn each_way_opens_our_page_and_goes_on_when_the_person_is_done(cx: &mut TestAppContext) {
    for (button, begins, address) in [
        ("onboarding-wallet", "web_begin Wallet", TEST_WALLET),
        ("onboarding-email", "web_begin Email", TEST_ADDRESS),
    ] {
        // A page of its own, so that one opened before isn't taken for it.
        let page = format!("{TEST_PAGE}{button}");
        let run = Run::over(Scripted::default().web_waits().web_opens(&page), cx);
        run.click(cx, button);
        assert!(run.called(begins), "{button}");
        assert_eq!(cx.opened_url(), Some(page));
        // It waits, however long: nothing is made and no step comes on.
        assert!(run.shown(cx, "onboarding-waiting"));
        assert!(!run.shown(cx, "onboarding-created"));
        assert_eq!(run.id(cx), None);

        assert!(run.accounts.web_answers(None));
        cx.run_until_parked();
        run.skip(cx);
        assert!(run.shown(cx, "onboarding-created"));
        assert_eq!(run.id(cx).as_deref(), Some(address));
        // The local ID was not what was chosen.
        assert!(!run.sample.calls().contains(&"create_account".to_owned()));

        // Come back to, the screen says so, and asks nothing again.
        run.click(cx, "onboarding-back");
        run.skip(cx);
        run.view.update(cx, |view, cx| view.skip_sign_in(cx));
        assert!(run.shown(cx, "onboarding-signed-in") && !run.shown(cx, "onboarding-created"));
        run.click(cx, "onboarding-carry-on");
        run.skip(cx);
        assert!(run.shown(cx, "onboarding-created"));
        assert_eq!(run.began(), 1);
    }
}

#[ui::test]
fn a_refusal_is_said_and_can_be_tried_again(cx: &mut TestAppContext) {
    let run = Run::over(Scripted::default().web_waits(), cx);
    run.click(cx, "onboarding-wallet");
    assert!(run.accounts.web_answers(Some("Your wallet said no.")));
    cx.run_until_parked();
    assert_eq!(run.trouble(cx).as_deref(), Some("Your wallet said no."));
    assert!(!run.shown(cx, "onboarding-waiting") && run.shown(cx, "onboarding-sign-in"));
    // Its page may still be open: finishing it there must sign nothing in.
    assert!(run.called("web_cancel attempt-1"));

    run.click(cx, "onboarding-wallet");
    assert_eq!(run.trouble(cx), None);
    assert!(run.accounts.web_answers(None));
    cx.run_until_parked();
    assert_eq!(run.id(cx).as_deref(), Some(TEST_WALLET));
}

#[ui::test]
fn cancel_forgets_the_attempt_and_the_other_ways_are_offered(cx: &mut TestAppContext) {
    let run = Run::over(Scripted::default().web_waits(), cx);
    run.click(cx, "onboarding-email");
    run.click(cx, "onboarding-cancel");
    assert!(run.called("web_cancel attempt-1"));
    assert!(!run.shown(cx, "onboarding-waiting"));
    // Its end is no trouble to say, and finishing it signs nothing in.
    assert_eq!(run.trouble(cx), None);
    assert!(!run.accounts.web_answers(None));

    run.click(cx, "onboarding-local");
    run.skip(cx);
    assert!(run.shown(cx, "onboarding-created"));
    assert_eq!(run.id(cx).as_deref(), Some(SAMPLE_ID));
}

#[ui::test]
fn a_mac_signed_in_already_is_not_asked_again(cx: &mut TestAppContext) {
    let run = Run::over(Scripted::signed_in(), cx);
    assert!(run.shown(cx, "onboarding-signed-in"));
    run.click(cx, "onboarding-carry-on");
    run.skip(cx);
    assert!(run.shown(cx, "onboarding-created"));
    assert_eq!(run.id(cx).as_deref(), Some(TEST_ADDRESS));
    assert_eq!(run.began(), 0);
}

#[ui::test]
fn leaving_the_screen_cancels_what_it_waits_for(cx: &mut TestAppContext) {
    let run = Run::over(Scripted::default().web_waits(), cx);
    run.click(cx, "onboarding-email");
    run.click(cx, "onboarding-previous");
    assert!(run.called("web_cancel attempt-1"));
    run.view.update(cx, |view, cx| view.skip_rewind(cx));
    assert!(run.shown(cx, "onboarding-terms") && !run.shown(cx, "onboarding-sign-in"));
    run.accept(cx);
    assert!(!run.shown(cx, "onboarding-waiting"));
}

#[ui::test]
fn a_page_that_is_not_a_secure_address_is_never_opened(cx: &mut TestAppContext) {
    let run = Run::over(Scripted::default().web_opens("file:///etc/hosts"), cx);
    run.click(cx, "onboarding-email");
    assert_eq!(cx.opened_url(), None);
    assert!(run.trouble(cx).is_some() && run.called("web_cancel attempt-1"));
    assert!(!run.shown(cx, "onboarding-waiting"));
    assert_eq!(run.id(cx), None);
}

#[ui::test]
fn a_build_that_cannot_sign_in_offers_staying_local(cx: &mut TestAppContext) {
    let accounts = Arc::new(Scripted::default());
    let run = Run::at_sign_in(Sample::default(), accounts, cx);
    assert!(run.shown(cx, "onboarding-no-sign-in"));
    run.click(cx, "onboarding-wallet");
    run.click(cx, "onboarding-email");
    assert_eq!(cx.opened_url(), None);
    assert!(!run.shown(cx, "onboarding-waiting"));
    run.click(cx, "onboarding-local");
    run.skip(cx);
    assert!(run.shown(cx, "onboarding-created"));
}

/// Signed in with an email and at "Add a passkey".
fn at_passkey(accounts: Scripted, cx: &mut TestAppContext) -> Run {
    let run = Run::over(accounts.web_waits(), cx);
    run.click(cx, "onboarding-email");
    assert!(run.accounts.web_answers(None));
    cx.run_until_parked();
    run.skip(cx);
    run.click(cx, "onboarding-next");
    run.skip(cx);
    assert!(run.shown(cx, "onboarding-passkey-offer"));
    run
}

#[ui::test]
fn a_passkey_is_added_on_our_page_to_the_account_there_is(cx: &mut TestAppContext) {
    let run = at_passkey(Scripted::default(), cx);
    // Nothing is asked for until the person presses.
    assert!(!run.called("passkey_begin"));
    run.click(cx, "onboarding-passkey-add");
    assert_eq!(cx.opened_url(), Some(format!("{TEST_PAGE}attempt-2")));
    assert!(run.shown(cx, "onboarding-passkey-waiting"));

    // A refusal is said, and it can be tried again.
    assert!(run.accounts.passkey_answers(Some("No passkey was made.")));
    cx.run_until_parked();
    assert_eq!(run.trouble(cx).as_deref(), Some("No passkey was made."));
    run.click(cx, "onboarding-passkey-add");
    assert_eq!(run.trouble(cx), None);
    assert!(run.accounts.passkey_answers(None));
    cx.run_until_parked();
    assert!(run.shown(cx, "onboarding-passkey-added"));

    // The account is the one signed in to; no other was made.
    assert_eq!(run.id(cx).as_deref(), Some(TEST_ADDRESS));
    assert_eq!(run.began(), 1);
    run.click(cx, "onboarding-next");
    run.skip(cx);
    assert!(run.shown(cx, "onboarding-models"));
}

#[ui::test]
fn the_passkey_can_be_skipped_even_with_its_page_open(cx: &mut TestAppContext) {
    let run = at_passkey(Scripted::default(), cx);
    run.click(cx, "onboarding-passkey-add");
    run.click(cx, "onboarding-next");
    assert!(run.called("web_cancel attempt-2"));
    assert!(!run.accounts.passkey_answers(None));
    run.skip(cx);
    assert!(run.shown(cx, "onboarding-models"));
    assert_eq!(run.trouble(cx), None);
    // It is still there to come back to.
    run.click(cx, "onboarding-back");
    run.skip(cx);
    assert!(run.shown(cx, "onboarding-passkey-offer"));
}

#[ui::test]
fn a_passkey_added_after_cancel_asks_for_no_other(cx: &mut TestAppContext) {
    let run = at_passkey(Scripted::default().cancels_late(), cx);
    run.click(cx, "onboarding-passkey-add");
    run.click(cx, "onboarding-cancel");
    run.click(cx, "onboarding-passkey-add");
    assert!(run.shown(cx, "onboarding-passkey-waiting"));
    // The first page's end comes after all: the second is given up.
    assert!(run.accounts.passkey_answers(None));
    cx.run_until_parked();
    assert!(run.shown(cx, "onboarding-passkey-added"));
    assert!(run.called("web_cancel attempt-3"));
    assert!(run.view.read_with(cx, |view, _| view.waiting().is_none()));
}

#[ui::test]
fn staying_local_is_offered_no_passkey(cx: &mut TestAppContext) {
    let run = Run::over(Scripted::default(), cx);
    run.click(cx, "onboarding-local");
    run.skip(cx);
    run.click(cx, "onboarding-next");
    run.skip(cx);
    assert!(run.shown(cx, "onboarding-models") && !run.shown(cx, "onboarding-passkey"));
    run.click(cx, "onboarding-back");
    run.skip(cx);
    assert!(run.shown(cx, "onboarding-created"));
    assert!(!run.called("passkey_begin"));
}
