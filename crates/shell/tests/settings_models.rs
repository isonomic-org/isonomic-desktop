// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Models and Connectors against the SDK's in-memory engine over the real
//! client: download, cancel and remove a model; add and remove a provider,
//! with the engine's refusal shown as written; test a provider and count
//! what was sent to it; add a connection by
//! address, sign in to it with the state following the engine's event,
//! and remove it.
//!
//! As in the Engine page's tests, the engine and client run on their own
//! Tokio runtime and each call is finished there before GPUI sees it,
//! since GPUI's test scheduler refuses wakeups from other threads.

extern crate ui as gpui;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use futures::StreamExt as _;
use isonomic_app::MemorySettings;
use isonomic_client::{Client, ClientError, ConnectionStates, Live};
use isonomic_proto::connections::{
    AddConnection, Connection, ConnectionSecret, ConnectionState, ConnectionTool,
};
use isonomic_proto::identity::KitStatus;
use isonomic_proto::models::{CatalogueEntry, DownloadProgress};
use isonomic_proto::providers::{AddProvider, ModelProvider, ProviderState};
use isonomic_proto::usage::ModelUsage;
use isonomic_proto::HardwareProfile;
use isonomic_testkit::{DownloadStep, Gate, TestEngine};
use shell::logs::LogSource;
use shell::settings::account_port::AccountPort;
use shell::settings::data::{Loaded, Tested};
use shell::settings::dialogs::{add_connection, add_provider};
use shell::settings::engine::{Answer, SettingsEngine};
use shell::settings::pages::{connectors, models, providers};
use shell::settings::Settings;
use tokio::runtime::{Handle, Runtime};
use tokio::sync::watch;
use ui::{
    px, size, AppContext as _, Bounds, Entity, Point, TestAppContext, WindowBounds, WindowOptions,
};

/// Calls over the real client, finished on the engine's runtime.
struct Relayed {
    client: Client,
    runtime: Handle,
    live: watch::Receiver<Live>,
    changes: watch::Receiver<ConnectionStates>,
}

fn said(error: ClientError) -> String {
    shell::workspace::engine::said(error)
}

impl Relayed {
    fn call<T, F>(&self, call: impl FnOnce(Client) -> F) -> Answer<T>
    where
        T: Send + 'static,
        F: std::future::Future<Output = Result<T, ClientError>>,
    {
        let answer = self
            .runtime
            .block_on(call(self.client.clone()))
            .map_err(said);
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
        Box::pin(async { Ok(KitStatus::default()) })
    }

    fn shutdown(&self) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn remote(&self) -> Answer<bool> {
        self.call(|c| async move { c.models().remote().await })
    }

    fn set_remote(&self, on: bool) -> Answer<()> {
        self.call(|c| async move { c.models().set_remote(on).await })
    }

    fn catalogue(&self) -> Answer<Vec<CatalogueEntry>> {
        self.call(|c| async move { c.models().catalogue().await })
    }

    /// The events that come within a moment; a download still running
    /// after that stays open, as the engine's would.
    fn download(&self, model: &str) -> BoxStream<'static, Result<DownloadProgress, String>> {
        let (client, model) = (self.client.clone(), model.to_string());
        let events = self.runtime.block_on(async move {
            let mut stream = match client.models().download(&model).await {
                Ok(stream) => stream,
                Err(error) => return (vec![Err(said(error))], true),
            };
            let mut events = Vec::new();
            loop {
                match tokio::time::timeout(Duration::from_millis(300), stream.next()).await {
                    Ok(Some(event)) => {
                        let ended = event.as_ref().map_or(true, |e| e.outcome.is_some());
                        events.push(event.map_err(said));
                        if ended {
                            return (events, true);
                        }
                    }
                    Ok(None) => return (events, true),
                    Err(_) => return (events, false),
                }
            }
        });
        let (events, ended) = events;
        let shown = futures::stream::iter(events);
        if ended {
            shown.boxed()
        } else {
            shown.chain(futures::stream::pending()).boxed()
        }
    }

    fn cancel_download(&self, model: &str) -> Answer<()> {
        let model = model.to_string();
        self.call(|c| async move { c.models().cancel_download(&model).await })
    }

    fn remove_model(&self, model: &str) -> Answer<()> {
        let model = model.to_string();
        self.call(|c| async move { c.models().remove(&model).await })
    }

    fn profile(&self) -> Answer<HardwareProfile> {
        self.call(|c| async move { c.profile().await })
    }

    fn providers(&self) -> Answer<Vec<ModelProvider>> {
        self.call(|c| async move { c.models().providers().await })
    }

    fn add_provider(&self, add: AddProvider) -> Answer<ModelProvider> {
        self.call(|c| async move { c.models().add_provider(add).await })
    }

    fn remove_provider(&self, id: &str) -> Answer<()> {
        let id = id.to_string();
        self.call(|c| async move { c.models().remove_provider(&id).await })
    }

    fn test_provider(&self, id: &str) -> Answer<ModelProvider> {
        let id = id.to_string();
        self.call(|c| async move { c.models().test_provider(&id).await })
    }

    fn usage(&self) -> Answer<Vec<ModelUsage>> {
        self.call(|c| async move { c.models().usage(None).await })
    }

    fn connections(&self) -> Answer<Vec<Connection>> {
        self.call(|c| async move { c.connections().list().await })
    }

    fn connection_changes(&self) -> Option<watch::Receiver<ConnectionStates>> {
        Some(self.changes.clone())
    }

    fn add_connection(&self, add: AddConnection) -> Answer<Connection> {
        self.call(|c| async move { c.connections().add(add).await })
    }

    fn sign_in(&self, id: &str) -> Answer<String> {
        let id = id.to_string();
        self.call(|c| async move { c.connections().sign_in(&id).await.map(|s| s.url) })
    }

    fn remove_connection(&self, id: &str) -> Answer<()> {
        let id = id.to_string();
        self.call(|c| async move { c.connections().remove(&id).await })
    }

    fn tools(&self, id: &str) -> Answer<Vec<ConnectionTool>> {
        let id = id.to_string();
        self.call(|c| async move { c.connections().tools(&id).await })
    }
}

