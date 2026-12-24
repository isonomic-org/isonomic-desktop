// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What an app's page in Settings needs from the app itself: its acts run,
//! its lists filled in, its live lines. The app is built for it without
//! its tab being chosen, and the page's switches never wait for it.

use std::collections::HashMap;

use isonomic_app::settings::Choice;
use ui::{App, Context, Window};

use super::{AppState, AppTab};

/// What the page waits for, and the lists it has read.
#[derive(Default)]
pub(super) struct PageState {
    /// Acts pressed before the app was built, each once.
    acts: Vec<String>,
    lists: HashMap<String, Vec<Choice>>,
}

impl PageState {
    /// The app could not be built, stopped or was closed: nothing waits
    /// for it any more.
    pub(super) fn forget(&mut self) {
        self.acts.clear();
        self.lists.clear();
    }
}

impl AppTab {
    /// Build the app, if it is not, without its tab being chosen. The
    /// keyboard stays where it is.
    pub fn build_behind(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.state, AppState::Closed | AppState::Failed(_)) {
            self.behind = true;
            self.ask(window, cx).detach();
        }
    }

    /// Run the act `id` of the app's page: now, or once the app is built.
    /// Pressed again meanwhile, it still runs once.
    pub fn run_act(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.act_waits(id) {
            return;
        }
        self.page.acts.push(id.to_owned());
        match self.state {
            AppState::Open(_) => self.run_waiting_acts(window, cx),
            _ => self.build_behind(window, cx),
        }
        cx.notify();
    }

    /// Whether the act `id` waits for the app to be built.
    pub fn act_waits(&self, id: &str) -> bool {
        self.page.acts.iter().any(|act| act == id)
    }

    /// Run what was pressed while the app was being built.
    pub(super) fn run_waiting_acts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for id in std::mem::take(&mut self.page.acts) {
            let AppState::Open(app) = &self.state else {
                return;
            };
            if let Err(error) = reports::panic::contain(|| app.run_act(&id, window, cx)) {
                return self.stopped(error, cx);
            }
        }
    }

    /// Whether the app could not be built, or stopped.
    pub fn failed(&self) -> bool {
        matches!(self.state, AppState::Failed(_))
    }

    /// Ask the app again for the lists `ids` of its page, once it is
    /// built.
    pub fn read_lists(&mut self, ids: &[&'static str], cx: &mut Context<Self>) {
        for id in ids {
            let AppState::Open(app) = &self.state else {
                return;
            };
            match reports::panic::contain(|| app.options(id, cx)) {
                Ok(list) => {
                    self.page.lists.insert((*id).to_owned(), list);
                }
                Err(error) => return self.stopped(error, cx),
            }
        }
        cx.notify();
    }

    /// The items of the page's list `id`, as last read.
    pub fn list(&self, id: &str) -> Option<&[Choice]> {
        self.page.lists.get(id).map(Vec::as_slice)
    }

    /// The app's live line for the row `id` of its page, while it is
    /// built.
    pub fn row_note(&self, id: &str, cx: &App) -> Option<String> {
        match &self.state {
            AppState::Open(app) => app.row_note(id, cx),
            _ => None,
        }
    }
}
