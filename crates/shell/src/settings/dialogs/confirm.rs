// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A change that removes or restarts something asks first: what will
//! happen in one sentence, Cancel, and a button named by what it does. It
//! starts on Cancel, and only the button itself does it.

use std::rc::Rc;

use ui::component::button::{Button, ButtonVariant, ButtonVariants as _};
use ui::component::dialog::DialogFooter;
use ui::component::{Sizable as _, WindowExt as _};
use ui::{
    div, App, InteractiveElement as _, ParentElement as _, SharedString, TestSupportExt as _,
    Window,
};

use super::super::ids;
use super::super::states::Action;
use crate::dialog_keys::{DialogKeys, Enter};

/// Open the confirmation `id`: `title`, then `sentence`; `verb` does
/// `act` and closes it, Cancel only closes it.
pub fn open(
    id: SharedString,
    title: impl Into<SharedString>,
    sentence: impl Into<SharedString>,
    verb: impl Into<SharedString>,
    act: Action,
    window: &mut Window,
    cx: &mut App,
) {
    let (title, sentence, verb) = (title.into(), sentence.into(), verb.into());
    let (keys, cancel) = (DialogKeys::new(cx), cx.focus_handle());
    let (drawn, first) = (keys.clone(), cancel.clone());
    window.open_dialog(cx, move |dialog, _, cx| {
        let act = Rc::clone(&act);
        drawn.dress(
            dialog.title(title.clone()).centered(),
            div().id(id.clone()).test_support().child(sentence.clone()),
            DialogFooter::new()
                .child(
                    Button::new(ids::part(&id, "cancel"))
                        .label("Cancel")
                        .track_focus(&cancel)
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                )
                .child(
                    Button::new(ids::part(&id, "confirm"))
                        .primary()
                        .label(verb.clone())
                        .on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            act(window, cx);
                        }),
                ),
            Enter::Stays,
            cx,
        )
    });
    keys.start(Some(&first), window, cx);
}

/// What a page's own Reset button says.
pub const RESET: &str = "Reset\u{2026}";

/// The small "Reset…" that ends a page's Reset row, in the look `tone`
/// gives it: [`ButtonVariant::Default`] for a plain one, `Danger` for a soft
/// red one. It asks first, as [`open`] does with `title` and `sentence`,
/// and only Reset does `act`.
pub fn reset_button(
    id: SharedString,
    dialog: SharedString,
    tone: ButtonVariant,
    title: &'static str,
    sentence: &'static str,
    act: Action,
) -> Button {
    Button::new(id)
        .label(RESET)
        .small()
        .with_variant(tone)
        .on_click(move |_, window, cx| {
            open(
                dialog.clone(),
                title,
                sentence,
                "Reset",
                Rc::clone(&act),
                window,
                cx,
            );
        })
}
