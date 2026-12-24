// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The key that goes to the sidebar's search field: Command-F, or
//! Control-F elsewhere, wherever the focus is while Settings is on show.

use ui::component::WindowExt as _;
use ui::{Context, Modifiers, Window};

use super::Settings;

impl Settings {
    /// Listen for the key, from the first time Settings is drawn.
    pub(super) fn listen_for_search(&mut self, cx: &mut Context<Self>) {
        if self.search_key.is_some() {
            return;
        }
        let view = cx.weak_entity();
        self.search_key = Some(cx.intercept_keystrokes(move |event, window, cx| {
            let keys = &event.keystroke;
            if keys.key != "f" || keys.modifiers != Modifiers::secondary_key(cx) {
                return;
            }
            // What a dialog asks comes first.
            if window.has_active_dialog(cx) {
                return;
            }
            let found = view.update(cx, |view, cx| view.focus_search(window, cx));
            if found.is_ok() {
                cx.stop_propagation();
            }
        }));
    }

    /// Settings left the screen: the key is the shown app's again.
    pub fn hidden(&mut self) {
        self.search_key = None;
    }

    /// Put the focus at the start of Settings: Tab goes to the search field
    /// from there.
    pub fn focus_start(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.before_search.focus(window, cx);
    }

    /// Put the focus in the sidebar's search field. The library keeps the
    /// field to itself, so it is reached from just before it.
    fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_start(window, cx);
        window.focus_next(cx);
    }
}
