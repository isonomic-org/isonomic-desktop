// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Data tab: a table of data in the grid, read only or kept by a
//! store.
//!
//! The tab joins the lineup the first time a table is shown and stays for
//! the rest of the window's life; a later table replaces the one on
//! screen. Tables are read off the foreground thread by the caller (see
//! [`ui::data_table::read_delimited`] and
//! [`ui::data_table::read_delimited_editable`]).
//!
//! An editable table is kept by the window's [`TableStore`]: on the first
//! edit the store is given the table as it was shown, then every edit, in
//! order, one batch at a time. The grid shows each edit at once and marks
//! its cells pending until the store answers, and failed, with the reason,
//! if it refused.

use std::sync::Arc;

use futures::channel::mpsc;
use futures::StreamExt as _;
use ui::data_edits::Snapshot;
use ui::data_table::{read_only, DataTable, Editable, Edited, ReadOnly};
use ui::{AppContext as _, AsyncApp, Context, Entity, SharedString, WeakEntity, Window};

use crate::data_store::{KeptTable, TableStore};
use crate::{Listed, Shell};

/// The Data tab's id in the lineup.
pub const DATA_TAB: &str = "data";

/// A small sample table as comma-separated text, shown when the window is
/// asked for data without a file.
pub const SAMPLE: &str = include_str!("data_sample.csv");

impl Shell {
    /// Keep edits made in the Data tab's editable tables in `store`.
    pub fn keep_data_in(&mut self, store: Arc<dyn TableStore>) {
        self.table_store = Some(store);
    }

    /// Show `table` under `title` in the Data tab, adding the tab if
    /// needed, and bring the tab on screen. A table that could not be read
    /// shows as none, with the reason under it.
    pub fn open_data(
        &mut self,
        title: impl Into<SharedString>,
        table: Result<ReadOnly, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<DataTable> {
        let data = self.show_data(title, table, cx);
        self.bring_data_on_screen(window, cx);
        data
    }

    /// As [`open_data`](Self::open_data), for a table whose edits the
    /// window's store keeps (see [`show_editable_data`](Self::show_editable_data)).
    pub fn open_editable_data(
        &mut self,
        title: impl Into<SharedString>,
        table: Result<Editable, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<DataTable> {
        let data = self.show_editable_data(title, table, cx);
        self.bring_data_on_screen(window, cx);
        data
    }

    fn bring_data_on_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(of) = self.listed.iter().position(|t| t.id == DATA_TAB) {
            let at = self.tab_of(of, cx);
            self.select(at, window, cx);
        }
    }

    /// Show `table` (or why there is none) under `title` in the Data tab
    /// without changing the tab on screen.
    pub fn show_data(
        &mut self,
        title: impl Into<SharedString>,
        table: Result<ReadOnly, String>,
        cx: &mut Context<Self>,
    ) -> Entity<DataTable> {
        let title = title.into();
        let data = self.data_tab(cx);
        self.data_saving = None;
        data.update(cx, |d, cx| match table {
            Ok(table) => d.set_table(title, table, cx),
            Err(why) => d.set_problem(title, why, cx),
        });
        data
    }

    /// Show `table` under `title` in the Data tab, taking edits that the
    /// window's store keeps, without changing the tab on screen. With no
    /// store the table is shown read only, once it is copied as such off
    /// the foreground thread.
    pub fn show_editable_data(
        &mut self,
        title: impl Into<SharedString>,
        table: Result<Editable, String>,
        cx: &mut Context<Self>,
    ) -> Entity<DataTable> {
        let title = title.into();
        let table = match table {
            Ok(table) => table,
            Err(why) => return self.show_data(title, Err(why), cx),
        };
        let Some(store) = self.table_store.clone() else {
            let data = self.data_tab(cx);
            cx.spawn(async move |shell, cx| {
                let (table, _) = table.split();
                let table = cx.background_spawn(async move { read_only(table) }).await;
                let _ = shell.update(cx, |shell, cx| shell.show_data(title, table, cx));
            })
            .detach();
            return data;
        };
        let data = self.data_tab(cx);
        let (table, rows) = table.split();
        let shown = data.update(cx, |d, cx| d.set_editable_table(title.clone(), table, cx));
        let (edits, edited) = mpsc::unbounded();
        self.data_saving = Some(cx.subscribe(&data, move |_, _, event: &Edited, _| {
            if event.table == shown {
                let _ = edits.unbounded_send(event.clone());
            }
        }));
        let weak = data.downgrade();
        cx.spawn(async move |_, cx| {
            keep(store, title.to_string(), rows, shown, edited, weak, cx).await
        })
        .detach();
        data
    }

    fn data_tab(&mut self, cx: &mut Context<Self>) -> Entity<DataTable> {
        match self.data.clone() {
            Some(data) => data,
            None => self.add_data_tab(cx),
        }
    }

    fn add_data_tab(&mut self, cx: &mut Context<Self>) -> Entity<DataTable> {
        let data = cx.new(|cx| DataTable::new("", ReadOnly::empty(), cx));
        self.data = Some(data.clone());
        self.listed.push(Listed {
            id: DATA_TAB.into(),
            title: "Data".into(),
            icon: "layout-dashboard".into(),
            focus: cx.focus_handle(),
            view: data.clone().into(),
            app: None,
        });
        cx.notify();
        data
    }

    /// The Data tab's content, once a table was shown.
    pub fn data(&self) -> Option<&Entity<DataTable>> {
        self.data.as_ref()
    }
}

/// Keep table `shown`'s edits in `store`, in order: the table itself on
/// the first edit, then each batch, answering the table after each. Ends
/// once another table is shown and its last edits are answered.
async fn keep(
    store: Arc<dyn TableStore>,
    title: String,
    rows: Snapshot,
    shown: u64,
    mut edited: mpsc::UnboundedReceiver<Edited>,
    data: WeakEntity<DataTable>,
    cx: &mut AsyncApp,
) {
    // Nothing is kept until something is edited.
    let Some(first) = edited.next().await else {
        return;
    };
    let kept: Result<Arc<dyn KeptTable>, String> = store.keep(title, rows).await;
    let mut next = Some(first);
    while let Some(batch) = next {
        let outcome = match &kept {
            Ok(table) => table.save(batch.edits).await,
            Err(why) => Err(format!("the table could not be kept ({why})")),
        };
        let answered = data.update(cx, |d, cx| d.settle(shown, batch.ticket, outcome, cx));
        if answered.is_err() {
            return;
        }
        next = edited.next().await;
    }
}
