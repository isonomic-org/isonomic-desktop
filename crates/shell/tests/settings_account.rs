// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Account and Devices & sync. The recovery kit against the SDK's
//! in-memory engine over the real client: save it (shown once, written to
//! a file as given, recorded as saved), then restore it, which spends it
//! and leads straight to saving the new one. Signing in, connecting a
//! wallet, signing out and closing the account through the scripted
//! account port, and the disabled sign-in of a build without it. Only the
//! test engine's public test words and made-up accounts appear here.

// The scripted account port exists only with debug assertions.
#![cfg(debug_assertions)]

extern crate ui as gpui;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use futures::channel::oneshot;
use futures::future::BoxFuture;
use isonomic_app::MemorySettings;
use isonomic_client::{Client, Live};
use isonomic_proto::identity::{Identity, KitRestore, KitRestored, KitStatus, RecoveryKit};
use isonomic_testkit::TestEngine;
use shell::logs::LogSource;
use shell::settings::account_fake::Scripted;
use shell::settings::account_port::{
    AccountKind, AccountPort, ChainStatus, EmailSignedIn, Unavailable, WalletStatus, ENGINE_WAITS,
    NO_SIGN_IN,
};
use shell::settings::data_account::EmailFor;
use shell::settings::dialogs::{self, account::Which};
use shell::settings::engine::{Answer, SettingsEngine};
use shell::settings::ids;
use shell::settings::pages::account::{sign_in_note, KitRow};
use shell::settings::wallet_pairing::PairFor;
use shell::settings::Settings;
use tokio::runtime::{Handle, Runtime};
use tokio::sync::watch;
use ui::component::WindowExt as _;
use ui::test::{TestQueryExt as _, TestWindowExt as _};
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, ElementId, Entity, Point, TestAppContext,
    WindowBounds, WindowOptions,
};

/// Holds the next "kit saved" answer back until the test lets it go.
type Gate = Arc<Mutex<Option<oneshot::Receiver<()>>>>;

struct Relayed {
    client: Client,
    runtime: Handle,
    live: watch::Receiver<Live>,
    gate: Gate,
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

    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>> {
        self.call(|c| async move { c.kit_status().await })
    }

    fn shutdown(&self) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn identity(&self) -> Answer<Identity> {
        self.call(|c| async move { c.identity().await })
    }

    fn kit_export(&self) -> Answer<RecoveryKit> {
        self.call(|c| async move { c.kit_export(true).await })
    }

    fn kit_saved(&self) -> Answer<()> {
        let answer = self.call(|c| async move { c.kit_saved().await });
        match self.gate.lock().unwrap().take() {
            Some(held) => Box::pin(async move {
                let _ = held.await;
                answer.await
            }),
            None => answer,
        }
    }

    fn kit_restore(&self, restore: KitRestore) -> Answer<KitRestored> {
        self.call(|c| async move { c.kit_restore(restore).await })
    }
}

struct Harness {
    view: Entity<Settings>,
    gate: Gate,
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
    let gate = Gate::default();
    let source: Arc<dyn SettingsEngine> = Arc::new(Relayed {
        client,
        runtime: runtime.handle().clone(),
        live,
        gate: gate.clone(),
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
        gate,
        _engine: engine,
        _live: live_tx,
        _runtime: runtime,
    }
}

fn kit_row(cx: &mut TestAppContext, h: &Harness) -> Option<KitRow> {
    h.view.read_with(cx, |view, _| view.kit().cloned())
}

/// Every named element drawn in `window` now.
fn drawn(cx: &mut TestAppContext, window: AnyWindowHandle) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        for element in window.elements() {
            for id in element.path() {
                if let ElementId::Name(name) = id {
                    found.insert(name.to_string());
                }
            }
        }
    })
    .unwrap();
    found
}

