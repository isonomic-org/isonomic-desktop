// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Privacy & permissions against the SDK's in-memory engine over the real
//! client: link a folder, turn web access on and off, unlink the folder,
//! with the engine's refusal shown as written. Problem reports: the mode
//! is the reports crate's own, and a deleted report is gone from disk.
//! The window's own pages: a switch per app on Notifications, developer
//! tabs and Reset all settings on Advanced.
//!
//! As in the Models tests, the engine and client run on their own Tokio
//! runtime and each call is finished there before GPUI sees it.

extern crate ui as gpui;

use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_app::{MemorySettings, SettingsStore as _};
use isonomic_client::{Client, Live};
use isonomic_proto::identity::KitStatus;
use isonomic_proto::manifest::{AgentsAccess, Capabilities, Manifest};
use isonomic_proto::permissions::{GrantPermission, KitState, Permissions, Revocable, FILES_KIT};
use isonomic_testkit::TestEngine;
use reports::settings::Mode;
use serde_json::{json, Value};
use shell::logs::LogSource;
use shell::settings::data::Loaded;
use shell::settings::data_privacy::{web, InstalledApp};
use shell::settings::engine::{Answer, SettingsEngine};
use shell::settings::pages::connectors::DEVELOPER_TABS;
use shell::settings::pages::{notifications, privacy};
use shell::settings::{Settings, APP, KEY};
use tokio::runtime::{Handle, Runtime};
use tokio::sync::watch;
use ui::{
    px, size, AppContext as _, Bounds, Entity, Point, TestAppContext, WindowBounds, WindowOptions,
};

const CHAT: &str = "com.isonomic.chat";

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

    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>> {
        Box::pin(async { Ok(KitStatus::default()) })
    }

    fn shutdown(&self) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn app_permissions(&self, app: &str) -> Answer<Permissions> {
        let app = app.to_string();
        self.call(|c| async move { c.permissions().list(Some(&app)).await })
    }

    fn grant(&self, grant: GrantPermission) -> Answer<Permissions> {
        self.call(|c| async move { c.permissions().grant(grant).await })
    }

    fn revoke(&self, app: &str, permission: Revocable) -> Answer<()> {
        let app = app.to_string();
        self.call(|c| async move { c.permissions().revoke(&app, permission).await })
    }
}

fn manifest() -> Manifest {
    Manifest {
        id: CHAT.into(),
        name: "Chat".into(),
        version: "1.0.0".into(),
        icon: "chat".into(),
        capabilities: Capabilities {
            agents: Some(AgentsAccess {
                kits: vec![FILES_KIT.into(), "web".into()],
            }),
            ..Default::default()
        },
        schemas: vec![],
    }
}

struct Harness {
    engine: TestEngine,
    view: Entity<Settings>,
    store: Arc<MemorySettings>,
    _live: watch::Sender<Live>,
    _runtime: Runtime,
}

fn open(cx: &mut TestAppContext) -> Harness {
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
    engine.grant(&manifest());
    let (live_tx, live) = watch::channel(Live {
        connected: true,
        ..Live::default()
    });
    let source: Arc<dyn SettingsEngine> = Arc::new(Relayed {
        client,
        runtime: runtime.handle().clone(),
        live,
    });
    let store = Arc::new(MemorySettings::default());
    let kept = Arc::clone(&store);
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
            cx.new(|cx| {
                let mut view = Settings::new(kept, Some(source), cx);
                view.set_apps(vec![InstalledApp::from_manifest(&manifest())], cx);
                view
            })
        })
        .expect("open test window")
    });
    cx.run_until_parked();
    Harness {
        engine,
        view,
        store,
        _live: live_tx,
        _runtime: runtime,
    }
}

fn held(cx: &mut TestAppContext, h: &Harness) -> Permissions {
    h.view
        .read_with(cx, |view, _| match view.privacy_data().held.get(CHAT) {
            Some(Loaded::Ready(held)) => held.clone(),
            other => panic!("not read: {other:?}"),
        })
}

