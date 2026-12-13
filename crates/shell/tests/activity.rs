// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Activity in a headless window, against the in-memory engine: an
//! approval an app's conversation waits on is shown and answered there
//! with the person's own token; a kit is switched on and off; a remembered
//! approval is listed and ended; an app that runs no conversations is not
//! listed, and one mounted after Activity was offered is; a change that
//! fails is said; while a change runs, the tab says so and its controls do
//! nothing.

extern crate ui as gpui;

use std::sync::Arc;

use futures::future::BoxFuture;
use hello_app::Hello;
use isonomic_app::testing::wait_until;
use isonomic_app::{register, App, AppContext, Manifest, MemorySettings};
use isonomic_client::{AppClient, Live};
use isonomic_proto::agents::schema::{Event, ToolOutcome};
use isonomic_proto::agents::SessionId;
use isonomic_proto::manifest::AgentsAccess;
use isonomic_proto::permissions::{FolderAccess, GrantPermission, Grantable, KitState, LinkFolder};
use isonomic_proto::Capabilities;
use isonomic_testkit::TestEngine;
use shell::activity::Activity;
use shell::apps::AppHost;
use shell::logs::LogSource;
use shell::Shell;
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{
    div, px, size, AnyView, AnyWindowHandle, AppContext as _, Bounds, Context, Entity,
    InteractiveElement as _, IntoElement, Point, Render, Styled as _, TestAppContext,
    TestSupportExt as _, Window, WindowBounds, WindowOptions,
};

const WORKER: &str = "com.isonomic.activity-check";
const LATER: &str = "com.isonomic.activity-later";

struct Worker;

impl Render for Worker {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().id("worker-app").test_support().size_full()
    }
}

impl App for Worker {
    fn manifest() -> Manifest {
        Manifest {
            id: WORKER.into(),
            name: "Activity check".into(),
            version: "0.1.0".into(),
            icon: "dot".into(),
            capabilities: Capabilities {
                agents: Some(AgentsAccess {
                    kits: vec!["files".into(), "web".into()],
                }),
                ..Default::default()
            },
            schemas: vec![],
        }
    }

    fn build(_: AppContext, _: &mut Window, app: &mut ui::App) -> AnyView {
        app.new(|_| Worker).into()
    }
}

/// Another app that runs conversations, mounted once the window is up.
struct Later;

impl Render for Later {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().id("later-app").test_support().size_full()
    }
}

impl App for Later {
    fn manifest() -> Manifest {
        Manifest {
            id: LATER.into(),
            name: "Later".into(),
            ..Worker::manifest()
        }
    }

    fn build(_: AppContext, _: &mut Window, app: &mut ui::App) -> AnyView {
        app.new(|_| Later).into()
    }
}

struct NoLogs;

impl LogSource for NoLogs {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

struct Rig {
    engine: TestEngine,
    runtime: tokio::runtime::Runtime,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    host: AppHost,
    activity: Entity<Activity>,
}

fn rig(cx: &mut TestAppContext) -> Rig {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    let client = engine.client_on(runtime.handle());
    let host = AppHost::new(client.clone(), Arc::new(MemorySettings::default()));
    let (_, live) = watch::channel(Live::default());
    let later = host.clone();
    let (window, shell) = cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(900.), px(900.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| {
                let mut shell = Shell::new(live, Arc::new(NoLogs), cx);
                shell.mount(register::<Hello>(), host.clone(), cx);
                shell.offer_activity(client, cx);
                // Mounted after Activity was offered: still followed.
                shell.mount(register::<Worker>(), host, cx);
                shell
            })
        })
        .expect("open test window")
    });
    let shell: Entity<Shell> = shell;
    // The engine answers on its own runtime's threads.
    cx.executor().allow_parking();
    let activity = shell.read_with(cx, |s, _| s.activity().cloned()).unwrap();
    Rig {
        engine,
        runtime,
        window,
        shell,
        host: later,
        activity,
    }
}

impl Rig {
    /// The app's own client, as the window would have granted it.
    fn app(&self) -> AppClient {
        let token = self.engine.grant(&Worker::manifest());
        self.engine.client_on(self.runtime.handle()).scoped(token)
    }

    fn block<T>(&self, f: impl std::future::Future<Output = T>) -> T {
        self.runtime.block_on(f)
    }

    /// Link `Design` for reading and changes that ask first.
    fn link_design(&self) {
        let path = self.engine.permissions().scratch_root().join("Design");
        let grant = GrantPermission {
            app: WORKER.into(),
            grant: Grantable::Folder(LinkFolder {
                path: path.to_string_lossy().into_owned(),
                access: FolderAccess::ReadWrite,
            }),
            session: None,
            expires_at: None,
        };
        let shell = self.engine.client_on(self.runtime.handle());
        self.block(shell.permissions().grant(grant)).unwrap();
    }

