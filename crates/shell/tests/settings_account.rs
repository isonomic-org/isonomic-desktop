// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Account and Devices & sync, over the SDK's in-memory engine and the
//! real client. Signing in, connecting a wallet, signing out and closing
//! the account through the scripted account port, and the disabled
//! sign-in of a build without it. Only made-up accounts appear here.

// The scripted account port exists only with debug assertions.
#![cfg(debug_assertions)]

extern crate ui as gpui;

use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_app::MemorySettings;
use isonomic_client::{Client, Live};
use isonomic_proto::identity::Identity;
use isonomic_testkit::TestEngine;
use shell::logs::LogSource;
use shell::settings::account_fake::Scripted;
use shell::settings::account_port::{
    AccountKind, AccountPort, ChainStatus, EmailSignedIn, Unavailable, WalletStatus, ENGINE_WAITS,
    NO_SIGN_IN,
};
use shell::settings::data_account::EmailFor;
use shell::settings::engine::{Answer, SettingsEngine};
use shell::settings::pages::account::sign_in_note;
use shell::settings::wallet_pairing::PairFor;
use shell::settings::Settings;
use tokio::runtime::{Handle, Runtime};
use tokio::sync::watch;
use ui::{
    px, size, AppContext as _, Bounds, Entity, Point, TestAppContext, WindowBounds, WindowOptions,
};

struct Relayed {
    client: Client,
    runtime: Handle,
    live: watch::Receiver<Live>,
}

impl Relayed {
    fn call<T, F>(&self, call: impl FnOnce(Client) -> F) -> Answer<T>
    where
        T: Send + 'static,
        F: std::future::Future<Output = Result<T, isonomic_client::ClientError>>,
    {
        let answer = self
            .runtime
            .block_on(call(self.client.clone()))
            .map_err(shell::workspace::engine::said);
        Box::pin(async move { answer })
    }
}

impl LogSource for Relayed {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

impl SettingsEngine for Relayed {
    fn live(&self) -> watch::Receiver<Live> {
        self.live.clone()
    }

    fn shutdown(&self) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn identity(&self) -> Answer<Identity> {
        self.call(|c| async move { c.identity().await })
    }
}

struct Harness {
    view: Entity<Settings>,
    _engine: TestEngine,
    _live: watch::Sender<Live>,
    _runtime: Runtime,
}

fn open(cx: &mut TestAppContext, port: Arc<dyn AccountPort>) -> Harness {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = TestEngine::new();
    let client = {
        let _inside = runtime.enter();
        engine.client()
    };
    let (live_tx, live) = watch::channel(Live {
        connected: true,
        ..Live::default()
    });
    let source: Arc<dyn SettingsEngine> = Arc::new(Relayed {
        client,
        runtime: runtime.handle().clone(),
        live,
    });
    let (_, view) = cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(1376.), px(968.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| Settings::new(Arc::new(MemorySettings::default()), Some(source), cx))
        })
        .expect("open test window")
    });
    view.update(cx, |view, cx| {
        view.set_account_port(port, cx);
        view.show_left_out(cx);
        view.refresh(cx);
        view.open("account", cx);
    });
    cx.run_until_parked();
    Harness {
        view,
        _engine: engine,
        _live: live_tx,
        _runtime: runtime,
    }
}

#[ui::test]
fn a_build_without_the_account_calls_offers_no_sign_in(cx: &mut TestAppContext) {
    let h = open(cx, Arc::new(Unavailable));
    h.view.update(cx, |v, cx| {
        v.start_email(cx);
        v.start_wallet(cx);
    });
    let account = h.view.read_with(cx, |v, _| v.account().clone());
    assert!(!account.sign_in);
    assert!(account.email.is_none() && account.wallet.is_none());
    assert!(account.signed_in().is_none());
}

