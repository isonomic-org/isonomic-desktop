// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Flow developer tab in a headless window: a graph joins the rail and
//! draws in Flow's editor, takes the keyboard (again when the tab is chosen
//! from the rail, and when a later graph replaces it on screen), is
//! replaced by a later graph, and says why when there is none. The sample runs to its answer.

extern crate ui as gpui;

use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_client::Live;
use shell::flow::{Opened, FLOW_TAB};
use shell::logs::LogSource;
use shell::Shell;
use tokio::sync::watch;
use ui::flow::{RunOptions, RunOutcome, Targets, Value};
use ui::flow_tab::{blank_flow, engine, read_flow, sample_flow, FlowTab};
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Focusable as _, Point,
    TestAppContext, WindowBounds, WindowOptions,
};

struct NoLogs;

impl LogSource for NoLogs {
    fn last_lines(&self, _: &str) -> BoxFuture<'static, Result<Vec<String>, String>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn retry(&self, _: &str) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<Shell>) {
    let (_, live) = watch::channel(Live::default());
    cx.update(|cx| {
        ui::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: Point::default(),
                size: size(px(900.), px(700.)),
            })),
            ..Default::default()
        };
        ui::open_window(options, cx, |_, cx| {
            cx.new(|cx| Shell::new(live, Arc::new(NoLogs), cx))
        })
        .expect("open test window")
    })
}

fn frames(cx: &mut TestAppContext, window: AnyWindowHandle) {
    for _ in 0..3 {
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        cx.run_until_parked();
    }
}

fn shown(cx: &mut TestAppContext, window: AnyWindowHandle, id: &'static str) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.try_find(id).map(|e| e.visible()).unwrap_or(false)
    })
    .unwrap()
}

fn flow(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    shell: &Entity<Shell>,
    title: &str,
    flow: Result<Opened, String>,
) -> Entity<FlowTab> {
    let title = title.to_owned();
    let tab = cx
        .update_window(window, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.open_flow(title, flow, window, cx))
        })
        .unwrap();
    frames(cx, window);
    tab
}

fn opened(document: ui::flow::Document) -> Result<Opened, String> {
    Ok(Opened {
        document,
        note: None,
    })
}

fn editor_focused(cx: &mut TestAppContext, window: AnyWindowHandle, tab: &Entity<FlowTab>) -> bool {
    cx.update_window(window, |_, window, cx| {
        let editor = tab.read(cx).editor().clone();
        editor.focus_handle(cx).is_focused(window)
    })
    .unwrap()
}

fn show(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    shell: &Entity<Shell>,
    title: &str,
    flow: Result<Opened, String>,
) -> Entity<FlowTab> {
    let title = title.to_owned();
    let tab = cx
        .update_window(window, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.show_flow(title, flow, window, cx))
        })
        .unwrap();
    frames(cx, window);
    tab
}

fn selected(cx: &mut TestAppContext, shell: &Entity<Shell>) -> String {
    shell.read_with(cx, |shell, _| shell.selected_tab().to_string())
}

fn node_count(cx: &mut TestAppContext, tab: &Entity<FlowTab>) -> usize {
    cx.update(|cx| {
        let editor = tab.read(cx).editor().read(cx);
        editor.document().read(cx).document().root().node_count()
    })
}

#[ui::test]
fn a_graph_opens_the_flow_tab_and_draws_in_the_editor(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    assert!(!shown(cx, window, "rail-flow"));

    let tab = flow(cx, window, &shell, "Sample", opened(sample_flow()));
    assert_eq!(
        shell.read_with(cx, |shell, _| shell.selected_tab().to_string()),
        FLOW_TAB
    );
    for id in ["rail-flow", "flow", "flow-header", "flow-editor"] {
        assert!(shown(cx, window, id), "{id} is not on screen");
    }
    assert!(!shown(cx, window, "flow-notice"));
    assert_eq!(cx.update(|cx| tab.read(cx).title().to_string()), "Sample");
    assert_eq!(node_count(cx, &tab), 5);

    // The graph has the keyboard, so the editor's keys reach it.
    assert!(
        editor_focused(cx, window, &tab),
        "the editor has the keyboard"
    );

    // Home is one click away, and the Flow tab stays in the rail.
    cx.update_window(window, |_, window, cx| window.click("rail-home", cx))
        .unwrap();
    assert!(shown(cx, window, "rail-flow"));
    assert!(!shown(cx, window, "flow"));
}