    /// A conversation of the app whose model writes a file in `Design`,
    /// left waiting on the person's approval.
    fn waiting_write(&self, app: &AppClient, name: &str) -> SessionId {
        let input = format!("{{\"path\":\"Design/{name}\",\"text\":\"hi\"}}");
        self.engine
            .agents()
            .with(|host| host.model.calls(&[("write_file", input.as_str())]));
        let agents = app.agents();
        let session = self.block(agents.create("test")).unwrap();
        self.block(agents.send_text(&session, "Write it.")).unwrap();
        session
    }

    fn outcomes(&self, session: &SessionId) -> Vec<ToolOutcome> {
        let log = self.engine.agents().log(session);
        log.into_iter()
            .filter_map(|e| match e.event {
                Event::ToolResult(result) => Some(result.outcome),
                _ => None,
            })
            .collect()
    }

    fn shown(&self, cx: &mut TestAppContext, id: &str) -> bool {
        let id = kept(id);
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.try_find(id).map(|e| e.visible()).unwrap_or(false)
        })
        .unwrap()
    }

    fn click(&self, cx: &mut TestAppContext, id: &str) {
        let id = kept(id);
        cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            window.click(id, cx);
        })
        .unwrap();
    }

    /// Open the tab and wait for what it reads on opening.
    fn open(&self, cx: &mut TestAppContext) {
        self.click(cx, "rail-activity");
        self.settle(cx);
    }

    fn error(&self, cx: &mut TestAppContext) -> Option<String> {
        self.activity
            .read_with(cx, |a, _| a.change_error().map(str::to_owned))
    }

    fn count(&self, method: &str) -> usize {
        let calls = self.engine.calls();
        calls
            .iter()
            .filter(|c| c.app.is_none() && c.method == method)
            .count()
    }

    fn settle(&self, cx: &mut TestAppContext) {
        wait_until(cx, &self.activity, |a| !a.is_reading() && !a.is_changing());
    }
}

fn kept(id: &str) -> &'static str {
    Box::leak(id.to_string().into_boxed_str())
}

#[ui::test]
fn a_waiting_approval_is_answered_in_activity(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let app = rig.app();
    rig.link_design();
    let allowed = rig.waiting_write(&app, "a.md");
    let denied = rig.waiting_write(&app, "b.md");
    rig.open(cx);

    // Only the app that runs conversations is listed.
    let ids: Vec<String> = rig
        .activity
        .read_with(cx, |a, _| a.apps().iter().map(|a| a.id.clone()).collect());
    assert_eq!(ids, [WORKER]);
    assert!(rig.shown(cx, &format!("activity-app-{WORKER}")));
    assert!(rig.shown(cx, &format!("activity-folders-{WORKER}")));
    let waiting = rig
        .activity
        .read_with(cx, |a, _| a.apps()[0].waiting.clone());
    assert_eq!(waiting.len(), 2);
    let key = |session: &SessionId| {
        let found = waiting.iter().find(|w| &w.session == session).unwrap();
        format!("{}-{}", found.session, found.request.approval)
    };
    let (allow, deny) = (key(&allowed), key(&denied));
    assert!(rig.shown(cx, &format!("activity-waiting-{allow}")));

    // Allowed here: the window minted the person's token for it.
    rig.click(cx, &format!("activity-allow-{allow}"));
    rig.settle(cx);
    assert_eq!(rig.outcomes(&allowed), [ToolOutcome::Ok]);
    let mints = rig.engine.calls();
    let minted = mints
        .iter()
        .filter(|c| c.app.is_none() && c.method == "approvals.user_action")
        .count();
    assert_eq!(minted, 1);

    // Denied here: the change does not run.
    rig.click(cx, &format!("activity-deny-{deny}"));
    rig.settle(cx);
    let outcomes = rig.outcomes(&denied);
    assert_eq!(outcomes.len(), 1);
    assert_ne!(outcomes[0], ToolOutcome::Ok);
    assert_eq!(rig.activity.read_with(cx, |a, _| a.waiting()), 0);
    assert_eq!(
        rig.activity
            .read_with(cx, |a, _| a.change_error().map(str::to_owned)),
        None
    );
}

#[ui::test]
fn a_kit_is_switched_on_and_off(cx: &mut TestAppContext) {
    let rig = rig(cx);
    // Never opened: the engine doesn't know it, and it holds nothing.
    rig.open(cx);
    assert!(rig.shown(cx, &format!("activity-unopened-{WORKER}")));
    assert!(!rig.shown(cx, "activity-error"));
    let _app = rig.app();
    rig.click(cx, "activity-refresh");
    rig.settle(cx);
    assert!(!rig.shown(cx, &format!("activity-unopened-{WORKER}")));
    let held = |cx: &mut TestAppContext| {
        rig.activity
            .read_with(cx, |a, _| a.apps()[0].held.clone().expect("listed"))
    };
    let kit = |cx: &mut TestAppContext| held(cx).kits[0].state;
    // Files is the folders, so only the web has a switch.
    assert_eq!(held(cx).kits.len(), 1);
    assert_eq!(kit(cx), KitState::NotAsked);
    assert!(rig.shown(cx, &format!("activity-kit-{WORKER}-web")));
    let switch = format!("activity-kit-switch-{WORKER}-web");
    rig.click(cx, &switch);
    rig.settle(cx);
    assert_eq!(kit(cx), KitState::On);
    rig.click(cx, &switch);
    rig.settle(cx);
    assert_eq!(kit(cx), KitState::Off);
}

