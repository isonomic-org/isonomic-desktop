// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The account port over the SDK's in-memory engine and its sign-in
//! service: signing in with an email code and with a wallet, what is said
//! when either is refused, "Only this device", and signing out.

use std::time::Duration;

/// Only a test build connects a wallet on the engine's page, in the browser.
const TEST_BUILD: bool = cfg!(feature = "test-sign-in");

use futures::StreamExt as _;
use isonomic_proto::account::Anchor;
use isonomic_proto::{ErrorCode, WireError};
use isonomic_testkit::{FakeAccount, TestEngine, ACCOUNT_CODE};
use shell::settings::account_engine::{EngineAccounts, ONLY_COMPUTER};
use shell::settings::account_port::{
    AccountKind, AccountPort as _, ChainStatus, EmailSignedIn, Serves, SignInWith, WalletStatus,
    NOT_YET,
};
use tokio::runtime::Runtime;

const PERSON: &str = "person@example.com";
const RIGHT: &str = ACCOUNT_CODE;
const EXISTING: &str = "0x1111111111111111111111111111111111111111";

struct Rig {
    runtime: Runtime,
    engine: TestEngine,
    accounts: EngineAccounts,
}

impl Rig {
    /// An engine where "Only this device" is off.
    fn new() -> Rig {
        let rig = Self::only_here();
        rig.engine.models().set_remote_enabled(true);
        rig
    }

    /// An engine as it first starts: "Only this device" is on.
    fn only_here() -> Rig {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let engine = runtime.block_on(async { TestEngine::new() });
        let client = engine.client_on(runtime.handle());
        let accounts = EngineAccounts::new(client);
        Rig {
            runtime,
            engine,
            accounts,
        }
    }

    fn wait<T>(&self, answer: impl std::future::Future<Output = T>) -> T {
        let limit = Duration::from_secs(10);
        let answer = async { tokio::time::timeout(limit, answer).await };
        self.runtime.block_on(answer).expect("answered in time")
    }

    fn service(&self) -> FakeAccount {
        self.engine.account()
    }
}

#[test]
fn what_is_offered_is_known_once_the_account_is_read() {
    let rig = Rig::new();
    assert!(!rig.accounts.available() && !rig.accounts.offers_wallet());
    assert_eq!(rig.wait(rig.accounts.get()), Ok(None));
    assert!(rig.accounts.available());
    assert_eq!(rig.accounts.offers_wallet(), TEST_BUILD);
}

#[test]
fn an_older_engine_offers_no_way_to_sign_in() {
    let unknown = || WireError::new(ErrorCode::UnknownMethod, "no such method");
    // One from before accounts.
    let rig = Rig::new();
    rig.engine.fail_next("account.get", unknown());
    assert_eq!(rig.wait(rig.accounts.get()), Err(NOT_YET.to_owned()));
    assert!(!rig.accounts.available() && !rig.accounts.offers_wallet());
    // One that keeps the account and signs nobody in.
    let rig = Rig::new();
    rig.engine.fail_next("account.email_verify", unknown());
    rig.engine.fail_next("account.sign_in_cancel", unknown());
    assert_eq!(rig.wait(rig.accounts.get()), Ok(None));
    assert!(!rig.accounts.available() && !rig.accounts.offers_wallet());
    // One that signs in with an email only.
    let rig = Rig::new();
    rig.engine.fail_next("account.sign_in_cancel", unknown());
    assert_eq!(rig.wait(rig.accounts.get()), Ok(None));
    assert!(rig.accounts.available() && !rig.accounts.offers_wallet());
}

#[test]
fn finding_out_what_is_offered_sends_and_changes_nothing() {
    // Also while "Only this device" is on, and while a page is open.
    let rig = Rig::only_here();
    assert_eq!(rig.wait(rig.accounts.get()), Ok(None));
    assert!(rig.accounts.available());
    assert_eq!(rig.accounts.offers_wallet(), TEST_BUILD);
    rig.engine.models().set_remote_enabled(true);
    rig.service().hold_pages(true);
    let page = rig.wait(rig.accounts.wallet_begin()).unwrap();
    rig.wait(rig.accounts.get()).unwrap();
    assert_eq!(rig.service().open_pages().len(), 1, "{}", page.url);
    assert!(rig.service().emails().is_empty());
    // A code that was sent still works after the account is read.
    rig.wait(rig.accounts.wallet_cancel(page.id)).unwrap();
    rig.wait(rig.accounts.email_begin(PERSON.into())).unwrap();
    rig.wait(rig.accounts.get()).unwrap();
    let right = rig.accounts.email_verify(PERSON.into(), RIGHT.into());
    assert_eq!(rig.wait(right), Ok(EmailSignedIn::NewAccount));
}

