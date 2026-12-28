// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! "Sign in to Isonomic" over scripted accounts, where connecting a phone
//! wallet is offered: the person says whether it has an account, its QR
//! code is shown, and the screen goes on once the pairing is done; a
//! refusal is said and can be tried again; Cancel ends the pairing; and a
//! build that can't sign in offers only staying local. Signing in with an
//! email is in `onboarding_email.rs`.

extern crate ui as gpui;

use std::sync::Arc;

use shell::onboarding::backend::{Sample, SAMPLE_ID};
use shell::onboarding::{self, Chosen, Onboarding};
use shell::settings::account_fake::{Scripted, TEST_ADDRESS, TEST_WALLET};
use shell::settings::account_port::WalletStatus;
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
        calls
            .iter()
            .filter(|c| c.starts_with("wallet_begin"))
            .count()
    }

    fn called(&self, call: &str) -> bool {
        self.accounts.calls().iter().any(|made| made == call)
    }

    /// "Connect wallet", then the wallet's answer about its account.
    fn connect(&self, cx: &mut TestAppContext, button: &'static str) {
        self.click(cx, "onboarding-wallet");
        assert!(
            self.shown(cx, "onboarding-waiting"),
            "the question is asked"
        );
        self.click(cx, button);
    }

    /// The pairing asks again, after its moment.
    fn later(&self, cx: &mut TestAppContext) {
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(2));
        cx.run_until_parked();
    }
}

/// A phone that has not scanned yet.
fn waiting() -> Scripted {
    Scripted::default().wallet_answers(vec![WalletStatus::Waiting; 9])
}

