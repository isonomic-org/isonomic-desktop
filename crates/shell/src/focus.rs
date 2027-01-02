// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What has the focus can leave the screen: a switch scrolled out of a
//! Settings page, a field in an app that Settings took the place of, a
//! button whose page was swapped for another. Keys then reach nothing, Tab
//! among them, so a person without a pointer would be stuck. The window
//! goes on from where the screen starts at the next Tab. Until then nothing
//! moves, so what is drawn again a moment later still has the focus.

use ui::component::WindowExt as _;
use ui::{Context, FocusHandle, Subscription, Window};

use crate::Shell;

#[derive(Default)]
pub(crate) struct Slot {
    /// What had the focus as it left the screen, until it is back; and what
    /// hears that it is.
    gone: Option<(Option<FocusHandle>, Option<Subscription>)>,
    listening: Vec<Subscription>,
}

impl Shell {
    /// Listen for Tab, from the first time the window is drawn.
    pub(crate) fn listen_for_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.tab_focus.listening.is_empty() {
            return;
        }
        let lost = cx.on_focus_lost(window, |shell, window, cx| {
            let gone = window.focused(cx);
            let back = gone.as_ref().map(|handle| {
                cx.on_focus_in(handle, window, |shell, _, _| shell.tab_focus.gone = None)
            });
            shell.tab_focus.gone = Some((gone, back));
        });
        let ours = window.window_handle();
        let shell = cx.weak_entity();
        let key = cx.intercept_keystrokes(move |event, window, cx| {
            let held = event.keystroke.modifiers;
            let tab = event.keystroke.key == "tab" && !(held.control || held.alt || held.platform);
            // Never behind a drawer or a dialog; dialogs see to their own
            // (`dialog_keys`).
            let covered = window.has_active_dialog(cx) || window.has_active_drawer(cx);
            if !tab || window.window_handle() != ours || covered {
                return;
            }
            let went = shell.update(cx, |shell, cx| shell.tab_on(held.shift, window, cx));
            if went.unwrap_or(false) {
                cx.stop_propagation();
            }
        });
        self.tab_focus.listening = vec![lost, key];
    }

    /// Go on from where the screen starts, if what has the focus is gone.
    fn tab_on(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((gone, _)) = self.tab_focus.gone.take() else {
            return false;
        };
        // Something else can have taken the focus since.
        if window.focused(cx) != gone {
            return false;
        }
        match self.settings().filter(|_| self.install.is_none()).cloned() {
            Some(settings) => settings.read(cx).take_focus().focus(window, cx),
            None => self.focus_start(window, cx),
        }
        match back {
            true => window.focus_prev(cx),
            false => window.focus_next(cx),
        }
        true
    }
}