#[test]
fn an_engine_without_only_this_device_has_nothing_to_turn_off() {
    let rig = Rig::new();
    let unknown = WireError::new(ErrorCode::UnknownMethod, "no such method");
    rig.engine.fail_next("models.remote_state", unknown);
    assert_eq!(rig.wait(rig.accounts.only_this_device()), Ok(false));
}

#[test]
fn an_engine_that_lists_no_computers_still_shows_the_account() {
    let rig = Rig::new();
    let page = rig.wait(rig.accounts.wallet_begin()).unwrap();
    rig.wait(rig.accounts.wallet_status(page.id)).unwrap();
    let unknown = WireError::new(ErrorCode::UnknownMethod, "no such method");
    rig.engine.fail_next("account.devices", unknown.clone());
    let account = rig.wait(rig.accounts.get()).unwrap().expect("signed in");
    assert_eq!(account.computers, None);
    // One that can't just now: still signed in, and the list says why.
    let locked = WireError::new(ErrorCode::Internal, "The key store is locked.");
    rig.engine.fail_next("account.devices", locked.clone());
    let account = rig.wait(rig.accounts.get()).unwrap().expect("signed in");
    assert_eq!(account.computers, None);
    rig.engine.fail_next("account.devices", locked);
    let listed = rig.wait(rig.accounts.devices());
    assert!(listed.is_err_and(|why| why.contains("The key store is locked.")));
    // What the pinned engine can't do is not offered: only adding an email.
    let only_adding = Serves {
        add_email: true,
        ..Serves::default()
    };
    assert_eq!(rig.accounts.serves(), only_adding);
    rig.engine.fail_next("account.export", unknown);
    assert_eq!(rig.wait(rig.accounts.export()), Err(NOT_YET.to_owned()));
}

#[test]
fn an_email_makes_a_built_in_wallet_on_this_computer() {
    let rig = Rig::new();
    let accounts = &rig.accounts;
    // Nothing was sent: no code can be right.
    assert!(rig
        .wait(accounts.email_verify(PERSON.into(), RIGHT.into()))
        .is_err());
    rig.wait(accounts.email_begin(PERSON.into())).unwrap();
    let wrong = rig.wait(accounts.email_verify(PERSON.into(), "000000".into()));
    assert!(wrong.is_err_and(|why| !why.is_empty()));
    let other = rig.wait(accounts.email_verify("other@example.com".into(), RIGHT.into()));
    assert!(other.is_err(), "a code is for the address it was sent to");
    assert_eq!(rig.wait(accounts.get()), Ok(None));
    let done = rig.wait(accounts.email_verify(PERSON.into(), RIGHT.into()));
    assert_eq!(done, Ok(EmailSignedIn::NewAccount));
    let account = rig.wait(accounts.get()).unwrap().expect("signed in");
    // The engine makes built-in wallets: the email is its way back.
    assert_eq!(account.kind, AccountKind::BuiltIn);
    assert_eq!(account.email.as_deref(), Some(PERSON));
    assert_eq!(account.chain, ChainStatus::NotOnChainYet);
    assert_eq!(account.computers, Some(1));
    let computers = rig.wait(accounts.devices()).unwrap();
    assert!(computers.len() == 1 && computers[0].this);
    assert_eq!(
        rig.service()
            .emails()
            .iter()
            .filter(|(to, what)| to == PERSON && what == "code")
            .count(),
        1
    );
}

#[test]
fn an_engine_without_built_in_wallets_makes_an_email_account() {
    let unknown = WireError::new(ErrorCode::UnknownMethod, "no such method");
    let rig = Rig::new();
    rig.engine.fail_next("account.wallet_create", unknown);
    assert_eq!(rig.wait(rig.accounts.get()), Ok(None));
    rig.wait(rig.accounts.email_begin(PERSON.into())).unwrap();
    let done = rig.wait(rig.accounts.email_verify(PERSON.into(), RIGHT.into()));
    assert_eq!(done, Ok(EmailSignedIn::NewAccount));
    let account = rig.wait(rig.accounts.get()).unwrap().expect("signed in");
    assert_eq!(account.kind, AccountKind::Device);
}