#[ui::test]
fn a_wallet_shows_its_code_and_goes_on_when_the_pairing_is_done(cx: &mut TestAppContext) {
    let run = Run::over(waiting(), cx);
    run.connect(cx, "onboarding-wallet-new");
    assert!(run.called("wallet_begin NewAccount"));
    // It waits, however long: nothing is made and no step comes on.
    assert!(run.shown(cx, "onboarding-wallet.qr") && run.shown(cx, "onboarding-wallet.computer"));
    assert!(!run.shown(cx, "onboarding-created"));
    assert_eq!(run.id(cx), None);
    assert_eq!(cx.opened_url(), None, "no browser");

    run.accounts.wallet_answers_now(vec![]);
    run.later(cx);
    run.skip(cx);
    assert!(run.shown(cx, "onboarding-created"));
    assert_eq!(run.id(cx).as_deref(), Some(TEST_WALLET));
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

#[ui::test]
fn a_refusal_is_said_and_can_be_tried_again(cx: &mut TestAppContext) {
    let refused = WalletStatus::Refused("Your wallet said no.".into());
    let run = Run::over(Scripted::default().wallet_answers(vec![refused]), cx);
    run.connect(cx, "onboarding-wallet-join");
    assert!(run.called("wallet_begin Join"));
    assert_eq!(run.trouble(cx).as_deref(), Some("Your wallet said no."));
    assert!(!run.shown(cx, "onboarding-waiting") && run.shown(cx, "onboarding-sign-in"));
    // It ended: nothing is left to cancel.
    assert!(!run.called("wallet_cancel wallet-1"));

    run.connect(cx, "onboarding-wallet-join");
    assert_eq!(run.trouble(cx), None);
    assert_eq!(run.id(cx).as_deref(), Some(TEST_WALLET));
}

#[ui::test]
fn cancel_ends_the_pairing_and_the_other_ways_are_offered(cx: &mut TestAppContext) {
    let run = Run::over(waiting(), cx);
    run.connect(cx, "onboarding-wallet-new");
    run.click(cx, "onboarding-cancel");
    assert!(run.called("wallet_cancel wallet-1"));
    assert!(!run.shown(cx, "onboarding-waiting"));
    // Its end is no trouble to say, and a later answer signs nothing in.
    assert_eq!(run.trouble(cx), None);
    run.accounts.wallet_answers_now(vec![]);
    run.later(cx);
    assert_eq!(run.id(cx), None);

    run.click(cx, "onboarding-local");
    run.skip(cx);
    assert!(run.shown(cx, "onboarding-created"));
    assert_eq!(run.id(cx).as_deref(), Some(SAMPLE_ID));
}

#[ui::test]
fn a_phone_that_signed_just_before_cancel_is_signed_in(cx: &mut TestAppContext) {
    let run = Run::over(waiting(), cx);
    run.connect(cx, "onboarding-wallet-join");
    run.accounts.phone_signed();
    run.click(cx, "onboarding-cancel");
    assert!(run.called("wallet_cancel wallet-1"));
    // Read again: the screen says this Mac is in, and Stay local is not
    // what it offers.
    assert!(run.shown(cx, "onboarding-signed-in"));
    assert!(!run.shown(cx, "onboarding-local"));
}

#[ui::test]
fn a_pairing_whose_status_is_lost_is_let_go(cx: &mut TestAppContext) {
    let run = Run::over(waiting(), cx);
    run.connect(cx, "onboarding-wallet-new");
    run.accounts.wallet_lost();
    run.later(cx);
    assert_eq!(
        run.trouble(cx).as_deref(),
        Some("The pairing can't be read.")
    );
    assert!(
        run.called("wallet_cancel wallet-1"),
        "no phone signs in later"
    );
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
    let run = Run::over(waiting(), cx);
    run.connect(cx, "onboarding-wallet-new");
    run.click(cx, "onboarding-previous");
    assert!(run.called("wallet_cancel wallet-1"));
    run.view.update(cx, |view, cx| view.skip_rewind(cx));
    assert!(run.shown(cx, "onboarding-terms") && !run.shown(cx, "onboarding-sign-in"));
    run.accept(cx);
    assert!(!run.shown(cx, "onboarding-waiting"));
}

#[ui::test]
fn no_relay_is_said_and_nothing_waits(cx: &mut TestAppContext) {
    let run = Run::over(Scripted::default().without_relay(), cx);
    run.connect(cx, "onboarding-wallet-new");
    let said = shell::settings::wallet_pairing::NO_PHONE_WALLET;
    assert_eq!(run.trouble(cx).as_deref(), Some(said));
    assert!(!run.shown(cx, "onboarding-waiting"));
    assert_eq!(run.id(cx), None);
}

#[ui::test]
fn a_build_that_cannot_sign_in_offers_staying_local(cx: &mut TestAppContext) {
    let accounts = Arc::new(Scripted::default());
    let run = Run::at_sign_in(Sample::default(), accounts, cx);
    assert!(run.shown(cx, "onboarding-no-sign-in"));
    // Neither a wallet nor an email is offered.
    assert!(!run.shown(cx, "onboarding-wallet"));
    assert!(!run.shown(cx, "onboarding-email-address"));
    assert!(!run.shown(cx, "onboarding-email-continue"));
    assert_eq!(cx.opened_url(), None);
    assert!(!run.shown(cx, "onboarding-waiting"));
    run.click(cx, "onboarding-local");
    run.skip(cx);
    assert!(run.shown(cx, "onboarding-created"));
}

#[ui::test]
fn an_engine_that_has_not_answered_is_not_called_a_build_without_sign_in(cx: &mut TestAppContext) {
    let accounts = Arc::new(Scripted::default().engine_silent());
    let sample = Sample::default().with_accounts(accounts.clone());
    let run = Run::at_sign_in(sample, accounts, cx);
    assert!(run.shown(cx, "onboarding-engine-waits"));
    assert!(!run.shown(cx, "onboarding-no-sign-in"));
    assert!(!run.shown(cx, "onboarding-email-address"));
    // Once it answers, signing in is offered.
    run.accounts.engine_answers();
    run.view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert!(run.shown(cx, "onboarding-email-address"));
    assert!(!run.shown(cx, "onboarding-engine-waits"));
}

#[ui::test]
fn a_person_with_an_account_gets_back_in_by_signing_in(cx: &mut TestAppContext) {
    let accounts = Arc::new(Scripted::default());
    let backend = Arc::new(Sample::default().with_accounts(accounts));
    let (_, view) = cx.update(|cx| {
        ui::init(cx);
        let options = onboarding::window_options(cx);
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| Onboarding::over(backend, cx))
        })
        .expect("open test window")
    });
    view.update(cx, |view, cx| view.skip(cx));
    // The email or the wallet finds the account: no kit is asked for.
    view.update(cx, |view, cx| view.choose(Chosen::Recover, cx));
    cx.run_until_parked();
    assert!(view.read_with(cx, |view, _| view.recovering().is_none()));
    assert!(view.read_with(cx, |view, _| view.terms_now().is_some()));
}
