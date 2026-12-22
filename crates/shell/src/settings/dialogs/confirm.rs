// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A change that removes or restarts something asks first: what will
//! happen in one sentence, Cancel, and a button named by what it does.

use std::rc::Rc;

use ui::component::button::{Button, ButtonVariants as _};
use ui::component::dialog::DialogFooter;
use ui::component::WindowExt as _;
use ui::{
    div, App, InteractiveElement as _, ParentElement as _, SharedString, TestSupportExt as _,
    Window,
};

use super::super::states::Action;

/// Open the confirmation `id`: `title`, then `sentence`; `verb` does
/// `act` and closes it, Cancel only closes it.
pub fn open(
    id: &'static str,
    title: impl Into<SharedString>,
    sentence: impl Into<SharedString>,
    verb: impl Into<SharedString>,
    act: Action,
    window: &mut Window,
    cx: &mut App,
) {
    let (title, sentence, verb) = (title.into(), sentence.into(), verb.into());
    window.open_dialog(cx, move |dialog, _, _| {
        let act = Rc::clone(&act);
        dialog
            .title(title.clone())
            .centered()
            .child(div().id(id).test_support().child(sentence.clone()))
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new(SharedString::from(format!("{id}-cancel")))
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new(SharedString::from(format!("{id}-confirm")))
                            .primary()
                            .label(verb.clone())
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                act(window, cx);
                            }),
                    ),
            )
    });
}
