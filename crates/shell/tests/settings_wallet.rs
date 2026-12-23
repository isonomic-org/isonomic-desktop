// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Connecting a wallet in Settings, over the scripted account port: the
//! page opened in the browser, trying again, and what happens to an
//! attempt that is let go.

use std::sync::Arc;

use isonomic_app::MemorySettings;

use shell::settings::account_fake::{Scripted, TEST_PAGE};
use shell::settings::account_port::{WalletStatus, BAD_PAGE};
use shell::settings::data::Loaded;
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

fn start(cx: &mut TestAppContext, view: &Entity<Settings>) {
    view.update(cx, |v, cx| v.start_wallet(cx));
    cx.run_until_parked();
}

fn status(cx: &mut TestAppContext, view: &Entity<Settings>) -> WalletStatus {
    view.read_with(cx, |v, _| v.account().wallet.clone().unwrap().status)
}

fn cancelled(port: &Scripted) -> Vec<String> {
    let calls = port.calls().into_iter();
    calls.filter(|c| c.starts_with("wallet_cancel")).collect()
}

#[ui::test]
fn connecting_a_wallet_after_a_decline(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default().wallet_answers(vec![WalletStatus::Declined]));
    let view = open(cx, &port);
    start(cx, &view);
    assert_eq!(status(cx, &view), WalletStatus::Declined);
    start(cx, &view);
    assert!(matches!(status(cx, &view), WalletStatus::Done(_)));
    assert!(view.read_with(cx, |v, _| v.account().signed_in().is_some()));
    assert_eq!(cx.opened_url(), Some(format!("{TEST_PAGE}wallet-2")));
    view.update(cx, |v, cx| v.close_wallet(cx));
    cx.run_until_parked();
    // Neither was still open: there was nothing to forget.
    assert!(cancelled(&port).is_empty());
}

#[ui::test]
fn a_wallet_that_is_not_offered_is_never_started(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default().without_wallet());
    let view = open(cx, &port);
    start(cx, &view);
    assert!(view.read_with(cx, |v, _| v.account().wallet.is_none()));
    assert!(!port.calls().contains(&"wallet_begin".to_string()));
}

#[ui::test]
fn a_page_that_is_not_ours_is_said_and_never_opened(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default().web_opens("http://sign-in.example/a"));
    let view = open(cx, &port);
    start(cx, &view);
    assert_eq!(cx.opened_url(), None);
    let page = view.read_with(cx, |v, _| v.account().wallet.clone().unwrap().page);
    assert!(matches!(page, Loaded::Failed(why) if why == BAD_PAGE));
    view.update(cx, |v, cx| v.open_wallet_page(cx));
    assert_eq!(cx.opened_url(), None);
    assert_eq!(cancelled(&port), ["wallet_cancel wallet-1"]);
}

#[ui::test]
fn an_attempt_let_go_is_forgotten_and_not_the_next_one(cx: &mut TestAppContext) {
    let waits = vec![WalletStatus::Waiting; 9];
    let port = Arc::new(Scripted::default().wallet_answers(waits));
    let view = open(cx, &port);
    start(cx, &view);
    start(cx, &view);
    assert_eq!(cancelled(&port), ["wallet_cancel wallet-1"]);
    let reads = port.calls().iter().filter(|c| *c == "get").count();
    assert_eq!(reads, 2, "the account is read again once it is forgotten");
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    let calls = port.calls();
    let asked = |id: &str| calls.iter().filter(|c| c.ends_with(id)).count();
    assert_eq!(asked("wallet_status wallet-1"), 1);
    assert!(asked("wallet_status wallet-2") > 1);
}

#[ui::test]
fn a_page_that_comes_after_the_dialog_closed_is_not_opened(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default());
    let view = open(cx, &port);
    port.hold_email();
    start(cx, &view);
    view.update(cx, |v, cx| v.close_wallet(cx));
    port.email_answers();
    cx.run_until_parked();
    assert_eq!(cx.opened_url(), None);
    assert_eq!(cancelled(&port), ["wallet_cancel wallet-1"]);
}
