// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Data tab in a headless window: a table joins the rail and draws in
//! the grid, scrolls, takes a selection, refuses every edit, is replaced
//! by a later table, and says why when there is none.

extern crate ui as gpui;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use futures::future::BoxFuture;
use isonomic_client::Live;
use shell::data::{DATA_TAB, SAMPLE};
use shell::logs::LogSource;
use shell::Shell;
use tokio::sync::watch;
use ui::data_table::{read_delimited, DataTable};

/// What the grid says when it refuses a change to a read-only table.
const READ_ONLY: &str = "the table is read-only";
use ui::grid::data::{Condition, Direction, Value};
use ui::grid::interact::Cell;
use ui::grid::{Computing, GridEvent, GridState, GridView, BACKGROUND_ROWS};
use ui::test::TestWindowExt as _;
use ui::{
    point, px, size, AnyWindowHandle, AppContext as _, Bounds, Entity, Point, ScrollDelta,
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

fn data(
    cx: &mut TestAppContext,
    window: AnyWindowHandle,
    shell: &Entity<Shell>,
    title: &str,
    table: Result<ui::data_table::ReadOnly, String>,
) -> Entity<DataTable> {
    let title = title.to_owned();
    let data = cx
        .update_window(window, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.open_data(title, table, window, cx))
        })
        .unwrap();
    frames(cx, window);
    data
}

fn grid(
    cx: &mut TestAppContext,
    data: &Entity<DataTable>,
) -> (Entity<GridView>, Entity<GridState>) {
    cx.update(|cx| {
        let data = data.read(cx);
        (data.grid().clone(), data.state().clone())
    })
}

/// `rows` rows of three columns, as comma-separated text.
fn many(rows: usize) -> String {
    let mut text = String::from("Id,Name,Score\n");
    for row in 0..rows {
        text.push_str(&format!("{row},Person {row},{}\n", row % 97));
    }
    text
}

/// The middle of a data cell, in the window.
fn cell_at(
    cx: &mut TestAppContext,
    grid: &Entity<GridView>,
    row: usize,
    column: usize,
) -> Point<ui::Pixels> {
    let bounds = cx
        .update(|cx| grid.read(cx).cell_bounds(row, column))
        .expect("the cell is on screen");
    bounds.center()
}

#[ui::test]
fn a_table_opens_the_data_tab_and_draws_in_the_grid(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    assert!(!shown(cx, window, "rail-data"));

    let data = data(cx, window, &shell, "Orders", read_delimited(SAMPLE, ','));
    assert_eq!(
        shell.read_with(cx, |shell, _| shell.selected_tab().to_string()),
        DATA_TAB
    );
    for id in [
        "rail-data",
        "data-table",
        "data-table-header",
        "data-table-grid",
    ] {
        assert!(shown(cx, window, id), "{id} is not on screen");
    }
    assert!(!shown(cx, window, "data-table-notice"));
    assert_eq!(cx.update(|cx| data.read(cx).title().to_string()), "Orders");

    let (view, state) = grid(cx, &data);
    assert_eq!(state.update(cx, |s, _| s.row_count()), 12);
    assert_eq!(state.read_with(cx, |s, _| s.header_text(1)), "Customer");
    let drawn = view.update(cx, |v, cx| v.drawn_text(0, 1, cx));
    assert_eq!(drawn.as_deref(), Some("Amina"));
    assert!(cx.update(|cx| view.read(cx).painted_cells()) > 0);

    // Home is one click away, and the Data tab stays in the rail.
    cx.update_window(window, |_, window, cx| window.click("rail-home", cx))
        .unwrap();
    assert!(shown(cx, window, "rail-data"));
    assert!(!shown(cx, window, "data-table"));
}

