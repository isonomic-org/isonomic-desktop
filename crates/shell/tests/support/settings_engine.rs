// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Settings over the SDK's in-memory engine and the real client, for the
//! Models, Providers and Connectors tests. The engine and client run on their
//! own Tokio runtime and each call is finished there before GPUI sees it,
//! since GPUI's test scheduler refuses wakeups from other threads.

use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use futures::StreamExt as _;
use isonomic_app::MemorySettings;
use isonomic_client::{Client, ClientError, ConnectionStates, Live};
use isonomic_proto::connections::{AddConnection, Connection, ConnectionTool};
use isonomic_proto::identity::KitStatus;
use isonomic_proto::models::{CatalogueEntry, DownloadProgress};
use isonomic_proto::providers::{AddProvider, ModelProvider};
use isonomic_proto::usage::ModelUsage;
use isonomic_proto::HardwareProfile;
use isonomic_testkit::TestEngine;
use shell::logs::LogSource;
use shell::settings::engine::{Answer, SettingsEngine};
use shell::settings::Settings;
use tokio::runtime::{Handle, Runtime};
use tokio::sync::watch;
use ui::{
    px, size, AppContext as _, Bounds, Entity, Point, TestAppContext, WindowBounds, WindowOptions,
};

/// Calls over the real client, finished on the engine's runtime.
pub struct Relayed {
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

#[allow(dead_code, reason = "not every test reads every part")]
pub struct Harness {
    pub engine: TestEngine,
    pub client: Client,
    pub view: Entity<Settings>,
    pub relay: watch::Sender<ConnectionStates>,
    _live: watch::Sender<Live>,
    pub runtime: Runtime,
}

/// Settings open on `page`, over the SDK's in-memory engine.
pub fn open(cx: &mut TestAppContext, page: &str) -> Harness {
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
    #[allow(dead_code, reason = "not every test asks")]
    pub fn installed(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.view.read_with(cx, |view, _| {
            let data = view.models_data();
            let installed = data.installed().expect("the catalogue is read");
            installed.iter().map(|e| e.detail.info.id.clone()).collect()
        })
    }

    /// Show the window the connection events the client has seen.
    #[allow(dead_code, reason = "not every test asks")]
    pub fn relay_changes(&self, cx: &mut TestAppContext, want: impl Fn(&ConnectionStates) -> bool) {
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
