// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Connecting a phone wallet in Settings, over the scripted account port:
//! whether the wallet has an account, its QR code, trying again, the link
//! copied, and what happens to a pairing that is let go.

use std::sync::Arc;

use isonomic_app::MemorySettings;

use shell::settings::account_fake::{Scripted, TEST_PAIRING_LINK};
use shell::settings::account_port::WalletStatus;
use shell::settings::data::Loaded;
use shell::settings::wallet_pairing::{PairFor, NO_PHONE_WALLET};
use shell::settings::Settings;
use ui::{AppContext as _, Entity, TestAppContext, WindowOptions};

fn open(cx: &mut TestAppContext, port: &Arc<Scripted>) -> Entity<Settings> {
    let (_, view) = cx.update(|cx| {
        ui::init(cx);
        ui::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| Settings::new(Arc::new(MemorySettings::default()), None, cx))
        })
        .expect("open test window")
    });
    view.update(cx, |view, cx| view.set_account_port(port.clone(), cx));
    cx.run_until_parked();
    view
}

/// "Connect a wallet", then the wallet's answer to whether it has one.
fn pair(cx: &mut TestAppContext, view: &Entity<Settings>, purpose: PairFor) {
    view.update(cx, |v, cx| v.start_wallet(cx));
    view.update(cx, |v, cx| v.pair_wallet(purpose, cx));
    cx.run_until_parked();
}

fn status(cx: &mut TestAppContext, view: &Entity<Settings>) -> WalletStatus {
    view.read_with(cx, |v, _| v.account().wallet.clone().unwrap().status)
}

fn calls(port: &Scripted, starting: &str) -> Vec<String> {
    let calls = port.calls().into_iter();
    calls.filter(|c| c.starts_with(starting)).collect()
}

#[ui::test]
fn the_person_says_first_whether_the_wallet_has_an_account(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default());
    let view = open(cx, &port);
    view.update(cx, |v, cx| v.start_wallet(cx));
    cx.run_until_parked();
    let flow = view.read_with(cx, |v, _| v.account().wallet.clone().unwrap());
    assert_eq!(flow.purpose, None);
    assert!(calls(&port, "wallet_begin").is_empty(), "nothing begun yet");
    view.update(cx, |v, cx| v.pair_wallet(PairFor::Join, cx));
    cx.run_until_parked();
    assert_eq!(calls(&port, "wallet_begin"), ["wallet_begin Join"]);
    assert!(matches!(status(cx, &view), WalletStatus::Done(_)));
    assert!(view.read_with(cx, |v, _| v.account().signed_in().is_some()));
}

#[ui::test]
fn a_wallet_follows_each_step_and_tries_again_after_a_decline(cx: &mut TestAppContext) {
    // The first answer is news; the same step again is not.
    let steps = vec![
        WalletStatus::Waiting,
        WalletStatus::Waiting,
        WalletStatus::Connected {
            wallet: "test-wallet-0001".into(),
            name: "Test Wallet".into(),
        },
        WalletStatus::Signing,
        WalletStatus::Declined,
    ];
    let port = Arc::new(Scripted::default().wallet_answers(steps));
    let view = open(cx, &port);
    pair(cx, &view, PairFor::NewAccount);
    // Waiting is no new step: asked again only after a moment.
    assert_eq!(status(cx, &view), WalletStatus::Waiting);
    view.update(cx, |v, cx| v.copy_wallet_link(cx));
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some(TEST_PAIRING_LINK));
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(status(cx, &view), WalletStatus::Declined);
    view.update(cx, |v, cx| v.pair_wallet(PairFor::NewAccount, cx));
    cx.run_until_parked();
    assert!(matches!(status(cx, &view), WalletStatus::Done(_)));
    view.update(cx, |v, cx| v.close_wallet(cx));
    cx.run_until_parked();
    // Neither was still open: there was nothing to cancel.
    assert!(calls(&port, "wallet_cancel").is_empty());
}

#[ui::test]
fn a_wallet_that_is_not_offered_is_never_started(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default().without_wallet());
    let view = open(cx, &port);
    pair(cx, &view, PairFor::NewAccount);
    assert!(view.read_with(cx, |v, _| v.account().wallet.is_none()));
    assert!(calls(&port, "wallet_begin").is_empty());
}

#[ui::test]
fn no_relay_is_said_plainly(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default().without_relay());
    let view = open(cx, &port);
    pair(cx, &view, PairFor::NewAccount);
    let pairing = view.read_with(cx, |v, _| v.account().wallet.clone().unwrap().pairing);
    assert_eq!(pairing, Loaded::Failed(NO_PHONE_WALLET.into()));
    assert!(calls(&port, "wallet_status").is_empty());
}

#[ui::test]
fn a_pairing_let_go_is_cancelled_and_not_the_next_one(cx: &mut TestAppContext) {
    let waits = vec![WalletStatus::Waiting; 9];
    let port = Arc::new(Scripted::default().wallet_answers(waits));
    let view = open(cx, &port);
    pair(cx, &view, PairFor::NewAccount);
    view.update(cx, |v, cx| v.pair_wallet(PairFor::NewAccount, cx));
    cx.run_until_parked();
    assert_eq!(calls(&port, "wallet_cancel"), ["wallet_cancel wallet-1"]);
    let reads = port.calls().iter().filter(|c| *c == "get").count();
    assert_eq!(reads, 2, "the account is read again once it is cancelled");
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    let asked = |id: &str| calls(&port, &format!("wallet_status {id}")).len();
    assert_eq!(asked("wallet-1"), 2, "never again once let go");
    assert!(asked("wallet-2") > 2);
}

#[ui::test]
fn a_pairing_that_comes_after_the_dialog_closed_is_cancelled(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default());
    let view = open(cx, &port);
    port.hold_email();
    pair(cx, &view, PairFor::NewAccount);
    view.update(cx, |v, cx| v.close_wallet(cx));
    port.email_answers();
    cx.run_until_parked();
    assert_eq!(calls(&port, "wallet_cancel"), ["wallet_cancel wallet-1"]);
    assert!(calls(&port, "wallet_status").is_empty());
}
