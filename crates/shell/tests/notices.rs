// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! System notifications: what is told while another window is in front,
//! the switches that stop it, how much it says, and what pressing it
//! opens. The test platform stands in for the system's notification
//! center.

extern crate ui as gpui;

use std::cell::RefCell;
use std::sync::Arc;

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use futures::{channel::mpsc, StreamExt as _};
use hello_app::Hello;
use isonomic_app::{
    register, testing::wait_until, App, AppContext as Host, Attention, MemorySettings,
};
use isonomic_client::Live;
use isonomic_proto::identity::KitStatus;
use isonomic_proto::models::{DownloadOutcome, DownloadProgress};
use isonomic_proto::{Manifest, ServiceState, ServiceStatus, SystemStatus};
use isonomic_testkit::TestEngine;
use serde_json::json;
use shell::apps::{AppHost, AppState};
use shell::logs::LogSource;
use shell::notices::{JOINED, NO_CONTENT};
use shell::settings::account_port::{AccountInfo, AccountKind, AccountPort, ChainStatus};
use shell::settings::engine::{Answer, SettingsEngine};
use shell::updates::{UpdateStage, UpdateStatus};
use shell::Shell;
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{
    AnyWindowHandle, AppContext as _, Entity, SystemNotificationResponse, TestAppContext,
    VisualTestContext, WindowOptions,
};

const NOTES: &str = "com.example.notes";

thread_local! {
    /// What the app was built with, for the test to ask for attention.
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
}

struct Notes;

impl App for Notes {
    fn manifest() -> Manifest {
        let mut manifest = Hello::manifest();
        (manifest.id, manifest.name) = (NOTES.into(), "Notes".into());
        manifest
    }

    fn build(host: Host, _: &mut gpui::Window, app: &mut gpui::App) -> gpui::AnyView {
        HOST.with(|held| *held.borrow_mut() = Some(host));
        app.new(|_| gpui::Empty).into()
    }
}

/// Answers one download with what the test sends.
struct Engine {
    live: watch::Receiver<Live>,
    events: std::sync::Mutex<Option<mpsc::UnboundedReceiver<DownloadProgress>>>,
    account: Arc<Account>,
}

/// An email account whose computers the test counts, saying each change.
#[derive(Default)]
struct Account {
    computers: std::sync::Mutex<usize>,
    changed: std::sync::Mutex<Option<mpsc::UnboundedReceiver<()>>>,
}

impl AccountPort for Account {
    fn get(&self) -> Answer<Option<AccountInfo>> {
        let computers = *self.computers.lock().unwrap();
        Box::pin(async move {
            Ok(Some(AccountInfo {
                address: "0x5e1f".into(),
                kind: AccountKind::Device,
                created_at: 0,
                chain: ChainStatus::NotOnChainYet,
                email: Some("robin@example.com".into()),
                wallet: None,
                computers: Some(computers),
            }))
        })
    }

    fn changes(&self) -> BoxStream<'static, ()> {
        let changed = self.changed.lock().unwrap().take();
        changed.map_or_else(
            || futures::stream::pending().boxed(),
            |changed| changed.boxed(),
        )
    }
}

impl LogSource for Engine {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

impl SettingsEngine for Engine {
    fn live(&self) -> watch::Receiver<Live> {
        self.live.clone()
    }

    fn kit_status(&self) -> BoxFuture<'static, Result<KitStatus, String>> {
        Box::pin(async { Ok(KitStatus::default()) })
    }

    fn shutdown(&self) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    fn accounts(&self) -> Arc<dyn AccountPort> {
        self.account.clone()
    }

    fn download(&self, _: &str) -> BoxStream<'static, Result<DownloadProgress, String>> {
        let events = self.events.lock().unwrap().take().expect("one download");
        events.map(Ok).boxed()
    }
}

struct Harness {
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    status: watch::Sender<Live>,
    download: mpsc::UnboundedSender<DownloadProgress>,
    account: Arc<Account>,
    account_changed: mpsc::UnboundedSender<()>,
    _runtime: tokio::runtime::Runtime,
}