#[test]
fn an_email_with_an_account_is_joined() {
    let rig = Rig::new();
    rig.service().existing(PERSON, EXISTING);
    rig.wait(rig.accounts.email_begin(PERSON.into())).unwrap();
    let done = rig.wait(rig.accounts.email_verify(PERSON.into(), RIGHT.into()));
    assert_eq!(done, Ok(EmailSignedIn::Joined));
    let account = rig.wait(rig.accounts.get()).unwrap().unwrap();
    assert_eq!(
        (account.address.as_str(), account.computers),
        (EXISTING, Some(2))
    );
    // Nor is a number made up where the engine doesn't list them.
    let unknown = WireError::new(ErrorCode::UnknownMethod, "no such method");
    rig.engine.fail_next("account.devices", unknown);
    let account = rig.wait(rig.accounts.get()).unwrap().unwrap();
    assert_eq!(account.computers, None);
    assert_eq!(EmailSignedIn::among(None), EmailSignedIn::SignedIn);
}

#[test]
fn an_unreachable_service_is_said_and_can_be_tried_again() {
    let rig = Rig::new();
    rig.service().set_reachable(false);
    let said = rig
        .wait(rig.accounts.email_begin(PERSON.into()))
        .unwrap_err();
    assert!(!said.is_empty() && !said.contains("Engine("), "{said}");
    rig.service().set_reachable(true);
    rig.wait(rig.accounts.email_begin(PERSON.into())).unwrap();
}

#[test]
fn a_wallet_signs_in_on_the_page() {
    let rig = Rig::new();
    let page = rig.wait(rig.accounts.wallet_begin()).unwrap();
    assert!(page.code.is_some());
    let stands = rig.wait(rig.accounts.wallet_status(page.id)).unwrap();
    let account = rig.wait(rig.accounts.get()).unwrap().unwrap();
    assert_eq!(stands, WalletStatus::Done(account.address));
    assert_eq!(account.kind, AccountKind::Wallet);
    assert!(account.wallet.is_some() && account.email.is_none());
}

#[test]
fn a_wallet_account_adds_an_email() {
    let rig = Rig::new();
    assert!(rig.accounts.serves().add_email);
    let page = rig.wait(rig.accounts.wallet_begin()).unwrap();
    rig.wait(rig.accounts.wallet_status(page.id)).unwrap();
    rig.wait(rig.accounts.email_add_begin(PERSON.into()))
        .unwrap();
    let wrong = rig.wait(
        rig.accounts
            .email_add_finish(PERSON.into(), "000000".into()),
    );
    assert!(wrong.is_err_and(|why| !why.is_empty()));
    let other = rig.wait(
        rig.accounts
            .email_add_finish("other@example.com".into(), RIGHT.into()),
    );
    assert!(other.is_err(), "a code is for the address it was sent to");
    rig.wait(rig.accounts.email_add_finish(PERSON.into(), RIGHT.into()))
        .unwrap();
    let account = rig.wait(rig.accounts.get()).unwrap().unwrap();
    assert_eq!(
        account.kind,
        AccountKind::Wallet,
        "still the wallet's account"
    );
    assert_eq!(account.email.as_deref(), Some(PERSON));
    // An account that has an email is refused another, in the engine's words.
    let again = rig.wait(rig.accounts.email_add_begin("second@example.com".into()));
    assert!(again.is_err_and(|why| !why.is_empty()));
}

#[test]
fn a_wallet_that_declines_or_never_answers_signs_nothing_in() {
    let rig = Rig::new();
    rig.service().hold_pages(true);
    for expires in [false, true] {
        let page = rig.wait(rig.accounts.wallet_begin()).unwrap();
        let service = rig.service();
        let stands = rig.wait(async {
            let status = tokio::spawn(rig.accounts.wallet_status(page.id.clone()));
            tokio::time::sleep(Duration::from_millis(20)).await;
            assert!(!status.is_finished(), "it waits for the person");
            assert!(match expires {
                true => service.expire_page(&page.id),
                false => service.decline_page(&page.id),
            });
            status.await.unwrap()
        });
        let expected = match expires {
            true => WalletStatus::NoAnswer,
            false => WalletStatus::Declined,
        };
        assert_eq!(stands, Ok(expected));
    }
    assert_eq!(rig.wait(rig.accounts.get()), Ok(None));
}

#[test]
fn a_page_let_go_signs_nothing_in() {
    let rig = Rig::new();
    rig.service().hold_pages(true);
    let page = rig
        .wait(rig.accounts.web_sign_in_begin(SignInWith::Wallet))
        .unwrap();
    let refused = rig.wait(async {
        let done = tokio::spawn(rig.accounts.web_sign_in_finish(page.id.clone()));
        tokio::time::sleep(Duration::from_millis(20)).await;
        rig.accounts.web_cancel(page.id.clone()).await.unwrap();
        done.await.unwrap()
    });
    assert!(refused.is_err());
    assert!(!rig.service().finish_page(&page.id));
    assert_eq!(rig.wait(rig.accounts.get()), Ok(None));
}