#[ui::test]
fn a_long_table_scrolls_and_takes_a_selection(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let data = data(
        cx,
        window,
        &shell,
        "Many",
        read_delimited(&many(5_000), ','),
    );
    let (view, state) = grid(cx, &data);
    assert_eq!(state.update(cx, |s, _| s.row_count()), 5_000);
    let first = cx.update(|cx| view.read(cx).visible_rows());
    assert_eq!(first.start, 0);
    // Only what is on screen is painted, not every row.
    assert!(cx.update(|cx| view.read(cx).painted_cells()) < 1_000);

    cx.update_window(window, |_, window, cx| {
        window.scroll(
            "data-table-grid",
            ScrollDelta::Pixels(point(px(0.), px(-4_000.))),
            cx,
        )
    })
    .unwrap();
    frames(cx, window);
    let later = cx.update(|cx| view.read(cx).visible_rows());
    assert!(later.start > 50, "scrolled down: {later:?}");

    // A drag from one cell to another selects the range between.
    let (top, bottom) = (later.start + 1, later.start + 3);
    let from = cell_at(cx, &view, top, 0);
    let to = cell_at(cx, &view, bottom, 1);
    cx.update_window(window, |_, window, cx| window.drag(from, to, cx))
        .unwrap();
    frames(cx, window);
    let selection = state.read_with(cx, |s, _| s.selection().clone());
    assert_eq!(selection.active.row, top);
    let range = selection.ranges.last().copied().unwrap();
    assert_eq!(range.rows(), (top, bottom));
    assert_eq!(range.columns(), (0, 1));
    assert_eq!(state.update(cx, |s, _| s.selected_rows()).len(), 3);
}

#[ui::test]
fn the_table_takes_no_edits(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let data = data(cx, window, &shell, "Orders", read_delimited(SAMPLE, ','));
    let (_, state) = grid(cx, &data);
    assert!(state.read_with(cx, |s, _| s.is_read_only()));

    let refused = state.update(cx, |s, cx| s.set_cell_text(0, 1, "Someone else", cx));
    assert!(refused.is_err());
    assert_eq!(state.update(cx, |s, _| s.cell_text(0, 1)), "Amina");
    assert_eq!(state.update(cx, |s, cx| s.insert_row(true, cx)), None);
    assert_eq!(state.update(cx, |s, cx| s.delete_rows(cx)), 0);
    frames(cx, window);
    assert_eq!(state.update(cx, |s, _| s.row_count()), 12);
    assert!(state.update(cx, |s, _| s.take_changes()).is_empty());

    // What the grid refused is said under it.
    assert!(shown(cx, window, "data-table-notice"));
    assert!(cx.update(|cx| data.read(cx).notice().is_some()));
}

/// Every cell's text, row by row.
fn contents(cx: &mut TestAppContext, state: &Entity<GridState>) -> Vec<String> {
    state.update(cx, |s, _| {
        let mut all = Vec::new();
        for row in 0..s.row_count() {
            all.extend((0..s.column_count()).map(|column| s.cell_text(row, column)));
        }
        all
    })
}