fn open(cx: &mut TestAppContext) -> Harness {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    let client = engine.client_on(runtime.handle());
    let apps = AppHost::new(client, Arc::new(MemorySettings::default()));
    let (status, live) = watch::channel(Live::default());
    let (download, events) = mpsc::unbounded();
    let (account_changed, changes) = mpsc::unbounded();
    let account = Arc::new(Account {
        computers: std::sync::Mutex::new(1),
        changed: std::sync::Mutex::new(Some(changes)),
    });
    let source = Arc::new(Engine {
        live: live.clone(),
        events: std::sync::Mutex::new(Some(events)),
        account: account.clone(),
    });
    let (window, shell) = cx.update(|cx| {
        ui::init(cx);
        ui::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| {
                let mut shell = Shell::new(live.clone(), source.clone(), cx);
                shell.offer_settings(Arc::new(MemorySettings::default()), cx);
                shell.offer_settings_engine(source);
                shell.mount(register::<Notes>(), apps, cx);
                shell.send_notices(live, window, cx);
                shell
            })
        })
        .expect("open test window")
    });
    cx.run_until_parked();
    let h = Harness {
        window,
        shell,
        status,
        download,
        account,
        account_changed,
        _runtime: runtime,
    };
    h.look(cx);
    h
}

impl Harness {
    /// The window comes to the front.
    fn look(&self, cx: &mut TestAppContext) {
        cx.update_window(self.window, |_, window, _| window.activate_window())
            .unwrap();
        cx.run_until_parked();
    }

    /// Another window comes to the front.
    fn look_away(&self, cx: &mut TestAppContext) {
        VisualTestContext::from_window(self.window, cx).deactivate_window();
    }

    fn switch(&self, cx: &mut TestAppContext, field: &str, on: bool) {
        self.shell.update(cx, |shell, cx| {
            let model = shell.settings_model().unwrap().clone();
            model.update(cx, |model, cx| model.set(field, json!(on), cx));
        });
        cx.run_until_parked();
    }

    fn service(&self, cx: &mut TestAppContext, state: ServiceState) {
        let service = ServiceStatus {
            name: "postgres".into(),
            tier: 1,
            state,
            restart_count: 0,
            last_healthy_unix: None,
        };
        let system = SystemStatus {
            aggregate: state,
            services: vec![service],
            cold_start_ms: None,
        };
        self.status.send_replace(Live {
            system: Some(system),
            ..Default::default()
        });
        cx.run_until_parked();
    }

    fn update(&self, cx: &mut TestAppContext, stage: UpdateStage) {
        let status = UpdateStatus {
            stage,
            version: "2.0.0".into(),
            ..Default::default()
        };
        self.shell
            .update(cx, |shell, cx| shell.set_update(status, cx));
        cx.run_until_parked();
    }

    /// The account now has `computers`, and the engine says it changed.
    fn computers(&self, cx: &mut TestAppContext, computers: usize) {
        *self.account.computers.lock().unwrap() = computers;
        self.account_changed.unbounded_send(()).unwrap();
        cx.run_until_parked();
    }

    fn press(&self, cx: &mut TestAppContext, tag: &str) {
        cx.simulate_system_notification_response(SystemNotificationResponse {
            tag: tag.to_string().into(),
            action_id: None,
        });
        cx.run_until_parked();
    }

    /// The page Settings shows, or the tab on screen.
    fn at(&self, cx: &mut TestAppContext) -> String {
        self.shell
            .read_with(cx, |shell, cx| match shell.settings() {
                Some(settings) => settings.read(cx).page(cx).to_string(),
                None => shell.selected_tab().to_string(),
            })
    }
}

/// Each notice so far: its app, then its words.
fn told(cx: &TestAppContext) -> Vec<(String, String)> {
    let shown = cx.shown_system_notifications().into_iter();
    shown
        .map(|notice| (notice.title.to_string(), notice.body.to_string()))
        .collect()
}

fn own(says: &str) -> (String, String) {
    (shell::APP_NAME.into(), says.into())
}