#[ui::test]
fn choosing_the_flow_tab_again_gives_the_graph_the_keyboard(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let tab = flow(cx, window, &shell, "Sample", opened(sample_flow()));
    cx.update_window(window, |_, window, cx| window.click("rail-home", cx))
        .unwrap();
    // The keyboard moves to the rail, as it does when a keyboard user
    // leaves the graph.
    cx.update_window(window, |_, window, cx| {
        let home = shell.read(cx).rail_focus("home").cloned().unwrap();
        home.focus(window, cx);
    })
    .unwrap();
    frames(cx, window);
    assert!(
        !editor_focused(cx, window, &tab),
        "the rail has the keyboard"
    );

    cx.update_window(window, |_, window, cx| window.click("rail-flow", cx))
        .unwrap();
    frames(cx, window);
    assert_eq!(selected(cx, &shell), FLOW_TAB);
    assert!(shown(cx, window, "flow-editor"));
    assert!(
        editor_focused(cx, window, &tab),
        "the graph has the keyboard"
    );
}

#[ui::test]
fn a_graph_shown_while_the_tab_is_on_screen_keeps_the_keyboard(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let tab = flow(cx, window, &shell, "Sample", opened(sample_flow()));
    let first = cx.update(|cx| tab.read(cx).editor().clone());

    let again = show(cx, window, &shell, "Untitled", opened(blank_flow()));
    assert_eq!(again, tab);
    let second = cx.update(|cx| again.read(cx).editor().clone());
    assert_ne!(second, first, "the later graph has an editor of its own");
    assert_eq!(selected(cx, &shell), FLOW_TAB);
    assert_eq!(node_count(cx, &again), 0);
    assert!(
        editor_focused(cx, window, &again),
        "the new graph has the keyboard"
    );

    // Away from the tab, a later graph changes neither the tab on screen
    // nor where the keyboard is.
    cx.update_window(window, |_, window, cx| window.click("rail-home", cx))
        .unwrap();
    frames(cx, window);
    let later = show(cx, window, &shell, "Sample", opened(sample_flow()));
    assert_eq!(selected(cx, &shell), "home");
    assert!(!shown(cx, window, "flow"));
    assert_eq!(node_count(cx, &later), 5);
    assert!(
        !editor_focused(cx, window, &later),
        "Home keeps the keyboard"
    );
}

#[ui::test]
fn a_later_graph_replaces_the_first_and_a_problem_is_said(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let first = flow(cx, window, &shell, "Sample", opened(sample_flow()));
    let again = flow(cx, window, &shell, "Untitled", opened(blank_flow()));
    assert_eq!(again, first);
    assert_eq!(
        shell.read_with(cx, |shell, _| shell.flow().cloned()),
        Some(first.clone())
    );
    assert_eq!(node_count(cx, &again), 0);
    assert_eq!(
        cx.update(|cx| again.read(cx).title().to_string()),
        "Untitled"
    );
    let rail = cx
        .update_window(window, |_, window, _| window.find_all("rail-flow").len())
        .unwrap();
    assert_eq!(rail, 1, "one Flow tab");

    let broken = flow(
        cx,
        window,
        &shell,
        "Broken",
        Err("Could not open broken.isoflow: no such file".to_owned()),
    );
    assert!(shown(cx, window, "flow-notice"));
    assert_eq!(node_count(cx, &broken), 0);
    assert_eq!(
        cx.update(|cx| broken.read(cx).notice().map(|n| n.to_string())),
        Some("Could not open broken.isoflow: no such file".to_owned())
    );
}

#[ui::test]
fn what_reading_said_is_under_the_graph(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    // A node of a pack this window does not have stays, with a problem.
    let mut text = engine().save(&sample_flow()).unwrap();
    text = text.replacen("std/math.add", "elsewhere/add", 1);
    let (document, note) = read_flow(text.as_bytes()).unwrap();
    let note = note.expect("the missing pack is said");
    assert!(note.contains("problem"), "{note}");
    let tab = flow(
        cx,
        window,
        &shell,
        "Kept",
        Ok(Opened {
            document,
            note: Some(note.clone()),
        }),
    );
    assert!(shown(cx, window, "flow-notice"));
    assert_eq!(node_count(cx, &tab), 5);
    assert_eq!(
        cx.update(|cx| tab.read(cx).notice().map(|n| n.to_string())),
        Some(note)
    );
}

#[test]
fn a_file_that_is_not_a_flow_is_refused() {
    let why = read_flow(b"not json").unwrap_err();
    assert!(why.contains("not JSON"), "{why}");
}

#[test]
fn the_sample_runs_to_its_answer() {
    let running = engine()
        .run(&sample_flow(), Targets::Sinks, RunOptions::new())
        .unwrap();
    assert!(
        matches!(running.wait(), RunOutcome::Completed),
        "{:?}",
        running.outcome()
    );
    let products: Vec<f64> = running
        .plan()
        .nodes()
        .iter()
        .filter(|node| node.target)
        .filter_map(|node| running.output(&node.path))
        .filter_map(|outputs| outputs.get("product").and_then(Value::as_float))
        .collect();
    assert_eq!(products, vec![20.0]);
}
