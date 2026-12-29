// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The way into the search box by pointer, in a headless window: the
//! button at the end of the strip of tabs, on every screen, which leaves
//! the cursor in the box.

extern crate ui as gpui;

use std::sync::Arc;

use isonomic_app::MemorySettings;
use isonomic_client::Live;
use isonomic_testkit::TestEngine;
use shell::apps::{lineup, AppHost, LINEUP};
use shell::finder::DIALOG;
use shell::state::ReportState as _;
use shell::Shell;
use tokio::sync::watch;
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, TestAppContext,
    WindowBounds, WindowOptions,
};

#[path = "support/going.rs"]
mod going;

fn open(
    cx: &mut TestAppContext,
) -> (
    tokio::runtime::Runtime,
    TestEngine,
    AnyWindowHandle,
    Entity<Shell>,
) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    let host = AppHost::for_fixture(
        engine.client_on(runtime.handle()),
        Arc::new(MemorySettings::default()),
    );
    let (_, live) = watch::channel(Live::default());
    let (window, shell) = cx.update(|cx| {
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
                let mut shell = Shell::new(live, cx);
                shell.mount_lineup(lineup(&LINEUP, Vec::new()), &host, cx);
                shell.offer_settings(Arc::new(MemorySettings::default()), cx);
                shell
            })
        })
        .expect("open test window")
    });
    (runtime, engine, window, shell)
}

fn click(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.run_until_parked();
}

/// The dialog on show, by its name.
fn dialog(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    shell: &Entity<Shell>,
) -> Option<String> {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        Shell::report_state(shell, window, cx).dialog
    })
    .unwrap()
}

#[ui::test]
fn the_bars_button_opens_the_box_on_every_screen(cx: &mut TestAppContext) {
    let (_runtime, _engine, window, shell) = open(cx);
    // No tab open, an app and Settings, each as a person gets to it.
    let screens: [&dyn Fn(&mut TestAppContext); 3] = [
        &|_| {},
        &|cx| going::go(cx, window, &shell, "com.isonomic.docs"),
        &|cx| click(cx, window, "bar-settings"),
    ];
    for show in screens {
        show(cx);
        click(cx, window, "bar-search");
        assert_eq!(dialog(cx, window, &shell).as_deref(), Some(DIALOG));
        cx.simulate_keystrokes(window, "escape");
        cx.run_until_parked();
        assert_eq!(dialog(cx, window, &shell), None);
    }
}

#[ui::test]
fn the_bars_button_opens_the_box_with_the_cursor_in_it(cx: &mut TestAppContext) {
    let (_runtime, _engine, window, shell) = open(cx);
    click(cx, window, "bar-search");
    cx.simulate_keystrokes(window, "s t u d i o enter");
    cx.run_until_parked();
    assert_eq!(dialog(cx, window, &shell), None);
    assert_eq!(
        shell.read_with(cx, |shell, _| shell.selected_tab().to_owned()),
        "com.isonomic.studio"
    );
}
