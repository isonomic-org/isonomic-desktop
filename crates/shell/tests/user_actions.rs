// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! An app's ask for the person's user-action token, in a headless window:
//! answered by the shell's client only from the app's own click handler,
//! refused anywhere else.

extern crate ui as gpui;

use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use isonomic_app::testing::wait_until;
use isonomic_app::{register, App, AppContext, Manifest, MemorySettings};
use isonomic_client::Live;
use isonomic_proto::agents::schema::{Concurrency, Effect, ToolKind, Value};
use isonomic_proto::agents::{ApprovalId, SessionId, ToolSpec};
use isonomic_proto::manifest::AgentsAccess;
use isonomic_proto::Capabilities;
use isonomic_testkit::TestEngine;
use shell::apps::{AppHost, AppState};
use shell::logs::LogSource;
use shell::Shell;
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{
    div, px, size, AnyView, AnyWindowHandle, AppContext as _, Bounds, Context, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Point, Render,
    StatefulInteractiveElement as _, Styled as _, TestAppContext, TestSupportExt as _, Window,
    WindowBounds, WindowOptions,
};

const ASKER: &str = "com.isonomic.asker";

/// What each ask came back with: the refusal's code, or "token".
static ANSWERS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The approval the app asks for, once one waits.
static WAITING: Mutex<Option<(SessionId, ApprovalId)>> = Mutex::new(None);

struct NoLogs;

impl LogSource for NoLogs {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

/// An app with one Allow button that asks for the token as it is clicked.
struct Asker {
    app: AppContext,
    /// Allow's focus, for Enter on it.
    allow: FocusHandle,
}

impl Asker {
    /// Ask now: from the click handler, or from anywhere else.
    fn ask(&self, cx: &mut Context<Self>) {
        let waiting = WAITING.lock().unwrap().clone().expect("an approval waits");
        let asked = self.app.user_action(&waiting.0, &waiting.1);
        cx.background_spawn(async move {
            let answer = match asked.await {
                Ok(_) => "token".to_string(),
                Err(error) => error.code().to_string(),
            };
            ANSWERS.lock().unwrap().push(answer);
        })
        .detach();
    }
}

impl Render for Asker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            div()
                .id("allow")
                .test_support()
                .track_focus(&self.allow)
                .size(px(80.))
                .child("Allow")
                .on_click(cx.listener(|this, _, _, cx| this.ask(cx))),
        )
    }
}

impl App for Asker {
    fn manifest() -> Manifest {
        Manifest {
            id: ASKER.into(),
            name: "Asker".into(),
            version: "0.1.0".into(),
            icon: "sparkle".into(),
            capabilities: Capabilities {
                agents: Some(AgentsAccess::default()),
                ..Default::default()
            },
            schemas: vec![],
        }
    }

    fn build(app: AppContext, _: &mut Window, cx: &mut ui::App) -> AnyView {
        cx.new(|cx| Asker {
            app,
            allow: cx.focus_handle(),
        })
        .into()
    }
}

/// A session of the app's with one approval waiting for the person.
async fn waiting(engine: &TestEngine) -> (SessionId, ApprovalId) {
    let grant = engine.grant(&Asker::manifest());
    let agents = engine.client().scoped(grant).agents();
    let session = agents.create("test").await.unwrap();
    let post = ToolSpec {
        name: "post".into(),
        description: "The post tool.".into(),
        input_schema: Value::object([("type", Value::from("object"))]),
        kind: ToolKind::Client,
        effects: vec![Effect::ActsOutward],
        concurrency: Concurrency::Serial,
        scope: None,
    };
    let tools = agents.register_client_tools(&session, vec![post]);
    tools.await.unwrap();
    engine
        .agents()
        .with(|host| host.model.calls(&[("post", "{}")]));
    agents.send_text(&session, "Post.").await.unwrap();
    let pending = agents.approvals(None).await.unwrap();
    (session, pending[0].request.approval.clone())
}