#[ui::test]
fn nothing_the_person_does_changes_the_table(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let data = data(cx, window, &shell, "Orders", read_delimited(SAMPLE, ','));
    let (_, state) = grid(cx, &data);
    let before = contents(cx, &state);
    let last = before.len() / 6 - 1;
    type Try = fn(&mut GridState, &mut ui::Context<GridState>);
    let tries: [(&str, Try); 9] = [
        ("paste past the last row", |s, cx| {
            let last = s.row_count() - 1;
            s.click(
                Cell {
                    row: last,
                    column: 0,
                },
                false,
                false,
                cx,
            );
            s.paste_text("1\ta\n2\tb\n3\tc\n4\td", cx);
        }),
        ("paste over cells", |s, cx| {
            s.click(Cell { row: 0, column: 0 }, false, false, cx);
            s.paste_text("x\ty\nz\tw", cx);
        }),
        ("clear the selection", |s, cx| {
            s.select_all(cx);
            s.clear_selection(cx);
        }),
        ("fill down", |s, cx| {
            s.select_all(cx);
            s.fill_down(cx);
        }),
        ("fill right", |s, cx| {
            s.select_all(cx);
            s.fill_right(cx);
        }),
        ("fill to a cell", |s, cx| {
            s.click(Cell { row: 0, column: 1 }, false, false, cx);
            s.fill_to(Cell { row: 5, column: 1 }, cx);
        }),
        ("move rows", |s, cx| {
            s.click(Cell { row: 0, column: 0 }, false, false, cx);
            s.move_rows_by(true, cx);
            s.move_rows(5, cx);
        }),
        ("delete and add rows", |s, cx| {
            s.click(Cell { row: 0, column: 0 }, false, false, cx);
            s.delete_rows(cx);
            s.insert_row(true, cx);
        }),
        ("undo and redo", |s, cx| {
            s.undo(cx);
            s.redo(cx);
        }),
    ];
    for (what, act) in tries {
        state.update(cx, act);
        frames(cx, window);
        assert_eq!(contents(cx, &state), before, "{what} changed the table");
        assert!(
            state.update(cx, |s, _| s.take_changes()).is_empty(),
            "{what} left a change to save"
        );
    }
    assert_eq!(state.update(cx, |s, _| s.row_count()), last + 1);
    assert!(shown(cx, window, "data-table-notice"));

    // A paste past the last row is refused, and said: on a fresh table,
    // so nothing else said it first.
    let data = self::data(cx, window, &shell, "Orders", read_delimited(SAMPLE, ','));
    let (_, state) = grid(cx, &data);
    assert!(cx.update(|cx| data.read(cx).notice().is_none()));
    state.update(cx, |s, cx| {
        let last = s.row_count() - 1;
        s.click(
            Cell {
                row: last,
                column: 0,
            },
            false,
            false,
            cx,
        );
        s.paste_text("1\ta\n2\tb\n3\tc", cx);
    });
    frames(cx, window);
    assert_eq!(contents(cx, &state), before);
    assert!(state.update(cx, |s, _| s.take_changes()).is_empty());
    let notice = cx.update(|cx| data.read(cx).notice().map(|n| n.to_string()));
    assert_eq!(notice.as_deref(), Some(READ_ONLY));
}

#[ui::test]
fn rows_have_no_detail_band(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let data = data(cx, window, &shell, "Orders", read_delimited(SAMPLE, ','));
    let (_, state) = grid(cx, &data);
    // The Data tab gives rows no band, so there is nothing to open.
    assert_eq!(state.read_with(cx, |s, _| s.detail_rems()), None);
    // No arrow before the first cell's text.
    assert_eq!(state.update(cx, |s, _| s.cell_text(0, 0)), "1001");
    // Neither Alt+Enter's toggle nor Alt+Right's open opens one.
    assert!(!state.update(cx, |s, cx| s.toggle_detail(0, cx)));
    state.update(cx, |s, cx| s.set_row_open(0, true, cx));
    frames(cx, window);
    let first = state.update(cx, |s, _| s.row_id(0)).unwrap();
    assert!(!state.read_with(cx, |s, _| s.is_detail_open(first)));
    assert_eq!(state.update(cx, |s, _| s.cell_text(0, 0)), "1001");
}

#[ui::test]
fn sorting_a_large_table_leaves_the_window_free(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let rows = BACKGROUND_ROWS;
    let data = data(cx, window, &shell, "Many", read_delimited(&many(rows), ','));
    let (view, state) = grid(cx, &data);
    assert_eq!(state.update(cx, |s, _| s.row_count()), rows);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let into = seen.clone();
    cx.update(|cx| {
        cx.subscribe(&state, move |_, event: &GridEvent, _| {
            if let GridEvent::Computing(step) = event {
                into.borrow_mut().push(*step);
            }
        })
        .detach();
    });

    // Largest first: the sort runs away from the window's thread.
    state.update(cx, |s, cx| s.sort(0, Some(Direction::Descending), cx));
    assert!(state.read_with(cx, |s, _| s.is_computing()));

    // Meanwhile the window draws, the rows shown are the ones before, and
    // the status bar says the rows are being updated.
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    assert_eq!(state.update(cx, |s, _| s.cell_text(0, 0)), "0");
    let status = view.update(cx, |v, cx| v.status_text(cx));
    assert_eq!(status.computing.as_deref(), Some("Updating rows\u{2026}"));
    assert!(state.read_with(cx, |s, _| s.is_computing()));

    // A row moved meanwhile is refused because the table is read only,
    // not because its rows are being worked out.
    state.update(cx, |s, cx| s.move_rows_by(true, cx));
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    let notice = cx.update(|cx| data.read(cx).notice().map(|n| n.to_string()));
    assert_eq!(notice.as_deref(), Some(READ_ONLY));
    assert!(state.read_with(cx, |s, _| s.is_computing()));

    // The sorted rows land once the work is done.
    frames(cx, window);
    assert!(!state.read_with(cx, |s, _| s.is_computing()));
    let first = state.update(cx, |s, _| s.cell_text(0, 0)).replace(',', "");
    assert_eq!(first, (rows - 1).to_string());
    let status = view.update(cx, |v, cx| v.status_text(cx));
    assert_eq!(status.computing, None);
    assert_eq!(*seen.borrow(), [Computing::Started, Computing::Finished]);
}

