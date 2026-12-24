// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What choosing a row of the search box does.

use find::{ItemKey, Query};
use ui::component::WindowExt as _;
use ui::{Action, Context, SharedString, Window};

use crate::Shell;

/// What a row opens or runs.
pub enum Target {
    /// The tab with this id: an app, or the place of one.
    Tab(SharedString),
    /// The Settings page with this key, on this tab of it.
    Page(&'static str, Option<usize>),
    Command(Box<dyn Action>),
    /// The place in an app that this link names.
    Link(String),
}

impl Clone for Target {
    fn clone(&self) -> Self {
        match self {
            Self::Tab(id) => Self::Tab(id.clone()),
            Self::Page(key, tab) => Self::Page(key, *tab),
            Self::Command(action) => Self::Command(action.boxed_clone()),
            Self::Link(link) => Self::Link(link.clone()),
        }
    }
}

/// A row that was chosen, and the text it was chosen for.
#[derive(Clone)]
pub(super) struct Chosen {
    pub key: ItemKey,
    pub query: Query,
    pub target: Target,
}

impl Shell {
    /// Close the box and go where `chosen` says. Closing gives the focus
    /// back to the screen that is left, so what is shown takes it after.
    pub(super) fn go(&mut self, chosen: Chosen, window: &mut Window, cx: &mut Context<Self>) {
        if self.finder.open.take().is_none() {
            return;
        }
        self.note_chosen(&chosen.query, &chosen.key, cx);
        window.close_dialog(cx);
        // An open drawer shows what belongs to the screen being left, and
        // keeps the tabs' commands waiting.
        if window.has_active_drawer(cx) {
            window.close_drawer(cx);
        }
        match chosen.target {
            Target::Tab(id) => {
                if let Some(index) = self.tabs.iter().position(|tab| tab.id == id) {
                    self.select(index, window, cx);
                    self.tabs[index].focus.focus(window, cx);
                }
            }
            Target::Page(key, tab) => {
                self.note_opened(chosen.key, cx);
                self.show_settings_tab(key, tab, window, cx);
                if let Some(settings) = self.settings() {
                    settings.read(cx).take_focus().focus(window, cx);
                }
            }
            Target::Link(link) => {
                // The app puts the cursor where it belongs once it is there.
                if self.open_link(&link, window, cx) {
                    self.tabs[self.selected].focus.focus(window, cx);
                    self.note_opened(chosen.key.clone(), cx);
                    self.finder.sessions.shown = Some(chosen.key);
                }
            }
            // As its key would, once this update is over.
            Target::Command(action) => {
                window.defer(cx, move |window, cx| window.dispatch_action(action, cx))
            }
        }
    }
}