#[ui::test]
fn an_engine_that_has_not_answered_is_not_said_to_be_a_build_without_sign_in(
    cx: &mut TestAppContext,
) {
    let port = Arc::new(Scripted::default().engine_silent());
    let h = open(cx, port.clone());
    let account = h.view.read_with(cx, |v, _| v.account().clone());
    assert!(!account.sign_in);
    assert_eq!(sign_in_note(&account), Some(ENGINE_WAITS));

    // A build that answers it has no sign-in still says so.
    let h = open(cx, Arc::new(Unavailable));
    let account = h.view.read_with(cx, |v, _| v.account().clone());
    assert_eq!(sign_in_note(&account), Some(NO_SIGN_IN));
}

#[ui::test]
fn signing_in_with_an_email_code(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default());
    let h = open(cx, port.clone());
    h.view.update(cx, |v, cx| {
        v.start_email(cx);
        v.send_code("not an address", cx);
    });
    let sent = |cx: &mut TestAppContext| {
        h.view.read_with(cx, |v, _| {
            v.account().email.as_ref().unwrap().sent.is_some()
        })
    };
    assert!(!sent(cx), "a malformed address is not sent");
    h.view
        .update(cx, |v, cx| v.send_code("offline@example.com", cx));
    cx.run_until_parked();
    let error = h
        .view
        .read_with(cx, |v, _| v.account().email.as_ref().unwrap().error.clone());
    assert!(error.is_some() && !sent(cx));
    h.view
        .update(cx, |v, cx| v.send_code("person@example.com", cx));
    cx.run_until_parked();
    assert!(sent(cx));
    // Resend waits for its countdown.
    h.view
        .update(cx, |v, cx| v.send_code("person@example.com", cx));
    assert_eq!(
        port.calls().iter().filter(|c| *c == "email_begin").count(),
        2
    );

    for (code, said) in [
        ("000000", "That code is not right."),
        ("111111", "That code has expired."),
    ] {
        h.view.update(cx, |v, cx| v.verify_code(code, cx));
        cx.run_until_parked();
        let error = h.view.read_with(cx, |v, _| {
            v.account().email.as_ref().unwrap().code_error.clone()
        });
        assert_eq!(error.as_deref(), Some(said));
    }
    h.view.update(cx, |v, cx| v.verify_code("123456", cx));
    cx.run_until_parked();
    let account = h.view.read_with(cx, |v, _| v.account().clone());
    assert_eq!(
        account.email.as_ref().unwrap().done,
        Some(EmailSignedIn::NewAccount)
    );
    assert_eq!(
        account.signed_in().unwrap().email.as_deref(),
        Some("person@example.com")
    );
}

#[ui::test]
fn a_wallet_account_adds_an_email(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::signed_in_with(
        AccountKind::Wallet,
        ChainStatus::NotOnChainYet,
    ));
    let h = open(cx, port.clone());
    let adding = |cx: &mut TestAppContext| h.view.read_with(cx, |v, _| v.account().email.clone());
    h.view.update(cx, |v, cx| v.start_adding_email(cx));
    assert!(adding(cx).is_some_and(|flow| flow.purpose == EmailFor::Add));
    h.view
        .update(cx, |v, cx| v.send_code("person@example.com", cx));
    cx.run_until_parked();
    h.view.update(cx, |v, cx| v.verify_code("000000", cx));
    cx.run_until_parked();
    let flow = adding(cx).unwrap();
    assert_eq!(flow.code_error.as_deref(), Some("That code is not right."));
    h.view.update(cx, |v, cx| v.verify_code("123456", cx));
    cx.run_until_parked();
    assert_eq!(adding(cx).unwrap().done, Some(EmailSignedIn::Added));
    let calls = port.calls();
    assert!(calls.iter().any(|c| c == "email_add_begin"), "{calls:?}");
    assert!(!calls.iter().any(|c| c == "email_begin"), "{calls:?}");
    assert!(calls.iter().any(|c| c == "email_add_finish"), "{calls:?}");
    assert!(
        !calls.iter().any(|c| c == "email_verify"),
        "never a sign-in"
    );
    let account = h.view.read_with(cx, |v, _| v.account().clone());
    let account = account.signed_in().unwrap();
    assert_eq!(account.kind, AccountKind::Wallet);
    assert_eq!(account.email.as_deref(), Some("person@example.com"));
}

