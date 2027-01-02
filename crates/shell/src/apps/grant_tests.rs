// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Hold individual in-memory engine replies until the test releases them.

use super::super::{AppHost, AppState, AppTab};
use hello_app::Hello;
use isonomic_app::{register, MemorySettings};
use isonomic_client::{Client, Connector, Options};
use isonomic_proto::io::{read_message, write_message};
use isonomic_proto::{ErrorCode, Outcome, Reply, ServerMessage, WireError};
use isonomic_testkit::TestEngine;
use std::sync::{mpsc, Arc};
use std::time::Duration;
use tokio::sync::oneshot;
use ui::test::TestWindowExt as _;
use ui::{AnyWindowHandle, AppContext as _, Entity, Task, TestAppContext};

type Release = oneshot::Sender<()>;

fn controlled(engine: &TestEngine, pending: mpsc::Sender<Release>) -> Connector {
    let connect = engine.connector();
    Arc::new(move || {
        let connecting = connect();
        let pending = pending.clone();
        Box::pin(async move {
            let (mut replies, mut requests) = tokio::io::split(connecting.await?);
            let (client, proxy) = tokio::io::duplex(256 * 1024);
            let (mut input, output) = tokio::io::split(proxy);
            tokio::spawn(async move { tokio::io::copy(&mut input, &mut requests).await });
            let output = Arc::new(tokio::sync::Mutex::new(output));
            tokio::spawn(async move {
                while let Ok(Some(message)) = read_message::<_, ServerMessage>(&mut replies).await {
                    let output = output.clone();
                    if matches!(
                        message,
                        ServerMessage::Response {
                            outcome: Outcome::Result(Reply::Granted { .. }) | Outcome::Error(_),
                            ..
                        }
                    ) {
                        let (send, wait) = oneshot::channel();
                        if pending.send(send).is_err() {
                            return;
                        }
                        tokio::spawn(async move {
                            if wait.await.is_ok() {
                                write_message(&mut *output.lock().await, &message)
                                    .await
                                    .unwrap();
                            }
                        });
                    } else {
                        write_message(&mut *output.lock().await, &message)
                            .await
                            .unwrap();
                    }
                }
            });
            Ok(Box::new(client) as isonomic_client::BoxedStream)
        })
    })
}

struct Views(Vec<Entity<AppTab>>);

impl ui::Render for Views {
    fn render(&mut self, _: &mut ui::Window, _: &mut ui::Context<Self>) -> impl ui::IntoElement {
        use ui::ParentElement as _;
        ui::div().children(self.0.iter().cloned())
    }
}

struct Tabs {
    views: Entity<Views>,
    window: AnyWindowHandle,
    first: Entity<AppTab>,
    engine: TestEngine,
    pending: mpsc::Receiver<Release>,
    _runtime: tokio::runtime::Runtime,
}

impl Tabs {
    fn new(cx: &mut TestAppContext) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let engine = runtime.block_on(async { TestEngine::new() });
        let (send, pending) = mpsc::channel();
        let client = Client::start(
            runtime.handle(),
            controlled(&engine, send),
            Options::new("test").with_shell_status(false),
        );
        let host = AppHost::for_fixture(client, Arc::new(MemorySettings::default()));
        cx.executor().allow_parking();
        let (window, views) = cx.update(|cx| {
            ui::init(cx);
            ui::open_window(Default::default(), cx, |_, cx| {
                let first = cx.new(|_| AppTab::new(register::<Hello>(), host));
                cx.new(|_| Views(vec![first]))
            })
            .unwrap()
        });
        let first = views.read_with(cx, |views, _| views.0[0].clone());
        Self {
            views,
            window,
            first,
            engine,
            pending,
            _runtime: runtime,
        }
    }

    fn ask(&self, cx: &mut TestAppContext, tab: &Entity<AppTab>) -> Task<()> {
        let task = cx
            .update_window(self.window, |_, window, cx| {
                tab.update(cx, |tab, cx| tab.ask(window, cx))
            })
            .unwrap();
        cx.run_until_parked();
        task
    }

    fn reply(&self) -> Release {
        self.pending
            .recv_timeout(Duration::from_secs(5))
            .expect("pending engine reply")
    }

    fn sibling(&self, cx: &mut TestAppContext) -> Entity<AppTab> {
        let tab = self.first.update(cx, |tab, cx| tab.add_sibling(cx));
        self.views.update(cx, |views, cx| {
            views.0.push(tab.clone());
            cx.notify();
        });
        cx.update_window(self.window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        tab
    }

    fn check_reuse(&self, cx: &mut TestAppContext, survivor: &Entity<AppTab>, count: usize) {
        let later = self.sibling(cx);
        let _task = self.ask(cx, &later);
        cx.update(|cx| {
            if let AppState::Failed(error) = survivor.read(cx).state() {
                panic!("survivor failed: {error}");
            }
            assert!(matches!(survivor.read(cx).state(), AppState::Open(_)));
            assert!(
                matches!(later.read(cx).state(), AppState::Open(_)),
                "later tab must open from cache"
            );
        });
        assert_eq!(
            self.engine
                .calls()
                .iter()
                .filter(|c| c.method == "apps.grant")
                .count(),
            count
        );
    }
}