#[ui::test]
fn a_stopped_service_is_told_once_only_while_the_person_is_elsewhere(cx: &mut TestAppContext) {
    let h = open(cx);
    h.switch(cx, "notify.show_content", true);
    h.service(cx, ServiceState::Healthy);
    h.service(cx, ServiceState::Degraded);
    assert_eq!(told(cx), [], "the window is in front");

    h.service(cx, ServiceState::Healthy);
    h.look_away(cx);
    h.service(cx, ServiceState::Degraded);
    h.service(cx, ServiceState::Starting);
    h.service(cx, ServiceState::Degraded);
    assert_eq!(told(cx), [own("The database stopped working.")]);

    h.service(cx, ServiceState::Starting);
    assert_eq!(cx.delivered_system_notifications().len(), 1);
    h.service(cx, ServiceState::Healthy);
    assert_eq!(cx.delivered_system_notifications(), [], "taken back");

    h.press(cx, "service:postgres");
    assert_eq!(h.at(cx), "engine");
}

#[ui::test]
fn a_switch_that_is_off_stops_its_kind(cx: &mut TestAppContext) {
    let h = open(cx);
    h.look_away(cx);
    h.switch(cx, "notify.engine", false);
    h.service(cx, ServiceState::Degraded);
    assert_eq!(told(cx), []);
    h.switch(cx, "notify.updates", false);
    h.update(cx, UpdateStage::Ready);
    assert_eq!(told(cx), []);
}

#[ui::test]
fn a_notice_says_only_whose_it_is_until_content_is_allowed(cx: &mut TestAppContext) {
    let h = open(cx);
    h.look_away(cx);
    h.update(cx, UpdateStage::Available);
    assert_eq!(told(cx), []);
    h.update(cx, UpdateStage::Ready);
    assert_eq!(told(cx), [own(NO_CONTENT)]);
    h.update(cx, UpdateStage::Ready);
    assert_eq!(told(cx).len(), 1);

    h.press(cx, "update");
    assert_eq!(h.at(cx), "about");
}

#[ui::test]
fn a_download_is_told_when_it_ends_but_not_when_it_is_cancelled(cx: &mut TestAppContext) {
    for (on, outcome, says) in [
        (false, DownloadOutcome::Installed, None),
        (
            true,
            DownloadOutcome::Installed,
            Some("small is ready to use."),
        ),
        (
            true,
            DownloadOutcome::Failed,
            Some("small could not be downloaded."),
        ),
        (true, DownloadOutcome::Cancelled, None),
    ] {
        let before = told(cx).len();
        let h = open(cx);
        h.switch(cx, "notify.show_content", true);
        h.switch(cx, "notify.downloads", on);
        cx.update_window(h.window, |_, window, cx| {
            h.shell.update(cx, |shell, cx| {
                shell.show_settings(window, cx);
                let settings = shell.settings().unwrap().clone();
                settings.update(cx, |view, cx| view.download_model("small".into(), cx));
            })
        })
        .unwrap();
        h.look_away(cx);
        let event = DownloadProgress {
            model: "small".into(),
            received_bytes: 1,
            total_bytes: Some(1),
            outcome: Some(outcome),
            error: None,
        };
        h.download.unbounded_send(event).unwrap();
        cx.run_until_parked();
        let expected: Vec<_> = says.map(own).into_iter().collect();
        assert_eq!(told(cx)[before..], expected[..], "{outcome:?}");
    }
}