#[ui::test]
fn folders_and_web_access_change_through_the_engine(cx: &mut TestAppContext) {
    let h = open(cx);
    h.view.update(cx, |view, cx| view.open(privacy::PAGE, cx));
    cx.run_until_parked();
    // Shown: what the app holds is read.
    assert!(held(cx, &h).folders.is_empty());
    assert_eq!(web(&held(cx, &h)), Some(KitState::NotAsked));

    h.view
        .update(cx, |view, cx| view.open_app_permissions(CHAT.into(), cx));
    let folder = h.engine.permissions().scratch_root().join("Design");
    h.view
        .update(cx, |view, cx| view.link_folder(CHAT.into(), &folder, cx));
    cx.run_until_parked();
    let linked = held(cx, &h).folders;
    assert_eq!(linked.len(), 1);
    assert_eq!(linked[0].name, "Design");

    h.view
        .update(cx, |view, cx| view.set_web(CHAT.into(), true, cx));
    cx.run_until_parked();
    assert_eq!(web(&held(cx, &h)), Some(KitState::On));
    h.view
        .update(cx, |view, cx| view.set_web(CHAT.into(), false, cx));
    cx.run_until_parked();
    assert_eq!(web(&held(cx, &h)), Some(KitState::Off));

    let id = linked[0].id.clone();
    h.view
        .update(cx, |view, cx| view.unlink_folder(CHAT.into(), id, cx));
    cx.run_until_parked();
    assert!(held(cx, &h).folders.is_empty());

    // A folder the engine never links: its words, as written.
    let outside = h.engine.permissions().scratch_root();
    h.view
        .update(cx, |view, cx| view.link_folder(CHAT.into(), &outside, cx));
    cx.run_until_parked();
    let failed = h
        .view
        .read_with(cx, |view, _| view.privacy_data().failed.clone());
    assert!(failed.is_some_and(|why| !why.is_empty()));
    assert!(held(cx, &h).folders.is_empty());

    // Nothing remembered to clear; clearing still asks every app.
    h.view.update(cx, |view, cx| view.clear_approvals(cx));
    cx.run_until_parked();
    let (clearing, failed) = h.view.read_with(cx, |view, _| {
        let data = view.privacy_data();
        (data.clearing, data.clear_failed.clone())
    });
    assert!(!clearing);
    assert_eq!(failed, None);
}

#[ui::test]
fn problem_reports_are_the_reports_crate_s_own(cx: &mut TestAppContext) {
    let h = open(cx);
    let capsule = tempfile::tempdir().unwrap();
    let store = reports::store::Store::in_capsule(capsule.path());
    store.save(&json!({"kind": "panic"}), 1_000).unwrap();
    let kept = Arc::new(reports::kept::Kept::in_capsule(capsule.path()));
    h.view
        .update(cx, |view, cx| view.use_reports(Arc::clone(&kept), cx));
    cx.run_until_parked();
    let (mode, list) = h.view.read_with(cx, |view, _| {
        let data = view.privacy_data();
        (
            data.report_mode,
            data.reports.ready().cloned().unwrap_or_default(),
        )
    });
    assert_eq!(mode, Some(Mode::Ask));
    assert_eq!(list.len(), 1);

    h.view
        .update(cx, |view, cx| view.set_report_mode(Mode::Never, cx));
    cx.run_until_parked();
    assert_eq!(kept.settings().mode, Mode::Never);

    h.view
        .update(cx, |view, cx| view.delete_report(list[0].clone(), cx));
    cx.run_until_parked();
    assert!(kept.pending().is_empty());
    let left = h.view.read_with(cx, |view, _| {
        view.privacy_data().reports.ready().map(Vec::len)
    });
    assert_eq!(left, Some(0));
}

#[ui::test]
fn the_window_s_own_pages_keep_their_switches(cx: &mut TestAppContext) {
    let h = open(cx);
    let model = h.view.read_with(cx, |view, _| view.model().clone());
    model.update(cx, |model, cx| {
        model.set(&notifications::app_field(CHAT), Value::Bool(false), cx);
        model.set(DEVELOPER_TABS, Value::Bool(true), cx);
        model.set(privacy::ANALYTICS, Value::Bool(true), cx);
    });
    cx.run_until_parked();
    let flushed = model.read_with(cx, |model, _| model.flushed());
    cx.foreground_executor().block_test(flushed);
    let kept = h.store.get(APP, KEY).expect("written");
    assert_eq!(kept["notify.app.com.isonomic.chat"], Value::Bool(false));
    assert_eq!(kept[DEVELOPER_TABS], Value::Bool(true));
    assert_eq!(kept[privacy::ANALYTICS], Value::Bool(true));

    // Reset all settings: every field back to its default.
    h.view.update(cx, |view, cx| view.reset_all(cx));
    cx.run_until_parked();
    let flushed = model.read_with(cx, |model, _| model.flushed());
    cx.foreground_executor().block_test(flushed);
    assert_eq!(h.store.get(APP, KEY), Some(json!({})));
    assert!(!model.read_with(cx, |model, _| model.flag(DEVELOPER_TABS, false)));
}