/// Ending a remembered approval revokes it by its id; one the engine no
/// longer holds is said. (The test engine lists no remembered approvals,
/// so their rows are drawn only against the real engine.)
#[ui::test]
fn ending_a_remembered_approval_revokes_it(cx: &mut TestAppContext) {
    let rig = rig(cx);
    rig.open(cx);
    rig.activity
        .update(cx, |a, cx| a.forget(WORKER, "approval-gone", cx));
    rig.settle(cx);
    let calls = rig.engine.calls();
    let revokes = calls
        .iter()
        .filter(|c| c.app.is_none() && c.method == "permissions.revoke")
        .count();
    assert_eq!(revokes, 1);
    assert!(rig
        .activity
        .read_with(cx, |a, _| a.change_error().is_some()));
    assert!(rig.shown(cx, "activity-error"));
}

#[ui::test]
fn an_app_mounted_after_activity_was_offered_is_listed(cx: &mut TestAppContext) {
    let rig = rig(cx);
    // The rig mounts the worker after offering Activity.
    rig.open(cx);
    assert!(rig.shown(cx, &format!("activity-app-{WORKER}")));
    assert!(!rig.shown(cx, &format!("activity-app-{LATER}")));
    // One mounted once the tab is already open shows up there too.
    let host = rig.host.clone();
    rig.shell
        .update(cx, |shell, cx| shell.mount(register::<Later>(), host, cx));
    rig.click(cx, "activity-refresh");
    rig.settle(cx);
    let ids: Vec<String> = rig
        .activity
        .read_with(cx, |a, _| a.apps().iter().map(|a| a.id.clone()).collect());
    assert_eq!(ids, [WORKER, LATER]);
    assert!(rig.shown(cx, &format!("activity-app-{LATER}")));
    assert!(rig.shown(cx, &format!("activity-unopened-{LATER}")));
}

#[ui::test]
fn a_decision_that_fails_is_said(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let app = rig.app();
    rig.link_design();
    let session = rig.waiting_write(&app, "a.md");
    rig.open(cx);
    let waiting = rig
        .activity
        .read_with(cx, |a, _| a.apps()[0].waiting[0].clone());
    rig.activity
        .update(cx, |a, cx| a.decide(&waiting, true, cx));
    rig.settle(cx);
    assert_eq!(rig.outcomes(&session), [ToolOutcome::Ok]);
    assert_eq!(rig.error(cx), None);
    assert!(!rig.shown(cx, "activity-error"));

    // Answered already: the engine refuses a second answer, and the tab
    // says why.
    rig.activity
        .update(cx, |a, cx| a.decide(&waiting, false, cx));
    rig.settle(cx);
    assert!(rig.error(cx).is_some());
    assert!(rig.shown(cx, "activity-error"));
    assert_eq!(rig.outcomes(&session), [ToolOutcome::Ok]);

    // The next change that works clears it.
    let _app = rig.app();
    rig.activity
        .update(cx, |a, cx| a.switch_kit(WORKER, "web", true, cx));
    rig.settle(cx);
    assert_eq!(rig.error(cx), None);
    assert!(!rig.shown(cx, "activity-error"));
}

#[ui::test]
fn while_a_change_runs_the_tab_says_so_and_its_controls_wait(cx: &mut TestAppContext) {
    let rig = rig(cx);
    let app = rig.app();
    rig.link_design();
    let session = rig.waiting_write(&app, "a.md");
    rig.open(cx);
    assert!(!rig.shown(cx, "activity-changing"));
    let key = rig.activity.read_with(cx, |a, _| {
        let w = &a.apps()[0].waiting[0];
        format!("{}-{}", w.session, w.request.approval)
    });

    // A change starts: the tab says so at once.
    rig.activity
        .update(cx, |a, cx| a.switch_kit(WORKER, "web", true, cx));
    assert!(rig.activity.read_with(cx, |a, _| a.is_changing()));
    assert!(rig.shown(cx, "activity-changing"));
    // Allow is disabled meanwhile, and a change asked for anyway is not
    // run.
    rig.click(cx, &format!("activity-allow-{key}"));
    rig.activity
        .update(cx, |a, cx| a.forget(WORKER, "approval-gone", cx));
    rig.settle(cx);
    assert!(!rig.shown(cx, "activity-changing"));
    assert_eq!(rig.count("approvals.user_action"), 0);
    assert_eq!(rig.count("permissions.revoke"), 0);
    assert!(rig.outcomes(&session).is_empty());
    assert_eq!(rig.activity.read_with(cx, |a, _| a.waiting()), 1);
    assert_eq!(rig.error(cx), None);

    // Once it is done, the same press goes through.
    rig.click(cx, &format!("activity-allow-{key}"));
    rig.settle(cx);
    assert_eq!(rig.count("approvals.user_action"), 1);
    assert_eq!(rig.outcomes(&session), [ToolOutcome::Ok]);
}
