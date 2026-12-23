// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Account's passkeys over a scripted account: added on our web page,
//! given up, refused and removed, and never without an account.

// The scripted account port exists only with debug assertions.
#![cfg(debug_assertions)]

extern crate ui as gpui;

use std::sync::Arc;

use isonomic_app::MemorySettings;
use shell::settings::account_fake::Scripted;
use shell::settings::account_port::AccountPort;
use shell::settings::Settings;
use ui::{AppContext as _, Entity, TestAppContext, WindowOptions};

fn open(cx: &mut TestAppContext, port: Arc<dyn AccountPort>) -> Entity<Settings> {
    let (_, view) = cx.update(|cx| {
        ui::init(cx);
        ui::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|cx| Settings::new(Arc::new(MemorySettings::default()), None, cx))
        })
        .expect("open test window")
    });
    view.update(cx, |view, cx| {
        view.set_account_port(port, cx);
        view.open("account", cx);
    });
    cx.run_until_parked();
    view
}

#[ui::test]
fn a_passkey_is_added_in_the_browser_and_removed(cx: &mut TestAppContext) {
    let passkeys = |cx: &mut TestAppContext, view: &Entity<Settings>| {
        view.read_with(cx, |v, _| {
            v.account().passkeys.ready().map_or(0, |all| all.len())
        })
    };
    // Never without an account: a passkey makes none.
    let nobody = Arc::new(Scripted::default());
    let view = open(cx, nobody.clone());
    view.update(cx, |v, cx| v.add_passkey(cx));
    cx.run_until_parked();
    assert!(!nobody.calls().contains(&"passkey_begin".to_string()));

    let port = Arc::new(Scripted::signed_in().web_waits());
    view.update(cx, |v, cx| v.set_account_port(port.clone(), cx));
    cx.run_until_parked();
    // Given up, it leaves nothing behind and other changes can go on.
    view.update(cx, |v, cx| v.add_passkey(cx));
    cx.run_until_parked();
    assert!(cx.opened_url().is_some());
    // One change at a time: no other goes to the port meanwhile.
    view.update(cx, |v, cx| {
        v.remove_email(cx);
        assert!(!v.remove_passkey("test-passkey-1".into(), cx));
    });
    cx.run_until_parked();
    assert!(!port.calls().iter().any(|c| c.contains("remove")));
    view.update(cx, |v, cx| v.cancel_passkey(cx));
    cx.run_until_parked();
    assert!(port.calls().contains(&"web_cancel attempt-1".to_string()));
    assert!(!port.passkey_answers(None));
    assert!(view.read_with(cx, |v, _| v.account().busy.is_none()));

    // Refused, the row says why; then it is added.
    for refused in [Some("No passkey was made."), None] {
        view.update(cx, |v, cx| v.add_passkey(cx));
        cx.run_until_parked();
        assert!(port.passkey_answers(refused));
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert_eq!(v.account().passkey_said.as_deref(), refused);
            assert!(v.account().busy.is_none());
        });
    }
    assert_eq!(passkeys(cx, &view), 1);

    view.update(cx, |v, cx| {
        assert!(v.remove_passkey("test-passkey-1".into(), cx));
    });
    cx.run_until_parked();
    assert_eq!(passkeys(cx, &view), 0);
}
