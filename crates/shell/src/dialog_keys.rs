// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! What Enter does in a dialog, and where a dialog starts. The library
//! takes Enter anywhere in a dialog as a way to close it, so a press on a
//! focused button closed the dialog without doing what the button says,
//! and a press in a field lost what was typed. Here Enter presses the
//! button that is focused, sends a form from its fields, and closes the
//! dialog only from its own close button.

use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

use ui::component::dialog::{Dialog, DialogFooter};
use ui::{
    div, App, FocusHandle, Global, InteractiveElement as _, IntoElement, KeyBinding, NoAction,
    ParentElement as _, Styled as _, Window,
};

use crate::settings::states::Action;

/// The key context in which Enter is left to the focused button.
const BUTTONS: &str = "IsonomicDialogButtons";

/// The key context of a dialog's body, which tells its fields from the
/// close button in its corner.
const BODY: &str = "IsonomicDialogBody";

/// The key is bound once per app.
struct KeysBound;

impl Global for KeysBound {}

fn bind(cx: &mut App) {
    if !cx.has_global::<KeysBound>() {
        cx.bind_keys([KeyBinding::new("enter", NoAction, Some(BUTTONS))]);
        cx.set_global(KeysBound);
    }
}

/// `child`, whose buttons Enter presses when they are focused.
pub fn pressable(child: impl IntoElement, cx: &mut App) -> impl IntoElement {
    bind(cx);
    div().w_full().key_context(BUTTONS).child(child)
}

/// The dialog's `footer`, whose buttons Enter presses when focused.
pub fn buttons(footer: DialogFooter, cx: &mut App) -> impl IntoElement {
    pressable(footer, cx)
}

/// What Enter does outside a dialog's buttons.
pub enum Enter {
    /// The dialog has only Close left, so Enter closes it.
    Closes,
    /// Nothing: what the dialog does needs its button.
    Stays,
    /// What the dialog's main button does. The dialog closes itself once
    /// that is done.
    Does(Action),
}

impl Enter {
    /// Enter does `act`.
    pub fn does(act: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self::Does(Rc::new(act))
    }
}

/// Where the focus is in one dialog, so that Enter on the close button in
/// its corner still closes it.
#[derive(Clone)]
pub struct DialogKeys {
    /// The dialog itself, which has the focus when nothing in it does.
    whole: Arc<OnceLock<FocusHandle>>,
    /// The step the dialog last drew.
    step: Arc<Mutex<Option<&'static str>>>,
}

impl DialogKeys {
    pub fn new(cx: &mut App) -> Self {
        bind(cx);
        Self {
            whole: Arc::default(),
            step: Arc::default(),
        }
    }

    /// Call right after the dialog is opened: it starts on `first`.
    pub fn start(&self, first: Option<&FocusHandle>, window: &mut Window, cx: &mut App) {
        if let Some(whole) = window.focused(cx) {
            let _ = self.whole.set(whole);
        }
        if let Some(first) = first {
            first.focus(window, cx);
        }
    }

    /// Call on each draw of a dialog that has steps. What had the focus is
    /// gone once the step changes, and keys then reach nothing: they go to
    /// `field`, where the step has one, or to the dialog itself.
    pub fn follow(
        &self,
        step: &'static str,
        field: Option<&FocusHandle>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let last = self.step.lock().unwrap().replace(step);
        // A dialog is drawn a little longer while it closes, when the focus
        // is back on what opened it. It is not taken from there.
        let ours = last.is_none() || self.on_whole(window) || within(&[BODY, BUTTONS], window);
        if last == Some(step) || !ours {
            return;
        }
        if let Some(to) = field.or(self.whole.get()) {
            to.focus(window, cx);
        }
    }

    /// `dialog` with `body`, `footer`, and `enter` for the Enter key.
    pub fn dress(
        &self,
        dialog: Dialog,
        body: impl IntoElement,
        footer: DialogFooter,
        enter: Enter,
        cx: &mut App,
    ) -> Dialog {
        let keys = self.clone();
        dialog
            .child(div().w_full().key_context(BODY).child(body))
            .footer(buttons(footer, cx))
            .on_ok(move |_, window, cx| {
                if keys.on_close_button(window) {
                    return true;
                }
                match &enter {
                    Enter::Closes => true,
                    Enter::Stays => false,
                    Enter::Does(act) => {
                        act(window, cx);
                        false
                    }
                }
            })
    }

    /// Neither the dialog itself nor anything in its body is focused. Its
    /// other buttons take Enter themselves, so this is the close button.
    fn on_close_button(&self, window: &Window) -> bool {
        !self.on_whole(window) && !within(&[BODY], window)
    }

    fn on_whole(&self, window: &Window) -> bool {
        self.whole.get().is_some_and(|h| h.is_focused(window))
    }
}

/// Was what has the focus drawn inside one of `contexts`?
fn within(contexts: &[&str], window: &Window) -> bool {
    let stack = window.context_stack();
    stack
        .iter()
        .any(|context| contexts.iter().any(|name| context.contains(name)))
}
