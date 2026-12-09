// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A table of results: rows drawn with the grid, read only, in a frame
//! with a title.
//!
//! Anything that shows tabular data (a file, the answer to a query, a
//! table an assistant made) puts it in a [`DataTable`]. The person can
//! scroll, select, sort, filter, search and copy; nothing they do changes
//! the data. Tables are made off the foreground thread with
//! [`read_delimited`] or [`read_only`], since a large file takes a while
//! to read.

use grid_core::{Limits, Table};
use grid_gpui::{GridEvent, GridState, GridView};
use isonomic_app::ui::{
    component::{h_flex, label::Label, v_flex, ActiveTheme as _, StyledExt as _},
    div, App, AppContext as _, Context, Entity, Global, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, TestSupportExt as _,
    Window,
};

/// The most bytes of delimited text [`read_delimited`] takes.
pub const MAX_TEXT_BYTES: usize = 64 << 20;

/// The field separator for a file, by its extension: a tab for `tsv` and
/// `tab`, a comma otherwise.
pub fn delimiter_for(path: &std::path::Path) -> char {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("tsv") || ext.eq_ignore_ascii_case("tab") => '\t',
        _ => ',',
    }
}

/// A table whose every column is read only. Made off the foreground
/// thread by [`read_delimited`] or [`read_only`], so showing it copies
/// nothing.
#[derive(Debug)]
pub struct ReadOnly(Table);

impl ReadOnly {
    /// A table with no columns and no rows.
    pub fn empty() -> ReadOnly {
        ReadOnly(Table::new(Vec::new()))
    }

    pub fn table(&self) -> &Table {
        &self.0
    }
}

/// Delimited text with a header line, as a read-only table. The types of
/// the columns are inferred. Says what is wrong with text that is too
/// long or does not make a table.
pub fn read_delimited(text: &str, delimiter: char) -> Result<ReadOnly, String> {
    if text.len() > MAX_TEXT_BYTES {
        return Err(format!(
            "it is longer than a table may be ({MAX_TEXT_BYTES} bytes)"
        ));
    }
    let table = grid_formats::import_delimited(text, delimiter, Limits::default())
        .map_err(|e| e.to_string())?;
    read_only(table)
}

/// The same rows and columns, with every column read only. Copies a table
/// that has an editable column, so it takes as long as the table is large.
pub fn read_only(table: Table) -> Result<ReadOnly, String> {
    if table.specs().iter().all(|spec| !spec.editable) {
        return Ok(ReadOnly(table));
    }
    let specs = table
        .specs()
        .iter()
        .map(|spec| spec.clone().read_only(true))
        .collect();
    let limits = Limits {
        rows: table.len().max(Limits::default().rows),
        ..Limits::default()
    };
    let mut out = Table::try_with_limits(specs, limits).map_err(|e| e.to_string())?;
    for row in 0..table.len() {
        out.push(&table.row(row)).map_err(|e| e.to_string())?;
    }
    Ok(ReadOnly(out))
}

/// Said when the grid let a change through and it was put back.
pub const READ_ONLY_NOTICE: &str = "This table is read only. Nothing was changed.";

/// The grid's keys are bound once per app.
struct KeysBound;

impl Global for KeysBound {}

fn bind_keys(cx: &mut App) {
    if !cx.has_global::<KeysBound>() {
        grid_gpui::init(cx);
        cx.set_global(KeysBound);
    }
}

/// A read-only table under a title, with a line for what the grid last
/// refused or said.
pub struct DataTable {
    title: SharedString,
    state: Entity<GridState>,
    grid: Entity<GridView>,
    notice: Option<SharedString>,
    _events: Subscription,
}

impl DataTable {
    /// `table` under `title`.
    pub fn new(
        title: impl Into<SharedString>,
        table: ReadOnly,
        cx: &mut Context<Self>,
    ) -> DataTable {
        bind_keys(cx);
        let (state, grid, events) = Self::make_grid(table, cx);
        DataTable {
            title: title.into(),
            state,
            grid,
            notice: None,
            _events: events,
        }
    }

    fn make_grid(
        table: ReadOnly,
        cx: &mut Context<Self>,
    ) -> (Entity<GridState>, Entity<GridView>, Subscription) {
        let state = cx.new(|cx| GridState::new(table.0, cx));
        let grid = cx.new(|cx| GridView::new(state.clone(), cx));
        let events = cx.subscribe(&state, |this, state, event: &GridEvent, cx| match event {
            GridEvent::Refused(why) | GridEvent::Notice(why) => {
                this.notice = Some(why.clone().into());
                cx.notify();
            }
            // Read-only columns refuse edits to cells, but some actions
            // can still add rows (a paste past the last row). Whatever got
            // through is put back: nothing is ever meant to be on the undo
            // list, so all of it is undone.
            GridEvent::Changed => {
                let put_back = state.update(cx, |state, cx| {
                    let changes = state.take_changes();
                    if changes.is_empty() {
                        return false;
                    }
                    // A step holds one change or more, so this many undos
                    // are enough; an undo the grid refuses does not loop.
                    for _ in 0..changes.len() {
                        if !state.can_undo() {
                            break;
                        }
                        state.undo(cx);
                    }
                    state.take_changes();
                    true
                });
                if put_back {
                    this.notice = Some(READ_ONLY_NOTICE.into());
                    cx.notify();
                }
            }
            _ => {}
        });
        (state, grid, events)
    }

    /// Show another table under `title`, from its first cell.
    pub fn set_table(
        &mut self,
        title: impl Into<SharedString>,
        table: ReadOnly,
        cx: &mut Context<Self>,
    ) {
        let (state, grid, events) = Self::make_grid(table, cx);
        self.title = title.into();
        self.state = state;
        self.grid = grid;
        self.notice = None;
        self._events = events;
        cx.notify();
    }

    /// Show no table under `title`, and say why on the line under it.
    pub fn set_problem(
        &mut self,
        title: impl Into<SharedString>,
        why: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.set_table(title, ReadOnly::empty(), cx);
        self.notice = Some(why.into());
    }

    pub fn title(&self) -> &SharedString {
        &self.title
    }

    /// The grid's state: its rows, query and selection.
    pub fn state(&self) -> &Entity<GridState> {
        &self.state
    }

    /// The element that draws the grid.
    pub fn grid(&self) -> &Entity<GridView> {
        &self.grid
    }

    /// What the grid last refused or said, until another table is shown.
    pub fn notice(&self) -> Option<&SharedString> {
        self.notice.as_ref()
    }
}

impl Render for DataTable {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let header = h_flex()
            .id("data-table-header")
            .test_support()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .child(Label::new(self.title.clone()).font_semibold())
            .child(Label::new("Read only").text_color(theme.muted_foreground));
        let notice = self.notice.clone().map(|line| {
            div()
                .id("data-table-notice")
                .test_support()
                .px_4()
                .py_2()
                .border_t_1()
                .border_color(theme.border)
                .child(Label::new(line).text_color(theme.muted_foreground))
        });
        v_flex()
            .id("data-table")
            .test_support()
            .size_full()
            .overflow_hidden()
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius)
            .bg(theme.background)
            .child(header)
            .child(
                div()
                    .id("data-table-grid")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.grid.clone()),
            )
            .children(notice)
    }
}
