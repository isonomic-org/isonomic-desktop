// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A wallet account's own email over the SDK's in-memory engine: adding
//! one, changing it with a code to each address, and removing it.

use isonomic_testkit::ACCOUNT_CODE;
use shell::settings::account_port::{AccountKind, AccountPort as _, WalletStatus};
use shell::settings::wallet_pairing::PairFor;

#[path = "support/account_rig.rs"]
mod account_rig;
use account_rig::Rig;

const PERSON: &str = "person@example.com";
const RIGHT: &str = ACCOUNT_CODE;

#[test]
fn a_wallet_account_adds_an_email() {
    let rig = Rig::new();
    assert!(rig.accounts.serves().add_email);
    assert!(matches!(
        rig.pair(PairFor::NewAccount),
        WalletStatus::Done(_)
    ));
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
fn a_wallet_account_changes_its_email_and_removes_it() {
    let rig = Rig::new();
    let serves = rig.accounts.serves();
    assert!(serves.change_email && serves.remove_email);
    assert!(matches!(
        rig.pair(PairFor::NewAccount),
        WalletStatus::Done(_)
    ));
    rig.wait(rig.accounts.email_add_begin(PERSON.into()))
        .unwrap();
    rig.wait(rig.accounts.email_add_finish(PERSON.into(), RIGHT.into()))
        .unwrap();

    let new = "new@example.com";
    rig.wait(rig.accounts.email_change_begin(new.into()))
        .unwrap();
    let wrong = rig.wait(rig.accounts.email_change_finish(
        new.into(),
        RIGHT.into(),
        "000000".into(),
    ));
    assert!(
        wrong.is_err_and(|why| !why.is_empty()),
        "the old address's code is checked"
    );
    rig.wait(
        rig.accounts
            .email_change_finish(new.into(), RIGHT.into(), RIGHT.into()),
    )
    .unwrap();
    let account = rig.wait(rig.accounts.get()).unwrap().unwrap();
    assert_eq!(account.kind, AccountKind::Wallet);
    assert_eq!(account.email.as_deref(), Some(new));

    rig.wait(rig.accounts.email_remove()).unwrap();
    let account = rig.wait(rig.accounts.get()).unwrap().unwrap();
    assert_eq!(account.email, None, "the wallet signs in without it");
}
