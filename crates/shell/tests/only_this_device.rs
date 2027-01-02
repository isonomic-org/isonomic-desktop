// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Signing in while "Only this device" is on, in onboarding and in
//! Settings, over the scripted account port: the person is asked before
//! anything is sent, declining changes nothing, and agreeing goes on to
//! the way they chose.

extern crate ui as gpui;

use std::sync::Arc;
use std::time::Duration;

use isonomic_app::MemorySettings;

use shell::onboarding::backend::Sample;
use shell::onboarding::{self, Onboarding};
use shell::settings::account_fake::Scripted;
use shell::settings::account_port::{AccountKind, ChainStatus, SignInWith, WalletStatus};
use shell::settings::data_account::EmailFor;
use shell::settings::dialogs::account::{self, Which};
use shell::settings::only_here::Stands;
use shell::settings::wallet_pairing::PairFor;
use shell::settings::Settings;
use ui::test::TestWindowExt as _;
use ui::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, WindowOptions};

struct Setup {
    window: AnyWindowHandle,
    view: Entity<Onboarding>,
    accounts: Arc<Scripted>,
}

impl Setup {
    /// Onboarding at "Sign in to Isonomic".
    fn over(accounts: Scripted, cx: &mut TestAppContext) -> Setup {
        let accounts = Arc::new(accounts);
        let backend = Arc::new(Sample::default().with_accounts(accounts.clone()));
        let (window, view) = cx.update(|cx| {
            ui::init(cx);
            let options = onboarding::window_options(cx);
            ui::open_window(options, cx, |_, cx| {
                cx.new(|cx| Onboarding::over(backend, cx))
            })
            .expect("open test window")
        });
        let run = Setup {
            window,
            view,
            accounts,
        };
        run.view.update(cx, |view, cx| view.skip(cx));
        run.click(cx, "onboarding-new-account");
        run.view.update(cx, |view, cx| view.skip_terms(cx));
        run.click(cx, "onboarding-accept");
        run.view.update(cx, |view, cx| view.skip_signing(cx));
        run.view.update(cx, |view, cx| view.skip_sign_in(cx));
        cx.run_until_parked();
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

    fn shown(&self, cx: &mut TestAppContext, id: &'static str) -> bool {
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some_and(|element| element.visible())
        })
        .unwrap()
    }

    /// An address typed, and "Continue with email".
    fn email(&self, cx: &mut TestAppContext) {
        cx.simulate_input(self.window, "person@example.com");
        self.click(cx, "onboarding-email-continue");
    }

    fn trouble(&self, cx: &mut TestAppContext) -> Option<String> {
        self.view.read_with(cx, |view, _| view.trouble())
    }
}

/// The calls that send something out or change the setting.
fn sent(accounts: &Scripted) -> Vec<String> {
    let calls = accounts.calls().into_iter();
    calls.filter(|c| c != "get" && c != "devices").collect()
}

#[ui::test]
fn setup_asks_first_and_declining_changes_nothing(cx: &mut TestAppContext) {
    let run = Setup::over(Scripted::default().only_here(), cx);
    cx.simulate_input(run.window, "person@example.com");
    for (way, pressed) in [
        ("email", "onboarding-email-continue"),
        ("wallet", "onboarding-wallet"),
    ] {
        run.click(cx, pressed);
        assert!(run.shown(cx, "onboarding-only-here"), "{way}");
        assert!(!run.shown(cx, "onboarding-local"), "{way}");
        run.click(cx, "onboarding-only-here-keep");
        assert!(run.shown(cx, pressed) && !run.shown(cx, "onboarding-only-here"));
    }
    assert!(sent(&run.accounts).is_empty());
    assert!(run.accounts.is_only_here());
    assert_eq!(cx.opened_url(), None);
    run.click(cx, "onboarding-local");
    assert!(run.accounts.is_only_here());
}

#[ui::test]
fn setup_goes_on_to_the_way_chosen(cx: &mut TestAppContext) {
    let run = Setup::over(Scripted::default().only_here(), cx);
    run.email(cx);
    run.click(cx, "onboarding-only-here-off");
    // Once it is off, the code goes to the address typed.
    assert!(run.shown(cx, "onboarding-email-code"));
    assert_eq!(
        sent(&run.accounts),
        ["leave_only_this_device", "email_begin"]
    );

    let waits = vec![WalletStatus::Waiting; 9];
    let run = Setup::over(Scripted::default().only_here().wallet_answers(waits), cx);
    run.click(cx, "onboarding-wallet");
    run.click(cx, "onboarding-only-here-off");
    assert!(run.shown(cx, "onboarding-waiting"));
    run.click(cx, "onboarding-wallet-new");
    assert_eq!(
        sent(&run.accounts)[..2],
        ["leave_only_this_device", "wallet_begin NewAccount"]
    );
}