#[ui::test]
fn signing_out_and_closing_end_the_account(cx: &mut TestAppContext) {
    // The only computer signs out at once: there is no kit to save first.
    let port = Arc::new(Scripted::signed_in());
    let h = open(cx, port.clone());
    h.view.update(cx, |v, cx| {
        v.start_sign_out(cx);
        v.sign_out_deletes(false, cx);
        v.sign_out(cx);
    });
    cx.run_until_parked();
    assert!(port.calls().contains(&"sign_out delete=false".to_string()));
    assert!(h
        .view
        .read_with(cx, |v, _| v.account().signed_in().is_none()));

    let port = Arc::new(Scripted::signed_in());
    h.view
        .update(cx, |v, cx| v.set_account_port(port.clone(), cx));
    cx.run_until_parked();
    h.view.update(cx, |v, cx| {
        assert!(v.close_account(true, cx));
    });
    cx.run_until_parked();
    assert!(port.calls().contains(&"close delete=true".to_string()));
    assert!(h
        .view
        .read_with(cx, |v, _| v.account().signed_in().is_none()));
}

#[ui::test]
fn letting_the_dialogs_go_ends_their_flows(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default().wallet_answers(vec![WalletStatus::Waiting; 3]));
    let h = open(cx, port.clone());
    h.view.update(cx, |v, cx| {
        v.start_wallet(cx);
        v.pair_wallet(PairFor::NewAccount, cx);
    });
    cx.run_until_parked();
    h.view.update(cx, |v, cx| v.release_account_dialogs(cx));
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(5));
    cx.run_until_parked();
    let account = h.view.read_with(cx, |v, _| v.account().clone());
    assert!(account.wallet.is_none());
    assert!(
        account.signed_in().is_none(),
        "a cancelled wallet never signs in"
    );
    // The phone may still answer: the pairing is cancelled.
    assert!(port.calls().contains(&"wallet_cancel wallet-1".to_string()));
    assert_eq!(
        port.calls()
            .iter()
            .filter(|c| *c == "wallet_status wallet-1")
            .count(),
        2
    );
}

#[ui::test]
fn a_late_answer_lands_only_in_its_own_flow(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::default());
    let h = open(cx, port.clone());
    // A code sent from a dialog that was closed and opened again does not
    // move the new one on, and Resend still waits for its countdown.
    h.view.update(cx, |v, cx| {
        v.start_email(cx);
        v.send_code("person@example.com", cx);
        v.close_email(cx);
        v.start_email(cx);
    });
    cx.run_until_parked();
    let flow = h
        .view
        .read_with(cx, |v, _| v.account().email.clone().unwrap());
    assert!(flow.sent.is_none() && flow.email.is_empty());
    h.view
        .update(cx, |v, cx| v.send_code("person@example.com", cx));
    cx.run_until_parked();
    assert_eq!(
        port.calls().iter().filter(|c| *c == "email_begin").count(),
        1,
        "reopening does not skip the Resend wait"
    );
}

#[ui::test]
fn one_account_change_at_a_time_and_never_this_computer(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::signed_in_with(
        AccountKind::Wallet,
        ChainStatus::OnChain,
    ));
    let h = open(cx, port.clone());
    let this = h.view.read_with(cx, |v, _| {
        let computers = v.account().computers.ready().unwrap().clone();
        computers.iter().find(|c| c.this).unwrap().id.clone()
    });
    h.view.update(cx, |v, cx| {
        assert!(!v.remove_computer(this.clone(), cx), "never this computer");
        // While one change is under way, the others are not sent.
        v.remove_email(cx);
        assert!(!v.close_account(false, cx));
        assert!(!v.remove_computer("test-computer-1".into(), cx));
        v.start_sign_out(cx);
        v.sign_out(cx);
        assert!(v.account().sign_out.as_ref().unwrap().blocked);
    });
    cx.run_until_parked();
    let calls = port.calls();
    assert!(calls.contains(&"email_remove".to_string()));
    assert!(!calls
        .iter()
        .any(|c| c.starts_with("close") || c.starts_with("sign_out") || c.starts_with("remove")));
    // Once it ends, signing out goes ahead.
    h.view.update(cx, |v, cx| v.sign_out(cx));
    cx.run_until_parked();
    assert!(port.calls().iter().any(|c| c.starts_with("sign_out")));
}

