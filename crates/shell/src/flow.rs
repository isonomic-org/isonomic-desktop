// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Flow tab, for developers: a node graph drawn, edited and run with
//! Flow's editor, until an app of its own shows flows.
//!
//! The tab joins the rail the first time a graph is shown and stays for
//! the rest of the window's life; a later graph replaces the one on
//! screen. Graphs are read off the foreground thread by the caller (see
//! [`ui::flow_tab::read_flow`]); nothing is saved.

use ui::flow::Document;
use ui::flow_tab::{blank_flow, FlowTab};
use ui::{AppContext as _, Context, Entity, SharedString, Window};

use crate::{Shell, Tab};

/// The Flow tab's id in the rail.
pub const FLOW_TAB: &str = "flow";

/// A graph to show in the Flow tab, read off the foreground thread.
#[derive(Debug)]
pub struct Opened {
    pub document: Document,
    /// What reading it said: parts dropped, problems in the graph.
    pub note: Option<String>,
}

impl Shell {
    /// Show `flow` under `title` in the Flow tab, adding the tab if needed,
    /// bring the tab on screen and give the graph the keyboard. A graph
    /// that could not be read shows as an empty one, with the reason under
    /// it.
    pub fn open_flow(
        &mut self,
        title: impl Into<SharedString>,
        flow: Result<Opened, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<FlowTab> {
        let tab = self.show_flow(title, flow, window, cx);
        if let Some(index) = self.tabs.iter().position(|t| t.id == FLOW_TAB) {
            self.select(index, window, cx);
        }
        self.focus_flow(window, cx);
        tab
    }

    /// Show `flow` (or why there is none) under `title` in the Flow tab
    /// without changing the tab on screen. While the Flow tab is on screen
    /// the new graph takes the keyboard, as the one it replaces had.
    pub fn show_flow(
        &mut self,
        title: impl Into<SharedString>,
        flow: Result<Opened, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<FlowTab> {
        let title = title.into();
        let tab = match self.flow.clone() {
            Some(tab) => tab,
            None => self.add_flow_tab(cx),
        };
        tab.update(cx, |t, cx| match flow {
            Ok(opened) => t.set_flow(title, opened.document, opened.note, cx),
            Err(why) => t.set_problem(title, why, cx),
        });
        if self.flow_on_screen() {
            self.focus_flow(window, cx);
        }
        tab
    }

    /// Whether the Flow tab is the one on screen.
    pub(crate) fn flow_on_screen(&self) -> bool {
        !self.settings.shown && self.tabs[self.selected].id == FLOW_TAB
    }

    /// Give the graph in the Flow tab the keyboard, if there is one.
    pub(crate) fn focus_flow(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = &self.flow {
            let editor = tab.read(cx).editor().clone();
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
    }

    fn add_flow_tab(&mut self, cx: &mut Context<Self>) -> Entity<FlowTab> {
        let tab = cx.new(|cx| FlowTab::new("", blank_flow(), cx));
        self.flow = Some(tab.clone());
        self.tabs.push(Tab {
            id: FLOW_TAB.into(),
            title: "Flow".into(),
            icon: "flow-connection".into(),
            focus: cx.focus_handle(),
            view: tab.clone().into(),
            app: None,
        });
        cx.notify();
        tab
    }

    /// The Flow tab's content, once a graph was shown.
    pub fn flow(&self) -> Option<&Entity<FlowTab>> {
        self.flow.as_ref()
    }
}