#[test]
fn only_this_device_is_read_and_turned_off() {
    let rig = Rig::only_here();
    assert_eq!(rig.wait(rig.accounts.only_this_device()), Ok(true));
    // Reading the account works; what needs the network is refused, and
    // nothing was sent.
    assert_eq!(rig.wait(rig.accounts.get()), Ok(None));
    assert_eq!(rig.accounts.offers_wallet(), TEST_BUILD);
    let said = rig
        .wait(rig.accounts.email_begin(PERSON.into()))
        .unwrap_err();
    assert!(said.contains("Only this device"), "{said}");
    assert!(rig.service().emails().is_empty());
    rig.wait(rig.accounts.leave_only_this_device()).unwrap();
    assert_eq!(rig.wait(rig.accounts.only_this_device()), Ok(false));
    rig.wait(rig.accounts.email_begin(PERSON.into())).unwrap();
}

#[test]
fn a_change_made_elsewhere_is_told() {
    let rig = Rig::new();
    let mut changes = rig.accounts.changes();
    rig.wait(rig.accounts.wallet_begin()).unwrap();
    // The first call has the client connected, so it hears of this.
    rig.service().set_anchor(Anchor::Behind);
    assert_eq!(rig.wait(changes.next()), Some(()));
    // "Only this device" pauses the account.
    rig.engine.models().set_remote_enabled(false);
    assert_eq!(rig.wait(changes.next()), Some(()));
}

#[test]
fn signing_out_keeps_or_deletes_as_chosen() {
    let rig = Rig::new();
    for delete in [false, true] {
        let page = rig.wait(rig.accounts.wallet_begin()).unwrap();
        rig.wait(rig.accounts.wallet_status(page.id)).unwrap();
        rig.wait(rig.accounts.sign_out(delete)).unwrap();
        assert_eq!(rig.wait(rig.accounts.get()), Ok(None));
    }
    // The engine is told what to keep, the window what to delete.
    assert_eq!(rig.service().sign_outs(), [true, false]);
}

#[test]
fn an_only_computer_signs_out_and_an_engine_that_refuses_says_so() {
    let rig = Rig::new();
    // Each time with another address: a new code waits half a minute.
    let sign_in = |rig: &Rig, address: &str| {
        rig.wait(rig.accounts.email_begin(address.into())).unwrap();
        rig.wait(rig.accounts.email_verify(address.into(), RIGHT.into()))
            .unwrap();
    };
    // An account's only computer signs out without a recovery kit.
    sign_in(&rig, PERSON);
    assert_eq!(rig.wait(rig.accounts.sign_out(false)), Ok(()));
    assert_eq!(rig.wait(rig.accounts.get()), Ok(None));
    assert_eq!(rig.service().sign_outs(), [true]);
    // An engine that still refuses it is said plainly.
    sign_in(&rig, "another@example.com");
    let refused = WireError::new(ErrorCode::AccountRefused, "A recovery kit is needed.");
    rig.engine.fail_next("account.sign_out", refused);
    let said = rig.wait(rig.accounts.sign_out(false));
    assert_eq!(said, Err(ONLY_COMPUTER.to_owned()));
    // What an engine says of deleting the data is shown as written.
    let why = "This version can't delete your data here yet.";
    let refused = WireError::new(ErrorCode::AccountRefused, why);
    rig.engine.fail_next("account.sign_out", refused);
    assert_eq!(rig.wait(rig.accounts.sign_out(true)), Err(why.to_owned()));
    assert!(rig.wait(rig.accounts.get()).unwrap().is_some());
    assert_eq!(rig.service().sign_outs(), [true]);
    // Refused for another reason: the engine's words.
    let rig = Rig::new();
    let why = "This computer is not signed in.";
    assert_eq!(rig.wait(rig.accounts.sign_out(false)), Err(why.to_owned()));
}

#[test]
fn a_wallet_that_is_refused_says_why() {
    let rig = Rig::new();
    let page = rig.wait(rig.accounts.wallet_begin()).unwrap();
    let why = "This wallet's account is on another computer.";
    let refused = WireError::new(ErrorCode::AccountRefused, why);
    rig.engine.fail_next("account.sign_in_finish", refused);
    let stands = rig.wait(rig.accounts.wallet_status(page.id));
    assert_eq!(stands, Ok(WalletStatus::Refused(why.to_owned())));
}
