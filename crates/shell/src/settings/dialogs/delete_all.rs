// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! Delete all data on this computer: not undoable, so the word DELETE is
//! typed before the button turns on. What will happen is listed first.
//! The page says how it went.

use ui::base::v_flex;
use ui::component::dialog::DialogFooter;
use ui::component::WindowExt as _;
use ui::extra::typed_confirm_dialog::{ConfirmEvent, TypedConfirmDialog};
use ui::{
    App, AppContext as _, Entity, Focusable as _, InteractiveElement as _, ParentElement as _,
    SharedString, Styled as _, TestSupportExt as _, WeakEntity, Window,
};

use super::super::{ids, Settings};
use crate::dialog_keys::{pressable, DialogKeys, Enter};

/// The word typed to confirm.
pub const WORD: &str = "DELETE";

/// What deleting does, listed in the dialog.
pub const SAYS: [&str; 3] = [
    "Your chats, files, memory, models, connections and settings on this computer are deleted.",
    "Backups in a folder you chose and other computers in your account are not touched.",
    "This computer\u{2019}s identity is deleted too, and can\u{2019}t be brought back without an account.",
];

/// The dialog's id.
pub fn id() -> SharedString {
    ids::control("storage", "delete-all-dialog")
}

/// Open the typed confirmation over Settings, `view`. The engine is asked
/// only when it confirms, which it does only once the word is typed.
pub fn open(
    view: WeakEntity<Settings>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<TypedConfirmDialog> {
    let typed = cx.new(|cx| {
        TypedConfirmDialog::new(
            "Delete all data on this computer",
            WORD,
            "Delete all data",
            window,
            cx,
        )
    });
    let window_handle = window.window_handle();
    cx.subscribe(&typed, move |_, event: &ConfirmEvent, cx| {
        let confirmed = *event == ConfirmEvent::Confirm;
        let view = view.clone();
        let _ = window_handle.update(cx, |_, window, cx| {
            window.close_dialog(cx);
            if confirmed {
                let _ = view.update(cx, |view, cx| view.delete_all_data(cx));
            }
        });
    })
    .detach();
    let id = id();
    let shown = typed.clone();
    let keys = DialogKeys::new(cx);
    let drawn = keys.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let body = pressable(shown.clone(), cx);
        drawn.dress(
            dialog.centered(),
            v_flex()
                .id(id.clone())
                .test_support()
                .gap_3()
                .child(super::what_happens(&SAYS))
                .child(body),
            DialogFooter::new(),
            Enter::Stays,
            cx,
        )
    });
    // The word comes first: nothing is deleted before it is typed.
    keys.start(Some(&typed.focus_handle(cx)), window, cx);
    typed
}
