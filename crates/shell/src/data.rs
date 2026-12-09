// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Data tab: a table of data, read only, in the grid.
//!
//! The tab joins the rail the first time a table is shown and stays for
//! the rest of the window's life; a later table replaces the one on
//! screen. Tables are read off the foreground thread by the caller (see
//! [`ui::data_table::read_delimited`]).

use ui::data_table::DataTable;
use ui::grid::data::Table;
use ui::{AppContext as _, Context, Entity, SharedString, Window};

use crate::{Shell, Tab};

/// The Data tab's id in the rail.
pub const DATA_TAB: &str = "data";

/// A small sample table as comma-separated text, shown when the window is
/// asked for data without a file.
pub const SAMPLE: &str = include_str!("data_sample.csv");

impl Shell {
    /// Show `table` under `title` in the Data tab, adding the tab if
    /// needed, and bring the tab on screen. A table that could not be read
    /// shows as none, with the reason under it.
    pub fn open_data(
        &mut self,
        title: impl Into<SharedString>,
        table: Result<Table, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<DataTable> {
        let data = self.show_data(title, table, cx);
        if let Some(index) = self.tabs.iter().position(|t| t.id == DATA_TAB) {
            self.select(index, window, cx);
        }
        data
    }

    /// Show `table` (or why there is none) under `title` in the Data tab
    /// without changing the tab on screen.
    pub fn show_data(
        &mut self,
        title: impl Into<SharedString>,
        table: Result<Table, String>,
        cx: &mut Context<Self>,
    ) -> Entity<DataTable> {
        let title = title.into();
        let data = match self.data.clone() {
            Some(data) => data,
            None => self.add_data_tab(cx),
        };
        data.update(cx, |d, cx| match table {
            Ok(table) => d.set_table(title, table, cx),
            Err(why) => d.set_problem(title, why, cx),
        });
        data
    }

    fn add_data_tab(&mut self, cx: &mut Context<Self>) -> Entity<DataTable> {
        let data = cx.new(|cx| DataTable::new("", Table::new(Vec::new()), cx));
        self.data = Some(data.clone());
        self.tabs.push(Tab {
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
