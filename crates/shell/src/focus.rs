// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What has the focus can leave the screen: a control goes with its page
//! when another page is opened. No key reaches anything after that, Tab
//! among them, until the pointer is used. So the window puts the focus back
//! where the screen starts.

use ui::component::WindowExt as _;
use ui::{Context, Window};

use crate::Shell;

impl Shell {
    /// Listen for it, from the first time the window is drawn.
    pub(crate) fn keep_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.focus_lost.is_some() {
            return;
        }
        self.focus_lost = Some(cx.on_focus_lost(window, |shell, window, cx| {
            // A dialog sees to its own (`dialog_keys`).
            if window.has_active_dialog(cx) {
                return;
            }
            match shell.settings().cloned() {
                Some(settings) => settings.update(cx, |view, cx| view.focus_start(window, cx)),
                // An app keeps its own focus, also for what it draws again.
                None if shell.tabs[shell.selected].app.is_some() => (),
                None => shell.focus_rail(window, cx),
            }
        }));
    }
}