struct Harness {
    engine: TestEngine,
    client: Client,
    view: Entity<Settings>,
    relay: watch::Sender<ConnectionStates>,
    _live: watch::Sender<Live>,
    runtime: Runtime,
}

fn open(cx: &mut TestAppContext, page: &str) -> Harness {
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
    let (relay, changes) = watch::channel(ConnectionStates::default());
    let source: Arc<dyn SettingsEngine> = Arc::new(Relayed {
        client: client.clone(),
        runtime: runtime.handle().clone(),
        live,
        changes,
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
    assert!(view.update(cx, |view, cx| view.open(page, cx)));
    // Opening the page by its key is enough to ask the engine for it.
    cx.run_until_parked();
    Harness {
        engine,
        client,
        view,
        relay,
        _live: live_tx,
        runtime,
    }
}

impl Harness {
    fn installed(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.view.read_with(cx, |view, _| {
            let data = view.models_data();
            let installed = data.installed().expect("the catalogue is read");
            installed.iter().map(|e| e.detail.info.id.clone()).collect()
        })
    }

    /// Show the window the connection events the client has seen.
    fn relay_changes(&self, cx: &mut TestAppContext, want: impl Fn(&ConnectionStates) -> bool) {
        let mut changes = self.client.connections().changes();
        let seen = self.runtime.block_on(async {
            let wait = changes.wait_for(|seen| want(seen));
            tokio::time::timeout(Duration::from_secs(10), wait)
                .await
                .map(|seen| seen.map(|seen| seen.clone()))
        });
        let seen = seen.expect("the event came").expect("the client runs");
        self.relay.send_replace(seen);
        cx.run_until_parked();
    }
}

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
fn a_provider_is_added_refused_in_the_engines_words_and_removed(cx: &mut TestAppContext) {
    let h = open(cx, models::PAGE);
    let providers = |cx: &mut TestAppContext| {
        h.view.read_with(cx, |v, _| {
            v.models_data()
                .providers
                .ready()
                .cloned()
                .expect("providers read")
        })
    };
    assert!(providers(cx).is_empty());

    // The dialog asks for a key before sending; a call without one that
    // reaches the engine anyway is refused in the engine's words.
    let blank = add_provider::call("Lab", 0, "https://lab.example/v1", " ");
    assert_eq!(blank.err(), Some("Enter the provider's API key."));
    let mut refused = add_provider::call("Lab", 0, "https://lab.example/v1", "key-1").unwrap();
    refused.secret = ConnectionSecret::new("");
    let task = h.view.update(cx, |v, cx| v.add_provider(refused, cx));
    cx.run_until_parked();
    let answer = cx.foreground_executor().block_test(task);
    assert_eq!(answer, Err("A provider needs a key.".to_string()));

    let add = add_provider::call("Lab", 0, "https://lab.example/v1", "key-1").unwrap();
    let task = h.view.update(cx, |v, cx| v.add_provider(add, cx));
    cx.run_until_parked();
    assert_eq!(cx.foreground_executor().block_test(task), Ok(()));
    cx.run_until_parked();
    let added = providers(cx);
    assert_eq!(added.len(), 1);
    // The first provider turns "Only this device" off, and the page says so.
    let only_here = |cx: &mut TestAppContext| {
        let read = |v: &Settings, _: &_| v.models_data().only_here.ready().copied();
        h.view.read_with(cx, read)
    };
    assert_eq!(only_here(cx), Some(false));

    h.view
        .update(cx, |v, cx| v.remove_provider(added[0].id.clone(), cx));
    cx.run_until_parked();
    assert!(providers(cx).is_empty());
}

#[ui::test]
fn a_provider_is_tested_and_says_what_was_sent_to_it(cx: &mut TestAppContext) {
    let h = open(cx, models::PAGE);
    let add = add_provider::call("Lab", 0, "https://lab.example/v1", "key-1").unwrap();
    let task = h.view.update(cx, |v, cx| v.add_provider(add, cx));
    cx.run_until_parked();
    assert_eq!(cx.foreground_executor().block_test(task), Ok(()));
    let id = h.view.read_with(cx, |v, _| {
        v.models_data().providers.ready().expect("providers read")[0]
            .id
            .clone()
    });

    // What was sent to its models, every app's together; not another's.
    for (app, model, input) in [(None, "chat", 1_200), (Some("chat"), "chat", 34)] {
        h.engine.models().add_usage(ModelUsage {
            app: app.map(str::to_string),
            model: format!("{id}/{model}"),
            replies: 1,
            input_tokens: input,
            ..ModelUsage::default()
        });
    }
    h.engine.models().add_usage(ModelUsage {
        model: "elsewhere/chat".into(),
        input_tokens: 99,
        ..ModelUsage::default()
    });
    h.view.update(cx, |v, cx| v.load_models(cx));
    cx.run_until_parked();
    let sent = h.view.read_with(cx, |v, _| v.models_data().sent(&id));
    assert_eq!(sent, Loaded::Ready(1_234));
    assert_eq!(providers::sent_words(1_234), "Sent: 1,234 tokens");
    assert_eq!(providers::sent_words(1), "Sent: 1 token");

    // A test that passes, then one the provider fails, in its words: the
    // row shows the provider as the try left it.
    let test = |cx: &mut TestAppContext| {
        h.view.update(cx, |v, cx| v.test_provider(id.clone(), cx));
        let running = h
            .view
            .read_with(cx, |v, _| v.models_data().testing.contains(&id));
        assert!(running, "the row waits for the answer");
        cx.run_until_parked();
        h.view.read_with(cx, |v, _| {
            let data = v.models_data();
            assert!(data.testing.is_empty());
            let state = data.providers.ready().expect("providers read")[0].state;
            (data.tested[&id].clone(), state)
        })
    };
    assert_eq!(test(cx), (Tested::Passed, ProviderState::Ready));
    h.engine.models().fail_provider(&id, "The key was refused.");
    let failed = Tested::Failed("The key was refused.".into());
    assert_eq!(test(cx), (failed, ProviderState::Failed));
    h.engine.models().recover_provider(&id);
    assert_eq!(test(cx), (Tested::Passed, ProviderState::Ready));

    // A provider the engine does not have is refused in its words.
    h.view
        .update(cx, |v, cx| v.test_provider("gone".into(), cx));
    cx.run_until_parked();
    let gone = h
        .view
        .read_with(cx, |v, _| v.models_data().tested["gone"].clone());
    assert!(matches!(gone, Tested::Failed(why) if !why.is_empty()));
}

/// A removed provider takes how its test went and what was sent to it
/// along: one added again starts fresh.
#[ui::test]
fn a_removed_provider_is_forgotten(cx: &mut TestAppContext) {
    let h = open(cx, models::PAGE);
    let add = |cx: &mut TestAppContext| {
        let add = add_provider::call("Lab", 0, "https://lab.example/v1", "key-1").unwrap();
        let task = h.view.update(cx, |v, cx| v.add_provider(add, cx));
        cx.run_until_parked();
        assert_eq!(cx.foreground_executor().block_test(task), Ok(()));
        h.view.read_with(cx, |v, _| {
            v.models_data().providers.ready().expect("providers read")[0]
                .id
                .clone()
        })
    };
    let id = add(cx);
    h.engine.models().add_usage(ModelUsage {
        model: format!("{id}/chat"),
        replies: 1,
        input_tokens: 500,
        ..ModelUsage::default()
    });
    h.engine.models().add_usage(ModelUsage {
        model: "elsewhere/chat".into(),
        input_tokens: 99,
        ..ModelUsage::default()
    });
    h.view.update(cx, |v, cx| v.load_models(cx));
    h.view.update(cx, |v, cx| v.test_provider(id.clone(), cx));
    cx.run_until_parked();
    let known = h.view.read_with(cx, |v, _| {
        let data = v.models_data();
        (data.tested.get(&id).cloned(), data.sent(&id))
    });
    assert_eq!(known, (Some(Tested::Passed), Loaded::Ready(500)));

    h.view.update(cx, |v, cx| v.remove_provider(id.clone(), cx));
    cx.run_until_parked();
    let forgotten = |cx: &mut TestAppContext, id: &str| {
        h.view.read_with(cx, |v, _| {
            let data = v.models_data();
            (data.tested.get(id).cloned(), data.sent(id))
        })
    };
    assert_eq!(forgotten(cx, &id), (None, Loaded::Ready(0)));
    // Another provider's usage stays.
    let elsewhere = h
        .view
        .read_with(cx, |v, _| v.models_data().sent("elsewhere"));
    assert_eq!(elsewhere, Loaded::Ready(99));

    let again = add(cx);
    assert_eq!(forgotten(cx, &again), (None, Loaded::Ready(0)));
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
