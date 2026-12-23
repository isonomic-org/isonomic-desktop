// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings as people get it: nothing sends them to a recovery kit, holds
//! signing out until one is saved, or offers to remove another computer.
//! The other Settings tests draw those parts with `show_left_out`.

extern crate ui as gpui;

use std::sync::Arc;

use isonomic_app::MemorySettings;
use shell::settings::account_fake::Scripted;
use shell::settings::account_port::{AccountKind, AccountPort, ChainStatus, Unavailable};
use shell::settings::pages::account::{NO_PASSWORD, NO_PASSWORD_LOCAL};
use shell::settings::Settings;
use ui::test::{TestQueryExt as _, TestWindowExt as _};
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, ElementId, Entity, Point, TestAppContext,
    WindowBounds, WindowOptions,
};

fn open(
    cx: &mut TestAppContext,
    port: Arc<dyn AccountPort>,
) -> (AnyWindowHandle, Entity<Settings>) {
    let (window, view) = cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(1376.), px(4000.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| Settings::new(Arc::new(MemorySettings::default()), None, cx))
        })
        .expect("open test window")
    });
    view.update(cx, |view, cx| view.set_account_port(port, cx));
    cx.run_until_parked();
    (window, view)
}

/// The ids drawn on `page`.
fn drawn(
    cx: &mut TestAppContext,
    (window, view): &(AnyWindowHandle, Entity<Settings>),
    page: &str,
) -> Vec<String> {
    view.update(cx, |view, cx| view.open(page, cx));
    cx.run_until_parked();
    cx.update_window(*window, |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        let elements = window.elements();
        let ids = elements.iter().flat_map(|element| element.path());
        ids.filter_map(|id| match id {
            ElementId::Name(name) => Some(name.to_string()),
            _ => None,
        })
        .collect()
    })
    .unwrap()
}

#[ui::test]
fn no_kit_and_no_removing_a_computer(cx: &mut TestAppContext) {
    let signed_in = Scripted::signed_in_with(AccountKind::Device, ChainStatus::NotOnChainYet);
    let ports: [Arc<dyn AccountPort>; 2] = [Arc::new(Unavailable), Arc::new(signed_in)];
    for port in ports {
        let open = open(cx, port);
        let account = drawn(cx, &open, "account");
        assert!(account
            .iter()
            .any(|id| id == "settings.account.no-password-note"));
        for id in &account {
            assert!(
                !id.contains("recovery-kit") && !id.contains("new-kit"),
                "{id}"
            );
        }
        for id in drawn(cx, &open, "devices") {
            assert!(
                !(id.contains("computers.") && id.ends_with(".remove")),
                "{id}"
            );
        }
    }
    for says in [NO_PASSWORD, NO_PASSWORD_LOCAL] {
        assert!(!says.contains("kit"), "{says}");
    }
}

#[ui::test]
fn signing_out_waits_for_no_kit(cx: &mut TestAppContext) {
    let port = Arc::new(Scripted::signed_in());
    let (_, view) = open(cx, port.clone());
    assert!(!view.read_with(cx, |v, _| v.kit_guard()));
    view.update(cx, |v, cx| {
        v.start_sign_out(cx);
        v.sign_out_deletes(false, cx);
        v.sign_out(cx);
    });
    cx.run_until_parked();
    assert!(port.calls().contains(&"sign_out delete=false".to_string()));
}