#[ui::test]
fn a_filter_narrows_the_rows_and_one_a_column_cannot_take_is_refused(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let data = data(cx, window, &shell, "Orders", read_delimited(SAMPLE, ','));
    let (_, state) = grid(cx, &data);
    let before = contents(cx, &state);
    let id = |state: &Entity<GridState>, cx: &mut TestAppContext, column: usize| {
        state.read_with(cx, |s, _| s.table().specs()[column].id.clone())
    };

    // The West region's orders.
    let region = id(&state, cx, 2);
    let narrowed = state.update(cx, |s, cx| {
        s.try_column_filter(&region, Some(Condition::Equals(Value::text("West"))), cx)
    });
    assert_eq!(narrowed, Ok(()));
    frames(cx, window);
    assert_eq!(state.update(cx, |s, _| s.row_count()), 4);
    assert!(state.read_with(cx, |s, _| s.is_filtered(2)));

    // Text cannot be looked for in an amount: refused with the reason,
    // and the rows stay as they were.
    let amount = id(&state, cx, 3);
    let refused = state.update(cx, |s, cx| {
        s.try_column_filter(&amount, Some(Condition::Contains("x".into())), cx)
    });
    assert!(refused.is_err(), "{refused:?}");
    assert!(!refused.unwrap_err().is_empty());
    assert_eq!(state.update(cx, |s, _| s.row_count()), 4);

    // Cleared, every row is back, unchanged.
    state.update(cx, |s, cx| s.clear_filters(cx));
    frames(cx, window);
    assert_eq!(contents(cx, &state), before);
    assert!(state.update(cx, |s, _| s.take_changes()).is_empty());
}

#[ui::test]
fn a_later_table_replaces_the_first_and_a_problem_is_said(cx: &mut TestAppContext) {
    let (window, shell) = open(cx);
    let first = data(cx, window, &shell, "Orders", read_delimited(SAMPLE, ','));
    let again = data(
        cx,
        window,
        &shell,
        "Scores",
        read_delimited("Name,Score\nAda,9\n", ','),
    );
    assert_eq!(again, first);
    assert_eq!(
        shell.read_with(cx, |shell, _| shell.data().cloned()),
        Some(first.clone())
    );
    let (_, state) = grid(cx, &again);
    assert_eq!(state.update(cx, |s, _| s.row_count()), 1);
    assert_eq!(cx.update(|cx| again.read(cx).title().to_string()), "Scores");
    let rail = cx
        .update_window(window, |_, window, _| window.find_all("rail-data").len())
        .unwrap();
    assert_eq!(rail, 1, "one Data tab");

    let broken = data(
        cx,
        window,
        &shell,
        "Broken",
        Err("Could not read broken.csv: no such file".to_owned()),
    );
    assert!(shown(cx, window, "data-table-notice"));
    let (_, state) = grid(cx, &broken);
    assert_eq!(state.update(cx, |s, _| s.row_count()), 0);
    assert_eq!(
        cx.update(|cx| broken.read(cx).notice().map(|n| n.to_string())),
        Some("Could not read broken.csv: no such file".to_owned())
    );

    // A table after a problem starts with nothing said.
    data(cx, window, &shell, "Orders", read_delimited(SAMPLE, ','));
    assert!(!shown(cx, window, "data-table-notice"));
    assert_eq!(cx.update(|cx| broken.read(cx).notice().cloned()), None);
}