#[ui::test]
fn setup_says_when_the_setting_cannot_be_turned_off(cx: &mut TestAppContext) {
    let run = Setup::over(Scripted::default().only_here(), cx);
    run.accounts.only_here_stays(true);
    run.email(cx);
    run.click(cx, "onboarding-only-here-off");
    assert!(run.shown(cx, "onboarding-only-here"));
    assert!(run
        .trouble(cx)
        .is_some_and(|why| why.contains("could not be changed")));
    assert_eq!(sent(&run.accounts), ["leave_only_this_device"]);
    run.accounts.only_here_stays(false);
    run.click(cx, "onboarding-only-here-off");
    assert!(run.shown(cx, "onboarding-email-code"));
    assert_eq!(run.trouble(cx), None);
}

#[ui::test]
fn setup_never_waits_on_the_setting(cx: &mut TestAppContext) {
    // No answer: said after a while, and nothing was started.
    let run = Setup::over(Scripted::default().only_here_silent(), cx);
    run.email(cx);
    assert!(run.shown(cx, "onboarding-email-continue"));
    cx.executor().advance_clock(Duration::from_secs(31));
    cx.run_until_parked();
    assert!(run.trouble(cx).is_some());
    assert!(!run.shown(cx, "onboarding-email-code"));
    // Staying local doesn't wait for it.
    run.click(cx, "onboarding-email-continue");
    run.click(cx, "onboarding-local");
    assert!(run.view.read_with(cx, |view, _| view.id()).is_some());
    cx.executor().advance_clock(Duration::from_secs(31));
    cx.run_until_parked();
    assert_eq!(run.trouble(cx), None);
    assert!(sent(&run.accounts).is_empty());
}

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

fn stands(cx: &mut TestAppContext, view: &Entity<Settings>) -> Option<Stands> {
    view.read_with(cx, |v, _| v.account().only_here.clone().map(|o| o.stands))
}

#[ui::test]
fn settings_ask_first_whichever_way_is_opened(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default().only_here());
    let (window, view) = settings(cx, &port);
    for which in [Which::Email, Which::Wallet] {
        let settings = view.downgrade();
        cx.update_window(window, |_, window, cx| {
            account::open(settings, which.clone(), window, cx)
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(stands(cx, &view), Some(Stands::Asking(None)), "{which:?}");
        view.update(cx, |v, cx| v.release_account_dialogs(cx));
        assert_eq!(stands(cx, &view), None);
    }
    assert!(sent(&port).is_empty() && port.is_only_here());
    assert_eq!(cx.opened_url(), None);
}

#[ui::test]
fn settings_go_on_once_it_is_off(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default().only_here());
    let (_, view) = settings(cx, &port);
    port.only_here_stays(true);
    view.update(cx, |v, cx| v.ask_to_sign_in(SignInWith::Email, cx));
    cx.run_until_parked();
    view.update(cx, |v, cx| v.leave_only_here(cx));
    cx.run_until_parked();
    assert!(matches!(stands(cx, &view), Some(Stands::Asking(Some(_)))));
    assert!(view.read_with(cx, |v, _| v.account().email.is_none()));
    port.only_here_stays(false);
    view.update(cx, |v, cx| v.leave_only_here(cx));
    cx.run_until_parked();
    assert_eq!(stands(cx, &view), None);
    assert!(view.read_with(cx, |v, _| v.account().email.is_some()));
    view.update(cx, |v, cx| v.release_account_dialogs(cx));
    // It is off now: a wallet is connected with nothing asked.
    view.update(cx, |v, cx| v.ask_to_sign_in(SignInWith::Wallet, cx));
    cx.run_until_parked();
    assert_eq!(stands(cx, &view), None);
    view.update(cx, |v, cx| v.pair_wallet(PairFor::NewAccount, cx));
    cx.run_until_parked();
    assert!(port
        .calls()
        .contains(&"wallet_begin NewAccount".to_string()));
}

