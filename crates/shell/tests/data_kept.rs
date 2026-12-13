// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Edits in the Data tab kept in the engine, against the in-memory engine:
//! nothing is kept until something is edited; then the table is kept in
//! the Data schema and each edit after it; a refused edit is marked and
//! said; with no store the table stays read only.

extern crate ui as gpui;

use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_app::testing::wait_until;
use isonomic_client::Live;
use isonomic_proto::sql::normalize;
use isonomic_proto::SqlValue;
use isonomic_testkit::{SqlCall, TestEngine};
use shell::data::SAMPLE;
use shell::data_store::{
    EngineTables, ADD_ROWS, ADD_TABLE, DATA_APP, DATA_SCHEMA, PLACE_ROW, REMOVE_ROW, SETUP,
    SET_CELL,
};
use shell::logs::LogSource;
use shell::Shell;
use tokio::sync::watch;
use ui::data_table::{read_delimited_editable, DataTable};
use ui::grid::interact::Cell;
use ui::grid::GridState;
use ui::test::TestWindowExt as _;
use ui::{
    px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, TestAppContext,
    WindowBounds, WindowOptions,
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

/// An in-memory engine with a shell client on its own runtime.
struct Engine {
    engine: TestEngine,
    store: EngineTables,
    _runtime: tokio::runtime::Runtime,
}

fn engine() -> Engine {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let engine = runtime.block_on(async { TestEngine::new() });
    let store = EngineTables::new(engine.client_on(runtime.handle()));
    Engine {
        engine,
        store,
        _runtime: runtime,
    }
}

fn open(cx: &mut TestAppContext, store: Option<EngineTables>) -> (AnyWindowHandle, Entity<Shell>) {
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
            cx.new(|cx| {
                let mut shell = Shell::new(live, Arc::new(NoLogs), cx);
                if let Some(store) = store {
                    shell.keep_data_in(Arc::new(store));
                }
                shell
            })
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

fn orders(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    shell: &Entity<Shell>,
) -> (Entity<DataTable>, Entity<GridState>) {
    let data = cx
        .update_window(window, |_, window, cx| {
            shell.update(cx, |shell, cx| {
                let table = read_delimited_editable(SAMPLE, ',');
                shell.open_editable_data("Orders", table, window, cx)
            })
        })
        .unwrap();
    frames(cx, window);
    let state = cx.update(|cx| data.read(cx).state().clone());
    (data, state)
}

/// Run the window until the store has answered every edit.
fn answered(cx: &mut TestAppContext, data: &Entity<DataTable>) {
    wait_until(cx, data, |d| d.unanswered() == 0);
}

fn grants(engine: &Engine) -> usize {
    let calls = engine.engine.calls();
    calls.iter().filter(|c| c.method == "apps.grant").count()
}

/// The statements run, by their SQL alone.
fn ran(engine: &Engine) -> Vec<SqlCall> {
    engine.engine.sql().statements()
}

fn is(call: &SqlCall, sql: &str) -> bool {
    call.sql == normalize(sql)
}

#[ui::test]
fn an_edit_is_kept_in_the_engine(cx: &mut TestAppContext) {
    let engine = engine();
    let (window, shell) = open(cx, Some(engine.store.clone()));
    let (data, state) = orders(cx, window, &shell);
    assert!(cx.update(|cx| data.read(cx).is_editable()));
    assert!(!state.read_with(cx, |s, _| s.is_read_only()));

    // Shown, not kept: nothing reaches the engine before an edit.
    assert_eq!(grants(&engine), 0);
    assert!(ran(&engine).is_empty());

    let row = state.update(cx, |s, _| s.row_id(0)).unwrap();
    let set = state.update(cx, |s, cx| s.set_cell_text(0, 1, "Someone else", cx));
    assert!(set.is_ok(), "{set:?}");
    assert_eq!(cx.update(|cx| data.read(cx).state_text()), "Saving\u{2026}");
    answered(cx, &data);
    frames(cx, window);
    assert_eq!(cx.update(|cx| data.read(cx).state_text()), "Saved");
    assert_eq!(state.update(cx, |s, _| s.cell_text(0, 1)), "Someone else");
    assert_eq!(state.read_with(cx, |s, _| s.failure(0, 1)), None);

    // The Data manifest was granted once, its tables made, the table kept
    // with its twelve rows, then the cell set: all in the Data schema.
    assert_eq!(grants(&engine), 1);
    let calls = ran(&engine);
    assert!(calls
        .iter()
        .all(|c| c.app.as_deref() == Some(DATA_APP) && c.schema == DATA_SCHEMA));
    assert!(is(&calls[0], SETUP[0]) && is(&calls[1], SETUP[1]));
    assert!(is(&calls[2], ADD_TABLE));
    assert_eq!(calls[2].params[1], SqlValue::Text("Orders".into()));
    let id = calls[2].params[0].clone();
    assert!(is(&calls[3], ADD_ROWS));
    let SqlValue::Text(rows) = &calls[3].params[1] else {
        panic!("rows as JSON: {:?}", calls[3].params)
    };
    let rows: serde_json::Value = serde_json::from_str(rows).unwrap();
    assert_eq!(rows.as_array().map(Vec::len), Some(12));
    assert_eq!(rows[0]["cells"][1], "Amina");
    let last = calls.last().unwrap();
    assert!(is(last, SET_CELL), "{last:?}");
    assert_eq!(
        last.params,
        [
            id.clone(),
            SqlValue::Int(row.0 as i64),
            SqlValue::Text("1".into()),
            SqlValue::Text("Someone else".into()),
        ]
    );

    // A later edit is kept alone: no second grant, no second copy.
    let set = state.update(cx, |s, cx| s.set_cell_text(1, 1, "", cx));
    assert!(set.is_ok(), "{set:?}");
    answered(cx, &data);
    assert_eq!(grants(&engine), 1);
    let calls = ran(&engine);
    assert_eq!(calls.iter().filter(|c| is(c, ADD_TABLE)).count(), 1);
    let last = calls.last().unwrap();
    assert!(is(last, SET_CELL));
    assert_eq!(last.params[0], id);
    assert_eq!(last.params[3], SqlValue::Null);
}

#[ui::test]
fn rows_added_and_removed_are_kept(cx: &mut TestAppContext) {
    let engine = engine();
    let (window, shell) = open(cx, Some(engine.store.clone()));
    let (data, state) = orders(cx, window, &shell);

    state.update(cx, |s, cx| {
        s.click(Cell { row: 0, column: 0 }, false, false, cx)
    });
    let added = state.update(cx, |s, cx| s.insert_row(false, cx));
    assert!(added.is_some());
    answered(cx, &data);
    frames(cx, window);
    assert_eq!(state.update(cx, |s, _| s.row_count()), 13);
    let placed = ran(&engine);
    let placed = placed.last().unwrap();
    assert!(is(placed, PLACE_ROW), "{placed:?}");

    let SqlValue::Int(new_row) = placed.params[1] else {
        panic!("{placed:?}")
    };
    // The row first shown, wherever the new row went.
    let first = state.update(cx, |s, _| {
        let at = (0..s.row_count())
            .find(|&row| s.row_id(row).is_some_and(|id| id.0 as i64 != new_row))
            .unwrap();
        s.row_id(at).map(|id| (at, id)).unwrap()
    });
    let (at, first) = first;
    state.update(cx, |s, cx| {
        s.click(Cell { row: at, column: 0 }, false, false, cx)
    });
    assert_eq!(state.update(cx, |s, cx| s.delete_rows(cx)), 1);
    answered(cx, &data);
    let removed = ran(&engine);
    let removed = removed.last().unwrap();
    assert!(is(removed, REMOVE_ROW), "{removed:?}");
    assert_eq!(removed.params[1], SqlValue::Int(first.0 as i64));
    assert_ne!(new_row, first.0 as i64);
    assert_eq!(state.update(cx, |s, _| s.row_count()), 12);
}

#[ui::test]
fn an_edit_the_engine_refuses_is_marked_and_said(cx: &mut TestAppContext) {
    let engine = engine();
    engine.engine.sql().fail(SET_CELL, "the disk is full");
    let (window, shell) = open(cx, Some(engine.store.clone()));
    let (data, state) = orders(cx, window, &shell);

    let set = state.update(cx, |s, cx| s.set_cell_text(0, 1, "Someone else", cx));
    assert!(set.is_ok());
    answered(cx, &data);
    frames(cx, window);
    let failure = state.read_with(cx, |s, _| s.failure(0, 1));
    assert!(
        failure
            .as_deref()
            .is_some_and(|f| f.contains("the disk is full")),
        "{failure:?}"
    );
    let notice = cx.update(|cx| data.read(cx).notice().map(|n| n.to_string()));
    assert!(
        notice
            .as_deref()
            .is_some_and(|n| n.contains("the disk is full")),
        "{notice:?}"
    );
    assert!(!ran(&engine).iter().any(|c| is(c, SET_CELL)));
}

#[ui::test]
fn with_no_store_the_table_is_read_only(cx: &mut TestAppContext) {
    let (window, shell) = open(cx, None);
    let (data, _) = orders(cx, window, &shell);
    wait_until(cx, &data, |d| d.title().as_ref() == "Orders");
    frames(cx, window);
    let state = cx.update(|cx| data.read(cx).state().clone());
    assert!(!cx.update(|cx| data.read(cx).is_editable()));
    assert_eq!(cx.update(|cx| data.read(cx).state_text()), "Read only");
    assert!(state.read_with(cx, |s, _| s.is_read_only()));
    assert_eq!(state.update(cx, |s, _| s.row_count()), 12);
    let refused = state.update(cx, |s, cx| s.set_cell_text(0, 1, "Someone else", cx));
    assert!(refused.is_err());
}