#[ui::test]
fn an_app_that_waits_is_told_when_more_waits_and_opens_when_pressed(cx: &mut TestAppContext) {
    let h = open(cx);
    h.switch(cx, "notify.show_content", true);
    cx.update_window(h.window, |_, window, cx| {
        h.shell
            .update(cx, |shell, cx| shell.open_app(NOTES, window, cx))
    })
    .unwrap();
    let tab = h
        .shell
        .read_with(cx, |shell, _| shell.app(NOTES).cloned())
        .unwrap();
    wait_until(cx, &tab, |tab| matches!(tab.state(), AppState::Open(_)));
    let ask = |cx: &mut TestAppContext, attention| {
        HOST.with(|host| host.borrow().as_ref().unwrap().set_attention(attention));
        wait_until(cx, &tab, move |tab| tab.attention() == attention);
        cx.run_until_parked();
    };
    h.look_away(cx);
    ask(cx, Attention::Count(1));
    ask(cx, Attention::Count(3));
    assert_eq!(cx.delivered_system_notifications().len(), 1);
    ask(cx, Attention::Count(2));
    assert_eq!(cx.delivered_system_notifications(), [], "out of date");
    let notes = |says: &str| ("Notes".to_string(), says.to_string());
    let so_far = [
        notes("1 thing is waiting for you."),
        notes("3 things are waiting for you."),
    ];
    assert_eq!(told(cx), so_far);
    ask(cx, Attention::Count(0));

    h.switch(cx, "notify.app.com.example.notes", false);
    ask(cx, Attention::Dot);
    h.switch(cx, "notify.app.com.example.notes", true);
    assert_eq!(told(cx), so_far);
    ask(cx, Attention::None);
    ask(cx, Attention::Dot);
    assert_eq!(told(cx)[2..], [notes("Something is new.")]);
    h.switch(cx, "notify.show_content", false);
    ask(cx, Attention::None);
    ask(cx, Attention::Dot);
    assert_eq!(told(cx)[3..], [notes(NO_CONTENT)]);

    cx.update_window(h.window, |_, window, cx| {
        h.shell.update(cx, |shell, cx| {
            shell.show_settings_page("general", window, cx)
        })
    })
    .unwrap();
    h.press(cx, "app:com.example.notes");
    assert_eq!(h.at(cx), NOTES);
}

#[ui::test]
fn an_app_with_no_tab_that_asks_marks_the_plus_until_its_tab_opens(cx: &mut TestAppContext) {
    let h = open(cx);
    let marked = |cx: &mut TestAppContext, id: &'static str| {
        cx.update_window(h.window, |_, window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some_and(|found| found.visible())
        })
        .unwrap()
    };
    cx.update_window(h.window, |_, window, cx| {
        h.shell.update(cx, |shell, cx| {
            shell.load_at_start(&[NOTES.into()], window, cx)
        })
    })
    .unwrap();
    let tab = h
        .shell
        .read_with(cx, |shell, _| shell.app(NOTES).cloned())
        .unwrap();
    wait_until(cx, &tab, |tab| matches!(tab.state(), AppState::Open(_)));
    assert!(!marked(cx, "attention-new-tab"));
    HOST.with(|host| {
        host.borrow()
            .as_ref()
            .unwrap()
            .set_attention(Attention::Dot)
    });
    wait_until(cx, &tab, |tab| tab.attention() == Attention::Dot);
    assert!(
        marked(cx, "attention-new-tab"),
        "built with no tab, it asks"
    );
    cx.update_window(h.window, |_, window, cx| {
        h.shell
            .update(cx, |shell, cx| shell.open_app(NOTES, window, cx))
    })
    .unwrap();
    cx.run_until_parked();
    assert!(!marked(cx, "attention-new-tab"));
    assert!(
        marked(cx, "attention-com.example.notes"),
        "its own tab says it"
    );
}

#[ui::test]
fn another_computer_joining_the_account_is_told(cx: &mut TestAppContext) {
    let h = open(cx);
    h.switch(cx, "notify.show_content", true);
    h.look_away(cx);
    h.computers(cx, 1);
    assert_eq!(told(cx), [], "nothing joined");
    h.computers(cx, 2);
    assert_eq!(told(cx), [own(JOINED)]);
    h.computers(cx, 1);
    assert_eq!(
        told(cx),
        [own(JOINED)],
        "one leaving is not said as joining"
    );

    h.switch(cx, "notify.account", false);
    h.computers(cx, 2);
    assert_eq!(told(cx), [own(JOINED)], "its switch is off");

    h.press(cx, "account");
    assert_eq!(h.at(cx), "account");
}
