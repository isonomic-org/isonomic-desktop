// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The key that goes to the sidebar's search field: Command-F, or
//! Control-F elsewhere, wherever the focus is while Settings is on show.

use ui::component::key_hint::KeyHint;
use ui::component::WindowExt as _;
use ui::{Context, Keystroke, Modifiers, Window};

use super::Settings;

/// The key, as the search field's hint shows it.
pub const KEY: &str = if cfg!(target_os = "macos") {
    "cmd-f"
} else {
    "ctrl-f"
};

/// The hint at the end of the sidebar's search field.
pub fn hint() -> Option<KeyHint> {
    Keystroke::parse(KEY).ok().map(KeyHint::new)
}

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

    /// Put the focus in the sidebar's search field. The library keeps the
    /// field to itself, so it is reached from just before it.
    fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.before_search.focus(window, cx);
        window.focus_next(cx);
    }
}