fn answers(cx: &mut TestAppContext, count: usize) -> Vec<String> {
    for _ in 0..200 {
        cx.run_until_parked();
        if ANSWERS.lock().unwrap().len() >= count {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    ANSWERS.lock().unwrap().clone()
}

#[ui::test]
fn a_token_is_given_only_inside_the_persons_click(cx: &mut TestAppContext) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    let host = AppHost::new(
        engine.client_on(runtime.handle()),
        Arc::new(MemorySettings::default()),
    );
    let (_, live) = watch::channel(Live::default());
    let (window, shell): (AnyWindowHandle, Entity<Shell>) = cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(900.), px(600.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| {
                let mut shell = Shell::new(live, Arc::new(NoLogs), cx);
                shell.mount(register::<Asker>(), host, cx);
                shell
            })
        })
        .expect("open test window")
    });
    let click = |cx: &mut TestAppContext, id: &'static str| {
        cx.update_window(window, |_, window, cx| {
            window.activate_window();
            window.render_frame(cx);
            window.click(id, cx);
        })
        .unwrap();
    };

    // The person's window, in front, as after their first click in it.
    cx.update_window(window, |_, window, cx| {
        window.activate_window();
        shell.update(cx, |shell, cx| shell.open_app(ASKER, window, cx));
    })
    .unwrap();
    cx.run_until_parked();
    let tab = shell.read_with(cx, |s, _| s.app(ASKER).cloned()).unwrap();
    wait_until(cx, &tab, |tab| matches!(tab.state(), AppState::Open(_)));
    let asker = tab
        .read_with(cx, |tab, _| match tab.state() {
            AppState::Open(app) => app.view().downcast::<Asker>().ok(),
            _ => None,
        })
        .expect("the tab draws the app");

    *WAITING.lock().unwrap() = Some(runtime.block_on(waiting(&engine)));

    // Not from a click: refused, and nothing reaches the engine.
    asker.update(cx, |asker, cx| asker.ask(cx));
    assert_eq!(answers(cx, 1), ["no_user_input"]);
    let mints = |engine: &TestEngine| {
        let calls = engine.calls();
        calls
            .iter()
            .filter(|c| c.method == "approvals.user_action")
            .count()
    };
    assert_eq!(mints(&engine), 0);

    // From the click: the shell's client mints for this app.
    click(cx, "allow");
    assert_eq!(answers(cx, 2), ["no_user_input", "token"]);
    assert_eq!(mints(&engine), 1);

    // After the click is over, the gate is closed again.
    asker.update(cx, |asker, cx| asker.ask(cx));
    assert_eq!(answers(cx, 3), ["no_user_input", "token", "no_user_input"]);
    assert_eq!(mints(&engine), 1);

    // Enter on the focused Allow button clicks it on the key's release,
    // and that click gets its token too.
    cx.update_window(window, |_, window, cx| {
        use ui::InputEvent as _;
        let allow = asker.read(cx).allow.clone();
        window.focus(&allow, cx);
        // Drawn focused, so the button listens for Enter.
        window.render_frame(cx);
        let keystroke = ui::Keystroke::parse("enter").unwrap();
        let down = ui::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        };
        window.dispatch_event(down.to_platform_input(), cx);
    })
    .unwrap();
    // The release is its own event, as the platform sends it: the press's
    // gate is closed by then.
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        use ui::InputEvent as _;
        let keystroke = ui::Keystroke::parse("enter").unwrap();
        window.dispatch_event(ui::KeyUpEvent { keystroke }.to_platform_input(), cx);
    })
    .unwrap();
    assert_eq!(answers(cx, 4)[3], "token");
    assert_eq!(mints(&engine), 2);

    // And once that is over, closed again.
    asker.update(cx, |asker, cx| asker.ask(cx));
    assert_eq!(answers(cx, 5)[4], "no_user_input");
    assert_eq!(mints(&engine), 2);
}
