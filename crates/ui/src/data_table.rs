// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A table of results: rows drawn with the grid in a frame with a title,
//! read only or kept by a store.
//!
//! Anything that shows tabular data (a file, the answer to a query, a
//! table an assistant made) puts it in a [`DataTable`]. The person can
//! scroll, select, sort, filter, search and copy. In a read-only table
//! nothing they do changes the data. In an editable one every change is
//! handed out as an [`Edited`] event, in plain [`RowEdit`]s, for a store
//! to keep; its cells show as pending until the store answers through
//! [`DataTable::settle`], and as failed, with the reason, if it refused.
//! Tables are made off the foreground thread with [`read_delimited`],
//! [`read_only`] or [`editable`], since a large file takes a while to
//! read.

use grid_core::{Limits, Table};
use grid_gpui::{GridEvent, GridState, GridView, Ticket};
use isonomic_app::ui::{
    component::{h_flex, label::Label, v_flex, ActiveTheme as _, StyledExt as _},
    div, App, AppContext as _, Context, Entity, EventEmitter, Global, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription,
    TestSupportExt as _, Window,
};

use crate::data_edits::{edits_for, RowEdit, Snapshot};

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
    copy_rows(&table, specs).map(ReadOnly)
}

/// `table`'s rows under other column declarations.
fn copy_rows(table: &Table, specs: Vec<grid_core::ColumnSpec>) -> Result<Table, String> {
    let limits = Limits {
        rows: table.len().max(Limits::default().rows),
        ..Limits::default()
    };
    let mut out = Table::try_with_limits(specs, limits).map_err(|e| e.to_string())?;
    for row in 0..table.len() {
        out.push(&table.row(row)).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// A table whose every column takes edits, with the rows a store keeps
/// first. Made off the foreground thread by [`editable`].
#[derive(Debug)]
pub struct Editable {
    table: Table,
    snapshot: Snapshot,
}

impl Editable {
    pub fn table(&self) -> &Table {
        &self.table
    }

    /// The table's rows as a store first keeps them.
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// The table for the grid and the rows for the store, apart.
    pub fn split(self) -> (Table, Snapshot) {
        (self.table, self.snapshot)
    }
}

/// The same rows and columns, with every column taking edits, and the
/// rows as a store first keeps them. Copies a table that has a read-only
/// column, and reads every row, so it takes as long as the table is large.
pub fn editable(table: Table) -> Result<Editable, String> {
    let table = if table.specs().iter().all(|spec| spec.editable) {
        table
    } else {
        let specs = table
            .specs()
            .iter()
            .map(|spec| spec.clone().read_only(false))
            .collect();
        copy_rows(&table, specs)?
    };
    let snapshot = Snapshot::of(&table);
    Ok(Editable { table, snapshot })
}

/// Delimited text with a header line, as an editable table (see
/// [`read_delimited`] for what is refused).
pub fn read_delimited_editable(text: &str, delimiter: char) -> Result<Editable, String> {
    if text.len() > MAX_TEXT_BYTES {
        return Err(format!(
            "it is longer than a table may be ({MAX_TEXT_BYTES} bytes)"
        ));
    }
    let table = grid_formats::import_delimited(text, delimiter, Limits::default())
        .map_err(|e| e.to_string())?;
    editable(table)
}

/// The edits made in an editable table since the last event, for a store
/// to keep. The store answers with [`DataTable::settle`] and `ticket`.
#[derive(Clone, Debug, PartialEq)]
pub struct Edited {
    pub ticket: Ticket,
    /// Which table they were made in: a later table shown in the same
    /// frame takes no answer meant for an earlier one.
    pub table: u64,
    pub edits: Vec<RowEdit>,
}

/// The grid's keys are bound once per app.
struct KeysBound;

impl Global for KeysBound {}

fn bind_keys(cx: &mut App) {
    if !cx.has_global::<KeysBound>() {
        grid_gpui::init(cx);
        cx.set_global(KeysBound);
    }
}

/// A table under a title, with a line for what the grid last refused or
/// said.
pub struct DataTable {
    title: SharedString,
    state: Entity<GridState>,
    grid: Entity<GridView>,
    notice: Option<SharedString>,
    /// Counts the tables shown, so an answer finds the table it is for.
    shown: u64,
    editable: bool,
    /// Batches of edits handed out and not answered yet.
    unanswered: usize,
    _events: Subscription,
}

impl EventEmitter<Edited> for DataTable {}

impl DataTable {
    /// `table` under `title`.
    pub fn new(
        title: impl Into<SharedString>,
        table: ReadOnly,
        cx: &mut Context<Self>,
    ) -> DataTable {
        bind_keys(cx);
        let (state, grid, events) = Self::make_grid(table.0, cx);
        DataTable {
            title: title.into(),
            state,
            grid,
            notice: None,
            shown: 0,
            editable: false,
            unanswered: 0,
            _events: events,
        }
    }

    fn make_grid(
        table: Table,
        cx: &mut Context<Self>,
    ) -> (Entity<GridState>, Entity<GridView>, Subscription) {
        let state = cx.new(|cx| GridState::new(table, cx));
        let grid = cx.new(|cx| GridView::new(state.clone(), cx));
        let events = cx.subscribe(&state, |this, state, event: &GridEvent, cx| match event {
            GridEvent::Refused(why) | GridEvent::Notice(why) => {
                this.notice = Some(why.clone().into());
                cx.notify();
            }
            GridEvent::Changed if this.editable => this.hand_out(state, cx),
            _ => {}
        });
        (state, grid, events)
    }

    /// Hand out what the person changed since the last time, if anything.
    fn hand_out(&mut self, state: Entity<GridState>, cx: &mut Context<Self>) {
        let Some(outgoing) = state.update(cx, |s, cx| s.send_changes(cx)) else {
            return;
        };
        let edits = edits_for(&outgoing.changes, state.read(cx).table());
        self.unanswered += 1;
        cx.emit(Edited {
            ticket: outgoing.ticket,
            table: self.shown,
            edits,
        });
        cx.notify();
    }

    fn replace(
        &mut self,
        title: impl Into<SharedString>,
        table: Table,
        editable: bool,
        cx: &mut Context<Self>,
    ) {
        let (state, grid, events) = Self::make_grid(table, cx);
        self.title = title.into();
        self.state = state;
        self.grid = grid;
        self.notice = None;
        self.shown += 1;
        self.editable = editable;
        self.unanswered = 0;
        self._events = events;
        cx.notify();
    }

    /// Show another table under `title`, from its first cell.
    pub fn set_table(
        &mut self,
        title: impl Into<SharedString>,
        table: ReadOnly,
        cx: &mut Context<Self>,
    ) {
        self.replace(title, table.0, false, cx);
    }

    /// Show an editable table under `title`, from its first cell. Every
    /// change made in it is handed out as an [`Edited`] event. Returns the
    /// number [`Edited::table`] carries for it.
    pub fn set_editable_table(
        &mut self,
        title: impl Into<SharedString>,
        table: Table,
        cx: &mut Context<Self>,
    ) -> u64 {
        self.replace(title, table, true, cx);
        self.shown
    }

    /// The store's answer for the edits handed out with `ticket` in table
    /// `table`: kept, or refused with the reason. The grid marks the cells
    /// failed and puts rows back on a refusal, and says why under the
    /// table. An answer for a table no longer shown is dropped.
    pub fn settle(
        &mut self,
        table: u64,
        ticket: Ticket,
        outcome: Result<(), String>,
        cx: &mut Context<Self>,
    ) {
        if table != self.shown || !self.editable {
            return;
        }
        self.unanswered = self.unanswered.saturating_sub(1);
        self.state
            .update(cx, |s, cx| s.settle_changes(ticket, outcome, cx));
        cx.notify();
    }

    /// Whether the table on show takes edits.
    pub fn is_editable(&self) -> bool {
        self.editable
    }

    /// Batches of edits handed out that the store has not answered yet.
    pub fn unanswered(&self) -> usize {
        self.unanswered
    }

    /// Say `line` under the table, until the grid says something else or
    /// another table is shown.
    pub fn say(&mut self, line: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.notice = Some(line.into());
        cx.notify();
    }

    /// What the line beside the title says: whether the table takes edits
    /// and, if it does, whether they are kept yet.
    pub fn state_text(&self) -> &'static str {
        match (self.editable, self.unanswered) {
            (false, _) => "Read only",
            (true, 0) => "Saved",
            (true, _) => "Saving\u{2026}",
        }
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
        let state_text = self.state_text();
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
            .child(
                div()
                    .id("data-table-state")
                    .test_support()
                    .child(Label::new(state_text).text_color(theme.muted_foreground)),
            );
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
