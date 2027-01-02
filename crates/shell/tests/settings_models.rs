// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Models and Connectors against the SDK's in-memory engine over the real
//! client: download, cancel and remove a model; turn "Only this device" on
//! and off; add a connection by address, sign in to it with the state
//! following the engine's event, and remove it.

extern crate ui as gpui;

use std::sync::{Arc, Mutex};

use futures::stream::BoxStream;
use futures::StreamExt as _;
use isonomic_proto::connections::ConnectionState;
use isonomic_testkit::{DownloadStep, Gate};
use shell::settings::account_port::AccountPort;
use shell::settings::data::Loaded;
use shell::settings::dialogs::add_connection;
use shell::settings::pages::{connectors, models};
use ui::TestAppContext;

#[path = "support/settings_engine.rs"]
mod settings_engine;

use settings_engine::open;

#[ui::test]
fn a_model_downloads_cancels_and_is_removed(cx: &mut TestAppContext) {
    let h = open(cx, models::PAGE);
    assert_eq!(h.installed(cx), ["chat-small", "embed-small"]);
    let profile = h.view.read_with(cx, |v, _| v.models_data().profile.clone());
    assert!(matches!(profile, Loaded::Ready(_)), "{profile:?}");

    // Download to the end: installed, and nothing followed any more.
    h.engine.models().uninstall("embed-small");
    h.engine
        .models()
        .script_download("embed-small", vec![DownloadStep::Progress(1 << 30)]);
    h.view.update(cx, |v, cx| v.load_models(cx));
    cx.run_until_parked();
    assert_eq!(h.installed(cx), ["chat-small"]);
    h.view
        .update(cx, |v, cx| v.download_model("embed-small".into(), cx));
    cx.run_until_parked();
    assert!(h.engine.models().installed("embed-small"));
    assert_eq!(h.installed(cx), ["chat-small", "embed-small"]);
    assert!(h
        .view
        .read_with(cx, |v, _| v.models_data().downloads.is_empty()));

    // A held download shows its progress until Cancel stops it.
    h.engine.models().uninstall("embed-small");
    let gate = Gate::new();
    h.engine.models().script_download(
        "embed-small",
        vec![DownloadStep::Progress(1 << 20), DownloadStep::Hold(gate)],
    );
    h.view
        .update(cx, |v, cx| v.download_model("embed-small".into(), cx));
    cx.run_until_parked();
    let following = h
        .view
        .read_with(cx, |v, _| v.models_data().downloads.clone());
    assert_eq!(following["embed-small"].received, 1 << 20);
    h.view
        .update(cx, |v, cx| v.cancel_download("embed-small".into(), cx));
    cx.run_until_parked();
    assert!(h
        .view
        .read_with(cx, |v, _| v.models_data().downloads.is_empty()));
    assert!(!h.engine.models().installed("embed-small"));

    // Remove: the engine forgets the file and the list follows.
    h.view
        .update(cx, |v, cx| v.remove_model("chat-small".into(), cx));
    cx.run_until_parked();
    assert!(!h.engine.models().installed("chat-small"));
    assert!(h.installed(cx).is_empty());
}

#[ui::test]
fn only_this_device_is_the_engines_and_can_be_turned_back_on(cx: &mut TestAppContext) {
    let h = open(cx, models::PAGE);
    let on = |cx: &mut TestAppContext| {
        let read = h
            .view
            .read_with(cx, |v, _| v.models_data().only_here.clone());
        read.ready().copied().expect("it is read")
    };
    let online = || h.runtime.block_on(h.client.models().remote()).unwrap();
    assert!(
        on(cx) && !online(),
        "it is on until the person turns it off"
    );
    h.view.update(cx, |v, cx| v.set_only_here(false, cx));
    cx.run_until_parked();
    assert!(!on(cx) && online());
    h.view.update(cx, |v, cx| v.set_only_here(true, cx));
    cx.run_until_parked();
    assert!(on(cx) && !online());

    // A failure overtaken by a newer choice is not shown.
    let refused =
        isonomic_proto::WireError::new(isonomic_proto::ErrorCode::Internal, "The disk is full.");
    h.engine.fail_next("models.remote", refused);
    h.view.update(cx, |v, cx| {
        v.set_only_here(false, cx);
        v.set_only_here(true, cx);
    });
    cx.run_until_parked();
    let failed = h
        .view
        .read_with(cx, |v, _| v.models_data().only_here_failed.clone());
    assert!(on(cx) && failed.is_none(), "{failed:?}");

    // Turned elsewhere, it is read again.
    let (turned, told) = futures::channel::mpsc::unbounded();
    let port = Arc::new(Told(Mutex::new(Some(told))));
    h.view.update(cx, |v, cx| v.set_account_port(port, cx));
    h.engine.models().set_remote_enabled(true);
    turned.unbounded_send(()).unwrap();
    cx.run_until_parked();
    assert!(!on(cx));
}

/// An account port that tells of a change when the test says so.
struct Told(Mutex<Option<futures::channel::mpsc::UnboundedReceiver<()>>>);

impl AccountPort for Told {
    fn changes(&self) -> BoxStream<'static, ()> {
        self.0.lock().unwrap().take().expect("asked once").boxed()
    }
}

#[ui::test]
fn a_connection_is_added_signed_in_and_removed(cx: &mut TestAppContext) {
    let h = open(cx, connectors::PAGE);
    let list = |cx: &mut TestAppContext| {
        h.view.read_with(cx, |v, _| {
            v.connectors_data()
                .list
                .ready()
                .cloned()
                .expect("connections read")
        })
    };
    assert!(list(cx).is_empty());

    // No token: the engine says it needs a sign-in, which starts at once;
    // the engine's event brings it to ready.
    let add = add_connection::call(
        add_connection::Kind::Address,
        "https://tools.example/mcp",
        "",
    )
    .unwrap();
    let task = h
        .view
        .update(cx, |v, cx| v.add_connection("custom".into(), add, cx));
    cx.run_until_parked();
    assert_eq!(cx.foreground_executor().block_test(task), Ok(()));
    cx.run_until_parked();
    let added = list(cx);
    assert_eq!(added.len(), 1);
    let id = added[0].id.clone();
    h.relay_changes(cx, |seen| {
        seen.get(&id)
            .is_some_and(|c| c.state == ConnectionState::Ready)
    });
    assert_eq!(list(cx)[0].state, ConnectionState::Ready);

    // Its sub-page reads its tools; Remove takes it away and goes back.
    h.view.update(cx, |v, cx| v.open_connection(id.clone(), cx));
    cx.run_until_parked();
    let tools = h
        .view
        .read_with(cx, |v, _| v.connectors_data().tools.clone());
    assert!(
        matches!(tools, Loaded::Ready(ref t) if t.is_empty()),
        "{tools:?}"
    );
    h.view
        .update(cx, |v, cx| v.remove_connection(id.clone(), cx));
    cx.run_until_parked();
    assert!(list(cx).is_empty());
    assert!(h
        .view
        .read_with(cx, |v, _| v.connectors_data().open.is_none()));
    // Showing the client's events again does not bring it back.
    h.relay_changes(cx, |_| true);
    assert!(list(cx).is_empty());
}

#[test]
fn a_coming_soon_entry_cannot_be_added() {
    let soon = shell::connectors::CONNECTORS
        .iter()
        .find(|c| !c.available)
        .expect("one entry is coming soon");
    assert!(soon.add("").is_none() && soon.add("token").is_none());
}