#[ui::test]
fn the_kit_is_saved_then_restored_and_its_successor_saved(cx: &mut TestAppContext) {
    let h = open(cx, Arc::new(Unavailable));
    let id = h.view.read_with(cx, |v, _| {
        v.account().identity.ready().map(|i| i.id.clone())
    });
    assert!(id.is_some(), "the local ID is read from the engine");
    assert_eq!(kit_row(cx, &h).unwrap().status(), "Not saved");

    // Save: the words are shown once, the file is the kit as given.
    h.view.update(cx, |v, cx| v.save_kit(cx));
    cx.run_until_parked();
    let words = h
        .view
        .read_with(cx, |v, _| v.kit_words().map(<[String]>::to_vec))
        .unwrap();
    assert_eq!(words.len(), 24);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("kit.json");
    h.view.update(cx, |v, cx| v.save_kit_to(file.clone(), cx));
    cx.run_until_parked();
    let saved = std::fs::read_to_string(&file).unwrap();
    let given = h.view.read_with(cx, |v, _| {
        v.account()
            .kit
            .as_ref()
            .unwrap()
            .kit
            .ready()
            .unwrap()
            .kit
            .clone()
    });
    assert_eq!(saved, given);
    assert!(
        !saved.contains(&words.join(" ")),
        "the file never holds the words"
    );

    // Done waits for the tick, then records the kit as saved.
    h.view.update(cx, |v, cx| v.finish_kit(cx));
    cx.run_until_parked();
    assert!(h.view.read_with(cx, |v, _| v.account().kit.is_some()));
    h.view.update(cx, |v, cx| {
        v.tick_kit(true, cx);
        v.finish_kit(cx);
    });
    cx.run_until_parked();
    assert!(h.view.read_with(cx, |v, _| v.account().kit.is_none()));
    assert_eq!(kit_row(cx, &h).unwrap().status(), "Saved");

    // Restore, from its dialog: a word off the list is named by position,
    // then the person is asked before the unused ID is set aside.
    let window = cx.update(|cx| cx.windows()[0]);
    let weak = h.view.downgrade();
    cx.update_window(window, |_, window, cx| {
        dialogs::account::open(weak, Which::Restore, window, cx)
    })
    .unwrap();
    h.view
        .update(cx, |v, cx| v.use_restore_file(file.clone(), cx));
    cx.run_until_parked();
    let mut typed = words.clone();
    typed[2] = "notaword".into();
    h.view
        .update(cx, |v, cx| v.restore_kit(&typed.join(" "), cx));
    let problem = h.view.read_with(cx, |v, _| {
        v.account().restore.as_ref().unwrap().problem.clone()
    });
    assert_eq!(problem.as_deref(), Some("Word 3 is not on the list."));
    let typed = words.join(" ");
    h.view.update(cx, |v, cx| v.restore_kit(&typed, cx));
    assert!(h
        .view
        .read_with(cx, |v, _| v.account().restore.as_ref().unwrap().confirming));
    h.view.update(cx, |v, cx| v.restore_kit(&typed, cx));
    cx.run_until_parked();

    // The old kit is spent: the save step of the new kit follows at once,
    // with the engine's note as written.
    let (restored, note) = h.view.read_with(cx, |v, _| {
        let account = v.account();
        assert!(account.restore.is_none());
        let flow = account.kit.as_ref().expect("the new kit's save step");
        (
            v.kit_words().map(<[String]>::to_vec).unwrap(),
            flow.note.clone(),
        )
    });
    assert_ne!(restored, words, "a restore makes new words");
    assert!(note.is_some_and(|n| !n.is_empty()));

    // Saving the new kit ends the restore dialog on "saved", not on
    // "Nothing was changed".
    h.view.update(cx, |v, cx| {
        v.tick_kit(true, cx);
        v.finish_kit(cx);
    });
    cx.run_until_parked();
    let shown = drawn(cx, window);
    assert!(shown.contains(&ids::part(&Which::Kit.id(), "saved").to_string()));
    assert!(!shown.contains(&ids::part(&Which::Restore.id(), "closed").to_string()));
    cx.update_window(window, |_, window, cx| window.close_dialog(cx))
        .unwrap();
    h.view.update(cx, |v, cx| v.release_account_dialogs(cx));

    // The spent kit is refused, in the engine's words.
    h.view.update(cx, |v, cx| {
        v.start_restore(cx);
        v.use_restore_file(file.clone(), cx);
    });
    cx.run_until_parked();
    h.view.update(cx, |v, cx| {
        v.restore_kit(&typed, cx);
        v.restore_kit(&typed, cx);
    });
    cx.run_until_parked();
    let refused = h.view.read_with(cx, |v, _| {
        v.account().restore.as_ref().unwrap().refused.clone()
    });
    assert!(refused.is_some_and(|why| why.contains("Nothing was changed")));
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
fn signing_out_waits_for_the_kit_and_closing_ends_the_account(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::signed_in());
    let h = open(cx, port.clone());
    // The only computer, its kit not saved: signing out waits.
    assert!(h.view.read_with(cx, |v, _| v.kit_guard()));
    h.view.update(cx, |v, cx| {
        v.start_sign_out(cx);
        v.sign_out(cx);
    });
    cx.run_until_parked();
    assert!(!port.calls().iter().any(|c| c.starts_with("sign_out")));

    h.view.update(cx, |v, cx| {
        v.save_kit(cx);
    });
    cx.run_until_parked();
    h.view.update(cx, |v, cx| {
        v.tick_kit(true, cx);
        v.finish_kit(cx);
    });
    cx.run_until_parked();
    assert!(!h.view.read_with(cx, |v, _| v.kit_guard()));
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
        v.save_kit(cx);
    });
    cx.run_until_parked();
    h.view.update(cx, |v, cx| v.release_account_dialogs(cx));
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(5));
    cx.run_until_parked();
    let account = h.view.read_with(cx, |v, _| v.account().clone());
    assert!(account.wallet.is_none() && account.kit.is_none());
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
    assert!(
        h.view.read_with(cx, |v, _| v.kit_words().is_none()),
        "no words held"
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

    // Done on one kit, then a new kit asked for before the answer: the
    // new kit's words stay on show.
    h.view.update(cx, |v, cx| v.save_kit(cx));
    cx.run_until_parked();
    let (release, held) = oneshot::channel();
    *h.gate.lock().unwrap() = Some(held);
    h.view.update(cx, |v, cx| {
        v.tick_kit(true, cx);
        v.finish_kit(cx);
        v.release_account_dialogs(cx);
        v.save_kit(cx);
    });
    cx.run_until_parked();
    let shown = h
        .view
        .read_with(cx, |v, _| v.kit_words().map(<[String]>::to_vec));
    assert!(shown.is_some());
    release.send(()).unwrap();
    cx.run_until_parked();
    assert_eq!(
        h.view
            .read_with(cx, |v, _| v.kit_words().map(<[String]>::to_vec)),
        shown,
        "the older Done does not end the newer kit"
    );
}

#[ui::test]
fn one_account_change_at_a_time_and_never_this_computer(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::signed_in_with(
        AccountKind::Wallet,
        ChainStatus::OnChain,
    ));
    let h = open(cx, port.clone());
    // A wallet account is never held back by the kit.
    assert!(!h.view.read_with(cx, |v, _| v.kit_guard()));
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