#[ui::test]
fn settings_ask_first_before_adding_an_email(cx: &mut TestAppContext) {
    let wallet = Scripted::signed_in_with(AccountKind::Wallet, ChainStatus::NotOnChainYet);
    let port = Arc::new(wallet.only_here());
    let (window, view) = settings(cx, &port);
    let shown = view.downgrade();
    cx.update_window(window, |_, window, cx| {
        account::open(shown, Which::Email, window, cx)
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(stands(cx, &view), Some(Stands::Asking(None)));
    assert!(view.read_with(cx, |v, _| v.account().email.is_none()));
    view.update(cx, |v, cx| v.leave_only_here(cx));
    cx.run_until_parked();
    assert_eq!(stands(cx, &view), None);
    let adding = view.read_with(cx, |v, _| v.account().email.as_ref().map(|f| f.purpose));
    assert_eq!(adding, Some(EmailFor::Add));
}

#[ui::test]
fn settings_drop_an_answer_to_a_dialog_let_go(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default().only_here());
    let (_, view) = settings(cx, &port);
    view.update(cx, |v, cx| v.ask_to_sign_in(SignInWith::Email, cx));
    cx.run_until_parked();
    view.update(cx, |v, cx| {
        v.leave_only_here(cx);
        v.release_account_dialogs(cx);
    });
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.account().email.is_none()));
}

#[ui::test]
fn a_wallet_tried_again_asks_again(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default().wallet_answers(vec![WalletStatus::Declined]));
    let (window, view) = settings(cx, &port);
    let shown = view.downgrade();
    cx.update_window(window, |_, window, cx| {
        account::open(shown, Which::Wallet, window, cx)
    })
    .unwrap();
    cx.run_until_parked();
    view.update(cx, |v, cx| v.pair_wallet(PairFor::NewAccount, cx));
    cx.run_until_parked();
    port.now_only_here();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings.account.wallet-dialog.again", cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(stands(cx, &view), Some(Stands::Asking(None)));
    let begun = port
        .calls()
        .iter()
        .filter(|c| c.starts_with("wallet_begin"))
        .count();
    assert_eq!(begun, 1);
}

#[ui::test]
fn a_lost_answer_is_looked_up(cx: &mut TestAppContext) {
    let run = Setup::over(Scripted::default().only_here().only_here_lost(), cx);
    run.email(cx);
    run.click(cx, "onboarding-only-here-off");
    // What was agreed to is waited for: the screen stays.
    run.click(cx, "onboarding-previous");
    assert!(run.shown(cx, "onboarding-only-here"));
    cx.executor().advance_clock(Duration::from_secs(31));
    cx.run_until_parked();
    assert!(run.shown(cx, "onboarding-email-code"));
    assert_eq!(run.trouble(cx), None);
}

#[ui::test]
fn leaving_the_screen_leaves_the_question(cx: &mut TestAppContext) {
    let run = Setup::over(Scripted::default().only_here(), cx);
    run.email(cx);
    run.click(cx, "onboarding-previous");
    run.view.update(cx, |view, cx| view.skip_rewind(cx));
    run.click(cx, "onboarding-accept");
    run.view.update(cx, |view, cx| view.skip_signing(cx));
    run.view.update(cx, |view, cx| view.skip_sign_in(cx));
    cx.run_until_parked();
    let asked = run.shown(cx, "onboarding-only-here");
    assert!(run.shown(cx, "onboarding-email-continue") && !asked);
    assert!(run.accounts.is_only_here());
}

#[ui::test]
fn settings_say_when_the_setting_cannot_be_read(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default().only_here_silent());
    let (_, view) = settings(cx, &port);
    view.update(cx, |v, cx| v.ask_to_sign_in(SignInWith::Email, cx));
    cx.run_until_parked();
    assert_eq!(stands(cx, &view), Some(Stands::Reading));
    cx.executor().advance_clock(Duration::from_secs(31));
    cx.run_until_parked();
    assert!(matches!(stands(cx, &view), Some(Stands::Unread(_))));
    assert!(sent(&port).is_empty());
}

#[ui::test]
fn settings_wait_for_what_was_agreed_to(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default().only_here().only_here_lost());
    let (window, view) = settings(cx, &port);
    let shown = view.downgrade();
    cx.update_window(window, |_, window, cx| {
        account::open(shown, Which::Email, window, cx)
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings.account.email-dialog.turn-off", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.simulate_keystrokes(window, "escape");
    cx.run_until_parked();
    assert_eq!(stands(cx, &view), Some(Stands::TurningOff));
    cx.executor().advance_clock(Duration::from_secs(31));
    cx.run_until_parked();
    assert_eq!(stands(cx, &view), None);
    assert!(view.read_with(cx, |v, _| v.account().email.is_some()));
}
