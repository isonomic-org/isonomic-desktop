// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What choosing a row of the search box does.

use find::{ItemKey, Query};
use ui::component::WindowExt as _;
use ui::{Action, Context, SharedString, Window};

use crate::Shell;

/// What a row opens or runs.
pub enum Target {
    /// A tab of what has this id: an app, or the place of one.
    Tab(SharedString),
    /// The Settings page with this key, on this tab of it.
    Page(SharedString, Option<usize>),
    Command(Box<dyn Action>),
    /// The place in an app that this link names.
    Link(String),
}

impl Clone for Target {
    fn clone(&self) -> Self {
        match self {
            Self::Tab(id) => Self::Tab(id.clone()),
            Self::Page(key, tab) => Self::Page(key.clone(), *tab),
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
    /// Open a link the person chose in the window. The focus leaves the
    /// field it was in, with what is typed there, and the app puts the
    /// cursor where it belongs once it is there. `false` if no app on the
    /// plus opens it.
    pub fn go_to_link(&mut self, link: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let opened = self.open_link(link, window, cx);
        if opened {
            self.focus_shown(window, cx);
        }
        opened
    }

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
                if let Some(of) = self.listed.iter().position(|entry| entry.id == id) {
                    let at = self.tab_of(of, cx);
                    self.select(at, window, cx);
                    self.focus_shown(window, cx);
                }
            }
            Target::Page(key, tab) => {
                self.note_opened(chosen.key, cx);
                self.show_settings_tab(&key, tab, window, cx);
                if let Some(settings) = self.settings() {
                    settings.read(cx).take_focus().focus(window, cx);
                }
            }
            Target::Link(link) => {
                if self.go_to_link(&link, window, cx) {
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