fn close_one(cx: &mut TestAppContext, first: bool) {
    let tabs = Tabs::new(cx);
    let second = tabs.sibling(cx);
    let a = tabs.ask(cx, &tabs.first);
    let reply = tabs.reply();
    let b = tabs.ask(cx, &second);
    let (closed, survivor) = if first {
        (&tabs.first, &second)
    } else {
        (&second, &tabs.first)
    };
    cx.update(|cx| {
        assert!(matches!(closed.read(cx).state(), AppState::Granting));
        assert!(matches!(survivor.read(cx).state(), AppState::Granting));
        closed.update(cx, |tab, cx| tab.close(cx));
    });
    reply.send(()).unwrap();
    cx.foreground_executor()
        .clone()
        .block_test(futures::future::join(a, b));
    assert!(closed.read_with(cx, |tab, _| matches!(tab.state(), AppState::Closed)));
    tabs.check_reuse(cx, survivor, 1);
}

#[ui::test]
fn close_first_waiter(cx: &mut TestAppContext) {
    close_one(cx, true);
}

#[ui::test]
fn close_second_waiter(cx: &mut TestAppContext) {
    close_one(cx, false);
}

fn reopen(cx: &mut TestAppContext, refused: bool, old_first: bool) {
    let tabs = Tabs::new(cx);
    let tab = &tabs.first;
    if refused {
        tabs.engine.fail_next(
            "apps.grant",
            WireError::new(ErrorCode::CapabilityDenied, "old request"),
        );
    }
    let old = tabs.ask(cx, tab);
    let stale = tabs.reply();
    tab.update(cx, |tab, cx| tab.close(cx));
    let new = tabs.ask(cx, tab);
    let fresh = tabs.reply();
    let executor = cx.foreground_executor().clone();
    if old_first {
        stale.send(()).unwrap();
        executor.block_test(old);
        assert!(
            tab.read_with(cx, |tab, _| matches!(tab.state(), AppState::Granting)
                && tab.granted().is_none())
        );
        fresh.send(()).unwrap();
        executor.block_test(new);
    } else {
        fresh.send(()).unwrap();
        executor.block_test(new);
        let token = tab.read_with(cx, |tab, _| tab.granted().unwrap().token().clone());
        stale.send(()).unwrap();
        executor.block_test(old);
        assert!(tab.read_with(cx, |tab, _| tab.granted().unwrap().token() == &token));
    }
    tabs.check_reuse(cx, tab, 2);
}

#[ui::test]
fn stale_success_while_reopening(cx: &mut TestAppContext) {
    reopen(cx, false, true);
}

#[ui::test]
fn stale_refusal_while_reopening(cx: &mut TestAppContext) {
    reopen(cx, true, true);
}

#[ui::test]
fn stale_success_after_reopening(cx: &mut TestAppContext) {
    reopen(cx, false, false);
}

#[ui::test]
fn stale_refusal_after_reopening(cx: &mut TestAppContext) {
    reopen(cx, true, false);
}