#[ui::test]
fn a_pending_sign_out_waits_for_confirmation_and_keeps_data(cx: &mut TestAppContext) {
    use shell::settings::account_port::{AccountInfo, Serves, SIGN_OUT_PENDING};
    use std::sync::atomic::{AtomicBool, Ordering};

    struct Pending(AtomicBool);
    impl AccountPort for Pending {
        fn available(&self) -> bool {
            true
        }
        fn offers_wallet(&self) -> bool {
            true
        }
        fn serves(&self) -> Serves {
            Serves::ALL
        }
        fn sign_out_pending(&self) -> bool {
            self.0.load(Ordering::SeqCst)
        }
        fn get(&self) -> Answer<Option<AccountInfo>> {
            let pending = self.sign_out_pending();
            Box::pin(async move {
                if pending {
                    Err(SIGN_OUT_PENDING.to_owned())
                } else {
                    Ok(None)
                }
            })
        }
        fn sign_out(&self, delete_data: bool) -> Answer<()> {
            assert!(!delete_data);
            assert!(self.0.swap(false, Ordering::SeqCst));
            Box::pin(async { Ok(()) })
        }
    }
    let port = Arc::new(Pending(AtomicBool::new(true)));
    let h = open(cx, port.clone());
    h.view.update(cx, |v, cx| {
        assert_eq!(sign_in_note(v.account()), Some(SIGN_OUT_PENDING));
        assert!(!v.account().sign_in && !v.account().by_wallet);
        v.start_email(cx);
        v.start_wallet(cx);
        assert!(v.account().email.is_none() && v.account().wallet.is_none());
        v.start_sign_out(cx);
        v.sign_out_deletes(true, cx);
        assert!(!v.account().sign_out.as_ref().unwrap().delete_data);
        v.close_sign_out(cx);
    });
    cx.run_until_parked();
    assert!(port.sign_out_pending());
    h.view.update(cx, |v, cx| {
        v.start_sign_out(cx);
        v.sign_out(cx);
    });
    cx.run_until_parked();
    let state = h.view.read_with(cx, |v, _| v.account().clone());
    assert!(!state.sign_out_pending);
    assert!(state.sign_in && state.by_wallet);
}

#[ui::test]
fn a_departure_during_refresh_supersedes_the_earlier_account_read(cx: &mut TestAppContext) {
    use shell::settings::account_port::{AccountComputer, AccountInfo, SIGN_OUT_PENDING};
    use std::sync::atomic::{AtomicBool, Ordering};

    struct Crossing(Arc<AtomicBool>);
    impl AccountPort for Crossing {
        fn available(&self) -> bool {
            true
        }

        fn sign_out_pending(&self) -> bool {
            self.0.load(Ordering::SeqCst)
        }

        fn get(&self) -> Answer<Option<AccountInfo>> {
            Box::pin(async {
                Ok(Some(AccountInfo {
                    address: "an earlier account".to_owned(),
                    kind: AccountKind::Device,
                    created_at: 1,
                    chain: ChainStatus::NotOnChainYet,
                    email: None,
                    wallet: None,
                    computers: Some(2),
                }))
            })
        }

        fn devices(&self) -> Answer<Vec<AccountComputer>> {
            let pending = Arc::clone(&self.0);
            Box::pin(async move {
                pending.store(true, Ordering::SeqCst);
                Err(SIGN_OUT_PENDING.to_owned())
            })
        }
    }

    let h = open(cx, Arc::new(Crossing(Arc::new(AtomicBool::new(false)))));
    let account = h.view.read_with(cx, |v, _| v.account().clone());
    assert_eq!(sign_in_note(&account), Some(SIGN_OUT_PENDING));
    assert!(account.signed_in().is_none());
    assert!(!account.sign_in);
    assert!(account.computers.ready().is_none());
}
